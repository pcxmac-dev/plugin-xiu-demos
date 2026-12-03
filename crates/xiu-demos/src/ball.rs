//! The ball's motion: a sphere flying straight at a calm speed inside the box, bouncing off its six
//! faces perfectly elastically, and spinning as a ball that touched the face it bounced off.
//!
//! A step finds the face the ball meets first, moves it exactly there, bounces it, and goes on
//! with what is left of the step, so no bounce is missed or doubled at any frame rate and the
//! ball never leaves the box. A bounce turns round only the speed towards the face: the speed
//! itself never changes (the energy of the motion stays exactly what it was). The spin is
//! changed by the touch: the surface of a spinning ball moves at the contact point, and the
//! face's grip takes most of that slip away, as a ball rolling along the face would have none
//! (its spin about the face's normal untouched, as friction cannot turn it). Between bounces
//! the spin turns the ball steadily.

use xiu_scheme::Rng;

use crate::math::{Quat, V3, add, cross, dot, length, normalize, scale, sub};
use crate::shape;
use crate::space::Space;

/// How fast the ball flies, in window heights a second.
pub const SPEED: f64 = 0.42;

/// How much of the slip at the contact a bounce takes away (1: it leaves rolling along the face).
pub const GRIP: f64 = 0.8;

/// The most bounces one step handles (a safety net: a step of a second has one or two).
const MAX_BOUNCES_A_STEP: usize = 100_000;

/// A face of the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Left,
    Right,
    Bottom,
    Top,
    /// The window itself.
    Front,
    Back,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::Left,
        Face::Right,
        Face::Bottom,
        Face::Top,
        Face::Front,
        Face::Back,
    ];

    /// The face at the low or high end of `axis` (x, y, z).
    pub fn of(axis: usize, high: bool) -> Face {
        match (axis, high) {
            (0, false) => Face::Left,
            (0, true) => Face::Right,
            (1, false) => Face::Bottom,
            (1, true) => Face::Top,
            (_, false) => Face::Front,
            (_, true) => Face::Back,
        }
    }

    /// The axis it is across, and whether it is at the axis's high end.
    pub fn axis(self) -> (usize, bool) {
        match self {
            Face::Left => (0, false),
            Face::Right => (0, true),
            Face::Bottom => (1, false),
            Face::Top => (1, true),
            Face::Front => (2, false),
            Face::Back => (2, true),
        }
    }

    /// The unit normal pointing from the face into the box.
    pub fn inward(self) -> V3 {
        let (axis, high) = self.axis();
        let mut n = [0.0; 3];
        n[axis] = if high { -1.0 } else { 1.0 };
        n
    }
}

/// A bounce: the face hit, the contact point on it, and how far into the step it happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub face: Face,
    pub point: V3,
    pub after: f64,
}

/// Where the ball starts, drawn from the scheme's seed before the box's size is known: its place
/// as a part of the box along each axis, its velocity, its spin, and how it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    place: V3,
    velocity: V3,
    spin: V3,
    turn: Quat,
}

impl Start {
    pub fn new(rng: &mut Rng) -> Start {
        let place = [0.0; 3].map(|_: f64| rng.range(0.25, 0.75));
        // no axis left almost still, so it reaches every face, the front and the back too
        let direction = [
            rng.sign() * rng.range(0.55, 1.0),
            rng.sign() * rng.range(0.4, 0.8),
            rng.sign() * rng.range(0.4, 0.8),
        ];
        let velocity = scale(normalize(direction), SPEED);
        let axis = normalize([
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        ]);
        let spin = scale(axis, rng.range(1.0, 3.0));
        let turn = Quat::uniform(rng.unit(), rng.unit(), rng.unit());
        Start {
            place,
            velocity,
            spin,
            turn,
        }
    }
}

/// The ball now: where it is, how it moves and spins, how it is turned (its frame to the
/// world's), and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub centre: V3,
    pub velocity: V3,
    /// Its angular velocity, radians a second about the world's axes.
    pub spin: V3,
    pub turn: Quat,
    /// Its outer radius (the crowns of its padded panels; its seams lie a little lower).
    pub radius: f64,
}

/// Where the ball's centre can be in `space`: the box less its outer radius on each side (its
/// panels' crowns, the furthest its padded surface reaches: [`shape::OUTER`]), so no part of it
/// ever sinks into a face.
pub fn bounds(space: &Space) -> (V3, V3) {
    let r = space.radius() * shape::OUTER;
    let (min, max) = (space.min(), space.max());
    (min.map(|m| m + r), max.map(|m| m - r))
}

