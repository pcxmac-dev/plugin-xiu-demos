//! The cube's grid and the waves that light it. The box the ball flies in is invisible: each face
//! is a grid of crossing lines (about a quarter of the ball's diameter apart, [`spacing`]) that
//! shows only where a bounce lights it. A bounce lights its face as a drop of water lights a pond:
//! a wave of a few concentric crests, bright rings with dark troughs between them, runs out from
//! the contact point, the first crest leading, each crest behind it weaker, out to three or four
//! ball diameters, fading with distance and with time, gone after [`LIFE`] seconds ([`wave`]).
//! Only the grid's lines light up: the wave sets how bright a line is, the space between the lines
//! stays dark (the shader, `grid.wgsl`, draws the lines and the same wave).
//!
//! The grid is the cube's, fixed to the box (the same lines for every bounce, meeting at the
//! box's edges), so the contact point can be anywhere in a cell: the wave starts as a ring round
//! the ball, a radius out, and nothing is lit at the contact point itself (where the drop's crater
//! is), so no bright cross runs through the ball's centre. Each ripple is one
//! quad lying on its face, as far as its wave reaches and cut to the face, so only those pixels
//! are shaded; several can overlap, on one face or on several.

use std::f64::consts::TAU;

use crate::ball::Face;
use crate::math::V3;
use crate::space::Space;

/// How long a ripple lasts, in seconds (it is all but gone by 1.5 s).
pub const LIFE: f64 = 1.6;

/// Where the wave starts: its first crest's distance from the contact point, in ball diameters
/// (the ball's radius: the ring is born round the ball, as a drop's round the drop).
pub const START: f64 = 0.5;

/// How fast the first crest runs out, in ball diameters a second.
pub const SPEED: f64 = 2.6;

/// The distance between crests at the hit, and how much it grows each second, in ball diameters
/// (a drop's rings spread apart as they go).
pub const WAVELENGTH: (f64, f64) = (0.55, 0.35);

/// How far the wave reaches, in ball diameters: nothing is lit further out.
pub const REACH: f64 = 3.75;

/// How fast the crests behind the first weaken (each by e^(-1/DECAY)), and how many there are.
pub const DECAY: f64 = 1.5;
pub const CRESTS: f64 = 4.0;

/// The grid lines' brightest (their alpha at the first crest, at the hit).
pub const STRENGTH: f64 = 1.0;

/// The grid's cells across a ball's diameter.
pub const CELLS_PER_DIAMETER: f64 = 4.0;

/// The most ripples kept at once (the oldest goes first).
pub const MOST: usize = 8;

/// Floats in one of a ripple's vertices: its place in the world (3), its place in the grid's cells
/// (2), its place on the face from the contact point in ball diameters (2), its age in seconds.
pub const VERTEX_FLOATS: usize = 8;

/// One ripple: the face hit, the contact point, and when (the scheme's time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ripple {
    pub face: Face,
    pub point: V3,
    pub born: f64,
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How bright the wave makes the grid's lines `d` ball diameters from the contact point, `age`
/// seconds after the hit, from 0 to 1 (times [`STRENGTH`]). `grid.wgsl` computes the same.
pub fn wave(d: f64, age: f64) -> f64 {
    if !(0.0..LIFE).contains(&age) {
        return 0.0;
    }
    let front = START + SPEED * age;
    let lambda = WAVELENGTH.0 + WAVELENGTH.1 * age;
    // 0 at the first crest, 1 at the next one in, and so on
    let phase = (front - d) / lambda;
    let c = 0.5 + 0.5 * (TAU * phase).cos();
    let crest = c * c;
    let behind = (-phase.max(0.0) / DECAY).exp() * (1.0 - smoothstep(CRESTS - 0.5, CRESTS, phase));
    let ahead = if phase < 0.0 {
        (-(phase / 0.18).powi(2)).exp()
    } else {
        1.0
    };
    let centre = smoothstep(START * 0.5, START, d);
    let far = (1.0 - smoothstep(REACH * 0.75, REACH, d)) / (1.0 + 0.25 * d);
    let fade = 1.0 - smoothstep(0.2, LIFE, age);
    crest * behind * ahead * centre * far * fade
}

/// The grid's spacing along each axis of `space`'s box: as near a quarter of the ball's diameter
/// as a whole number of cells across the box allows, so lines run along every edge.
pub fn spacing(space: &Space) -> V3 {
    let target = 2.0 * space.radius() / CELLS_PER_DIAMETER;
    let (min, max) = (space.min(), space.max());
    std::array::from_fn(|i| {
        let extent = max[i] - min[i];
        extent / (extent / target).round().max(1.0)
    })
}

/// The ripples showing now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ripples {
    list: Vec<Ripple>,
}

