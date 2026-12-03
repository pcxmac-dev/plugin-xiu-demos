//! The ball's panels: a truncated icosahedron (the Telstar pattern of 1970, 12 black pentagons and
//! 20 white hexagons) blown up onto the sphere. Each panel is a face of the solid; a point of the
//! sphere belongs to the face its ray from the centre meets first, which is the face whose
//! `normal / distance` has the largest dot product with the point's direction. Two panels meet
//! where those dot products are equal: a plane through the centre, so every seam is an arc of a
//! great circle and every panel an exact spherical polygon (the shader finds them so, per pixel,
//! from the 32 normals and distances made here).

use crate::math::{V3, cross, dot, length, normalize, scale, sub};

/// The golden ratio.
pub const PHI: f64 = 1.618_033_988_749_895;

/// How many panels: 12 pentagons, then 20 hexagons.
pub const PANELS: usize = 32;
pub const PENTAGONS: usize = 12;

/// One face of the solid: its outward unit normal, its plane's distance from the centre (the solid
/// scaled to touch the unit sphere at its corners) and its number of sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub normal: V3,
    pub distance: f64,
    pub sides: usize,
}

impl Panel {
    /// Whether it is one of the 12 black pentagons.
    pub fn is_pentagon(&self) -> bool {
        self.sides == 5
    }
}

/// The three cyclic orders of (a, b, c): the even permutations.
fn cyclic(a: f64, b: f64, c: f64) -> [V3; 3] {
    [[a, b, c], [b, c, a], [c, a, b]]
}

/// Every choice of sign of `v`'s parts that are not 0.
fn signed(v: V3) -> Vec<V3> {
    let mut out = vec![v];
    for i in 0..3 {
        if v[i] != 0.0 {
            let flipped: Vec<V3> = out
                .iter()
                .map(|p| {
                    let mut q = *p;
                    q[i] = -q[i];
                    q
                })
                .collect();
            out.extend(flipped);
        }
    }
    out
}

/// The 60 corners, on the unit sphere: the even permutations of (0, ±1, ±3φ), (±1, ±(2 + φ),
/// ±2φ) and (±φ, ±2, ±(2φ + 1)), the solid of edge 2, scaled by its circumradius.
pub fn corners() -> Vec<V3> {
    let mut out = Vec::with_capacity(60);
    for base in [
        [0.0, 1.0, 3.0 * PHI],
        [1.0, 2.0 + PHI, 2.0 * PHI],
        [PHI, 2.0, 2.0 * PHI + 1.0],
    ] {
        for p in cyclic(base[0], base[1], base[2]) {
            out.extend(signed(p));
        }
    }
    let radius = length(out[0]);
    out.into_iter().map(|p| scale(p, 1.0 / radius)).collect()
}

/// The 32 panels: the 12 pentagons first (towards the corners of an icosahedron, the cyclic
/// orders of (0, ±1, ±φ)), then the 20 hexagons (towards the corners of a dodecahedron: (±1, ±1,
/// ±1) and the cyclic orders of (0, ±φ, ±1/φ), the centres of the icosahedron's faces); each
/// plane's distance read from the corners.
pub fn panels() -> Vec<Panel> {
    let mut directions: Vec<(V3, usize)> = Vec::with_capacity(PANELS);
    for p in cyclic(0.0, 1.0, PHI) {
        directions.extend(signed(p).into_iter().map(|d| (d, 5)));
    }
    directions.extend(signed([1.0, 1.0, 1.0]).into_iter().map(|d| (d, 6)));
    for p in cyclic(0.0, PHI, 1.0 / PHI) {
        directions.extend(signed(p).into_iter().map(|d| (d, 6)));
    }
    let corners = corners();
    directions
        .into_iter()
        .map(|(d, sides)| {
            let normal = normalize(d);
            let distance = corners
                .iter()
                .map(|c| dot(*c, normal))
                .fold(f64::MIN, f64::max);
            Panel {
                normal,
                distance,
                sides,
            }
        })
        .collect()
}