impl Ball {
    /// The ball at `start` in `space`.
    pub fn place(start: &Start, space: &Space) -> Ball {
        let (lo, hi) = bounds(space);
        Ball {
            centre: std::array::from_fn(|i| lo[i] + (hi[i] - lo[i]) * start.place[i]),
            velocity: start.velocity,
            spin: start.spin,
            turn: start.turn,
            radius: space.radius(),
        }
    }

    /// The ball after the box changed (a resize): its new radius, and its centre kept inside.
    pub fn refit(&mut self, space: &Space) {
        self.radius = space.radius();
        let (lo, hi) = bounds(space);
        for i in 0..3 {
            self.centre[i] = self.centre[i].clamp(lo[i], hi[i]);
        }
    }

    /// The energy of its flight (per unit of mass): the same before and after every bounce.
    pub fn energy(&self) -> f64 {
        dot(self.velocity, self.velocity) / 2.0
    }

    /// How fast its surface slides over `face` where it would touch it: the contact point's
    /// velocity along the face.
    pub fn slip(&self, face: Face) -> V3 {
        let n = face.inward();
        let tangential = sub(self.velocity, scale(n, dot(self.velocity, n)));
        // the contact point is at -radius * n from the centre
        let surface = cross(self.spin, scale(n, -self.radius));
        let surface = sub(surface, scale(n, dot(surface, n)));
        add(tangential, surface)
    }

    /// Flies straight for `t` seconds, turning with its spin.
    fn fly(&mut self, t: f64) {
        self.centre = add(self.centre, scale(self.velocity, t));
        let rate = length(self.spin);
        if rate > 0.0 && t > 0.0 {
            self.turn = self
                .turn
                .then(Quat::about(self.spin, rate * t))
                .normalized();
        }
    }

    /// Bounces off `face`: the speed towards it turned round, the spin given by the touch.
    fn bounce(&mut self, face: Face) {
        let (axis, _) = face.axis();
        let n = face.inward();
        // the spin a ball rolling along this face would have, from its velocity along it
        let along = sub(self.velocity, scale(n, dot(self.velocity, n)));
        let rolling = scale(cross(n, along), 1.0 / self.radius);
        let about_normal = scale(n, dot(self.spin, n));
        let across = sub(self.spin, about_normal);
        self.spin = add(about_normal, add(across, scale(sub(rolling, across), GRIP)));
        // perfectly elastic: only the sign of the speed towards the face changes
        self.velocity[axis] = -self.velocity[axis];
    }

    /// Moves on by `dt` seconds in `space`, each bounce added to `impacts` in the order they
    /// happened.
    pub fn step(&mut self, dt: f64, space: &Space, impacts: &mut Vec<Impact>) {
        let (lo, hi) = bounds(space);
        let mut left = dt.max(0.0);
        let mut done = 0.0;
        for _ in 0..MAX_BOUNCES_A_STEP {
            // the face it meets first, and when
            let mut first: Option<(f64, Face)> = None;
            for axis in 0..3 {
                let v = self.velocity[axis];
                let (t, high) = if v > 0.0 {
                    ((hi[axis] - self.centre[axis]) / v, true)
                } else if v < 0.0 {
                    ((lo[axis] - self.centre[axis]) / v, false)
                } else {
                    continue;
                };
                let t = t.max(0.0);
                if first.is_none_or(|(sooner, _)| t < sooner) {
                    first = Some((t, Face::of(axis, high)));
                }
            }
            match first {
                Some((t, face)) if t <= left => {
                    self.fly(t);
                    let (axis, high) = face.axis();
                    self.centre[axis] = if high { hi[axis] } else { lo[axis] };
                    self.keep_inside(lo, hi);
                    self.bounce(face);
                    let mut point = self.centre;
                    point[axis] = if high {
                        space.max()[axis]
                    } else {
                        space.min()[axis]
                    };
                    impacts.push(Impact {
                        face,
                        point,
                        after: done + t,
                    });
                    left -= t;
                    done += t;
                }
                _ => {
                    self.fly(left);
                    self.keep_inside(lo, hi);
                    return;
                }
            }
        }
        log::warn!(
            "a step of {dt} s bounced the ball {MAX_BOUNCES_A_STEP} times: the rest skipped"
        );
    }

