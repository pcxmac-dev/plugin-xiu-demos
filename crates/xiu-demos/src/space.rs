//! The box the ball flies in, and the camera that looks into it through the window.
//!
//! Units are window heights. The box's front face is the window itself: x from -aspect/2 to
//! aspect/2 (right), y from -1/2 to 1/2 (up), at z = 0; it goes back into the screen to z =
//! [`DEPTH`]. The camera stands [`EYE`] in front of the window on its centre, looking in, its view
//! just filling the window: so the front face is the window's edge, the back face a smaller
//! rectangle in the middle, and the box's four long edges run from the window's corners to it.

use crate::math::V3;

/// How deep the box is, in window heights.
pub const DEPTH: f64 = 1.0;

/// How far in front of the window the camera stands, in window heights: the back face is drawn
/// at EYE / (EYE + DEPTH) of the window's size.
pub const EYE: f64 = 1.15;

/// The ball's radius, as a part of the window's shorter side.
pub const RADIUS: f64 = 0.075;

/// The box and the camera for a window of `aspect` (its width over its height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub aspect: f64,
}

impl Space {
    /// The box for a window of that width over height (kept between 1/20 and 20).
    pub fn new(aspect: f64) -> Space {
        let aspect = if aspect.is_finite() { aspect } else { 1.0 };
        Space {
            aspect: aspect.clamp(0.05, 20.0),
        }
    }

    /// The box's lowest corner (left, bottom, front).
    pub fn min(&self) -> V3 {
        [-self.aspect / 2.0, -0.5, 0.0]
    }

    /// Its highest corner (right, top, back).
    pub fn max(&self) -> V3 {
        [self.aspect / 2.0, 0.5, DEPTH]
    }

    /// The ball's radius in this box.
    pub fn radius(&self) -> f64 {
        RADIUS * self.aspect.min(1.0)
    }

    /// Where the camera is.
    pub fn eye(&self) -> V3 {
        [0.0, 0.0, -EYE]
    }

    /// The tangent of half the camera's vertical field of view.
    pub fn tan_half(&self) -> f64 {
        0.5 / EYE
    }

    /// Where `p` is drawn, in normalised device coordinates (-1 to 1 across the window, y up).
    pub fn ndc(&self, p: V3) -> (f64, f64) {
        let w = (p[2] + EYE).max(1e-9) * self.tan_half();
        (p[0] / (w * self.aspect), p[1] / w)
    }

    /// Where `p` is drawn on a surface of `size`, in pixels from its top left, as the lines are
    /// given ([`crate::lines::triangles`] adds the half pixel to each).
    pub fn pixels(&self, p: V3, size: (u32, u32)) -> (f32, f32) {
        let (x, y) = self.ndc(p);
        let (w, h) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
        (
            ((x + 1.0) / 2.0 * w - 0.5) as f32,
            ((1.0 - y) / 2.0 * h - 0.5) as f32,
        )
    }

    /// Where the ball is drawn (ball.wgsl): a circle at its centre's place on the screen, of the
    /// size perspective gives a sphere at its centre's depth, so it stays round anywhere in the
    /// view. Its centre and radius as tangents (the screen one unit in front of the camera).
    pub fn ball_circle(&self, centre: V3, r: f64) -> ((f64, f64), f64) {
        let depth = (centre[2] + EYE).max(1e-9);
        ((centre[0] / depth, centre[1] / depth), r / depth)
    }

    /// The rectangle of the screen (in NDC: x0, y0, x1, y1) that holds the ball's circle.
    pub fn ball_bounds(&self, centre: V3, r: f64) -> [f64; 4] {
        let ((x, y), radius) = self.ball_circle(centre, r);
        let t = self.tan_half();
        [
            (x - radius) / (t * self.aspect),
            (y - radius) / t,
            (x + radius) / (t * self.aspect),
            (y + radius) / t,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{length, sub};

    #[test]
    fn the_front_face_fills_the_window_and_the_back_face_is_smaller_in_the_middle() {
        let s = Space::new(16.0 / 9.0);
        let (min, max) = (s.min(), s.max());
        let close =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12;
        assert!(close(s.ndc([min[0], min[1], 0.0]), (-1.0, -1.0)));
        assert!(close(s.ndc([max[0], max[1], 0.0]), (1.0, 1.0)));
        let back = s.ndc([max[0], max[1], DEPTH]);
        let shrink = EYE / (EYE + DEPTH);
        assert!(close(back, (shrink, shrink)));
        // in pixels: the window's corners (the lines add the half pixel)
        assert_eq!(s.pixels([min[0], max[1], 0.0], (1280, 720)), (-0.5, -0.5));
        assert_eq!(
            s.pixels([max[0], min[1], 0.0], (1280, 720)),
            (1279.5, 719.5)
        );
        assert!((s.radius() - RADIUS).abs() < 1e-12);
        assert!(
            (Space::new(0.5).radius() - RADIUS * 0.5).abs() < 1e-12,
            "a tall window"
        );
        assert_eq!(Space::new(f64::NAN).aspect, 1.0);
    }

    #[test]
    fn the_ball_is_a_circle_at_its_centres_place_and_smaller_further_back() {
        let s = Space::new(1.6);
        let (centre, r) = ([0.31, -0.22, 0.4], 0.075);
        let ((x, y), radius) = s.ball_circle(centre, r);
        let (cx, cy) = s.ndc(centre);
        assert!((x / (s.tan_half() * s.aspect) - cx).abs() < 1e-12);
        assert!((y / s.tan_half() - cy).abs() < 1e-12);
        let [x0, y0, x1, y1] = s.ball_bounds(centre, r);
        // as wide as it is tall, on the screen (NDC's x is the aspect times wider)
        assert!(((x1 - x0) * s.aspect - (y1 - y0)).abs() < 1e-12);
        assert!(((y1 - y0) / 2.0 * s.tan_half() - radius).abs() < 1e-12);
        let (_, further) = s.ball_circle([0.31, -0.22, 0.9], r);
        assert!(further < radius);
        // at the window it is the radius over the camera's distance
        let (_, front) = s.ball_circle([0.0, 0.0, r], r);
        assert!((front - r / (EYE + r)).abs() < 1e-12);
        // the camera is in front of the box: the eye is outside it
        assert!(length(sub(s.eye(), [0.0, 0.0, 0.0])) > 1.0);
    }
}
