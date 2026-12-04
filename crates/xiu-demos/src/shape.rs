//! The ball's shape: a padded leather ball, its surface displaced, not only its shading. Each
//! panel is pillowed, its crown on the outer sphere and its sides falling towards its seams; along
//! every seam the surface dips into a narrow groove, where the stitches are. So the ball is not
//! a perfect sphere: its outline is gently scalloped where seams cross it, and its normals (and the
//! light) come from that shape.
//!
//! The surface is a radius for each direction from the centre, `radius(u)`, in parts of the
//! ball's outer radius (the crowns, 1). The shader (`shaders/ball.wgsl`) ray-marches the same
//! function; this is its twin on the CPU, for the tests and for the flight, whose collisions use
//! the outer radius ([`OUTER`]) so the ball never sinks into a face.
//!
//! A direction's panel is the one whose plane its ray meets first (`telstar.rs`); the distance to
//! the seam with a neighbour `j` is the sine of the angle to the plane through the centre where
//! the two tie, `u . (w_own - w_j) / |w_own - w_j|` with `w = normal / distance`. Only the three
//! neighbours that come next in that order are looked at (a point's nearest seams are among
//! them). The pillow rises with a soft minimum of those distances (rounded where seams meet at
//! a corner), the groove follows the nearest seam.

use crate::math::{V3, add, dot, length, normalize, scale, sub};
use crate::telstar::Panel;

/// The crowns, on the outer sphere: the radius collisions use.
pub const OUTER: f64 = 1.0;

/// How far a panel's crown stands above the foot of its pillow, where its groove starts (parts of
/// the outer radius).
pub const PILLOW: f64 = 0.028;

/// How far in from its seams a panel's pillow rises (the sine of the angle); the middle further in
/// is flat on the outer sphere. Less than a pentagon's inradius (about 0.27).
pub const PILLOW_REACH: f64 = 0.17;

/// The groove along each seam: its depth below the pillow's foot, and its half width (radians).
pub const GROOVE_DEPTH: f64 = 0.006;
pub const GROOVE: f64 = 0.012;

/// How far the soft minimum of the seams' distances reaches (radians).
pub const SOFT: f64 = 0.03;

/// The lowest the surface goes: a seam's groove, its pillows at their feet.
pub const INNER: f64 = OUTER - PILLOW - GROOVE_DEPTH;

/// The panels looked at for a direction: its own and the three after it.
pub const NEAREST: usize = 4;

/// What the surface is made of at a direction: its panel, its nearest seam's neighbour and
/// distance, the soft distance the pillow rises with, and the radius there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub own: usize,
    pub next: usize,
    /// The distance to the nearest seam (the sine of the angle).
    pub seam: f64,
    /// The soft minimum of the distances to the three nearest seams.
    pub soft: f64,
    /// The surface's radius there, in parts of the outer radius.
    pub radius: f64,
    /// The way the soft distance grows (the seams' unit normals, weighted as the soft minimum
    /// weighs them), and the nearest seam's unit normal into this panel.
    pub pull: V3,
    pub across: V3,
}

/// How fast the pillow rises with the soft distance `ds`.
pub fn pillow_slope(ds: f64) -> f64 {
    let x = ds / PILLOW_REACH;
    if !(0.0..=1.0).contains(&x) {
        return 0.0;
    }
    let y = 1.0 - x;
    3.0 * PILLOW / PILLOW_REACH * y * y
}

/// How fast the surface climbs out of the groove with `d`.
pub fn groove_slope(d: f64) -> f64 {
    let x = (d / GROOVE).clamp(0.0, 1.0);
    GROOVE_DEPTH * 6.0 * x * (1.0 - x) / GROOVE
}

impl Skin {
    /// The surface's slope at the unit direction `u` it was found for: the radius's gradient
    /// across the sphere (tangent to it), per radian.
    pub fn slope(&self, u: V3) -> V3 {
        let tangent = |v: V3| sub(v, scale(u, dot(u, v)));
        add(
            scale(tangent(self.pull), pillow_slope(self.soft)),
            scale(tangent(self.across), groove_slope(self.seam)),
        )
    }

