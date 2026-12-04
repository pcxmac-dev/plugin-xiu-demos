//! The ball's rays on the CPU (0.2.0): the twin of `shaders/ball.wgsl`'s trace, in f64 over
//! `shape.rs`, as `shape.rs` is the twin of its shape. The tests hold what the shader relies on:
//! a ray lands on the surface, fewer steps land it in the same place, the shadow ray finds what
//! hides the light and fewer steps change it little, the horizons across the seams give their
//! occlusion, which agrees with 0.1.1's shade on average (so fading from one to the other is not
//! seen).
//!
//! Units: the ball's frame, in outer radii (the crowns at 1).

use crate::math::{V3, add, dot, length, normalize, scale, sub};
use crate::shape::{self, INNER, OUTER, Skin};
use crate::telstar::Panel;

/// How far a shadow ray starts above the surface, in outer radii, besides half a pixel.
pub const LIFT: f64 = 2e-4;

/// The horizon's samples across the seams, radians from the hit: the inner pair, the outer pair.
pub const HORIZON: [f64; 2] = [0.035, 0.09];

/// How strongly the traced occlusion darkens (`ao = 1 - K (1 - V)`): set so it agrees with
/// 0.1.1's shade on average over the sphere (physically a valley between pillows rising at 26
/// degrees hides only about 5% of the sky; the look asks for more).
pub const K: f64 = 14.0;

/// Where a ray along `dir` (unit), passing the centre nearest at `c` (at right angles to `dir`),
/// meets the surface: the shader's march (at most `march` turns, each at least 1/(march - 8) of
/// the way through the shell), then `halvings` halvings. `None`: a miss.
pub fn march(panels: &[Panel], c: V3, dir: V3, march: u32, halvings: u32) -> Option<f64> {
    let b = length(c);
    if b >= OUTER {
        return None;
    }
    let t0 = -(1.0 - b * b).sqrt();
    let t_end = if b < INNER {
        -(INNER * INNER - b * b).max(0.0).sqrt()
    } else {
        (1.0 - b * b).sqrt()
    };
    let least = (t_end - t0) / f64::from(march.saturating_sub(8).max(1));
    let outside = |t: f64| {
        let p = add(c, scale(dir, t));
        let l = length(p).max(1e-12);
        l - shape::skin(panels, scale(p, 1.0 / l)).radius
    };
    let (mut t, mut before, mut f_before) = (t0, t0, 0.0);
    for _ in 0..march {
        let f = outside(t);
        if f <= 0.0 {
            // halved down, then the crossing put where the line between the last two points
            // outside and inside crosses 0
            let (mut lo, mut hi, mut f_lo, mut f_hi) = (before, t, f_before, f);
            for _ in 0..halvings {
                let mid = 0.5 * (lo + hi);
                let fm = outside(mid);
                if fm <= 0.0 {
                    hi = mid;
                    f_hi = fm;
                } else {
                    lo = mid;
                    f_lo = fm;
                }
            }
            return Some(crossing(lo, hi, f_lo, f_hi));
        }
        if t >= t_end {
            return None;
        }
        before = t;
        f_before = f;
        t = (t + (f * 0.75).max(least)).min(t_end);
    }
    None
}

/// Where the line through (`lo`, `f_lo`) and (`hi`, `f_hi`) crosses 0, `f_lo` >= 0 >= `f_hi`
/// (`hi` when they are equal).
pub fn crossing(lo: f64, hi: f64, f_lo: f64, f_hi: f64) -> f64 {
    let span = f_lo - f_hi;
    if span > 1e-12 {
        lo + (hi - lo) * (f_lo / span).clamp(0.0, 1.0)
    } else {
        hi
    }
}