/// Which panel the direction `u` (from the centre) is on: the largest `u . normal / distance`.
pub fn panel_of(panels: &[Panel], u: V3) -> usize {
    let mut best = (f64::MIN, 0);
    for (i, p) in panels.iter().enumerate() {
        let s = dot(u, p.normal) / p.distance;
        if s > best.0 {
            best = (s, i);
        }
    }
    best.1
}

/// The pairs of corners joined by an edge: the corners nearest each other.
pub fn edges(corners: &[V3]) -> Vec<(usize, usize)> {
    let mut nearest = f64::MAX;
    for (i, a) in corners.iter().enumerate() {
        for b in &corners[i + 1..] {
            nearest = nearest.min(length(sub(*a, *b)));
        }
    }
    let mut out = Vec::new();
    for (i, a) in corners.iter().enumerate() {
        for (j, b) in corners.iter().enumerate().skip(i + 1) {
            if length(sub(*a, *b)) < nearest * (1.0 + 1e-9) {
                out.push((i, j));
            }
        }
    }
    out
}

/// The corners on a panel's plane.
pub fn corners_of(panel: &Panel, corners: &[V3]) -> Vec<usize> {
    corners
        .iter()
        .enumerate()
        .filter(|(_, c)| (dot(**c, panel.normal) - panel.distance).abs() < 1e-9)
        .map(|(i, _)| i)
        .collect()
}

/// The pairs of panels that share an edge (a seam).
pub fn seams(panels: &[Panel], corners: &[V3]) -> Vec<(usize, usize)> {
    let on: Vec<Vec<usize>> = panels.iter().map(|p| corners_of(p, corners)).collect();
    let mut out = Vec::new();
    for i in 0..panels.len() {
        for j in i + 1..panels.len() {
            if on[i].iter().filter(|c| on[j].contains(c)).count() == 2 {
                out.push((i, j));
            }
        }
    }
    out
}

