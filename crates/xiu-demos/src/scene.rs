//! The "mystify" scheme: Mystify's lines across the window as before (0.22.0), and behind the
//! window an invisible cube whose front face is the window itself, with a padded soccer ball
//! bouncing about inside it. The cube shows only where the ball hits it: the grid of lines its
//! faces are made of lights up there in waves, as a drop of water lights a pond.
//!
//! Drawn back to front in the frame's first pass, so no depth buffer is needed: Mystify's lines,
//! the waves on the five faces behind the ball, the ball, then the waves on the front face (the
//! window, which is in front of it). The box is convex and the camera looks in through its front,
//! so every point of the five faces behind is where a ray leaves the box: always behind the ball.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use xiu_scheme::{Entry, Gpu, Rng, Scheme, Theme, Viewport};

use crate::ball::{Ball, Impact, Start};
use crate::light::{self, Light};
use crate::lines::{self, Segment};
use crate::math::V3;
use crate::mystify::{LINE_PX, Mystify};
use crate::quality::{self, Quality};
use crate::ripple::{self, Ripple, Ripples};
use crate::shape;
use crate::space::{EYE, Space};
use crate::telstar::{self, Panel};
use crate::trace;

/// The scheme's name, as `scheme set` takes it.
pub const NAME: &str = "mystify";

/// What `scheme list` says of it.
pub const DESCRIPTION: &str = "Mystify's lines, and a padded soccer ball bouncing in an invisible cube that ripples where it hits";

/// How bright the ball and the cube's ripples are drawn: as lit while nothing is over them, and
/// dimmed while the shell's text is shown over them, so the text stays easy to read (0.1.1: 0.4;
/// 0.55, Mystify's lines' brightest, left the text at only 2.4 to 2.9:1 against the ball).
pub const BRIGHTNESS_FULL: f32 = 1.0;
pub const BRIGHTNESS_UNDER_TEXT: f32 = 0.4;

/// Stitches along a seam.
pub const STITCHES: f64 = 10.0;

/// The grid's lines: half their width in pixels at scale 1 (each a little over a pixel wide).
pub const GRID_HALF_PX: f64 = 0.65;

/// Floats in the ball's uniform: 13 vectors (0.1.1's 9, then the light, the lamp, the quality's
/// counts and its weights), then the 32 panels: 720 bytes.
pub const BALL_FLOATS: usize = (13 + telstar::PANELS) * 4;

/// Where the panels start in the ball's uniform, in floats.
pub const BALL_PANELS_AT: usize = 13 * 4;
/// Floats in the grid's uniform: 4 vectors.
pub const GRID_FLOATS: usize = 16;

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

/// How bright the ball is drawn with the shell's text shown over it or not.
pub fn brightness(text_shown: bool) -> f32 {
    if text_shown {
        BRIGHTNESS_UNDER_TEXT
    } else {
        BRIGHTNESS_FULL
    }
}

/// How strong the cube's ripples are with the shell's text shown over them or not: dimmed as the
/// ball is ([`ripple::STRENGTH`] times [`brightness`]).
pub fn ripple_strength(text_shown: bool) -> f64 {
    ripple::STRENGTH * f64::from(brightness(text_shown))
}

/// An error scope's answer, still to come (WebGPU answers later; wgpu-core at once).
type Check = Pin<Box<dyn Future<Output = Option<wgpu::Error>>>>;

/// What a frame writes to the GPU, all made on the CPU ([`Scene::written`]): testable without one.
pub struct Written {
    /// Mystify's lines as triangles in clip space.
    pub lines: Vec<f32>,
    /// The ripples' grid, the five faces behind the ball first.
    pub grid: Vec<f32>,
    /// How many of `grid`'s vertices are behind the ball.
    pub behind: u32,
    /// The ball's uniform.
    pub ball: Vec<f32>,
    /// The grid's uniform.
    pub grid_uniform: Vec<f32>,
}

/// The scene: its motion (pure, testable without a GPU) and what it draws with once given one.
pub struct Scene {
    mystify: Mystify,
    show_mystify: bool,
    start: Start,
    ball: Option<Ball>,
    /// The light moving in the box (0.2.0).
    light: Light,
    /// The ball's quality, stepped down when frames run late (0.2.0).
    quality: Quality,
    ripples: Ripples,
    impacts: Vec<Impact>,
    /// The scheme's own time: the sum of the steps it was given.
    time: f64,
    viewport: Viewport,
    space: Space,
    theme: Theme,
    panels: Vec<Panel>,
    half_seam: f64,
    /// Whether the shell's text was shown over the scheme at the last frame.
    text_shown: bool,
    parts: Option<Parts>,
    /// What the GPU said of the pipelines, if it has not said yet.
    checks: Vec<Check>,
}

