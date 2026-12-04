//! The light (0.2.0; the user, 2026-12-03: "lets use a moving light source and use ray tracing to
//! render the ball if possible"): one point light, a small bulb, moving slowly inside the box and
//! never drawn: it shows only in what it does to the ball (`shaders/ball.wgsl` traces its rays).
//!
//! **Where it wants to be** is a slow Lissajous curve ([`Light::path`]), mostly in the front half
//! of the box, so the side the camera sees is lit most of the time; its phases come from the
//! scheme's seed.
//!
//! **It never enters the ball.** The ball reaches every point of the box, so no path fixed in
//! advance can miss it, and no rule that looks only at where the path and the ball are now can keep
//! the light out of the ball without making it jump (it would have to go round the ball, and which
//! way round cannot be chosen continuously). So the light keeps a place of its own, moved in fixed
//! substeps of the scene's time ([`SUBSTEP`], counted from the scene's start): each substep it
//! follows its path at a calm pace, makes way when the ball comes near (out of the way and off the
//! ball's line, on the side it is on), never comes closer than [`NEAREST`] outer radii to the
//! ball's centre, and stays [`INSIDE`] radii inside every face. The ball at each substep is a copy
//! stepped there exactly ([`Ball::step`]), so the light is the same for the same scene time
//! whatever lengths the frames had.

use xiu_scheme::Rng;

use crate::ball::{Ball, Impact};
use crate::math::{V3, add, cross, dot, length, normalize, scale, sub};
use crate::shape;
use crate::space::Space;

/// The light's substep, seconds.
pub const SUBSTEP: f64 = 1.0 / 240.0;

/// The bulb's radius, in parts of the ball's outer radius (it is never drawn: it sets how soft the
/// shadows are and how large the highlight).
pub const BULB: f64 = 0.2;

/// The closest the light's centre comes to the ball's, in outer radii (the bulb never touches the
/// ball: 1.25 - 0.2 > 1).
pub const NEAREST: f64 = 1.25;

/// Within this many outer radii of the ball's centre the light makes way.
pub const MAKE_WAY: f64 = 3.0;

/// How far inside each face the light stays, in outer radii.
pub const INSIDE: f64 = 0.08;

/// How quickly it follows its path, and how quickly it makes way (time constants, seconds).
pub const FOLLOW: f64 = 0.8;
pub const DODGE: f64 = 0.05;

/// The fastest it follows its path, window heights a second (coming back after making way, or
/// after a resize, is never a rush).
pub const FOLLOW_SPEED: f64 = 0.2;

/// The path's periods along x, y and z, seconds (primes: it repeats after about 23 hours).
pub const PERIODS: V3 = [47.0, 29.0, 61.0];

/// How strong it is (`I`), and the distance its fall-off is softened over (`D0`, window heights):
/// the light arriving is `I / (1 + (d / D0)^2)`, 0.1.1's key light (2.6) at 0.6 window heights.
pub const STRENGTH: f64 = 6.3;
pub const FALLOFF: f64 = 0.5;

/// The light's halo, mirrored broadly by the ball's clear coat: its radius in window heights.
pub const GLOW: f64 = 0.12;

/// How much the light lights the room, which lights the ball a little (a factor of the shader's
/// room level).
pub const ROOM: f64 = 1.0;

/// The most passes of the last two rules (nearest, inside) a substep makes.
const PASSES: usize = 4;

/// A fixed direction for making way sideways when the light is right on the ball's line.
const SIDEWAYS: V3 = [0.36, 0.48, 0.8];

/// The light: its path's phases, its place, and the copy of the ball it keeps away from.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    phase: V3,
    place: Option<V3>,
    /// The ball at the last substep (a copy of the scene's, stepped exactly to each substep).
    ghost: Option<Ball>,
    ghost_time: f64,
    /// Substeps taken since the scene's start.
    steps: u64,
    /// A place set by hand (pictures), used instead of `place` while set.
    pinned: Option<V3>,
}