    /// The shape's unit normal there (no stitches): `normalize(u - slope / r)`.
    pub fn normal(&self, u: V3) -> V3 {
        normalize(sub(u, scale(self.slope(u), 1.0 / self.radius)))
    }
}

/// The pillow's rise `ds` in from the seams: steepest at its foot, flat from [`PILLOW_REACH`] in.
pub fn pillow(ds: f64) -> f64 {
    let x = (ds / PILLOW_REACH).clamp(0.0, 1.0);
    PILLOW * (1.0 - (1.0 - x).powi(3))
}

/// How deep the groove is `d` from the seam: [`GROOVE_DEPTH`] on it, rounded at its floor, none
/// past [`GROOVE`].
pub fn groove(d: f64) -> f64 {
    let x = (d / GROOVE).clamp(0.0, 1.0);
    GROOVE_DEPTH * (1.0 - x * x * (3.0 - 2.0 * x))
}

/// The surface's radius `ds` (soft) and `d1` (nearest) from the seams.
pub fn profile(ds: f64, d1: f64) -> f64 {
    OUTER - PILLOW + pillow(ds) - groove(d1)
}

/// The surface at the unit direction `u` (in the ball's own frame) on a ball of `panels`.
pub fn skin(panels: &[Panel], u: V3) -> Skin {
    let w = |i: usize| {
        let p = &panels[i];
        p.normal.map(|x| x / p.distance)
    };
    let mut order: Vec<(f64, usize)> = panels
        .iter()
        .enumerate()
        .map(|(i, p)| (dot(u, p.normal) / p.distance, i))
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let own = order[0].1;
    let mut nearest = (f64::MAX, own, [0.0; 3]);
    let mut sum = 0.0;
    let mut pull = [0.0; 3];
    for &(_, j) in &order[1..NEAREST] {
        let diff = sub(w(own), w(j));
        let m = scale(diff, 1.0 / length(diff));
        let d = dot(u, m);
        if d < nearest.0 {
            nearest = (d, j, m);
        }
        let e = (-d / SOFT).exp();
        sum += e;
        pull = add(pull, scale(m, e));
    }
    let soft = -SOFT * sum.ln();
    Skin {
        own,
        next: nearest.1,
        seam: nearest.0,
        soft,
        radius: profile(soft, nearest.0),
        pull: scale(pull, 1.0 / sum),
        across: nearest.2,
    }
}

/// The surface's radius at the direction `u` (any length but none).
pub fn radius(panels: &[Panel], u: V3) -> f64 {
    skin(panels, normalize(u)).radius
}