impl Scene {
    /// The scene for `seed`: Mystify's polygons from its first numbers (as Xiu drew them before),
    /// the ball's start from a stream of its own.
    pub fn new(seed: u64) -> Scene {
        let mut rng = Rng::new(seed);
        let mystify = Mystify::new(&mut rng);
        let start = Start::new(&mut rng.fork());
        // after the ball's: Mystify's numbers and the ball's start as 0.1.1 drew them
        let light = Light::new(&mut rng.fork());
        Scene {
            mystify,
            show_mystify: true,
            start,
            ball: None,
            light,
            quality: Quality::new(),
            ripples: Ripples::default(),
            impacts: Vec::new(),
            time: 0.0,
            viewport: Viewport {
                size: (1, 1),
                scale: 1.0,
            },
            space: Space::new(1.0),
            theme: Theme {
                background: [0, 0, 0],
                text: [196, 196, 196],
                accent: [126, 200, 255],
            },
            panels: telstar::panels(),
            half_seam: telstar::half_seam(&telstar::corners()),
            text_shown: crate::text_shown(),
            parts: None,
            checks: Vec::new(),
        }
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn space(&self) -> &Space {
        &self.space
    }

    /// The ball, once the scene has a size.
    pub fn ball(&self) -> Option<&Ball> {
        self.ball.as_ref()
    }

    /// The ball to move or turn by hand (pictures of it from chosen sides).
    pub fn ball_mut(&mut self) -> Option<&mut Ball> {
        self.ball.as_mut()
    }

    /// The light (its place: [`Light::place`]).
    pub fn light(&self) -> &Light {
        &self.light
    }

    /// Pins the light at a place in the box (window heights; pictures lit from chosen sides), or
    /// lets it move again (`None`).
    pub fn pin_light(&mut self, place: Option<V3>) {
        self.light.pin(place);
    }

    /// The ball's quality now.
    pub fn quality(&self) -> &Quality {
        &self.quality
    }

    /// Pins the ball's quality at a level (L0 the best; pictures, the bench), or lets it adapt
    /// to the frames again (`None`, the default).
    pub fn set_quality(&mut self, level: Option<usize>) {
        self.quality.pin(level);
    }

    /// Whether Mystify's lines are drawn (always in Xiu; pictures of the ball alone leave them out).
    pub fn set_mystify(&mut self, shown: bool) {
        self.show_mystify = shown;
    }

    pub fn ripples(&self) -> &[Ripple] {
        self.ripples.list()
    }

    /// Whether the scheme can draw: made on the GPU, and nothing failed there.
    pub fn ready(&self) -> bool {
        self.parts.is_some()
    }

    /// The lines drawn flat on the screen now: Mystify's (the cube has none of its own).
    pub fn segments(&self) -> Vec<Segment> {
        if self.show_mystify {
            self.mystify.frame(self.time, self.viewport.size)
        } else {
            Vec::new()
        }
    }

    /// The ball's uniform for a target (sRGB or not), with the shell's text shown over it or not:
    /// see `ball.wgsl`'s `Ball`.
    pub fn ball_uniform(&self, srgb: bool, text_shown: bool) -> Vec<f32> {
        let mut out = Vec::with_capacity(BALL_FLOATS);
        let Some(ball) = &self.ball else {
            out.resize(BALL_FLOATS, 0.0);
            return out;
        };
        let s = &self.space;
        let (w, h) = (
            f64::from(self.viewport.size.0.max(1)),
            f64::from(self.viewport.size.1.max(1)),
        );
        let [x0, y0, x1, y1] = s.ball_bounds(ball.centre, ball.radius * shape::OUTER);
        // two pixels more each way, for the anti-aliased edge
        let (px, py) = (4.0 / w, 4.0 / h);
        let eye = s.eye();
        let mut push = |v: [f64; 4]| out.extend(v.map(|x| x as f32));
        push([eye[0], eye[1], eye[2], s.tan_half()]);
        push([
            s.aspect,
            2.0 / h,
            if srgb { 1.0 } else { 0.0 },
            f64::from(brightness(text_shown)),
        ]);
        push([
            ball.centre[0],
            ball.centre[1],
            ball.centre[2],
            ball.radius * shape::OUTER,
        ]);
        push([x0 - px, y0 - py, x1 + px, y1 + py]);
        for column in ball.turn.columns() {
            push([column[0], column[1], column[2], 0.0]);
        }
        push([self.half_seam, shape::GROOVE, STITCHES, shape::SOFT]);
        push([
            shape::PILLOW,
            shape::PILLOW_REACH,
            shape::GROOVE_DEPTH,
            shape::INNER,
        ]);
        let at = self.light.place().unwrap_or(ball.centre);
        push([at[0], at[1], at[2], light::STRENGTH]);
        push([
            light::BULB * ball.radius * shape::OUTER,
            light::GLOW,
            light::FALLOFF,
            light::ROOM,
        ]);
        let counts = self.quality.counts();
        let most = quality::MOST;
        push([
            f64::from(counts.march.min(most.march)),
            f64::from(counts.halvings.min(most.halvings)),
            f64::from(counts.shadow.min(most.shadow)),
            f64::from(counts.horizon.min(most.horizon)),
        ]);
        let blend = self.quality.blend();
        push([blend.shadow, blend.occlusion, blend.outer, trace::K]);
        // each panel's unit normal over its plane's distance (what the shader's search takes),
        // and the distance
        for p in &self.panels {
            push([
                p.normal[0] / p.distance,
                p.normal[1] / p.distance,
                p.normal[2] / p.distance,
                p.distance,
            ]);
        }
        out
    }

    /// The grid's uniform for a target, with the shell's text shown over it or not: see
    /// `grid.wgsl`'s `Grid`.
    pub fn grid_uniform(&self, srgb: bool, text_shown: bool) -> Vec<f32> {
        let s = &self.space;
        let [r, g, b] = Theme::colour(self.theme.accent, srgb);
        let scale = self.viewport.scale.clamp(1.0, 4.0);
        [
            [s.tan_half(), s.aspect, EYE, GRID_HALF_PX * scale],
            [
                f64::from(r),
                f64::from(g),
                f64::from(b),
                ripple_strength(text_shown),
            ],
            [
                ripple::SPEED,
                ripple::WAVELENGTH.0,
                ripple::WAVELENGTH.1,
                ripple::REACH,
            ],
            [ripple::LIFE, ripple::START, ripple::DECAY, ripple::CRESTS],
        ]
        .iter()
        .flatten()
        .map(|&x| x as f32)
        .collect()
    }

    /// What the next frame writes for a target (sRGB or not), the CPU half of
    /// [`Scheme::prepare`]: Mystify's lines mapped to clip space on the scene's own viewport (the
    /// size they bounce in, the surface's physical size), the ripples, and the uniforms with what
    /// Xiu said last of its text ([`crate::text_shown`], read here at every frame).
    pub fn written(&mut self, srgb: bool) -> Written {
        self.text_shown = crate::text_shown();
        let size = self.viewport.size;
        let scale = self.viewport.scale.clamp(1.0, 4.0) as f32;
        let (grid, behind) = self.ripples.vertices(self.time, &self.space);
        Written {
            lines: lines::triangles(&self.segments(), LINE_PX * scale, size, srgb),
            grid,
            behind,
            ball: self.ball_uniform(srgb, self.text_shown),
            grid_uniform: self.grid_uniform(srgb, self.text_shown),
        }
    }

    /// Asks the GPU's pending answers once: a failure there (a shader the driver refused) drops
    /// what the scene draws with, so it draws nothing rather than something broken.
    fn check(&mut self) {
        let mut cx = Context::from_waker(Waker::noop());
        let mut failed = None;
        self.checks
            .retain_mut(|check| match check.as_mut().poll(&mut cx) {
                Poll::Ready(Some(error)) => {
                    failed = Some(error);
                    false
                }
                Poll::Ready(None) => false,
                Poll::Pending => true,
            });
        if let Some(error) = failed {
            log::error!(
                "the {NAME} scheme could not be made on this GPU, so it draws nothing: {error}"
            );
            self.parts = None;
            self.checks.clear();
        }
    }
}

impl Scheme for Scene {
    fn name(&self) -> &'static str {
        NAME
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    fn init(&mut self, gpu: &Gpu<'_>, theme: &Theme) {
        self.theme = *theme;
        // what goes wrong making the pipelines (a shader this driver will not take) is caught
        // here, not left to the device's handler, which would end Xiu
        let internal = gpu.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let parts = Parts::new(gpu);
        self.checks = vec![Box::pin(validation.pop()), Box::pin(internal.pop())];
        self.parts = Some(parts);
        self.check();
    }