impl Light {
    /// The light for a scene, its phases drawn from `rng`.
    pub fn new(rng: &mut Rng) -> Light {
        let tau = std::f64::consts::TAU;
        let phase = [0.0; 3].map(|_: f64| rng.range(0.0, tau));
        Light {
            phase,
            place: None,
            ghost: None,
            ghost_time: 0.0,
            steps: 0,
            pinned: None,
        }
    }

    /// Where the light is now (window heights, the world's frame): the pinned place if one is set,
    /// else its own, once the scene has a size.
    pub fn place(&self) -> Option<V3> {
        self.pinned.or(self.place)
    }

    /// Pins the light at a place (pictures from chosen sides), or lets it move again (`None`).
    pub fn pin(&mut self, place: Option<V3>) {
        self.pinned = place;
    }

    /// Substeps taken since the scene's start.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Where the light wants to be `t` seconds into the scene, in `space`.
    pub fn path(&self, t: f64, space: &Space) -> V3 {
        let r = space.radius() * shape::OUTER;
        let a = space.aspect;
        let w = |i: usize| (std::f64::consts::TAU * t / PERIODS[i] + self.phase[i]).sin();
        [
            0.70 * (a / 2.0 - 2.0 * r).max(0.0) * w(0),
            0.05 + 0.60 * (0.5 - 2.0 * r).max(0.0) * w(1),
            0.32 + 0.20 * w(2),
        ]
    }

    /// The box was given a size (the first time, or a resize) at scene time `time`, the ball as
    /// it is now (already refitted): the light placed on its path the first time, kept inside the
    /// new box and away from the ball.
    pub fn place_in(&mut self, ball: &Ball, space: &Space, time: f64) {
        let mut place = self.place.unwrap_or_else(|| self.path(time, space));
        settle(&mut place, ball, space);
        self.place = Some(place);
        self.ghost = Some(*ball);
        self.ghost_time = time;
    }

    /// Moves the light on to scene time `to`: every substep up to it, each with the ball stepped
    /// exactly there.
    pub fn advance(&mut self, to: f64, space: &Space) {
        let (Some(mut place), Some(mut ghost)) = (self.place, self.ghost) else {
            return;
        };
        let mut impacts: Vec<Impact> = Vec::new();
        loop {
            let t = (self.steps + 1) as f64 * SUBSTEP;
            // the same substeps for ten seconds in one step or in six hundred
            if t > to + 1e-9 {
                break;
            }
            if t > self.ghost_time {
                ghost.step(t - self.ghost_time, space, &mut impacts);
                impacts.clear();
                self.ghost_time = t;
            }
            let target = self.path(t, space);
            substep(&mut place, target, &ghost, space);
            self.steps += 1;
        }
        self.place = Some(place);
        self.ghost = Some(ghost);
    }
}

/// The ball's outer radius.
fn outer(ball: &Ball) -> f64 {
    ball.radius * shape::OUTER
}

/// One substep: follow the path, make way, never closer than [`NEAREST`], inside the box.
fn substep(place: &mut V3, target: V3, ball: &Ball, space: &Space) {
    let r = outer(ball);
    // 1. follow the path, calmly
    let mut step = scale(sub(target, *place), 1.0 - (-SUBSTEP / FOLLOW).exp());
    let most = FOLLOW_SPEED * SUBSTEP;
    let len = length(step);
    if len > most {
        step = scale(step, most / len);
    }
    *place = add(*place, step);
    // 2. make way: out of the ball's way and off its line
    let w = sub(*place, ball.centre);
    let d = length(w);
    if d < MAKE_WAY * r && d > 0.0 {
        let out = scale(w, 1.0 / d);
        let speed = length(ball.velocity);
        let mut away = out;
        if speed > 0.0 {
            let along = scale(ball.velocity, 1.0 / speed);
            let ahead = dot(out, along).max(0.0);
            let across = sub(w, scale(along, dot(w, along)));
            let side = if length(across) > 1e-9 * r {
                normalize(across)
            } else {
                normalize(cross(along, SIDEWAYS))
            };
            away = normalize(add(out, scale(side, 1.5 * ahead)));
        }
        let push = (MAKE_WAY * r - d) * (1.0 - (-SUBSTEP / DODGE).exp());
        *place = add(*place, scale(away, push));
    }
    // 3 and 4
    settle(place, ball, space);
}