impl Ripples {
    /// Adds a ripple (the oldest dropped past [`MOST`]).
    pub fn add(&mut self, ripple: Ripple) {
        if self.list.len() == MOST {
            self.list.remove(0);
        }
        self.list.push(ripple);
    }

    /// Drops those over at `now`.
    pub fn expire(&mut self, now: f64) {
        self.list.retain(|r| now - r.born < LIFE);
    }

    pub fn list(&self) -> &[Ripple] {
        &self.list
    }

    /// The vertices of every ripple at `now` in `space`: those on the faces behind the ball
    /// first, then those on the front face (the window, in front of the ball, so drawn after
    /// it); with how many vertices are behind.
    pub fn vertices(&self, now: f64, space: &Space) -> (Vec<f32>, u32) {
        let mut out = Vec::with_capacity(self.list.len() * 6 * VERTEX_FLOATS);
        let mut behind = 0;
        for front in [false, true] {
            for r in self
                .list
                .iter()
                .filter(|r| (r.face == Face::Front) == front)
            {
                let before = out.len();
                quad(r, now, space, &mut out);
                if !front {
                    behind += ((out.len() - before) / VERTEX_FLOATS) as u32;
                }
            }
        }
        (out, behind)
    }
}

/// The two axes along a face (the third is across it).
fn along(face: Face) -> (usize, usize) {
    match face.axis().0 {
        0 => (2, 1),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// A ripple's quad: as far as its wave reaches, cut to its face; nothing once it is over.
fn quad(r: &Ripple, now: f64, space: &Space, out: &mut Vec<f32>) {
    let age = now - r.born;
    if !(0.0..LIFE).contains(&age) {
        return;
    }
    let diameter = 2.0 * space.radius();
    let reach = (REACH + 0.1) * diameter;
    let (a, b) = along(r.face);
    let (min, max) = (space.min(), space.max());
    let cells = spacing(space);
    let span = |axis: usize| {
        let lo = (r.point[axis] - reach).max(min[axis]);
        let hi = (r.point[axis] + reach).min(max[axis]);
        (lo, hi)
    };
    let ((a0, a1), (b0, b1)) = (span(a), span(b));
    if a1 <= a0 || b1 <= b0 {
        return;
    }
    for (ua, ub) in [(a0, b0), (a1, b0), (a0, b1), (a0, b1), (a1, b0), (a1, b1)] {
        let mut p = r.point;
        p[a] = ua;
        p[b] = ub;
        out.extend_from_slice(&[p[0] as f32, p[1] as f32, p[2] as f32]);
        out.extend_from_slice(&[
            ((ua - min[a]) / cells[a]) as f32,
            ((ub - min[b]) / cells[b]) as f32,
        ]);
        out.extend_from_slice(&[
            ((ua - r.point[a]) / diameter) as f32,
            ((ub - r.point[b]) / diameter) as f32,
        ]);
        out.push(age as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ripple(face: Face, point: V3, born: f64) -> Ripple {
        Ripple { face, point, born }
    }

    /// The wave's brightness along a line out from the contact point, every 1/200 diameter.
    fn profile(age: f64) -> Vec<f64> {
        (0..=(REACH * 200.0) as usize)
            .map(|k| wave(k as f64 / 200.0, age))
            .collect()
    }

    /// The first crest, the one furthest out (ball diameters out, and how bright).
    fn leading(age: f64) -> (f64, f64) {
        let p = profile(age);
        (1..p.len() - 1)
            .rev()
            .find(|&k| p[k] > p[k - 1] && p[k] >= p[k + 1] && p[k] > 0.003)
            .map_or((0.0, 0.0), |k| (k as f64 / 200.0, p[k]))
    }

    fn brightest(age: f64) -> f64 {
        profile(age).into_iter().fold(0.0, f64::max)
    }

    #[test]
    fn the_crests_run_outward_and_fade_within_its_life() {
        let mut last = (0.0, f64::MAX);
        for age in [0.0, 0.1, 0.3, 0.6, 1.0, 1.2] {
            let (at, how) = leading(age);
            assert!(
                at > last.0,
                "{age}: the first crest further out ({at} > {})",
                last.0
            );
            assert!(how < last.1, "{age}: and weaker ({how} < {})", last.1);
            last = (at, how);
        }
        // it reaches three to four diameters out while it can still be seen
        let (at, how) = leading(1.1);
        assert!(at > 3.0 && at < 4.0 && how > 0.02, "{at} {how}");
        // all but gone by 1.5 s, gone at its life's end, nothing before the hit
        let first = brightest(0.1);
        assert!(brightest(1.5) < first * 0.05);
        for age in [LIFE, LIFE + 0.5, 2.0, -0.01] {
            assert!(profile(age).iter().all(|&b| b == 0.0), "{age}");
        }
        const { assert!(LIFE >= 1.0 && LIFE <= 2.0) };
    }

    #[test]
    fn a_wave_is_several_crests_with_dark_troughs_and_nothing_at_the_contact_point() {
        let p = profile(0.6);
        let mut crests = Vec::new();
        for k in 1..p.len() - 1 {
            if p[k] > p[k - 1] && p[k] >= p[k + 1] && p[k] > 0.01 {
                crests.push((k as f64 / 200.0, p[k]));
            }
        }
        assert!(crests.len() >= 3, "{crests:?}");
        // the first crest leads (furthest out) and is the brightest
        let first = crests.last().unwrap();
        assert!(crests.iter().all(|c| c.1 <= first.1));
        // between two crests the line goes dark
        let (a, b) = (crests[crests.len() - 2].0, first.0);
        let trough = (((a * 200.0) as usize)..((b * 200.0) as usize))
            .map(|k| p[k])
            .fold(f64::MAX, f64::min);
        assert!(trough < first.1 * 0.05, "{trough}");
        // no light at the contact point at any time: no cross through the ball's centre
        for age in [0.0, 0.05, 0.2, 0.5, 1.0] {
            assert_eq!(wave(0.0, age), 0.0);
            assert!(wave(START * 0.4, age) == 0.0);
        }
    }

    #[test]
    fn the_grid_is_a_quarter_of_the_balls_diameter_and_fits_the_box() {
        for aspect in [16.0 / 9.0, 1.0, 0.6, 2.4] {
            let space = Space::new(aspect);
            let target = space.radius() / 2.0;
            let s = spacing(&space);
            for i in 0..3 {
                let extent = space.max()[i] - space.min()[i];
                let n = extent / s[i];
                assert!((n - n.round()).abs() < 1e-9, "a whole number of cells");
                assert!((s[i] / target - 1.0).abs() < 0.1, "{aspect}: {s:?}");
            }
        }
    }

    #[test]
    fn a_ripple_lies_on_its_face_cut_to_it_and_front_ones_come_last() {
        let space = Space::new(16.0 / 9.0);
        let d = 2.0 * space.radius();
        let mut ripples = Ripples::default();
        // near the back face's left edge: cut there
        ripples.add(ripple(Face::Front, [0.1, 0.2, 0.0], 0.0));
        ripples.add(ripple(Face::Back, [-0.8, 0.0, 1.0], 0.0));
        let (v, behind) = ripples.vertices(0.3, &space);
        assert_eq!(v.len(), 2 * 6 * VERTEX_FLOATS);
        assert_eq!(behind, 6);
        let vertex = |i: usize| &v[i * VERTEX_FLOATS..(i + 1) * VERTEX_FLOATS];
        let cells = spacing(&space);
        for i in 0..6 {
            let back = vertex(i);
            assert_eq!(back[2], 1.0, "on the back face");
            assert!(back[0] >= space.min()[0] as f32 - 1e-6);
            // its place in the grid's cells, fixed to the box
            let x_cells = (f64::from(back[0]) - space.min()[0]) / cells[0];
            assert!((f64::from(back[3]) - x_cells).abs() < 1e-3);
            // and on the face from the contact point, in diameters
            assert!((f64::from(back[5]) - (f64::from(back[0]) + 0.8) / d).abs() < 1e-4);
            assert!((back[7] - 0.3).abs() < 1e-6, "its age");
            let front = vertex(6 + i);
            assert_eq!(front[2], 0.0, "the front face, drawn after the ball");
        }
    }

    #[test]
    fn old_ripples_go_no_more_than_the_most_are_kept_and_none_draw_nothing() {
        let space = Space::new(1.0);
        let mut ripples = Ripples::default();
        assert_eq!(ripples.vertices(0.0, &space), (Vec::new(), 0), "at rest");
        for i in 0..MOST + 3 {
            ripples.add(ripple(Face::Left, [-0.5, 0.0, 0.5], i as f64 * 0.01));
        }
        assert_eq!(ripples.list().len(), MOST);
        assert_eq!(ripples.list()[0].born, 0.03);
        ripples.expire(0.03 + LIFE);
        assert_eq!(ripples.list().len(), MOST - 1);
        ripples.expire(10.0);
        assert!(ripples.list().is_empty());
        assert_eq!(ripples.vertices(10.0, &space).0.len(), 0);
        // a side face's quad runs along z and y
        let mut side = Ripples::default();
        side.add(ripple(Face::Left, [-0.5, 0.1, 0.4], 0.0));
        let (v, behind) = side.vertices(0.2, &space);
        assert_eq!(behind, 6);
        assert!(v.chunks(VERTEX_FLOATS).all(|c| c[0] == -0.5));
    }
}