    fn resize(&mut self, viewport: Viewport) {
        self.viewport = viewport;
        self.space = Space::new(viewport.aspect());
        match &mut self.ball {
            Some(ball) => ball.refit(&self.space),
            None => self.ball = Some(Ball::place(&self.start, &self.space)),
        }
        if let Some(ball) = &self.ball {
            self.light.place_in(ball, &self.space, self.time);
        }
        self.quality.resized();
    }

    fn update(&mut self, dt: f64) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let before = self.time;
        if let Some(ball) = &mut self.ball {
            ball.step(dt, &self.space, &mut self.impacts);
        }
        for impact in self.impacts.drain(..) {
            self.ripples.add(Ripple {
                face: impact.face,
                point: impact.point,
                born: before + impact.after,
            });
        }
        self.time = before + dt;
        self.ripples.expire(self.time);
        self.light.advance(self.time, &self.space);
        self.quality.set_refresh(crate::refresh());
        self.quality.step(dt);
    }

    fn prepare(&mut self, gpu: &Gpu<'_>) {
        if !self.checks.is_empty() {
            self.check();
        }
        let Some(srgb) = self.parts.as_ref().map(|parts| parts.srgb) else {
            return;
        };
        let written = self.written(srgb);
        if let Some(parts) = &mut self.parts {
            parts.write(gpu, &written);
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some(parts) = &self.parts {
            parts.draw(pass, self.ball.is_some());
        }
    }
}

/// A vertex buffer that grows (to the next power of two) when what it holds outgrows it.
struct Growing {
    label: &'static str,
    buffer: wgpu::Buffer,
}

impl Growing {
    fn new(device: &wgpu::Device, label: &'static str, bytes: u64) -> Growing {
        Growing {
            label,
            buffer: Growing::make(device, label, bytes),
        }
    }