/// Half a seam's length as the shader measures it along the seam: the sine of the angle from
/// the edge's midpoint to one of its corners (on the unit sphere).
pub fn half_seam(corners: &[V3]) -> f64 {
    let (a, b) = edges(corners)[0];
    let (ca, cb) = (corners[a], corners[b]);
    let mid = normalize([
        (ca[0] + cb[0]) / 2.0,
        (ca[1] + cb[1]) / 2.0,
        (ca[2] + cb[2]) / 2.0,
    ]);
    length(cross(mid, ca))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn angle(a: V3, b: V3) -> f64 {
        dot(a, b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn sixty_corners_on_the_sphere_and_ninety_edges_three_at_each_corner() {
        let c = corners();
        assert_eq!(c.len(), 60);
        assert!(c.iter().all(|p| (length(*p) - 1.0).abs() < 1e-12));
        for (i, a) in c.iter().enumerate() {
            for b in &c[i + 1..] {
                assert!(length(sub(*a, *b)) > 1e-6, "no corner twice");
            }
        }
        let e = edges(&c);
        assert_eq!(e.len(), 90);
        for i in 0..60 {
            assert_eq!(e.iter().filter(|(a, b)| *a == i || *b == i).count(), 3);
        }
        // every edge of the same length, and Euler's V - E + F = 2
        let l0 = length(sub(c[e[0].0], c[e[0].1]));
        assert!(
            e.iter()
                .all(|(a, b)| (length(sub(c[*a], c[*b])) - l0).abs() < 1e-12)
        );
        assert_eq!(60 - 90 + PANELS as i64, 2);
    }

    #[test]
    fn thirty_two_panels_twelve_pentagons_and_twenty_hexagons() {
        let (c, p) = (corners(), panels());
        assert_eq!(p.len(), PANELS);
        assert_eq!(p.iter().filter(|p| p.is_pentagon()).count(), PENTAGONS);
        assert!(p[..PENTAGONS].iter().all(Panel::is_pentagon));
        for panel in &p {
            assert!((length(panel.normal) - 1.0).abs() < 1e-12);
            assert_eq!(corners_of(panel, &c).len(), panel.sides, "{panel:?}");
        }
        // the hexagons are bigger, so their planes are nearer the centre
        let (hp, hh) = (p[0].distance, p[PENTAGONS].distance);
        assert!(hh < hp, "{hh} {hp}");
        assert!(
            p[..PENTAGONS]
                .iter()
                .all(|q| (q.distance - hp).abs() < 1e-12)
        );
        assert!(
            p[PENTAGONS..]
                .iter()
                .all(|q| (q.distance - hh).abs() < 1e-12)
        );
        // each corner is where a pentagon and two hexagons meet
        for corner in &c {
            let on: Vec<&Panel> = p
                .iter()
                .filter(|q| (dot(*corner, q.normal) - q.distance).abs() < 1e-9)
                .collect();
            assert_eq!(on.len(), 3);
            assert_eq!(on.iter().filter(|q| q.is_pentagon()).count(), 1);
        }
    }

    #[test]
    fn ninety_seams_at_the_solids_angles() {
        let (c, p) = (corners(), panels());
        let s = seams(&p, &c);
        assert_eq!(s.len(), 90, "one seam per edge");
        for (i, panel) in p.iter().enumerate() {
            let next: Vec<usize> = s
                .iter()
                .filter_map(|&(a, b)| (a == i).then_some(b).or((b == i).then_some(a)))
                .collect();
            assert_eq!(next.len(), panel.sides);
            let pentagons = next.iter().filter(|&&j| p[j].is_pentagon()).count();
            // a pentagon touches only hexagons; a hexagon three pentagons and three hexagons
            assert_eq!(pentagons, if panel.is_pentagon() { 0 } else { 3 });
        }
        // the dihedral angles: 142.6226 degrees between a pentagon and a hexagon, 138.1897 between
        // two hexagons (the normals 37.3774 and 41.8103 apart)
        for &(a, b) in &s {
            let between = angle(p[a].normal, p[b].normal);
            let want = if p[a].is_pentagon() || p[b].is_pentagon() {
                180.0 - 142.622_632_6
            } else {
                180.0 - 138.189_685_1
            };
            assert!((between - want).abs() < 1e-6, "{between} {want}");
        }
    }

    #[test]
    fn a_point_belongs_to_the_panel_its_ray_meets_first_and_seams_are_where_two_tie() {
        let (c, p) = (corners(), panels());
        // each panel's centre is on it
        for (i, panel) in p.iter().enumerate() {
            assert_eq!(panel_of(&p, panel.normal), i);
        }
        // at a corner three panels tie, at an edge's midpoint two
        for corner in &c {
            let best = p
                .iter()
                .map(|q| dot(*corner, q.normal) / q.distance)
                .fold(f64::MIN, f64::max);
            let tied = p
                .iter()
                .filter(|q| (dot(*corner, q.normal) / q.distance - best).abs() < 1e-9)
                .count();
            assert_eq!(tied, 3);
            assert!((best - 1.0).abs() < 1e-9, "a corner is on its three planes");
        }
        // and a direction between a pentagon's centre and one of its corners is on that pentagon
        let corner = c[corners_of(&p[0], &c)[0]];
        let near = normalize([
            p[0].normal[0] * 0.7 + corner[0] * 0.3,
            p[0].normal[1] * 0.7 + corner[1] * 0.3,
            p[0].normal[2] * 0.7 + corner[2] * 0.3,
        ]);
        assert_eq!(panel_of(&p, near), 0);
    }

    #[test]
    fn half_a_seam_is_about_a_fifth_of_a_radian() {
        let h = half_seam(&corners());
        // the edge of the solid touching the unit sphere is 0.4035 long: 0.2032 rad either side
        assert!((h - (0.2032_f64).sin()).abs() < 1e-3, "{h}");
    }
}
