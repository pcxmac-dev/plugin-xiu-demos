//! Pictures of the `mystify` scheme drawn off-screen, with no window and nothing listening: the
//! scheme drawn on a texture (Vulkan, else OpenGL, on a device made with WebGL2's limits as Xiu
//! makes its own), read back and written as PNGs.
//!
//!     cargo run --release --example shots -- OUT_DIR [--reference PNG]
//!
//! Writes:
//! - ball-closeup-0.png, -1 and -2: the ball alone, about 500 px across, from three sides (a
//!   hexagon, a pentagon and a corner where three panels meet turned to the camera), at full
//!   brightness; ball-closeup-0-dimmed.png, the first as it is drawn under the shell's text;
//! - reference-compare.png (with `--reference`): that picture beside the first close-up;
//! - impact-back-t<ms>.png, impact-floor-t<ms>.png and impact-side-t<ms>.png: 1280x720, the waves
//!   on the back wall, the floor and a side wall 0, 100, 300, 600, 1000 and 1500 ms after the
//!   ball hits it; impact-sheet.png, the back wall's six in one picture;
//! - rest.png: a moment with no bounce for longer than a ripple lasts, the cube invisible.
//!
//! LIMINAL_XIU_BACKEND=gl draws with OpenGL.
//!
//!     cargo run --release --example shots -- --bench [FRAMES]
//!
//! Draws nothing to keep: the scheme's cost at 3840x2160, FRAMES frames (600 unless given: ten
//! seconds of the scene at 60 a second) each waited for, against as many frames that only clear.

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    shots::run();
}

#[cfg(not(target_arch = "wasm32"))]
mod shots {
    use std::fs::File;
    use std::io::BufWriter;
    use std::path::{Path, PathBuf};