/// The outline's radius in the direction `e` across the view (unit, at right angles to `view`):
/// how far from the centre a ray along `view` can pass and still touch the surface. Found by
/// halving between [`INNER`] and [`OUTER`], each ray sampled `samples` times through the shell.
pub fn outline(panels: &[Panel], view: V3, e: V3, samples: usize) -> f64 {
    let touches = |b: f64| {
        let half = (OUTER * OUTER - b * b).max(0.0).sqrt();
        (0..=samples).any(|k| {
            let t = -half + 2.0 * half * k as f64 / samples as f64;
            let p = [
                e[0] * b + view[0] * t,
                e[1] * b + view[1] * t,
                e[2] * b + view[2] * t,
            ];
            length(p) <= radius(panels, p)
        })
    };
    let (mut lo, mut hi) = (INNER * 0.999, OUTER);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if touches(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::cross;
    use crate::telstar::{self, corners};

    #[test]
    fn the_slope_is_the_radiuss_gradient() {
        // against differences of the radius, along two ways across the sphere at many places
        let panels = telstar::panels();
        let mut rng = xiu_scheme::Rng::new(11);
        let mut checked = 0;
        for _ in 0..4000 {
            let u = normalize([0.0; 3].map(|_: f64| rng.range(-1.0, 1.0)));
            let sk = skin(&panels, u);
            // away from the kinks: the groove's edge, the pillow's top, a change of panel order
            if (sk.seam - GROOVE).abs() < 2e-3 || (sk.soft - PILLOW_REACH).abs() < 2e-3 {
                continue;
            }
            let e1 = normalize(cross(u, [0.3, 0.5, 0.8]));
            let e2 = cross(u, e1);
            let g = sk.slope(u);
            let h = 1e-6;
            for e in [e1, e2] {
                let at = |s: f64| skin(&panels, normalize(add(u, scale(e, s))));
                let (a, b) = (at(h), at(-h));
                if a.own != sk.own || b.own != sk.own || a.next != sk.next || b.next != sk.next {
                    continue;
                }
                let numeric = (a.radius - b.radius) / (2.0 * h);
                assert!(
                    (numeric - dot(g, e)).abs() < 1e-4,
                    "{u:?}: {numeric} {}",
                    dot(g, e)
                );
                checked += 1;
            }
        }
        assert!(checked > 5000, "{checked}");
    }

    #[test]
    fn the_crowns_are_on_the_outer_sphere_and_the_seams_lower() {
        let panels = telstar::panels();
        // every panel's middle is on the outer sphere: a pentagon's too
        for p in &panels {
            let r = radius(&panels, p.normal);
            assert!((r - OUTER).abs() < 1e-12, "{p:?}: {r}");
        }
        // the middle of every seam is in its groove, below the pillows' feet
        let c = corners();
        for (a, b) in telstar::edges(&c) {
            let mid = normalize(add(c[a], c[b]));
            let r = radius(&panels, mid);
            assert!(r < OUTER - PILLOW + 1e-9, "{r}");
            assert!((r - INNER).abs() < 1e-6, "on the seam itself: {r}");
        }
        // and nowhere above the crowns or below the grooves
        let mut rng = xiu_scheme::Rng::new(7);
        for _ in 0..20_000 {
            let u = normalize([0.0; 3].map(|_: f64| rng.range(-1.0, 1.0)));
            let r = radius(&panels, u);
            assert!((INNER - 1e-12..=OUTER + 1e-12).contains(&r), "{u:?} {r}");
        }
    }

    #[test]
    fn a_panel_rises_from_its_seam_to_its_crown() {
        let panels = telstar::panels();
        let c = corners();
        let (a, b) = telstar::edges(&c)[0];
        let seam = normalize(add(c[a], c[b]));
        // walking from the seam's middle to the middle of a panel it borders
        let side = panels
            .iter()
            .find(|p| {
                let on = telstar::corners_of(p, &c);
                on.contains(&a) && on.contains(&b)
            })
            .expect("a panel on each side of a seam");
        let goal = side.normal;
        let mut last = radius(&panels, seam);
        let mut rose = 0;
        for k in 1..=60 {
            let t = k as f64 / 60.0;
            let u = normalize(add(scale(seam, 1.0 - t), scale(goal, t)));
            let r = radius(&panels, u);
            assert!(r >= last - 1e-9, "never down on the way in: {k} {r} {last}");
            if r > last {
                rose += 1;
            }
            last = r;
        }
        assert!(rose > 10);
        assert!((last - OUTER).abs() < 1e-12);
    }

    #[test]
    fn the_outline_is_not_a_circle_it_dips_where_seams_cross_it() {
        let panels = telstar::panels();
        let view = normalize([0.2, -0.3, 1.0]);
        let e1 = normalize(cross(view, [0.0, 1.0, 0.0]));
        let e2 = cross(view, e1);
        let radii: Vec<f64> = (0..90)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 90.0;
                let e = add(scale(e1, a.cos()), scale(e2, a.sin()));
                outline(&panels, view, e, 160)
            })
            .collect();
        let most = radii.iter().cloned().fold(f64::MIN, f64::max);
        let least = radii.iter().cloned().fold(f64::MAX, f64::min);
        // the crowns reach the outer sphere; between them the outline dips by more than a
        // hundredth of the radius: 2.5 px on a ball 500 px across
        assert!(most > OUTER - 0.002, "{most}");
        assert!(most - least > 0.01, "{most} {least}");
        assert!(least >= INNER - 1e-9);
        // and it goes up and down many times round the outline, not once
        let mut turns = 0;
        for k in 0..90 {
            let (a, b, c) = (radii[k], radii[(k + 1) % 90], radii[(k + 2) % 90]);
            if (b - a) * (c - b) < 0.0 && (b - a).abs() > 1e-5 {
                turns += 1;
            }
        }
        assert!(turns >= 6, "{turns}: {radii:?}");
    }
}
