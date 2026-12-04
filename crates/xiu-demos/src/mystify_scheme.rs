//! The `mystify` scheme (0.3.0: its own scheme again; the user, 2026-12-03: "then lets split the
//! ball from mystify and have them as two schemes"): Mystify's lines across the window and nothing
//! else, as Xiu drew them itself from 0.22.0 to 0.22.3 ([`crate::mystify`], [`crate::lines`]).
//!
//! Its own scene: the polygons from the seed's first numbers (the very lines Xiu drew before), one
//! pipeline and one vertex buffer. Nothing of the ball is made, moved or drawn here.
//!
//! The lines are kept dim whatever is over them (a capped brightness and alpha,
//! [`crate::mystify::BRIGHTNESS`], [`crate::mystify::ALPHA`]): they were drawn the same under the
//! text before the ball, and the ball's dimming under it ([`crate::ball_scheme`]) is the ball's.

use xiu_scheme::{Entry, Gpu, Rng, Scheme, Theme, Viewport};

use crate::gpu::{Growing, OnGpu};
use crate::lines::{self, Segment};
use crate::mystify::{LINE_PX, Mystify};

/// The scheme's name, as `scheme set` takes it.
pub const NAME: &str = "mystify";

/// What `scheme list` says of it.
pub const DESCRIPTION: &str = "Mystify's lines: polygons bouncing off the window's edges, trailing and turning through the hues";

/// The scheme's entry for the registry.
pub fn entry() -> Entry {
    Entry {
        name: NAME,
        description: DESCRIPTION,
        make,
    }
}

fn make(seed: u64) -> Box<dyn Scheme> {
    Box::new(Scene::new(seed))
}

/// The scene: Mystify's polygons (their motion a closed form of time, testable without a GPU) and
/// what it draws them with once given one.
pub struct Scene {
    mystify: Mystify,
    /// The scheme's own time: the sum of the steps it was given.
    time: f64,
    viewport: Viewport,
    gpu: OnGpu<Parts>,
}

impl Scene {
    /// The scene for `seed`: Mystify's polygons from the seed's first numbers, as Xiu drew them.
    pub fn new(seed: u64) -> Scene {
        Scene {
            mystify: Mystify::new(&mut Rng::new(seed)),
            time: 0.0,
            viewport: Viewport {
                size: (1, 1),
                scale: 1.0,
            },
            gpu: OnGpu::new(NAME),
        }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    /// Whether the scheme can draw: made on the GPU, and nothing failed there.
    pub fn ready(&self) -> bool {
        self.gpu.ready()
    }

    /// The lines drawn now, in pixels of the surface the scene was last given.
    pub fn segments(&self) -> Vec<Segment> {
        self.mystify.frame(self.time, self.viewport.size)
    }

    /// What the next frame writes for a target (sRGB or not), the CPU half of
    /// [`Scheme::prepare`]: the lines as triangles in clip space, mapped on the scene's own
    /// viewport (the surface's physical size, so they reach every edge of it).
    pub fn written(&self, srgb: bool) -> Vec<f32> {
        let scale = self.viewport.scale.clamp(1.0, 4.0) as f32;
        lines::triangles(&self.segments(), LINE_PX * scale, self.viewport.size, srgb)
    }
}

impl Scheme for Scene {
    fn name(&self) -> &'static str {
        NAME
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    fn init(&mut self, gpu: &Gpu<'_>, _theme: &Theme) {
        self.gpu.make(gpu, |gpu| Parts {
            srgb: gpu.format.is_srgb(),
            lines: lines::pipeline(gpu.device, gpu.format),
            buffer: Growing::new(gpu.device, "xiu-demos lines", 32 * 1024),
            vertices: 0,
        });
    }

    fn resize(&mut self, viewport: Viewport) {
        self.viewport = viewport;
    }

    fn update(&mut self, dt: f64) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.time += dt;
    }

    fn prepare(&mut self, gpu: &Gpu<'_>) {
        self.gpu.check();
        let Some(srgb) = self.gpu.get().map(|parts| parts.srgb) else {
            return;
        };
        let written = self.written(srgb);
        if let Some(parts) = self.gpu.get_mut() {
            parts.buffer.write(gpu, &written);
            parts.vertices = (written.len() / lines::VERTEX_FLOATS) as u32;
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(parts) = self.gpu.get()
            && parts.vertices > 0
        {
            pass.set_pipeline(&parts.lines);
            pass.set_vertex_buffer(0, parts.buffer.buffer.slice(..));
            pass.draw(0..parts.vertices, 0..1);
        }
    }
}

/// What the lines are drawn with on the GPU: one pipeline, one buffer.
struct Parts {
    srgb: bool,
    lines: wgpu::RenderPipeline,
    buffer: Growing,
    vertices: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use xiu_scheme::SEED;