    /// Its centre within `lo`..`hi` (a rounding past a face is taken back).
    fn keep_inside(&mut self, lo: V3, hi: V3) {
        for i in 0..3 {
            self.centre[i] = self.centre[i].clamp(lo[i], hi[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xiu_scheme::SEED;

    fn ball(space: &Space) -> Ball {
        Ball::place(&Start::new(&mut Rng::new(SEED)), space)
    }

    #[test]
    fn a_million_steps_stay_inside_the_box_and_keep_the_energy() {
        let space = Space::new(16.0 / 9.0);
        let mut b = ball(&space);
        let energy = b.energy();
        let (lo, hi) = bounds(&space);
        let mut impacts = Vec::new();
        let mut faces = std::collections::HashSet::new();
        for step in 0..1_000_000 {
            // frames of uneven length, as a real window gives
            let dt = if step % 7 == 0 {
                1.0 / 30.0
            } else {
                1.0 / 144.0
            };
            b.step(dt, &space, &mut impacts);
            for i in 0..3 {
                assert!(
                    b.centre[i] >= lo[i] && b.centre[i] <= hi[i],
                    "{step}: {b:?}"
                );
            }
            for impact in impacts.drain(..) {
                faces.insert(impact.face);
                assert!(impact.after >= 0.0 && impact.after <= dt);
            }
        }
        // perfectly elastic: the speed never changes
        assert!(
            (b.energy() - energy).abs() <= energy * 1e-12,
            "{} {energy}",
            b.energy()
        );
        assert!((length(b.velocity) - SPEED).abs() < 1e-12);
        assert_eq!(faces.len(), 6, "every face is hit: {faces:?}");
        // the turn stays a rotation
        let q = b.turn;
        assert!((q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_bounce_turns_round_the_speed_towards_the_face_and_lands_on_it() {
        let space = Space::new(1.5);
        let (lo, hi) = bounds(&space);
        let mut b = ball(&space);
        b.centre = [hi[0] - 0.01, 0.0, 0.5];
        b.velocity = [0.3, 0.1, -0.2];
        let mut impacts = Vec::new();
        b.step(0.1, &space, &mut impacts);
        assert_eq!(impacts.len(), 1);
        let hit = impacts[0];
        assert_eq!(hit.face, Face::Right);
        assert!((hit.after - 0.01 / 0.3).abs() < 1e-12);
        assert!((hit.point[0] - space.max()[0]).abs() < 1e-12, "on the face");
        assert!((hit.point[1] - 0.1 * hit.after).abs() < 1e-12);
        assert_eq!(b.velocity, [-0.3, 0.1, -0.2]);
        assert!(b.centre[0] < hi[0] && b.centre[0] > lo[0]);
        // and back the other way by the rest of the step
        assert!((b.centre[0] - (hi[0] - 0.3 * (0.1 - hit.after))).abs() < 1e-12);
    }

    #[test]
    fn a_bounce_gives_the_spin_of_a_ball_rolling_along_the_face() {
        let space = Space::new(16.0 / 9.0);
        let (_, hi) = bounds(&space);
        let mut b = ball(&space);
        // flying up into the top face, sideways and back, with a spin of its own
        b.centre = [0.0, hi[1] - 1e-6, 0.5];
        b.velocity = [0.25, 0.3, 0.1];
        b.spin = [0.7, -1.9, 2.3];
        let slip_before = b.slip(Face::Top);
        let normal_spin = dot(b.spin, Face::Top.inward());
        let mut impacts = Vec::new();
        b.step(1e-5, &space, &mut impacts);
        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].face, Face::Top);
        let slip_after = b.slip(Face::Top);
        // the grip takes that share of the slip away, and none of the spin about the normal
        for i in 0..3 {
            assert!(
                (slip_after[i] - slip_before[i] * (1.0 - GRIP)).abs() < 1e-6,
                "{slip_after:?} {slip_before:?}"
            );
        }
        assert!((dot(b.spin, Face::Top.inward()) - normal_spin).abs() < 1e-12);
        // rolling along the top at 0.25 (x) and 0.1 (z): a spin about z and x, in proportion
        let rolling = scale(cross(Face::Top.inward(), [0.25, 0.0, 0.1]), 1.0 / b.radius);
        assert!(
            length(rolling) > 3.0,
            "a fast spin for a small ball: {rolling:?}"
        );
    }

    #[test]
    fn the_spin_turns_the_ball_between_bounces() {
        let space = Space::new(1.0);
        let mut b = ball(&space);
        b.velocity = [0.0, 0.0, 1e-9];
        b.centre = [0.0, 0.0, 0.5];
        b.spin = [0.0, 0.0, std::f64::consts::PI];
        b.turn = Quat::IDENTITY;
        let mut impacts = Vec::new();
        for _ in 0..60 {
            b.step(1.0 / 120.0, &space, &mut impacts);
        }
        // half a second at half a turn a second: a quarter turn about z
        let x = b.turn.rotate([1.0, 0.0, 0.0]);
        assert!(length(sub(x, [0.0, 1.0, 0.0])) < 1e-9, "{x:?}");
        assert!(impacts.is_empty());
    }

    #[test]
    fn the_same_seed_and_steps_give_the_same_ball_and_frames_of_any_length_agree() {
        let space = Space::new(16.0 / 9.0);
        let run = |dts: &[f64]| {
            let mut b = ball(&space);
            let mut impacts = Vec::new();
            for &dt in dts {
                b.step(dt, &space, &mut impacts);
            }
            (b, impacts.len())
        };
        let sixty = vec![1.0 / 60.0; 600];
        assert_eq!(run(&sixty), run(&sixty));
        // ten seconds in one step or in six hundred: the same place and bounces
        let (a, na) = run(&sixty);
        let (b, nb) = run(&[10.0]);
        assert_eq!(na, nb);
        assert!(length(sub(a.centre, b.centre)) < 1e-9, "{a:?} {b:?}");
        assert!(length(sub(a.spin, b.spin)) < 1e-9);
        let other = Ball::place(&Start::new(&mut Rng::new(SEED + 1)), &space);
        assert_ne!(other.centre, ball(&space).centre);
    }

    #[test]
    fn a_smaller_box_keeps_the_ball_inside() {
        let wide = Space::new(2.4);
        let mut b = ball(&wide);
        b.centre = bounds(&wide).1;
        let narrow = Space::new(0.6);
        b.refit(&narrow);
        let (lo, hi) = bounds(&narrow);
        for i in 0..3 {
            assert!(b.centre[i] >= lo[i] && b.centre[i] <= hi[i]);
        }
        assert!((b.radius - narrow.radius()).abs() < 1e-12);
        let mut impacts = Vec::new();
        b.step(30.0, &narrow, &mut impacts);
        assert!(!impacts.is_empty());
    }

    #[test]
    fn the_start_reaches_every_axis_at_a_calm_speed() {
        for seed in 0..200 {
            let s = Start::new(&mut Rng::new(seed));
            assert!((length(s.velocity) - SPEED).abs() < 1e-12);
            for v in s.velocity {
                assert!(v.abs() > SPEED * 0.25, "{seed}: {:?}", s.velocity);
            }
            assert!(s.place.iter().all(|p| (0.25..0.75).contains(p)));
        }
    }

    #[test]
    fn a_bounce_uses_the_outer_radius_so_the_padding_never_sinks_into_a_face() {
        let space = Space::new(16.0 / 9.0);
        let panels = crate::telstar::panels();
        let mut b = ball(&space);
        b.centre = [0.0, 0.0, 0.5];
        b.velocity = [SPEED, 0.0, 0.0];
        let mut impacts = Vec::new();
        b.step(10.0, &space, &mut impacts);
        let hit = impacts[0];
        assert_eq!(hit.face, Face::Right);
        // at the touch the centre is the outer radius from the face
        let at_touch = hit.point[0] - space.radius() * shape::OUTER;
        let (_, hi) = bounds(&space);
        assert!((hi[0] - at_touch).abs() < 1e-12);
        // and however the ball is turned, no point of its surface is past the face then
        let mut rng = Rng::new(3);
        for _ in 0..5000 {
            let u = normalize([0.0; 3].map(|_: f64| rng.range(-1.0, 1.0)));
            let reach = shape::radius(&panels, u) * space.radius();
            assert!(at_touch + reach * u[0] <= space.max()[0] + 1e-12);
        }
        // the crowns touch it exactly: a panel's middle turned to the face
        let crown = shape::radius(&panels, panels[0].normal) * space.radius();
        assert!((at_touch + crown - space.max()[0]).abs() < 1e-12);
        // the outer radius is the most the surface reaches
        const { assert!(shape::OUTER > shape::INNER) };
    }
}