/// How much of the light reaches the surface point `hit` (its shape's normal `n0`) from a bulb at
/// `light` seen `theta` radians wide (its radius over its distance), for a pixel `pixel` radii
/// across: the shadow ray marched `steps` times to where it leaves the outer sphere, the light's
/// unblocked part at each point the surface's distance (corrected by its slope) over the
/// penumbra's width there, never under a pixel; the least, eased.
pub fn shadow(
    panels: &[Panel],
    hit: V3,
    n0: V3,
    light: V3,
    theta: f64,
    pixel: f64,
    steps: u32,
) -> f64 {
    let l = normalize(sub(light, hit));
    if dot(n0, l) <= 0.0 || steps == 0 {
        return 0.0;
    }
    let o = add(hit, scale(n0, LIFT + 0.5 * pixel));
    let bq = dot(o, l);
    let oo = dot(o, o);
    // through the ball's body: no march
    let inner = bq * bq - (oo - INNER * INNER);
    if inner > 0.0 && -bq - inner.sqrt() > 0.0 {
        return 0.0;
    }
    let outer = bq * bq - (oo - OUTER * OUTER);
    let t_exit = if outer > 0.0 { -bq + outer.sqrt() } else { 0.0 };
    if t_exit <= 0.0 {
        return 1.0;
    }
    let step = t_exit / f64::from(steps);
    let mut t = step;
    let mut lit: f64 = 1.0;
    let mut last = 0.0;
    for _ in 0..steps {
        let p = add(o, scale(l, t));
        let len = length(p).max(1e-12);
        let u = scale(p, 1.0 / len);
        let sk = shape::skin(panels, u);
        let f = len - sk.radius;
        if f <= 0.0 {
            return 0.0;
        }
        let g = length(sk.slope(u)) / sk.radius;
        let fc = f / (1.0 + g * g).sqrt();
        // where between this point and the last the ray came nearest the surface, taking the
        // two distances as a ball's around the same point
        let (near, at) = if last > fc {
            let y = fc * fc / (2.0 * last);
            ((fc * fc - y * y).max(0.0).sqrt(), (t - y).max(0.0))
        } else {
            (fc, t)
        };
        lit = lit.min((near / width(at, theta, pixel)).clamp(0.0, 1.0));
        last = fc;
        if t >= t_exit {
            break;
        }
        t = (t + (0.75 * f).max(step)).min(t_exit);
    }
    lit * lit * (3.0 - 2.0 * lit)
}

/// The penumbra's width `t` along a shadow ray from a bulb `theta` radians wide: never under a
/// pixel (no glitter where a groove's wall shades its floor), except over the first eight pixels
/// of the ray, where it grows from nothing (the surface the ray leaves is not what hides the
/// light).
pub fn width(t: f64, theta: f64, pixel: f64) -> f64 {
    (t * theta).max(pixel.min(t / SHADOW_RAMP))
}

/// Over how many pixels of a shadow ray the pixel's floor on the penumbra grows in.
pub const SHADOW_RAMP: f64 = 8.0;

/// The share of the sky the surface at `u` sees across its seams (1: all of it): the horizon on
/// each side along the way the soft distance grows, sampled at the inner pair and (weighted by
/// `outer`) the outer pair; the slice across the seam sees the mean of their cosines, the slice
/// along it all of it.
pub fn horizon(panels: &[Panel], u: V3, sk: &Skin, outer: f64) -> f64 {
    // the pillows' surface, the grooves left out (their floor is the seam's material, darkened as
    // 0.1.1 darkened it): the valley between two pillows, seen against the sphere's tangent plane
    // there (the pillow's own slope would put a crease along the seam)
    let hit = scale(u, padded(sk));
    let n0 = u;
    let way = {
        let t = sub(sk.pull, scale(u, dot(u, sk.pull)));
        if length(t) > 1e-9 {
            normalize(t)
        } else {
            normalize(sub(sk.across, scale(u, dot(u, sk.across))))
        }
    };
    let cos_at = |angle: f64| {
        let d = add(scale(u, angle.cos()), scale(way, angle.sin()));
        let w = sub(scale(d, padded(&shape::skin(panels, d))), hit);
        let h = dot(w, n0);
        if h <= 0.0 {
            return 1.0;
        }
        let across = length(sub(w, scale(n0, h)));
        across / (across * across + h * h).sqrt()
    };
    let side = |s: f64| {
        let inner = cos_at(s * HORIZON[0]);
        let far = 1.0 + (cos_at(s * HORIZON[1]) - 1.0) * outer;
        inner.min(far)
    };
    (1.0 + (side(1.0) + side(-1.0)) / 2.0) / 2.0
}