    fn make(device: &wgpu::Device, label: &'static str, bytes: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.max(256).next_power_of_two(),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn write(&mut self, gpu: &Gpu<'_>, floats: &[f32]) {
        if floats.is_empty() {
            return;
        }
        let bytes = as_bytes(floats);
        if bytes.len() as u64 > self.buffer.size() {
            self.buffer = Growing::make(gpu.device, self.label, bytes.len() as u64);
        }
        gpu.queue.write_buffer(&self.buffer, 0, &bytes);
    }
}

fn as_bytes(floats: &[f32]) -> Vec<u8> {
    floats.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// What the scene draws with on the GPU.
struct Parts {
    srgb: bool,
    lines: wgpu::RenderPipeline,
    line_buffer: Growing,
    line_vertices: u32,
    grid: wgpu::RenderPipeline,
    grid_buffer: Growing,
    grid_uniform: wgpu::Buffer,
    grid_group: wgpu::BindGroup,
    grid_behind: u32,
    grid_vertices: u32,
    ball: wgpu::RenderPipeline,
    ball_uniform: wgpu::Buffer,
    ball_group: wgpu::BindGroup,
}

/// A uniform buffer of `floats` floats with its bind group (binding 0, seen by both stages).
fn uniform(
    device: &wgpu::Device,
    label: &'static str,
    floats: usize,
) -> (wgpu::Buffer, wgpu::BindGroupLayout, wgpu::BindGroup) {
    let size = (floats * 4) as u64;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(size),
            },
            count: None,
        }],
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, layout, group)
}

/// A pipeline drawing premultiplied colour over what is there, with one bind group.
fn pipeline(
    gpu: &Gpu<'_>,
    label: &'static str,
    source: &'static str,
    group: &wgpu::BindGroupLayout,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    let layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(group)],
            immediate_size: 0,
        });
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
}

pub const GRID_SHADER: &str = include_str!("shaders/grid.wgsl");
pub const BALL_SHADER: &str = include_str!("shaders/ball.wgsl");