    fn scene(size: (u32, u32), scale: f64) -> Scene {
        let mut s = Scene::new(SEED);
        s.resize(Viewport { size, scale });
        s
    }

    #[test]
    fn its_name_and_description_are_its_entrys() {
        let e = entry();
        let made = (e.make)(SEED);
        assert_eq!((made.name(), made.description()), (e.name, e.description));
        assert!(xiu_scheme::valid_name(e.name));
    }

    #[test]
    fn it_draws_mystifys_lines_as_xiu_drew_them_and_nothing_else() {
        // the seed's first numbers, as Xiu 0.22.0 to 0.22.3 drew them (mystify.rs's test holds
        // them to that code's printed numbers): every line drawn is one of Mystify's
        let mut s = scene((1280, 720), 1.0);
        let m = Mystify::new(&mut Rng::new(SEED));
        for k in 0..240 {
            if k > 0 {
                s.update(0.05);
            }
            assert_eq!(s.segments(), m.frame(s.time(), (1280, 720)), "{k}");
            let w = s.written(false);
            assert_eq!(
                w,
                lines::triangles(&s.segments(), LINE_PX, (1280, 720), false)
            );
        }
    }

    #[test]
    fn the_lines_are_the_same_whether_the_text_is_shown_or_not() {
        // the ball's dimming is the ball's: the lines are capped dim as they always were
        let _held = crate::text_shown_lock();
        let before = crate::text_shown();
        let mut s = scene((1455, 1298), 1.25);
        s.update(2.0);
        crate::set_text_shown(false);
        let hidden = s.written(true);
        crate::set_text_shown(true);
        assert_eq!(s.written(true), hidden);
        crate::set_text_shown(before);
    }

    #[test]
    fn the_same_seed_and_steps_give_the_same_lines_and_another_seed_others() {
        let run = |seed: u64| {
            let mut s = Scene::new(seed);
            s.resize(Viewport {
                size: (1600, 900),
                scale: 1.0,
            });
            for i in 0..500 {
                s.update(if i % 3 == 0 { 0.02 } else { 0.01 });
            }
            s.written(false)
        };
        assert_eq!(run(SEED), run(SEED));
        assert_ne!(run(SEED), run(SEED ^ 1));
        // a closed form of time: one long step lands where many short ones do
        let mut a = scene((800, 600), 1.0);
        a.update(5.0);
        let mut b = scene((800, 600), 1.0);
        for _ in 0..500 {
            b.update(0.01);
        }
        assert!((a.time() - b.time()).abs() < 1e-9);
        // nothing that is not a step moves it
        a.update(f64::NAN);
        a.update(-1.0);
        a.update(f64::INFINITY);
        assert_eq!(a.time(), 5.0);
    }

    /// The extremes, in pixels, of every line drawn over `seconds` at 60 frames a second.
    fn line_extremes(s: &mut Scene, seconds: f64) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for _ in 0..(seconds * 60.0) as usize {
            s.update(1.0 / 60.0);
            for l in s.segments() {
                for (x, y) in [l.from, l.to] {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            }
        }
        b
    }

    #[test]
    fn the_lines_bounce_off_all_four_edges_of_the_surface_at_any_scale() {
        // the surface's size is in physical pixels at every scale (the user's browser: 1164x1038
        // CSS px at 1.25, 1455x1298 drawn): the lines reach its last pixel on each side and
        // never go past it
        for (size, scale) in [
            ((1455, 1298), 1.25),
            ((1280, 720), 1.0),
            ((2560, 1440), 2.0),
            ((1001, 892), 0.859),
            ((640, 1138), 1.5),
        ] {
            let mut s = scene(size, scale);
            let [x0, y0, x1, y1] = line_extremes(&mut s, 90.0);
            let (w, h) = ((size.0 - 1) as f32, (size.1 - 1) as f32);
            assert!(
                x0 >= 0.0 && y0 >= 0.0 && x1 <= w && y1 <= h,
                "{size:?}: inside"
            );
            assert!(
                x0 < 1.0 && y0 < 1.0 && x1 > w - 1.0 && y1 > h - 1.0,
                "{size:?} at {scale}: the lines reach x {x0}..{x1}, y {y0}..{y1}"
            );
        }
    }

    #[test]
    fn after_a_resize_the_lines_bounce_off_the_new_edges_and_never_the_old_ones() {
        // started small (the page before its layout, a window opened small), then made larger,
        // then smaller than at first
        let mut s = scene((900, 600), 1.0);
        line_extremes(&mut s, 5.0);
        for (size, scale) in [((1455, 1298), 1.25), ((640, 360), 1.0)] {
            s.resize(Viewport { size, scale });
            let [x0, y0, x1, y1] = line_extremes(&mut s, 90.0);
            let (w, h) = ((size.0 - 1) as f32, (size.1 - 1) as f32);
            assert!(
                x0 >= 0.0 && y0 >= 0.0 && x1 <= w && y1 <= h,
                "{size:?}: inside"
            );
            assert!(
                x0 < 1.0 && y0 < 1.0 && x1 > w - 1.0 && y1 > h - 1.0,
                "{size:?}: x {x0}..{x1}, y {y0}..{y1}"
            );
        }
    }