    use xiu_demos::ball::Face;
    use xiu_demos::math::{Quat, V3, cross, dot, length, normalize};
    use xiu_demos::ripple;
    use xiu_demos::scene::Scene;
    use xiu_demos::telstar;
    use xiu_scheme::{Gpu, Host, Registry, SEED, Scheme, Theme, Viewport};

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    const THEME: Theme = Theme {
        background: [0, 0, 0],
        text: [196, 196, 196],
        accent: [126, 200, 255],
    };
    const SIZE: (u32, u32) = (1280, 720);
    const TIMES_MS: [u32; 6] = [0, 100, 300, 600, 1000, 1500];

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let gl = std::env::var("LIMINAL_XIU_BACKEND").is_ok_and(|b| b.eq_ignore_ascii_case("gl"));
        let (device, queue, name) = device(gl);
        println!("drawing with {name}");
        let gpu = Gpu {
            device: &device,
            queue: &queue,
            format: FORMAT,
        };
        if args.first().is_some_and(|a| a == "--bench") {
            let frames = args
                .get(1)
                .map_or(600, |f| f.parse().expect("a number of frames"));
            bench(&gpu, frames);
            return;
        }
        let out = PathBuf::from(args.first().map_or("shots", String::as_str));
        let reference = args
            .iter()
            .position(|a| a == "--reference")
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from);
        std::fs::create_dir_all(&out).expect("the folder for the pictures");
        // no shell text over these pictures: the ball at full brightness
        xiu_demos::set_text_shown(false);

        // the ball close up, from three sides
        let mut first = None;
        for (i, (label, toward)) in sides().into_iter().enumerate() {
            let (pixels, size) = closeup(&gpu, toward);
            write(&out.join(format!("ball-closeup-{i}.png")), size, &pixels);
            println!("ball-closeup-{i}: {label}, {}x{} px", size.0, size.1);
            if i == 0 {
                first = Some((pixels, size));
                xiu_demos::set_text_shown(true);
                let (dim, size) = closeup(&gpu, toward);
                write(&out.join("ball-closeup-0-dimmed.png"), size, &dim);
                xiu_demos::set_text_shown(false);
            }
        }
        if let (Some(reference), Some((ours, size))) = (reference, first) {
            let (theirs, their_size) = read(&reference);
            let (sheet, sheet_size) = side_by_side(&theirs, their_size, &ours, size);
            write(&out.join("reference-compare.png"), sheet_size, &sheet);
        }

        // the waves after a bounce on the back wall, the floor and a side wall
        let viewport = Viewport {
            size: SIZE,
            scale: 1.0,
        };
        let hits = hits(viewport, 240.0);
        for (label, wanted) in [
            ("back", &[Face::Back][..]),
            ("floor", &[Face::Bottom][..]),
            ("side", &[Face::Left, Face::Right][..]),
        ] {
            let Some(&(face, born)) = hits.iter().find(|(f, born)| {
                // alone: no other bounce while its waves show
                wanted.contains(f)
                    && *born > 1.0
                    && !hits
                        .iter()
                        .any(|(_, b)| *b != *born && (b - born).abs() < ripple::LIFE)
            }) else {
                println!("no lone hit on the {label} in 240 s");
                continue;
            };
            println!("impact-{label}: {face:?} hit at {born:.3} s");
            let mut frames = Vec::new();
            for ms in TIMES_MS {
                let t = born + f64::from(ms) / 1000.0;
                let mut scene = scene_at(&gpu, viewport, t, true);
                let pixels = shoot(&gpu, &mut scene, viewport);
                write(
                    &out.join(format!("impact-{label}-t{ms}.png")),
                    SIZE,
                    &pixels,
                );
                frames.push(pixels);
            }
            if label == "back" {
                let (sheet, size) = contact_sheet(&frames, SIZE);
                write(&out.join("impact-sheet.png"), size, &sheet);
            }
        }

        // at rest: the first moment after 4 s with no ripple showing
        let mut scene = Scene::new(SEED);
        scene.resize(viewport);
        scene.update(4.0);
        while !scene.ripples().is_empty() {
            scene.update(1.0 / 60.0);
        }
        let t = scene.time() + 0.2;
        let mut scene = scene_at(&gpu, viewport, t, true);
        assert!(scene.ripples().is_empty(), "nothing showing at {t}");
        let pixels = shoot(&gpu, &mut scene, viewport);
        write(&out.join("rest.png"), SIZE, &pixels);
        println!("rest: at {t:.3} s");
    }

    fn registry() -> Registry {
        Registry::new().with(xiu_demos::register)
    }

    /// The directions in the ball's frame turned to the camera for the close-ups.
    fn sides() -> [(&'static str, V3); 3] {
        let panels = telstar::panels();
        let corners = telstar::corners();
        [
            ("a hexagon to the camera", panels[12].normal),
            ("a pentagon to the camera", panels[0].normal),
            ("a corner to the camera", corners[0]),
        ]
    }

    /// The rotation taking `from` to `to` (both unit).
    fn turning(from: V3, to: V3) -> Quat {
        let axis = cross(from, to);
        if length(axis) < 1e-9 {
            return Quat::IDENTITY;
        }
        Quat::about(axis, dot(from, to).clamp(-1.0, 1.0).acos())
    }

    /// The ball alone at the window, `toward` (in its frame) turned to the camera and tilted a
    /// little, drawn about 500 px across and cut out square.
    fn closeup(gpu: &Gpu<'_>, toward: V3) -> (Vec<u8>, (u32, u32)) {
        let side = 3560;
        let viewport = Viewport {
            size: (side, side),
            scale: 4.0,
        };
        let mut scene = Scene::new(SEED);
        scene.init(gpu, &THEME);
        scene.resize(viewport);
        scene.set_mystify(false);
        let r = scene.ball().unwrap().radius;
        let ball = scene.ball_mut().unwrap();
        // just off the window, still: no bounce, so no ripple in front of it
        ball.centre = [0.0, 0.0, r + 1e-3];
        ball.velocity = [0.0; 3];
        let face_on = turning(normalize(toward), [0.0, 0.0, -1.0]);
        let tilt = Quat::about([1.0, 0.0, 0.0], -0.3).then(Quat::about([0.0, 0.0, 1.0], 0.35));
        ball.turn = face_on.then(tilt).normalized();
        scene.update(0.0);
        let pixels = shoot(gpu, &mut scene, viewport);
        let s = scene.space();
        let b = scene.ball().unwrap();
        let [x0, _, x1, _] = s.ball_bounds(b.centre, b.radius);
        let across = (x1 - x0) / 2.0 * f64::from(side);
        let crop = (across * 1.12) as u32;
        let at = (side - crop) / 2;
        println!("the ball is {across:.0} px across");
        cut(&pixels, viewport.size, (at, at, crop))
    }

    /// A scene made on the GPU and moved on to `t` seconds (one step: the flight is exact at any).
    fn scene_at(gpu: &Gpu<'_>, viewport: Viewport, t: f64, mystify: bool) -> Scene {
        let mut scene = Scene::new(SEED);
        scene.init(gpu, &THEME);
        scene.resize(viewport);
        scene.set_mystify(mystify);
        scene.update(t);
        scene
    }

    /// The scheme's cost at 3840x2160 (scale 2), run by xiu-scheme's host as Xiu runs it:
    /// `frames` frames of it, each submitted and waited for (its update and buffers on the CPU,
    /// then the pass), against as many frames whose pass only clears. The frames step at 60 a
    /// second, so the ball moves, hits and ripples as it does on a screen.
    fn bench(gpu: &Gpu<'_>, frames: u32) {
        let viewport = Viewport {
            size: (3840, 2160),
            scale: 2.0,
        };
        let texture = target(gpu, viewport.size, false);
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut host = Host::new(gpu, registry(), SEED, THEME);
        let mut frame = |scheme: bool, n: u32| {
            if scheme {
                host.frame(gpu, viewport, Some(f64::from(n) / 60.0));
            }
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            {
                let mut pass = begin(&mut encoder, &target);
                if scheme {
                    host.draw(&mut pass);
                }
            }
            gpu.queue.submit([encoder.finish()]);
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("the frame drawn");
        };
        for (label, scheme) in [("clear only", false), ("mystify", true)] {
            // the pipelines made and the caches warm before anything is timed
            for n in 0..30 {
                frame(scheme, n);
            }
            let mut ms: Vec<f64> = (30..30 + frames)
                .map(|n| {
                    let start = std::time::Instant::now();
                    frame(scheme, n);
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            let mean = ms.iter().sum::<f64>() / ms.len() as f64;
            let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
            let (median, p95, most) = (at(0.5), at(0.95), at(1.0));
            println!(
                "{label:>10}: {frames} frames at 3840x2160: mean {mean:.3} ms, median {median:.3} \
                 ms, 95th {p95:.3} ms, most {most:.3} ms"
            );
        }
    }

    /// The scene alone on the CPU, stepped at 240 a second: when and where it hits.
    fn hits(viewport: Viewport, seconds: f64) -> Vec<(Face, f64)> {
        let mut scene = Scene::new(SEED);
        scene.resize(viewport);
        let mut out: Vec<(Face, f64)> = Vec::new();
        let steps = (seconds * 240.0) as usize;
        for _ in 0..steps {
            scene.update(1.0 / 240.0);
            for r in scene.ripples() {
                if !out.iter().any(|(_, born)| (born - r.born).abs() < 1e-9) {
                    out.push((r.face, r.born));
                }
            }
        }
        out
    }

    fn target(gpu: &Gpu<'_>, (width, height): (u32, u32), read: bool) -> wgpu::Texture {
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if read {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    }

    fn begin<'a>(
        encoder: &'a mut wgpu::CommandEncoder,
        target: &'a wgpu::TextureView,
    ) -> wgpu::RenderPass<'a> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("the background"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        })
    }

    /// One frame of `scene` as it is now on `viewport`, as RGBA rows.
    fn shoot(gpu: &Gpu<'_>, scene: &mut Scene, viewport: Viewport) -> Vec<u8> {
        let (width, height) = viewport.size;
        let texture = target(gpu, viewport.size, true);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        scene.prepare(gpu);
        assert!(scene.ready(), "the scheme was made on this GPU");
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = begin(&mut encoder, &view);
            scene.draw(&mut pass);
        }
        let padded = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot pixels"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        let (sent, mapped) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = sent.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the frame drawn");
        mapped.recv().unwrap().expect("its pixels");
        let data = buffer.get_mapped_range(..).expect("its pixels");
        let mut rows = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height as usize {
            let start = y * padded as usize;
            rows.extend_from_slice(&data[start..start + width as usize * 4]);
        }
        drop(data);
        buffer.unmap();
        rows
    }

    fn cut(
        pixels: &[u8],
        size: (u32, u32),
        (x, y, side): (u32, u32, u32),
    ) -> (Vec<u8>, (u32, u32)) {
        let w = side.min(size.0 - x);
        let mut out = Vec::with_capacity((side * side * 4) as usize);
        for row in y..(y + side).min(size.1) {
            let start = ((row * size.0 + x) * 4) as usize;
            out.extend_from_slice(&pixels[start..start + (w * 4) as usize]);
        }
        let h = (out.len() / 4) as u32 / w;
        (out, (w, h))
    }

    /// `pixels` resampled to `to` (bilinear; it only shrinks or grows a little here).
    fn resize(pixels: &[u8], (w, h): (u32, u32), to: (u32, u32)) -> Vec<u8> {
        let mut out = Vec::with_capacity((to.0 * to.1 * 4) as usize);
        for y in 0..to.1 {
            for x in 0..to.0 {
                let fx = ((f64::from(x) + 0.5) * f64::from(w) / f64::from(to.0) - 0.5)
                    .clamp(0.0, f64::from(w - 1));
                let fy = ((f64::from(y) + 0.5) * f64::from(h) / f64::from(to.1) - 0.5)
                    .clamp(0.0, f64::from(h - 1));
                let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                let (ax, ay) = (fx - f64::from(x0), fy - f64::from(y0));
                for c in 0..4 {
                    let p = |x: u32, y: u32| f64::from(pixels[((y * w + x) * 4 + c) as usize]);
                    let top = p(x0, y0) * (1.0 - ax) + p(x1, y0) * ax;
                    let bottom = p(x0, y1) * (1.0 - ax) + p(x1, y1) * ax;
                    out.push((top * (1.0 - ay) + bottom * ay).round() as u8);
                }
            }
        }
        out
    }

    /// A picture to lay on a canvas: its pixels, its size and its place.
    type Piece<'a> = (&'a [u8], (u32, u32), (u32, u32));

    /// Pictures laid on a canvas of `size`, each at its place, the rest black.
    fn canvas(size: (u32, u32), pieces: &[Piece<'_>]) -> Vec<u8> {
        let mut out = vec![0u8; (size.0 * size.1 * 4) as usize];
        for chunk in out.chunks_mut(4) {
            chunk[3] = 255;
        }
        for &(pixels, (w, h), (x, y)) in pieces {
            for row in 0..h {
                let from = (row * w * 4) as usize;
                let to = (((y + row) * size.0 + x) * 4) as usize;
                out[to..to + (w * 4) as usize]
                    .copy_from_slice(&pixels[from..from + (w * 4) as usize]);
            }
        }
        out
    }

    /// The reference picture (left) beside ours (right), both the same height.
    fn side_by_side(
        theirs: &[u8],
        their_size: (u32, u32),
        ours: &[u8],
        size: (u32, u32),
    ) -> (Vec<u8>, (u32, u32)) {
        let h = size.1;
        // the reference's ball fills its picture; ours is 1/1.12 of its square: the same size
        let ball = (f64::from(h) / 1.12) as u32;
        let their_w = (f64::from(their_size.0) * f64::from(ball) / f64::from(their_size.1)) as u32;
        let scaled = resize(theirs, their_size, (their_w, ball));
        let gap = 16;
        let left = their_w.max(size.0);
        let total = (left + gap + size.0, h);
        let mut sheet = canvas(
            total,
            &[
                (
                    &scaled,
                    (their_w, ball),
                    ((left - their_w) / 2, (h - ball) / 2),
                ),
                (ours, size, (left + gap, 0)),
            ],
        );
        // the reference on white, as it comes
        for y in 0..h {
            for x in 0..left {
                let i = ((y * total.0 + x) * 4) as usize;
                let inside = x >= (left - their_w) / 2
                    && x < (left - their_w) / 2 + their_w
                    && y >= (h - ball) / 2
                    && y < (h - ball) / 2 + ball;
                if !inside {
                    sheet[i..i + 3].copy_from_slice(&[255, 255, 255]);
                }
            }
        }
        (sheet, total)
    }

    /// Frames at half their size, three to a row.
    fn contact_sheet(frames: &[Vec<u8>], size: (u32, u32)) -> (Vec<u8>, (u32, u32)) {
        let small = (size.0 / 2, size.1 / 2);
        let gap = 6;
        let rows = frames.len().div_ceil(3) as u32;
        let total = (small.0 * 3 + gap * 2, small.1 * rows + gap * (rows - 1));
        let shrunk: Vec<Vec<u8>> = frames.iter().map(|f| resize(f, size, small)).collect();
        let pieces: Vec<Piece<'_>> = shrunk
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (col, row) = (i as u32 % 3, i as u32 / 3);
                (
                    f.as_slice(),
                    small,
                    (col * (small.0 + gap), row * (small.1 + gap)),
                )
            })
            .collect();
        let mut sheet = canvas(total, &pieces);
        // grey gaps between the frames
        for y in 0..total.1 {
            for x in 0..total.0 {
                let in_gap_x = (x % (small.0 + gap)) >= small.0;
                let in_gap_y = (y % (small.1 + gap)) >= small.1;
                if in_gap_x || in_gap_y {
                    let i = ((y * total.0 + x) * 4) as usize;
                    sheet[i..i + 3].copy_from_slice(&[70, 70, 70]);
                }
            }
        }
        (sheet, total)
    }

    fn device(gl: bool) -> (wgpu::Device, wgpu::Queue, String) {
        let backends = if gl {
            wgpu::Backends::GL
        } else {
            wgpu::Backends::VULKAN
        };
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .expect("an adapter");
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("xiu-demos shots"),
            // WebGL2's limits, as Xiu asks everywhere, with the adapter's own largest texture
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .expect("a device");
        (
            device,
            queue,
            format!("{:?} on {}", info.backend, info.name),
        )
    }

    /// A PNG as RGBA rows.
    fn read(path: &Path) -> (Vec<u8>, (u32, u32)) {
        let mut decoder = png::Decoder::new(std::io::BufReader::new(
            File::open(path).expect("the reference picture"),
        ));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().expect("a PNG");
        let mut buffer = vec![0; reader.output_buffer_size().expect("its size")];
        let info = reader.next_frame(&mut buffer).expect("its pixels");
        let (w, h) = (info.width, info.height);
        let bytes = &buffer[..info.buffer_size()];
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => bytes.to_vec(),
            png::ColorType::Rgb => bytes
                .chunks(3)
                .flat_map(|c| [c[0], c[1], c[2], 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => bytes
                .chunks(2)
                .flat_map(|c| [c[0], c[0], c[0], c[1]])
                .collect(),
            _ => bytes.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        };
        // over white, where it is transparent
        let rgba = rgba
            .chunks(4)
            .flat_map(|c| {
                let a = u32::from(c[3]);
                let over = |v: u8| ((u32::from(v) * a + 255 * (255 - a)) / 255) as u8;
                [over(c[0]), over(c[1]), over(c[2]), 255]
            })
            .collect();
        (rgba, (w, h))
    }

    fn write(path: &Path, (width, height): (u32, u32), rgba: &[u8]) {
        let file = BufWriter::new(File::create(path).expect("the picture's file"));
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header().expect("a PNG header");
        writer.write_image_data(rgba).expect("the picture");
        writer.finish().expect("the picture");
        println!("wrote {}", path.display());
    }
}