/// Never closer than [`NEAREST`] to the ball's centre, and [`INSIDE`] inside each face, the two
/// rules taken in turn until both hold (at most [`PASSES`] times). Pressed against a face, the
/// light goes round the ball within the face (on the side it is on), as pushing it straight out
/// of the ball would push it through the face: an edge or a corner never needs it (the ball's
/// centre is at least an outer radius from each face, so an edge is at least 1.30 radii from it).
fn settle(place: &mut V3, ball: &Ball, space: &Space) {
    let r = outer(ball);
    let (lo, hi) = (space.min(), space.max());
    let least = NEAREST * r;
    for _ in 0..PASSES {
        let w = sub(*place, ball.centre);
        let d = length(w);
        if d < least {
            let out = if d > 1e-12 {
                scale(w, 1.0 / d)
            } else {
                normalize(SIDEWAYS)
            };
            *place = add(ball.centre, scale(out, least));
        }
        let mut pressed = [false; 3];
        for i in 0..3 {
            let kept = place[i].clamp(lo[i] + INSIDE * r, hi[i] - INSIDE * r);
            pressed[i] = kept != place[i];
            place[i] = kept;
        }
        if length(sub(*place, ball.centre)) >= least - 1e-12 {
            break;
        }
        // round the ball within the faces it is pressed against
        let mut along = sub(*place, ball.centre);
        let mut held = 0.0;
        for i in 0..3 {
            if pressed[i] {
                held += along[i] * along[i];
                along[i] = 0.0;
            }
        }
        let room = least * least - held;
        if room <= 0.0 {
            continue;
        }
        if length(along) < 1e-12 * r {
            along = SIDEWAYS;
            for i in 0..3 {
                if pressed[i] {
                    along[i] = 0.0;
                }
            }
        }
        let along = normalize(along);
        for i in 0..3 {
            if !pressed[i] {
                place[i] = ball.centre[i] + along[i] * room.sqrt() * (1.0 + 1e-9);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ball::Start;
    use xiu_scheme::SEED;

    /// A ball and its light in a box of `aspect`, from `seed`, as the scene makes them.
    struct Run {
        space: Space,
        ball: Ball,
        light: Light,
        time: f64,
        impacts: Vec<Impact>,
    }

    impl Run {
        fn new(seed: u64, aspect: f64) -> Run {
            let mut rng = crate::ball_scheme::numbers(seed);
            let start = Start::new(&mut rng.fork());
            let mut light = Light::new(&mut rng.fork());
            let space = Space::new(aspect);
            let ball = Ball::place(&start, &space);
            light.place_in(&ball, &space, 0.0);
            Run {
                space,
                ball,
                light,
                time: 0.0,
                impacts: Vec::new(),
            }
        }

        fn step(&mut self, dt: f64) {
            self.ball.step(dt, &self.space, &mut self.impacts);
            self.impacts.clear();
            self.time += dt;
            self.light.advance(self.time, &self.space);
        }

        fn resize(&mut self, aspect: f64) {
            self.space = Space::new(aspect);
            self.ball.refit(&self.space);
            self.light.place_in(&self.ball, &self.space, self.time);
        }

        /// The light's distance from the ghost ball's centre, in outer radii, and whether it is
        /// inside the box by INSIDE radii.
        fn check(&self) -> (f64, bool) {
            let g = self.light.ghost.unwrap();
            let r = outer(&g);
            let p = self.light.place().unwrap();
            let d = length(sub(p, g.centre)) / r;
            let (lo, hi) = (self.space.min(), self.space.max());
            let inside = (0..3)
                .all(|i| p[i] >= lo[i] + INSIDE * r - 1e-12 && p[i] <= hi[i] - INSIDE * r + 1e-12);
            (d, inside)
        }
    }

    const ASPECTS: [f64; 5] = [16.0 / 9.0, 1455.0 / 1298.0, 1.0, 0.6, 2.4];

    #[test]
    fn the_light_never_enters_the_ball() {
        // ten minutes at 60 Hz for the Xiu seed at five shapes of window, two for twenty others
        // and for 52, whose ball the light has to make way for closely (0.3.0: the ball's numbers
        // are its scheme's own; of seeds 1 to 120, 52 brings it closest: 1.63 radii)
        let mut least = f64::MAX;
        for (k, seed) in std::iter::once(SEED).chain(1..=20).chain([52]).enumerate() {
            for aspect in ASPECTS {
                let mut run = Run::new(seed, aspect);
                let frames = if k == 0 { 600 * 60 } else { 120 * 60 };
                for _ in 0..frames {
                    run.step(1.0 / 60.0);
                    let (d, inside) = run.check();
                    assert!(d >= NEAREST - 1e-12, "seed {seed} at {aspect}: {d} radii");
                    assert!(inside, "seed {seed} at {aspect}: outside the box");
                    least = least.min(d);
                }
            }
        }
        // and it does come close at times: the rule is what keeps it out
        assert!(least < 2.0, "{least}");
    }

    #[test]
    fn a_ball_too_fast_to_make_way_for_still_never_reaches_the_light() {
        // the light pressed on a face, a ball coming straight at it far faster than the light can
        // make way: the last rules (never closer than NEAREST, inside the box) hold it out
        for (aspect, face) in [(16.0 / 9.0, 0), (1.0, 1), (0.6, 2), (16.0 / 9.0, 2)] {
            let space = Space::new(aspect);
            let mut run = Run::new(SEED, aspect);
            let r = outer(&run.ball);
            let hi = space.max();
            let mut place = [0.0, 0.0, 0.5];
            place[face] = hi[face] - INSIDE * r;
            let mut ghost = run.ball;
            ghost.centre = [0.0, 0.0, 0.5];
            ghost.velocity = [0.0; 3];
            ghost.velocity[face] = 6.0;
            run.light.place = Some(place);
            run.light.ghost = Some(ghost);
            run.light.ghost_time = run.time;
            let mut least = f64::MAX;
            for _ in 0..240 {
                run.time += SUBSTEP;
                run.light.advance(run.time, &space);
                let (d, inside) = run.check();
                least = least.min(d);
                assert!(d >= NEAREST - 1e-12, "{aspect} {face}: {d}");
                assert!(inside);
            }
            assert!(least < 1.5, "{aspect} {face}: the rule was needed: {least}");
        }
    }

    #[test]
    fn the_light_moves_slowly_and_smoothly() {
        // its path, at the shapes of window up to 16:9, never faster than 0.09 window heights a
        // second
        for aspect in [16.0 / 9.0, 1455.0 / 1298.0, 1.0, 0.6] {
            let run = Run::new(SEED, aspect);
            let mut last = run.light.path(0.0, &run.space);
            for k in 1..(240 * 600) {
                let p = run.light.path(k as f64 * SUBSTEP, &run.space);
                let v = length(sub(p, last)) / SUBSTEP;
                assert!(v < 0.09, "{aspect}: {v}");
                last = p;
            }
        }
        // the light itself: no substep moves it more than twice the ball's travel and its own
        // pace; away from the ball no faster than its following pace
        for seed in [SEED, 3, 9] {
            for aspect in ASPECTS {
                let mut run = Run::new(seed, aspect);
                let mut last = run.light.place().unwrap();
                let mut far_since = 0.0;
                let mut worst: f64 = 0.0;
                for _ in 0..(240 * 300) {
                    run.step(SUBSTEP);
                    let p = run.light.place().unwrap();
                    let moved = length(sub(p, last));
                    worst = worst.max(moved / SUBSTEP);
                    assert!(
                        moved <= (2.0 * crate::ball::SPEED + FOLLOW_SPEED) * SUBSTEP,
                        "seed {seed} at {aspect}: {} window heights a second",
                        moved / SUBSTEP
                    );
                    let (d, _) = run.check();
                    if d > MAKE_WAY + 0.01 {
                        far_since += SUBSTEP;
                    } else {
                        far_since = 0.0;
                    }
                    if far_since > 1.0 {
                        assert!(moved <= FOLLOW_SPEED * SUBSTEP + 1e-12);
                    }
                    last = p;
                }
                assert!(worst > 0.0);
            }
        }
    }

    #[test]
    fn the_light_is_the_same_for_the_same_steps_and_any_frame_length() {
        let run = |steps: usize, dt: f64| {
            let mut r = Run::new(SEED, 16.0 / 9.0);
            for _ in 0..steps {
                r.step(dt);
            }
            (r.light.place().unwrap(), r.light.steps())
        };
        assert_eq!(run(600, 1.0 / 60.0), run(600, 1.0 / 60.0));
        let (one, n1) = run(1, 10.0);
        for (steps, dt) in [(600, 1.0 / 60.0), (1440, 1.0 / 144.0), (7, 10.0 / 7.0)] {
            let (p, n) = run(steps, dt);
            assert_eq!(n, n1, "{steps}");
            for i in 0..3 {
                assert!((p[i] - one[i]).abs() < 1e-9, "{steps}: {p:?} {one:?}");
            }
        }
        assert_eq!(n1, 2400);
    }

    #[test]
    fn the_ball_is_lit_from_many_sides() {
        // seen from the ball: front (towards the camera, -z), behind, both sides, above, below
        let mut run = Run::new(SEED, 16.0 / 9.0);
        let mut seen = [false; 6];
        for _ in 0..(180 * 60) {
            run.step(1.0 / 60.0);
            let to = normalize(sub(run.light.place().unwrap(), run.ball.centre));
            for (i, axis) in [0, 0, 1, 1, 2, 2].into_iter().enumerate() {
                let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                if to[axis] * sign > 0.5 {
                    seen[i] = true;
                }
            }
        }
        assert_eq!(seen, [true; 6], "right, left, above, below, behind, front");
    }

    #[test]
    fn a_resize_keeps_the_light_inside_and_out_of_the_ball() {
        let mut run = Run::new(SEED, 900.0 / 600.0);
        for _ in 0..300 {
            run.step(1.0 / 60.0);
        }
        for aspect in [1455.0 / 1298.0, 640.0 / 360.0, 2560.0 / 1440.0, 0.3, 3.0] {
            run.resize(aspect);
            let (d, inside) = run.check();
            assert!(d >= NEAREST - 1e-12 && inside, "{aspect}: at once");
            for _ in 0..(60 * 20) {
                run.step(1.0 / 60.0);
                let (d, inside) = run.check();
                assert!(d >= NEAREST - 1e-12 && inside, "{aspect}: after");
            }
        }
    }

    #[test]
    fn the_light_comes_back_to_its_path_after_making_way() {
        // with the ball far, the light is near its path
        let mut run = Run::new(SEED, 16.0 / 9.0);
        let mut near_path = 0;
        let mut far = 0;
        for _ in 0..(120 * 60) {
            run.step(1.0 / 60.0);
            let (d, _) = run.check();
            if d > 6.0 {
                far += 1;
                let gap = length(sub(
                    run.light.place().unwrap(),
                    run.light.path(run.time, &run.space),
                ));
                if gap < 0.1 {
                    near_path += 1;
                }
            }
        }
        assert!(
            far > 1000 && near_path * 10 > far * 8,
            "{near_path} of {far}"
        );
    }

    #[test]
    fn the_lights_numbers_leave_the_balls_as_they_were() {
        // the ball's start is forked from the scheme's numbers first, the light's after it
        let mut rng = crate::ball_scheme::numbers(SEED);
        let ball = Start::new(&mut rng.fork());
        let mut again = crate::ball_scheme::numbers(SEED);
        assert_eq!(Start::new(&mut again.fork()), ball);
        let _light = Light::new(&mut again.fork());
        // a light that is pinned stays where it is put
        let mut run = Run::new(SEED, 1.0);
        run.light.pin(Some([0.1, 0.2, 0.3]));
        run.step(1.0);
        assert_eq!(run.light.place(), Some([0.1, 0.2, 0.3]));
        run.light.pin(None);
        assert_ne!(run.light.place(), Some([0.1, 0.2, 0.3]));
    }
}