impl Parts {
    fn new(gpu: &Gpu<'_>) -> Parts {
        let device = gpu.device;
        let (grid_uniform, grid_layout, grid_group) =
            uniform(device, "xiu-demos grid", GRID_FLOATS);
        let (ball_uniform, ball_layout, ball_group) =
            uniform(device, "xiu-demos ball", BALL_FLOATS);
        let grid_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32
        ];
        let grid = pipeline(
            gpu,
            "xiu-demos grid",
            GRID_SHADER,
            &grid_layout,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: (ripple::VERTEX_FLOATS * 4) as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &grid_attributes,
            })],
        );
        let ball = pipeline(gpu, "xiu-demos ball", BALL_SHADER, &ball_layout, &[]);
        Parts {
            srgb: gpu.format.is_srgb(),
            lines: lines::pipeline(device, gpu.format),
            line_buffer: Growing::new(device, "xiu-demos lines", 32 * 1024),
            line_vertices: 0,
            grid,
            grid_buffer: Growing::new(device, "xiu-demos grid", 4 * 1024),
            grid_uniform,
            grid_group,
            grid_behind: 0,
            grid_vertices: 0,
            ball,
            ball_uniform,
            ball_group,
        }
    }

    fn write(&mut self, gpu: &Gpu<'_>, written: &Written) {
        self.line_buffer.write(gpu, &written.lines);
        self.line_vertices = (written.lines.len() / lines::VERTEX_FLOATS) as u32;
        self.grid_buffer.write(gpu, &written.grid);
        self.grid_vertices = (written.grid.len() / ripple::VERTEX_FLOATS) as u32;
        self.grid_behind = written.behind;
        gpu.queue
            .write_buffer(&self.ball_uniform, 0, &as_bytes(&written.ball));
        gpu.queue
            .write_buffer(&self.grid_uniform, 0, &as_bytes(&written.grid_uniform));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, ball: bool) {
        if self.line_vertices > 0 {
            pass.set_pipeline(&self.lines);
            pass.set_vertex_buffer(0, self.line_buffer.buffer.slice(..));
            pass.draw(0..self.line_vertices, 0..1);
        }
        let grid = |pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>| {
            if range.is_empty() {
                return;
            }
            pass.set_pipeline(&self.grid);
            pass.set_bind_group(0, &self.grid_group, &[]);
            pass.set_vertex_buffer(0, self.grid_buffer.buffer.slice(..));
            pass.draw(range, 0..1);
        };
        grid(pass, 0..self.grid_behind);
        if ball {
            pass.set_pipeline(&self.ball);
            pass.set_bind_group(0, &self.ball_group, &[]);
            pass.draw(0..6, 0..1);
        }
        grid(pass, self.grid_behind..self.grid_vertices);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ball::Face;
    use xiu_scheme::SEED;

    fn scene(size: (u32, u32)) -> Scene {
        let mut s = Scene::new(SEED);
        s.resize(Viewport { size, scale: 1.0 });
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
    fn its_lines_are_mystifys_as_before_and_the_cube_draws_none() {
        let mut s = scene((1280, 720));
        let before = Mystify::new(&mut Rng::new(SEED)).frame(0.0, (1280, 720));
        assert_eq!(
            s.segments(),
            before,
            "Mystify's polygons, from the seed's first numbers, and nothing else"
        );
        s.set_mystify(false);
        assert!(s.segments().is_empty());
    }

    #[test]
    fn at_rest_nothing_of_the_cube_is_drawn() {
        let mut s = scene((1280, 720));
        // the first bounce: none before it
        let mut t = 0.0;
        while s.ripples().is_empty() {
            assert!(s.ripples.vertices(s.time(), s.space()).0.is_empty());
            s.update(1.0 / 60.0);
            t += 1.0 / 60.0;
            assert!(t < 30.0);
        }
        // a ripple shows, then once its life is over the cube is invisible again
        assert!(!s.ripples.vertices(s.time(), s.space()).0.is_empty());
        let born = s.ripples()[0].born;
        while s.time() < born + ripple::LIFE {
            s.update(1.0 / 60.0);
        }
        let (v, _) = s.ripples.vertices(s.time(), s.space());
        let live = s.ripples().iter().any(|r| r.born > born);
        assert!(v.is_empty() || live, "only a later bounce's ripple is left");
    }

    #[test]
    fn time_moves_the_ball_and_a_bounce_leaves_a_ripple_on_its_face() {
        let mut s = scene((1280, 720));
        let start = *s.ball().unwrap();
        let mut seen = Vec::new();
        for _ in 0..(60 * 20) {
            s.update(1.0 / 60.0);
            seen.extend(s.ripples().iter().map(|r| (r.face, r.born)));
        }
        assert!((s.time() - 20.0).abs() < 1e-9);
        assert_ne!(s.ball().unwrap().centre, start.centre);
        seen.dedup();
        assert!(
            seen.len() >= 8,
            "a calm ball still hits a face every few seconds: {seen:?}"
        );
        // each ripple lies on the face it names
        let mut s = scene((1280, 720));
        for _ in 0..(60 * 30) {
            s.update(1.0 / 60.0);
            for r in s.ripples() {
                let (axis, high) = r.face.axis();
                let plane = if high {
                    s.space().max()[axis]
                } else {
                    s.space().min()[axis]
                };
                assert!((r.point[axis] - plane).abs() < 1e-12);
                assert!(s.time() - r.born < ripple::LIFE);
            }
        }
        assert!(Face::ALL.len() == 6);
    }

    #[test]
    fn the_same_seed_and_steps_give_the_same_scene() {
        let run = || {
            let mut s = scene((1600, 900));
            for i in 0..500 {
                s.update(if i % 3 == 0 { 0.02 } else { 0.01 });
            }
            (
                *s.ball().unwrap(),
                s.ripples().to_vec(),
                s.ball_uniform(false, true),
            )
        };
        assert_eq!(run(), run());
        let other = {
            let mut s = Scene::new(SEED ^ 1);
            s.resize(Viewport {
                size: (1600, 900),
                scale: 1.0,
            });
            *s.ball().unwrap()
        };
        assert_ne!(other.centre, run().0.centre);
    }

    #[test]
    fn the_balls_uniform_covers_it_and_holds_its_shape_and_panels() {
        let mut s = scene((1280, 720));
        s.update(3.0);
        let u = s.ball_uniform(false, false);
        assert_eq!(u.len(), BALL_FLOATS);
        let ball = s.ball().unwrap();
        // the quad holds the centre's place on the screen
        let (cx, cy) = s.space().ndc(ball.centre);
        let (cx, cy) = (cx as f32, cy as f32);
        assert!(u[12] < cx && cx < u[14] && u[13] < cy && cy < u[15]);
        assert_eq!(
            u[8..12],
            [
                ball.centre[0] as f32,
                ball.centre[1] as f32,
                ball.centre[2] as f32,
                (ball.radius * shape::OUTER) as f32
            ]
        );
        // the shape's numbers, as shape.rs has them
        assert_eq!(u[32..36], [0.028f32, 0.17, 0.006, shape::INNER as f32]);
        // the twelve pentagons first, then the hexagons (a larger plane distance first), each as
        // its unit normal over its distance
        let panel = |i: usize| &u[BALL_PANELS_AT + i * 4..BALL_PANELS_AT + i * 4 + 4];
        assert!(panel(0)[3] > panel(12)[3]);
        for i in 0..telstar::PANELS {
            let p = panel(i);
            let n = [p[0] * p[3], p[1] * p[3], p[2] * p[3]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "{i}: {len}");
        }
        assert_eq!(
            s.ball_uniform(true, false)[6],
            1.0,
            "an sRGB target is said"
        );
        // a scene with no size yet draws no ball
        assert!(
            Scene::new(SEED)
                .ball_uniform(false, false)
                .iter()
                .all(|&x| x == 0.0)
        );
    }

    #[test]
    fn the_balls_uniform_holds_the_light_and_the_quality() {
        let mut s = scene((1280, 720));
        s.update(3.0);
        let u = s.ball_uniform(false, false);
        let ball = *s.ball().unwrap();
        let at = s.light().place().unwrap();
        assert_eq!(
            u[36..40],
            [
                at[0] as f32,
                at[1] as f32,
                at[2] as f32,
                light::STRENGTH as f32
            ]
        );
        assert_eq!(
            u[40..44],
            [
                (light::BULB * ball.radius) as f32,
                light::GLOW as f32,
                light::FALLOFF as f32,
                light::ROOM as f32
            ]
        );
        // full quality from the start: L0's counts, everything traced
        let l0 = quality::LEVELS[0];
        assert_eq!(
            u[44..48],
            [
                l0.march as f32,
                l0.halvings as f32,
                l0.shadow as f32,
                l0.horizon as f32
            ]
        );
        assert_eq!(u[48..52], [1.0, 1.0, 1.0, trace::K as f32]);
        // a pinned level: its counts and weights at once
        s.set_quality(Some(quality::LOWEST));
        let u = s.ball_uniform(false, false);
        assert_eq!(u[44..48], [32.0, 5.0, 0.0, 0.0]);
        assert_eq!(u[48..51], [0.0, 0.0, 0.0]);
        // a pinned light is the one drawn
        s.pin_light(Some([0.1, 0.2, 0.3]));
        assert_eq!(s.ball_uniform(false, false)[36..39], [0.1, 0.2, 0.3]);
        // the light moves with time, the same for the same steps
        s.pin_light(None);
        let before = s.ball_uniform(false, false)[36..39].to_vec();
        s.update(2.0);
        assert_ne!(s.ball_uniform(false, false)[36..39], before[..]);
    }

    #[test]
    fn the_light_drawn_is_inside_the_box_and_out_of_the_ball_after_resizes() {
        let mut s = Scene::new(SEED);
        for (size, scale) in [
            ((900, 600), 1.0),
            ((1455, 1298), 1.25),
            ((640, 360), 1.0),
            ((2560, 1440), 2.0),
        ] {
            s.resize(Viewport { size, scale });
            for k in 0..(60 * 30) {
                if k > 0 {
                    s.update(1.0 / 60.0);
                }
                let u = s.written(false).ball;
                let ball = s.ball().unwrap();
                let r = ball.radius * shape::OUTER;
                let at = [f64::from(u[36]), f64::from(u[37]), f64::from(u[38])];
                let d = crate::math::length(crate::math::sub(at, ball.centre));
                // within the light's substep of the ball drawn (the light keeps from the ball as
                // it was at its last substep, at most 1/240 s before)
                let slack = crate::ball::SPEED * light::SUBSTEP + 1e-6;
                assert!(d >= light::NEAREST * r - slack, "{size:?} {k}: {}", d / r);
                let (lo, hi) = (s.space().min(), s.space().max());
                for i in 0..3 {
                    assert!(at[i] > lo[i] && at[i] < hi[i], "{size:?} {k}");
                }
            }
        }
    }

    #[test]
    fn the_ball_is_dimmed_while_the_text_is_shown_over_it() {
        let mut s = scene((1280, 720));
        s.update(1.0);
        assert_eq!(s.ball_uniform(false, true)[7], BRIGHTNESS_UNDER_TEXT);
        assert_eq!(s.ball_uniform(false, false)[7], BRIGHTNESS_FULL);
        const { assert!(BRIGHTNESS_UNDER_TEXT <= crate::mystify::BRIGHTNESS) };
        // the scene follows what Xiu says, read at each frame
        let _held = crate::text_shown_lock();
        let before = crate::text_shown();
        crate::set_text_shown(false);
        assert!(!crate::text_shown());
        assert!(!Scene::new(SEED).text_shown);
        crate::set_text_shown(true);
        assert!(Scene::new(SEED).text_shown);
        crate::set_text_shown(before);
    }

    #[test]
    fn the_grids_uniform_holds_the_waves_numbers() {
        let s = scene((1280, 720));
        let g = s.grid_uniform(false, false);
        assert_eq!(g.len(), GRID_FLOATS);
        assert_eq!(g[3], GRID_HALF_PX as f32);
        assert_eq!(g[7], ripple::STRENGTH as f32);
        assert_eq!(g[8..12], [2.6f32, 0.55, 0.35, 3.75]);
        assert_eq!(g[12], ripple::LIFE as f32);
    }

    #[test]
    fn the_ripples_are_dimmed_as_the_ball_is_while_the_text_is_shown() {
        let s = scene((1280, 720));
        // 0.1.1: 0.4 under the text (0.55 left the text at 2.4 to 2.9:1), full when it is hidden
        assert_eq!(BRIGHTNESS_UNDER_TEXT, 0.4);
        assert_eq!(s.grid_uniform(false, true)[7], 0.4);
        assert_eq!(s.grid_uniform(false, false)[7], ripple::STRENGTH as f32);
        assert_eq!(
            s.grid_uniform(true, true)[7],
            s.grid_uniform(false, true)[7]
        );
        for shown in [true, false] {
            let ball = s.ball_uniform(false, shown)[7];
            assert_eq!(f64::from(ball) * ripple::STRENGTH, ripple_strength(shown));
        }
    }

    /// The extremes, in pixels, of every line Mystify draws over `seconds` at 60 frames a second.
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
    fn mystifys_lines_bounce_off_all_four_edges_of_the_surface_at_any_scale() {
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
            let mut s = Scene::new(SEED);
            s.resize(Viewport { size, scale });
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
        let mut s = Scene::new(SEED);
        s.resize(Viewport {
            size: (900, 600),
            scale: 1.0,
        });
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
            let w = s.written(false);
            for c in w.lines.chunks(lines::VERTEX_FLOATS) {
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
            let mut s = Scene::new(SEED);
            s.resize(Viewport { size, scale });
            let (lo, hi) = written_extremes(&mut s, 90.0);
            reach_every_edge(size, scale, lo, hi);
        }
    }

    #[test]
    fn after_resizes_the_lines_a_frame_writes_reach_the_new_edges() {
        // started small (the page before its layout), then the user's browser, then smaller: the
        // frames write on the size they were last given, never an older one
        let mut s = Scene::new(SEED);
        s.resize(Viewport {
            size: (900, 600),
            scale: 1.0,
        });
        written_extremes(&mut s, 5.0);
        for (size, scale) in [((1455, 1298), 1.25), ((1280, 720), 1.0), ((640, 360), 2.0)] {
            s.resize(Viewport { size, scale });
            let (lo, hi) = written_extremes(&mut s, 90.0);
            reach_every_edge(size, scale, lo, hi);
        }
    }

    #[test]
    fn what_a_frame_writes_follows_whether_xiu_shows_its_text() {
        // read at every frame (Scene::written): the ball and the ripples dimmed while Xiu says its
        // text is shown, at full brightness while it is hidden, on either kind of target
        let _held = crate::text_shown_lock();
        let before = crate::text_shown();
        let mut s = scene((1455, 1298));
        s.update(1.0);
        for srgb in [false, true] {
            for shown in [false, true, false, true] {
                crate::set_text_shown(shown);
                let w = s.written(srgb);
                assert_eq!(w.ball[7], brightness(shown), "the ball, {shown}");
                assert_eq!(
                    w.grid_uniform[7],
                    ripple_strength(shown) as f32,
                    "the ripples, {shown}"
                );
                assert_eq!(w.ball, s.ball_uniform(srgb, shown));
                assert_eq!(w.grid_uniform, s.grid_uniform(srgb, shown));
            }
        }
        crate::set_text_shown(before);
    }

    #[test]
    fn the_cubes_front_face_is_the_window_and_the_ball_is_sized_in_physical_pixels() {
        for (size, scale) in [
            ((1455, 1298), 1.25),
            ((1280, 720), 1.0),
            ((2560, 1440), 2.0),
        ] {
            let mut s = Scene::new(SEED);
            s.resize(Viewport { size, scale });
            let space = *s.space();
            let (min, max) = (space.min(), space.max());
            // the front face's corners are the surface's corners, at any scale
            assert_eq!(space.pixels([min[0], max[1], 0.0], size), (-0.5, -0.5));
            let far = space.pixels([max[0], min[1], 0.0], size);
            assert!(
                (far.0 - (size.0 as f32 - 0.5)).abs() < 1e-3,
                "{size:?} {far:?}"
            );
            assert!(
                (far.1 - (size.1 as f32 - 0.5)).abs() < 1e-3,
                "{size:?} {far:?}"
            );
            // the ball's pixel (its anti-aliased edge) is one of the surface's physical pixels
            s.update(1.0);
            let u = s.ball_uniform(false, false);
            assert_eq!(u[4], space.aspect as f32);
            assert_eq!(u[5], 2.0 / size.1 as f32, "{size:?}");
            // over a run it touches every face: its centre an outer radius from each
            let r = s.ball().unwrap().radius * shape::OUTER;
            let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
            for _ in 0..(120 * 60) {
                s.update(1.0 / 60.0);
                let c = s.ball().unwrap().centre;
                for i in 0..3 {
                    lo[i] = lo[i].min(c[i]);
                    hi[i] = hi[i].max(c[i]);
                }
            }
            for i in 0..3 {
                assert!(lo[i] - (min[i] + r) < 0.02, "{size:?} axis {i}: {}", lo[i]);
                assert!((max[i] - r) - hi[i] < 0.02, "{size:?} axis {i}: {}", hi[i]);
            }
        }
    }

    #[test]
    fn a_hidden_window_pauses_nothing_but_a_long_step_is_never_taken_twice() {
        // the host keeps steps short; the scene takes whatever it is given, once
        let mut a = scene((1280, 720));
        a.update(5.0);
        let mut b = scene((1280, 720));
        for _ in 0..500 {
            b.update(0.01);
        }
        let (pa, pb) = (a.ball().unwrap().centre, b.ball().unwrap().centre);
        for i in 0..3 {
            assert!((pa[i] - pb[i]).abs() < 1e-9);
        }
        a.update(f64::NAN);
        a.update(-1.0);
        assert!((a.time() - 5.0).abs() < 1e-12);
    }

    #[test]
    fn a_failure_the_gpu_reports_late_drops_the_scheme() {
        // WebGPU answers an error scope later: the scene asks again at each frame
        let mut s = scene((640, 360));
        let answered = std::rc::Rc::new(std::cell::Cell::new(false));
        let late = answered.clone();
        s.checks.push(Box::pin(std::future::poll_fn(move |_| {
            if late.get() {
                Poll::Ready(None)
            } else {
                Poll::Pending
            }
        })));
        s.check();
        assert_eq!(s.checks.len(), 1, "still waiting");
        answered.set(true);
        s.check();
        assert!(s.checks.is_empty(), "no error: nothing changes");
        assert!(!s.ready(), "never made on a GPU here");
        // an error, answered at once or later, ends the asking and leaves nothing to draw with
        s.checks.push(Box::pin(std::future::pending()));
        s.checks.push(Box::pin(std::future::ready(Some(
            wgpu::Error::Validation {
                source: "a shader the driver refused".into(),
                description: "refused".into(),
            },
        ))));
        s.check();
        assert!(s.checks.is_empty() && !s.ready());
    }
}