/// The pillows' surface's radius (the groove left out).
fn padded(sk: &Skin) -> f64 {
    sk.radius + shape::groove(sk.seam)
}

/// The traced occlusion from the share of the sky seen.
pub fn occlusion(seen: f64) -> f64 {
    (1.0 - K * (1.0 - seen)).clamp(0.0, 1.0)
}

/// 0.1.1's shade from the shape alone: the deeper below the crowns, the less light reaches.
pub fn shade_0_1_1(sk: &Skin) -> f64 {
    let below = ((1.0 - sk.radius) / (shape::PILLOW + shape::GROOVE_DEPTH)).clamp(0.0, 1.0);
    1.0 - 0.45 * below.powf(1.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::cross;
    use crate::quality::LEVELS;
    use crate::telstar::{self, corners};
    use xiu_scheme::Rng;

    fn unit(rng: &mut Rng) -> V3 {
        normalize([0.0; 3].map(|_: f64| rng.range(-1.0, 1.0)))
    }

    /// A ray from a random way, its offset `b` from the centre, as the shader makes it.
    fn ray(rng: &mut Rng, b: f64) -> (V3, V3) {
        let dir = unit(rng);
        let e = normalize(cross(dir, unit(rng)));
        (scale(e, b), dir)
    }

    #[test]
    fn a_traced_ray_lands_on_the_shape() {
        let panels = telstar::panels();
        let mut rng = Rng::new(5);
        let (mut hits, mut misses) = (0, 0);
        for k in 0..20_000 {
            // a third of them grazing: past the grooves' floor, through the shell only
            let b = if k % 3 == 0 {
                rng.range(INNER, OUTER)
            } else {
                rng.range(0.0, OUTER)
            };
            let (c, dir) = ray(&mut rng, b);
            match march(&panels, c, dir, 48, 6) {
                Some(t) => {
                    let p = add(c, scale(dir, t));
                    let r = shape::radius(&panels, p);
                    assert!(
                        (length(p) - r).abs() < 1e-4,
                        "{b}: {} against {r}",
                        length(p)
                    );
                    hits += 1;
                }
                None => {
                    // a miss passes outside the surface but for a sliver under a pixel's share
                    let half = (1.0 - b * b).max(0.0).sqrt();
                    let deepest = (0..=4000)
                        .map(|i| {
                            let t = -half + 2.0 * half * f64::from(i) / 4000.0;
                            let p = add(c, scale(dir, t));
                            length(p) - shape::radius(&panels, p)
                        })
                        .fold(f64::MAX, f64::min);
                    assert!(deepest > -1e-3, "{b}: {deepest}");
                    misses += 1;
                }
            }
        }
        assert!(hits > 15_000 && misses > 100, "{hits} {misses}");
    }

    #[test]
    fn fewer_march_steps_land_in_the_same_place() {
        let panels = telstar::panels();
        let mut rng = Rng::new(6);
        let (mut compared, mut differ) = (0, 0);
        let mut worst: f64 = 0.0;
        for k in 0..10_000 {
            let b = if k % 3 == 0 {
                rng.range(INNER, OUTER)
            } else {
                rng.range(0.0, OUTER)
            };
            let (c, dir) = ray(&mut rng, b);
            let at = |level: usize| {
                let l = LEVELS[level];
                march(&panels, c, dir, l.march, l.halvings).map(|t| add(c, scale(dir, t)))
            };
            let full = at(0);
            for level in 1..LEVELS.len() {
                match (full, at(level)) {
                    (Some(a), Some(b)) => {
                        worst = worst.max(length(sub(a, b)));
                        compared += 1;
                    }
                    (None, None) => {}
                    _ => differ += 1,
                }
            }
        }
        assert!(worst < 2e-4, "{worst}");
        // a ray that hits at one level and misses at another only grazes a crown: rare
        assert!(differ * 1000 < compared, "{differ} of {compared}");
    }

    /// The light at `distance` radii from the hit, from the way `l`.
    fn lit(panels: &[Panel], u: V3, l: V3, distance: f64, steps: u32) -> f64 {
        let sk = shape::skin(panels, u);
        let hit = scale(u, sk.radius);
        let light = add(hit, scale(l, distance));
        let theta = crate::light::BULB / length(light);
        shadow(panels, hit, sk.normal(u), light, theta, 0.004, steps)
    }

    #[test]
    fn a_crown_facing_the_light_is_lit_and_the_far_side_dark() {
        let panels = telstar::panels();
        for p in &panels {
            let u = p.normal;
            assert!(lit(&panels, u, u, 4.0, 24) > 0.999);
            let away = scale(u, -1.0);
            assert_eq!(lit(&panels, u, away, 4.0, 24), 0.0);
        }
    }

    /// A seam's middle, the way across it into one of its panels, and that panel's normal.
    fn a_seam(panels: &[Panel]) -> (V3, V3) {
        let c = corners();
        let (a, b) = telstar::edges(&c)[7];
        let mid = normalize(add(c[a], c[b]));
        let sk = shape::skin(panels, mid);
        (mid, sk.across)
    }

    #[test]
    fn pillows_shade_the_seams_under_a_grazing_light() {
        let panels = telstar::panels();
        let (mid, m) = a_seam(&panels);
        // the light low across the seam, from beyond the other panel, `deg` above the tangent
        // plane at the seam
        let light_at = |deg: f64| {
            let a = deg.to_radians();
            normalize(add(scale(m, -a.cos()), scale(mid, a.sin())))
        };
        let towards = |d: f64| normalize(add(mid, scale(m, d)));
        for d in [0.0, shape::GROOVE * 0.5] {
            let low = lit(&panels, towards(d), light_at(10.0), 5.0, 24);
            assert!(low < 0.3, "{d}: {low}");
            let high = lit(&panels, towards(d), light_at(90.0), 5.0, 24);
            assert!(high > 0.95, "{d}: {high}");
        }
        // rising without a jump as the light rises
        let mut last = lit(&panels, mid, light_at(5.0), 5.0, 24);
        for k in 1..=170 {
            let now = lit(&panels, mid, light_at(5.0 + f64::from(k) * 0.5), 5.0, 24);
            assert!((now - last).abs() < 0.12, "{k}: {last} to {now}");
            last = now;
        }
        assert!(last > 0.95);
    }

    #[test]
    fn fewer_shadow_steps_change_the_shadow_little() {
        let panels = telstar::panels();
        let mut rng = Rng::new(8);
        let (mut sum, mut worst, mut n, mut over) = (0.0, 0.0f64, 0, 0);
        for _ in 0..6000 {
            let u = unit(&mut rng);
            // lights above the surface, many grazing
            let l = normalize(add(u, scale(unit(&mut rng), rng.range(0.5, 1.6))));
            let distance = rng.range(1.0, 8.0);
            let full = lit(&panels, u, l, distance, 24);
            for steps in [16, 12] {
                let fewer = lit(&panels, u, l, distance, steps);
                sum += (full - fewer).abs();
                worst = worst.max((full - fewer).abs());
                if (full - fewer).abs() > 0.08 {
                    over += 1;
                }
                n += 1;
            }
        }
        let mean = sum / f64::from(n);
        println!("shadow steps: mean {mean}, worst {worst}, over 0.08: {over} of {n}");
        assert!(mean < 0.01, "{mean}");
        // a handful of grazing rays in ten thousand change by more (the penumbra's nearest point
        // falling between two samples): never by much
        assert!(over * 1000 <= n, "{over} of {n}");
        assert!(worst < 0.15, "{worst}");
    }

    #[test]
    fn the_seams_are_occluded_and_the_crowns_open() {
        let panels = telstar::panels();
        let ao = |u: V3| occlusion(horizon(&panels, u, &shape::skin(&panels, u), 1.0));
        for p in &panels {
            assert!((ao(p.normal) - 1.0).abs() < 1e-9, "a crown");
        }
        // from a seam's middle to the middle of a panel: least in the groove, rising
        let (mid, _) = a_seam(&panels);
        let goal = shape::skin(&panels, normalize(add(mid, scale(a_seam(&panels).1, 0.05))));
        let centre = panels[goal.own].normal;
        let mut last = ao(mid);
        assert!(last < 0.8, "{last}");
        for k in 1..=120 {
            let t = f64::from(k) / 120.0;
            let u = normalize(add(scale(mid, 1.0 - t), scale(centre, t)));
            let now = ao(u);
            assert!(now >= last - 1e-3, "{k}: {last} to {now}");
            last = now;
        }
        assert!((last - 1.0).abs() < 1e-9);
        // no crease across a corner's bisector: across it, near the corner, no jump
        let c = corners();
        let corner = c[0];
        let side = normalize(cross(corner, [0.2, 0.7, 0.1]));
        let up = cross(corner, side);
        let mut last = None;
        for k in 0..=400 {
            let a = std::f64::consts::TAU * f64::from(k) / 400.0;
            let u = normalize(add(
                corner,
                scale(add(scale(side, a.cos()), scale(up, a.sin())), 0.03),
            ));
            let now = ao(u);
            if let Some(before) = last {
                let step: f64 = now - before;
                assert!(step.abs() < 0.05, "{k}: {before} to {now}");
            }
            last = Some(now);
        }
    }

    #[test]
    fn traced_and_0_1_1_occlusion_agree_on_average() {
        let panels = telstar::panels();
        let mut rng = Rng::new(9);
        let (mut traced, mut old) = (0.0, 0.0);
        let n = 20_000;
        for _ in 0..n {
            let u = unit(&mut rng);
            let sk = shape::skin(&panels, u);
            traced += occlusion(horizon(&panels, u, &sk, 1.0));
            old += shade_0_1_1(&sk);
        }
        let (traced, old) = (traced / f64::from(n), old / f64::from(n));
        println!("occlusion: traced {traced}, 0.1.1 {old}");
        assert!((traced - old).abs() < 0.04, "traced {traced}, 0.1.1 {old}");
        // and with the outer pair left out (L1) too
        let mut inner = 0.0;
        for _ in 0..n {
            let u = unit(&mut rng);
            inner += occlusion(horizon(&panels, u, &shape::skin(&panels, u), 0.0));
        }
        let inner = inner / f64::from(n);
        println!("occlusion: inner pair {inner}");
        assert!(
            (inner - old).abs() < 0.04,
            "inner pair {inner}, 0.1.1 {old}"
        );
    }

    #[test]
    fn the_outer_pair_adds_the_far_side_of_a_valley() {
        // where the valley's far wall is further than the inner pair reaches, the outer pair sees
        // it: never less occluded with it, more at some places
        let panels = telstar::panels();
        let mut rng = Rng::new(10);
        let mut most: f64 = 0.0;
        for _ in 0..20_000 {
            let u = unit(&mut rng);
            let sk = shape::skin(&panels, u);
            let with = occlusion(horizon(&panels, u, &sk, 1.0));
            let without = occlusion(horizon(&panels, u, &sk, 0.0));
            assert!(with <= without + 1e-12);
            most = most.max(without - with);
        }
        println!("the outer pair darkens by at most {most}");
        assert!(most > 0.02, "{most}");
    }
}