    /// The extremes, in clip space, of the lines the frames write over `seconds` at 60 a second.
    fn written_extremes(s: &mut Scene, seconds: f64) -> ((f32, f32), (f32, f32)) {
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for _ in 0..(seconds * 60.0) as usize {
            s.update(1.0 / 60.0);
            for c in s.written(false).chunks(lines::VERTEX_FLOATS) {
                lo = (lo.0.min(c[0]), lo.1.min(c[1]));
                hi = (hi.0.max(c[0]), hi.1.max(c[1]));
            }
        }
        (lo, hi)
    }

    /// The clip-space extremes `lo`..`hi` reach within a pixel of each edge of a surface of `size`
    /// and pass it by no more than the line's half width at `scale`.
    fn reach_every_edge(size: (u32, u32), scale: f64, lo: (f32, f32), hi: (f32, f32)) {
        // a pixel is 2 / size wide in clip space
        let (px, py) = (2.0 / size.0 as f32, 2.0 / size.1 as f32);
        assert!(
            lo.0 < -1.0 + px && hi.0 > 1.0 - px,
            "{size:?} at {scale}: x {lo:?} {hi:?}"
        );
        assert!(
            lo.1 < -1.0 + py && hi.1 > 1.0 - py,
            "{size:?} at {scale}: y {lo:?} {hi:?}"
        );
        let reach = LINE_PX * scale.clamp(1.0, 4.0) as f32;
        assert!(
            lo.0 > -1.0 - reach * px && hi.0 < 1.0 + reach * px,
            "{size:?} at {scale}: x past the edge {lo:?} {hi:?}"
        );
        assert!(
            lo.1 > -1.0 - reach * py && hi.1 < 1.0 + reach * py,
            "{size:?} at {scale}: y past the edge {lo:?} {hi:?}"
        );
    }

    #[test]
    fn the_lines_a_frame_writes_reach_every_edge_of_the_surface_in_clip_space() {
        // what prepare writes (Scene::written), mapped on the size the scene was given: a corner
        // at the last pixel is drawn to the surface's edge (the quad around the pixel's centre)
        for (size, scale) in [
            ((1455, 1298), 1.25),
            ((1280, 720), 1.0),
            ((2560, 1440), 2.0),
        ] {
            let mut s = scene(size, scale);
            let (lo, hi) = written_extremes(&mut s, 90.0);
            reach_every_edge(size, scale, lo, hi);
        }
    }

    #[test]
    fn after_resizes_the_lines_a_frame_writes_reach_the_new_edges() {
        // started small (the page before its layout), then the user's browser, then smaller: the
        // frames write on the size they were last given, never an older one
        let mut s = scene((900, 600), 1.0);
        written_extremes(&mut s, 5.0);
        for (size, scale) in [((1455, 1298), 1.25), ((1280, 720), 1.0), ((640, 360), 2.0)] {
            s.resize(Viewport { size, scale });
            let (lo, hi) = written_extremes(&mut s, 90.0);
            reach_every_edge(size, scale, lo, hi);
        }
    }

    #[test]
    fn its_lines_are_wider_on_a_denser_screen_but_never_thinner_than_a_pixel() {
        let mut s = scene((1280, 720), 1.0);
        s.update(1.0);
        let width = |s: &Scene| {
            // the first line's quad: its two corners at one end, across the line
            let w = s.written(false);
            let (a, b) = (&w[0..2], &w[lines::VERTEX_FLOATS..lines::VERTEX_FLOATS + 2]);
            let (dx, dy) = ((a[0] - b[0]) * 640.0, (a[1] - b[1]) * 360.0);
            (dx * dx + dy * dy).sqrt()
        };
        assert!((width(&s) - LINE_PX).abs() < 1e-3);
        s.resize(Viewport {
            size: (1280, 720),
            scale: 2.0,
        });
        assert!((width(&s) - 2.0 * LINE_PX).abs() < 1e-3);
        s.resize(Viewport {
            size: (1280, 720),
            scale: 0.5,
        });
        assert!((width(&s) - LINE_PX).abs() < 1e-3);
    }

    #[test]
    fn nothing_is_drawn_before_it_is_made_on_a_gpu() {
        let mut s = scene((640, 360), 1.0);
        s.update(1.0);
        assert!(!s.ready());
        assert!(!s.written(false).is_empty(), "the CPU half still answers");
    }
}
