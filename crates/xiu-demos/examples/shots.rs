//! Pictures of the `ball` and `mystify` schemes drawn off-screen, with no window and nothing
//! listening: each scheme drawn on a texture (Vulkan, else OpenGL, on a device made with WebGL2's
//! limits as Xiu makes its own), read back and written as PNGs.
//!
//!     cargo run --release --example shots -- OUT_DIR [--reference PNG]
//!
//! Writes, first the two schemes as Xiu's host runs them (0.3.0):
//! - scheme-ball.png and scheme-mystify.png: 1280x720 at 6 s, each scheme alone, chosen by name
//!   from the registry (the ball first, the default);
//! - switch-to-mystify.png and switch-to-ball.png: a host that ran one scheme for 6 s, switched to
//!   the other and drew it for 1 s, each beside the other scheme drawn fresh for 1 s (the two
//!   halves the same: nothing of the scheme before is left; the differences printed);
//! - mystify-t<ms>ms.png and mystify-sheet.png: the `mystify` scheme every 1.5 s from 0 to 7.5 s;
//!
//! then the `ball` scheme:
//! - ball-closeup-0.png, -1 and -2: the ball alone, about 500 px across, from three sides (a
//!   hexagon, a pentagon and a corner where three panels meet turned to the camera), at full
//!   brightness, the light pinned above left in front (where 0.1.1's key light was);
//!   ball-closeup-0-dimmed.png, the first as it is drawn under the shell's text;
//! - reference-compare.png (with `--reference`): that picture beside the first close-up;
//! - light-sheet.png: the first close-up under eight places of the light (0.2.0);
//! - ladder.png: the first close-up at quality L0 to L2 and their differences from L0 times 8,
//!   the differences in numbers printed (and the same for a 1280x720 frame);
//! - motion-t<s>.png and motion-sheet.png: 1280x720 every second from 0 to 11 s, the light and
//!   the ball moving; motion-dimmed.png, the frame at 6 s under the shell's text;
//! - light-path.png: the light's and the ball's paths over two minutes, from the front and from
//!   above (the closest they came printed);
//! - impact-back-t<ms>.png, impact-floor-t<ms>.png and impact-side-t<ms>.png: 1280x720, the waves
//!   on the back wall, the floor and a side wall 0, 100, 300, 600, 1000 and 1500 ms after the
//!   ball hits it; impact-sheet.png, the back wall's six in one picture;
//! - rest.png: a moment with no bounce for longer than a ripple lasts, the cube invisible.
//!
//! LIMINAL_XIU_BACKEND=gl draws with OpenGL.
//!
//!     cargo run --release --example shots -- --bench [FRAMES] [--size WxH] [--scheme NAME] [--quality N] [--worst]
//!
//! Draws nothing to keep: a scheme's cost at 3840x2160 (or WxH), FRAMES frames (600 unless
//! given: ten seconds of the scene at 60 a second) each waited for, against as many frames that
//! only clear; `ball` unless `--scheme` names another; for the ball, at a pinned quality level
//! with `--quality`, and with `--worst` the ball pinned at its largest (touching the window in the
//! middle) and the light grazing it from the side.
//!
//!     cargo run --release --example shots -- --make [WGSL BYTES]
//!
//! Times making the ball's pipeline (its shader compiled), five times: the crate's own, or the
//! WGSL file given with a uniform of BYTES bytes (0.1.1's shader, to compare).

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
    use xiu_demos::ball_scheme::Scene;
    use xiu_demos::math::{Quat, V3, cross, dot, length, normalize};
    use xiu_demos::mystify_scheme;
    use xiu_demos::ripple;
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
    /// How long the scene is searched for a lone hit on each face, seconds.
    const SEARCH: f64 = 600.0;

    pub fn run() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let flag = |name: &str| args.iter().position(|a| a == name);
        let value = |name: &str| flag(name).and_then(|i| args.get(i + 1)).cloned();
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
                .filter(|a| !a.starts_with("--"))
                .map_or(600, |f| f.parse().expect("a number of frames"));
            let size = value("--size").map_or((3840, 2160), |s| {
                let (w, h) = s.split_once('x').expect("WxH");
                (w.parse().expect("a width"), h.parse().expect("a height"))
            });
            let level = value("--quality").map(|q| q.parse().expect("a level"));
            let scheme = value("--scheme").unwrap_or_else(|| xiu_demos::ball_scheme::NAME.into());
            bench(
                &gpu,
                frames,
                size,
                &scheme,
                level,
                flag("--worst").is_some(),
            );
            return;
        }
        if args.first().is_some_and(|a| a == "--make") {
            match (args.get(1), args.get(2)) {
                (Some(path), Some(bytes)) => {
                    let source = std::fs::read_to_string(path).expect("the WGSL file");
                    make_times(&gpu, &source, bytes.parse().expect("a size in bytes"), path);
                }
                _ => make_times(
                    &gpu,
                    xiu_demos::ball_scheme::BALL_SHADER,
                    (xiu_demos::ball_scheme::BALL_FLOATS * 4) as u64,
                    "ball.wgsl (0.2.0)",
                ),
            }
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

        // the two schemes as the host runs them, and a switch from each to the other
        schemes(&gpu, &out);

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
        if let (Some(reference), Some((ours, size))) = (reference, first.as_ref()) {
            let (theirs, their_size) = read(&reference);
            let (sheet, sheet_size) = side_by_side(&theirs, their_size, ours, *size);
            write(&out.join("reference-compare.png"), sheet_size, &sheet);
        }

        // the first close-up under eight places of the light
        let toward = sides()[0].1;
        let mut lit = Vec::new();
        for (label, way) in LIGHT_PLACES {
            let (pixels, size) = closeup_lit(&gpu, toward, normalize(way), None);
            println!("light-sheet: {label}");
            lit.push((pixels, size));
        }
        let size = lit[0].1;
        let frames: Vec<Vec<u8>> = lit.into_iter().map(|(p, _)| p).collect();
        let (sheet, sheet_size) = grid_sheet(&frames, size, 4, 2);
        write(&out.join("light-sheet.png"), sheet_size, &sheet);

        // the quality's ladder: L0 to L2 and the differences from L0, times 8
        let mut rungs = Vec::new();
        for level in 0..xiu_demos::quality::LEVELS.len() {
            let (pixels, size) = closeup_lit(&gpu, toward, normalize(KEY), Some(level));
            rungs.push((pixels, size));
        }
        let size = rungs[0].1;
        let mut ladder: Vec<Vec<u8>> = rungs.iter().map(|(p, _)| p.clone()).collect();
        for level in 1..rungs.len() {
            let (mean, p999, most) = differ(&rungs[level - 1].0, &rungs[level].0);
            println!(
                "ladder close-up L{} to L{level}: mean {mean:.3}/255, 99.9% under {p999}/255, most {most}/255",
                level - 1
            );
            let (mean, p999, most) = differ(&rungs[0].0, &rungs[level].0);
            println!(
                "ladder close-up L0 to L{level}: mean {mean:.3}/255, 99.9% under {p999}/255, most {most}/255"
            );
        }
        ladder.push(vec![0; ladder[0].len()]);
        for level in 1..rungs.len() {
            ladder.push(difference(&rungs[0].0, &rungs[level].0, 8));
        }
        let (sheet, sheet_size) = grid_sheet(&ladder, size, 4, 2);
        write(&out.join("ladder.png"), sheet_size, &sheet);
        let viewport = Viewport {
            size: SIZE,
            scale: 1.0,
        };
        let frames: Vec<Vec<u8>> = (0..xiu_demos::quality::LEVELS.len())
            .map(|level| {
                let mut scene = scene_at(&gpu, viewport, 6.0);
                scene.set_quality(Some(level));
                shoot(&gpu, &mut scene, viewport)
            })
            .collect();
        for level in 1..frames.len() {
            let (mean, p999, most) = differ(&frames[level - 1], &frames[level]);
            println!(
                "ladder 1280x720 at 6 s L{} to L{level}: mean {mean:.4}/255, 99.9% under {p999}/255, most {most}/255",
                level - 1
            );
        }

        // the light and the ball moving: every second from 0 to 11 s
        let mut moving = Vec::new();
        for s in 0..12u32 {
            let mut scene = scene_at(&gpu, viewport, f64::from(s));
            let pixels = shoot(&gpu, &mut scene, viewport);
            write(&out.join(format!("motion-t{s}.png")), SIZE, &pixels);
            let at = scene.light().place().unwrap();
            let b = scene.ball().unwrap().centre;
            println!(
                "motion-t{s}: light at ({:.3}, {:.3}, {:.3}), ball at ({:.3}, {:.3}, {:.3}), {} ripple(s)",
                at[0],
                at[1],
                at[2],
                b[0],
                b[1],
                b[2],
                scene.ripples().len()
            );
            moving.push(pixels);
        }
        let (sheet, sheet_size) = contact_sheet(&moving, SIZE);
        write(&out.join("motion-sheet.png"), sheet_size, &sheet);
        xiu_demos::set_text_shown(true);
        let mut scene = scene_at(&gpu, viewport, 6.0);
        let pixels = shoot(&gpu, &mut scene, viewport);
        write(&out.join("motion-dimmed.png"), SIZE, &pixels);
        xiu_demos::set_text_shown(false);

        // the light's and the ball's paths
        light_path(&out);

        // the waves after a bounce on the back wall, the floor and a side wall
        let viewport = Viewport {
            size: SIZE,
            scale: 1.0,
        };
        let hits = hits(viewport, SEARCH);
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
                println!("no lone hit on the {label} in {SEARCH} s");
                continue;
            };
            println!("impact-{label}: {face:?} hit at {born:.3} s");
            let mut frames = Vec::new();
            for ms in TIMES_MS {
                let t = born + f64::from(ms) / 1000.0;
                let mut scene = scene_at(&gpu, viewport, t);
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
        let mut scene = scene_at(&gpu, viewport, t);
        assert!(scene.ripples().is_empty(), "nothing showing at {t}");
        let pixels = shoot(&gpu, &mut scene, viewport);
        write(&out.join("rest.png"), SIZE, &pixels);
        println!("rest: at {t:.3} s");
    }

    fn registry() -> Registry {
        Registry::new().with(xiu_demos::register)
    }

    /// Frames of `host` at 60 a second from `from` to `to` seconds (`to` itself the last), each
    /// readied and drawn as Xiu does.
    fn run_host(gpu: &Gpu<'_>, host: &mut Host, viewport: Viewport, from: f64, to: f64) {
        let texture = target(gpu, viewport.size, false);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let frames = ((to - from) * 60.0).round() as u32;
        for n in 0..=frames {
            let t = if n == frames {
                to
            } else {
                from + f64::from(n) / 60.0
            };
            host.frame(gpu, viewport, Some(t));
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            {
                let mut pass = begin(&mut encoder, &view);
                host.draw(&mut pass);
            }
            gpu.queue.submit([encoder.finish()]);
        }
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the frames drawn");
    }

    /// The host's last frame as RGBA rows (drawn again: the frame readied last).
    fn shoot_host(gpu: &Gpu<'_>, host: &Host, viewport: Viewport) -> Vec<u8> {
        read_back(gpu, viewport, |pass| host.draw(pass))
    }

    /// The two schemes as Xiu's host runs them, chosen by name: each alone at 6 s, then a switch
    /// from each to the other, beside the other drawn fresh for as long.
    fn schemes(gpu: &Gpu<'_>, out: &Path) {
        let viewport = Viewport {
            size: SIZE,
            scale: 1.0,
        };
        let names: Vec<&str> = registry().names().iter().map(|(n, _)| *n).collect();
        println!("schemes, the default first: {names:?}");
        for name in &names {
            let mut host = Host::new(gpu, registry(), SEED, THEME);
            assert!(host.select(gpu, name));
            host.frame(gpu, viewport, Some(6.0));
            let pixels = shoot_host(gpu, &host, viewport);
            write(&out.join(format!("scheme-{name}.png")), SIZE, &pixels);
        }
        for (from, to) in [("ball", "mystify"), ("mystify", "ball")] {
            // the host as Xiu has it: `from` drawn for 6 s, then `scheme set to`, drawn for 1 s
            let mut host = Host::new(gpu, registry(), SEED, THEME);
            assert!(host.select(gpu, from));
            run_host(gpu, &mut host, viewport, 0.0, 6.0);
            assert!(host.select(gpu, to));
            assert_eq!(host.current(), Some(to));
            run_host(gpu, &mut host, viewport, 6.0 + 1.0 / 60.0, 7.0);
            let switched = shoot_host(gpu, &host, viewport);
            // `to` alone, chosen at the first frame and drawn for the same second
            let mut fresh = Host::new(gpu, registry(), SEED, THEME);
            assert!(fresh.select(gpu, to));
            run_host(gpu, &mut fresh, viewport, 0.0, 1.0);
            let alone = shoot_host(gpu, &fresh, viewport);
            let (mean, p999, most) = differ(&switched, &alone);
            println!(
                "switch-to-{to}: {from} for 6 s then {to} for 1 s, against {to} alone for 1 s: \
                 mean {mean:.4}/255, 99.9% under {p999}/255, most {most}/255"
            );
            let pieces = [
                (switched.as_slice(), SIZE, (0, 0)),
                (alone.as_slice(), SIZE, (SIZE.0 + 8, 0)),
            ];
            let total = (SIZE.0 * 2 + 8, SIZE.1);
            write(
                &out.join(format!("switch-to-{to}.png")),
                total,
                &canvas(total, &pieces),
            );
        }
        // the mystify scheme every 1.5 s
        let mut frames = Vec::new();
        for k in 0..6u32 {
            let t = f64::from(k) * 1.5;
            let mut scene = mystify_scheme::Scene::new(SEED);
            scene.init(gpu, &THEME);
            scene.resize(viewport);
            scene.update(t);
            scene.prepare(gpu);
            assert!(scene.ready(), "the scheme was made on this GPU");
            let pixels = read_back(gpu, viewport, |pass| scene.draw(pass));
            write(
                &out.join(format!("mystify-t{}ms.png", k * 1500)),
                SIZE,
                &pixels,
            );
            frames.push(pixels);
        }
        let (sheet, sheet_size) = contact_sheet(&frames, SIZE);
        write(&out.join("mystify-sheet.png"), sheet_size, &sheet);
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

    /// Where the light is put for the close-ups, from the ball's centre: above left in front,
    /// where 0.1.1's key light was.
    const KEY: V3 = [-0.45, 0.6, -0.68];

    /// The light's eight places for the light sheet, as ways from the ball's centre.
    const LIGHT_PLACES: [(&str, V3); 8] = [
        ("front left, high", [-0.45, 0.6, -0.68]),
        ("front right", [0.7, 0.1, -0.7]),
        ("above", [0.0, 1.0, -0.15]),
        ("below", [0.1, -1.0, -0.2]),
        ("left, grazing", [-1.0, 0.05, 0.08]),
        ("right, grazing", [1.0, -0.1, 0.1]),
        ("behind left", [-0.5, 0.3, 0.8]),
        ("straight behind", [0.0, 0.1, 1.0]),
    ];

    /// How far the close-ups' light is from the ball's centre, window heights (where it gives
    /// 0.1.1's key light's strength).
    const LIGHT_DISTANCE: f64 = 0.6;

    /// The ball alone at the window, `toward` (in its frame) turned to the camera and tilted a
    /// little, drawn about 500 px across and cut out square, lit from above left in front.
    fn closeup(gpu: &Gpu<'_>, toward: V3) -> (Vec<u8>, (u32, u32)) {
        closeup_lit(gpu, toward, normalize(KEY), None)
    }

    /// The close-up with the light the way `light` from the ball's centre (pinned, at
    /// [`LIGHT_DISTANCE`]), at a quality level or adaptive (at full quality: one step).
    fn closeup_lit(
        gpu: &Gpu<'_>,
        toward: V3,
        light: V3,
        level: Option<usize>,
    ) -> (Vec<u8>, (u32, u32)) {
        let side = 3560;
        let viewport = Viewport {
            size: (side, side),
            scale: 4.0,
        };
        let mut scene = Scene::new(SEED);
        scene.init(gpu, &THEME);
        scene.resize(viewport);
        let r = scene.ball().unwrap().radius;
        let ball = scene.ball_mut().unwrap();
        // just off the window, still: no bounce, so no ripple in front of it
        ball.centre = [0.0, 0.0, r + 1e-3];
        ball.velocity = [0.0; 3];
        let face_on = turning(normalize(toward), [0.0, 0.0, -1.0]);
        let tilt = Quat::about([1.0, 0.0, 0.0], -0.3).then(Quat::about([0.0, 0.0, 1.0], 0.35));
        ball.turn = face_on.then(tilt).normalized();
        let c = ball.centre;
        scene.pin_light(Some([
            c[0] + light[0] * LIGHT_DISTANCE,
            c[1] + light[1] * LIGHT_DISTANCE,
            c[2] + light[2] * LIGHT_DISTANCE,
        ]));
        scene.set_quality(level);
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
    fn scene_at(gpu: &Gpu<'_>, viewport: Viewport, t: f64) -> Scene {
        let mut scene = Scene::new(SEED);
        scene.init(gpu, &THEME);
        scene.resize(viewport);
        scene.update(t);
        scene
    }

    /// A scheme's cost at `size` (3840x2160: scale 2), the one called `name` run by xiu-scheme's
    /// host as Xiu runs it: `frames` frames of it, each submitted and waited for (its update and
    /// buffers on the CPU, then the pass), against as many frames whose pass only clears. The
    /// frames step at 60 a second, so the ball moves, hits and ripples as it does on a screen.
    /// With `level`, the ball's quality pinned; with `worst`, the ball's scene driven by itself (as
    /// the host does: resize, update, prepare, draw), the ball pinned at its largest in the middle
    /// of the window and the light grazing it from the side.
    fn bench(
        gpu: &Gpu<'_>,
        frames: u32,
        size: (u32, u32),
        name: &str,
        level: Option<usize>,
        worst: bool,
    ) {
        let viewport = Viewport {
            size,
            scale: f64::from(size.1) / 1080.0,
        };
        let texture = target(gpu, viewport.size, false);
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut host = Host::new(gpu, registry(), SEED, THEME);
        assert!(host.select(gpu, name), "no scheme called {name}");
        let mut scene = Scene::new(SEED);
        scene.init(gpu, &THEME);
        scene.resize(viewport);
        scene.set_quality(level);
        let own = level.is_some() || worst;
        assert!(
            !own || name == xiu_demos::ball_scheme::NAME,
            "--quality and --worst are the ball's"
        );
        let mut frame = |scheme: bool, n: u32| {
            if scheme && own {
                scene.update(if n == 0 { 0.0 } else { 1.0 / 60.0 });
                if worst {
                    let r = scene.ball().unwrap().radius;
                    let ball = scene.ball_mut().unwrap();
                    ball.centre = [0.0, 0.0, r];
                    ball.velocity = [0.0; 3];
                    scene.pin_light(Some([-1.3 * r, 0.0, r * 1.15]));
                }
                scene.prepare(gpu);
            } else if scheme {
                host.frame(gpu, viewport, Some(f64::from(n) / 60.0));
            }
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
            {
                let mut pass = begin(&mut encoder, &target);
                if scheme && own {
                    scene.draw(&mut pass);
                } else if scheme {
                    host.draw(&mut pass);
                }
            }
            gpu.queue.submit([encoder.finish()]);
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("the frame drawn");
        };
        for (label, scheme) in [("clear only", false), (name, true)] {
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
            let quality = match (level, worst) {
                _ if !scheme || name != xiu_demos::ball_scheme::NAME => String::new(),
                (Some(l), w) => format!(" (L{l}{})", if w { ", worst" } else { "" }),
                (None, true) => " (adaptive, worst)".to_string(),
                (None, false) => " (adaptive)".to_string(),
            };
            println!(
                "{label:>10}{quality}: {frames} frames at {}x{}: mean {mean:.3} ms, median {median:.3} \
                 ms, 95th {p95:.3} ms, most {most:.3} ms",
                size.0, size.1
            );
        }
    }

    /// Making the ball's pipeline from `source` (a uniform of `bytes`), five times, timed: the
    /// shader compiled by the driver (the first frame waits for it).
    fn make_times(gpu: &Gpu<'_>, source: &str, bytes: u64, label: &str) {
        for k in 0..5 {
            let start = std::time::Instant::now();
            let module = gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("timed ball"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            let layout = gpu
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: None,
                    entries: &[wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: wgpu::BufferSize::new(bytes),
                        },
                        count: None,
                    }],
                });
            let pipeline_layout =
                gpu.device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&layout)],
                        immediate_size: 0,
                    });
            let _pipeline = gpu
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("timed ball"),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: FORMAT,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                });
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("made");
            println!(
                "making {label}'s pipeline, time {}: {:.1} ms",
                k + 1,
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    /// The light's and the ball's paths over two minutes at 60 Hz (1280x720), from the front
    /// (x, y) and from above (x, z), side by side: the light yellow, the ball's centre blue, the
    /// box grey; the closest they came printed.
    fn light_path(out: &Path) {
        let viewport = Viewport {
            size: SIZE,
            scale: 1.0,
        };
        let mut scene = Scene::new(SEED);
        scene.resize(viewport);
        let space = *scene.space();
        let (lo, hi) = (space.min(), space.max());
        let panel = 600u32;
        let gap = 20u32;
        let size = (panel * 2 + gap, panel);
        let mut px = vec![0u8; (size.0 * size.1 * 4) as usize];
        for c in px.chunks_mut(4) {
            c.copy_from_slice(&[16, 16, 16, 255]);
        }
        let span = (hi[0] - lo[0]).max(1.0) * 1.05;
        let mut plot = |x: f64, y: f64, which: u32, colour: [u8; 3]| {
            let fx = (x / span + 0.5) * f64::from(panel);
            let fy = (0.5 - y / span) * f64::from(panel);
            if fx < 0.0 || fy < 0.0 || fx >= f64::from(panel) || fy >= f64::from(panel) {
                return;
            }
            let (ix, iy) = (fx as u32 + which * (panel + gap), fy as u32);
            let i = ((iy * size.0 + ix) * 4) as usize;
            px[i..i + 3].copy_from_slice(&colour);
        };
        // the box's outline in each view: front (x, y), above (x, z from the window)
        for k in 0..2000 {
            let s = f64::from(k) / 2000.0;
            let x = lo[0] + (hi[0] - lo[0]) * s;
            for (a, b) in [(x, lo[1]), (x, hi[1])] {
                plot(a, b, 0, [90, 90, 90]);
            }
            for (a, b) in [(x, 0.5 - lo[2]), (x, 0.5 - hi[2])] {
                plot(a, b, 1, [90, 90, 90]);
            }
            let y = lo[1] + (hi[1] - lo[1]) * s;
            plot(lo[0], y, 0, [90, 90, 90]);
            plot(hi[0], y, 0, [90, 90, 90]);
            let z = lo[2] + (hi[2] - lo[2]) * s;
            plot(lo[0], 0.5 - z, 1, [90, 90, 90]);
            plot(hi[0], 0.5 - z, 1, [90, 90, 90]);
        }
        let mut closest = f64::MAX;
        let r = scene.ball().unwrap().radius;
        for _ in 0..(120 * 60) {
            scene.update(1.0 / 60.0);
            let l = scene.light().place().unwrap();
            let b = scene.ball().unwrap().centre;
            closest = closest.min(length([l[0] - b[0], l[1] - b[1], l[2] - b[2]]) / r);
            plot(b[0], b[1], 0, [80, 150, 255]);
            plot(b[0], 0.5 - b[2], 1, [80, 150, 255]);
            plot(l[0], l[1], 0, [255, 220, 90]);
            plot(l[0], 0.5 - l[2], 1, [255, 220, 90]);
        }
        println!(
            "light-path: over two minutes the light came within {closest:.3} outer radii of the ball's centre (never under {})",
            xiu_demos::light::NEAREST
        );
        write(&out.join("light-path.png"), size, &px);
    }

    /// Mean, 99.9th percentile and largest difference of two pictures' colour channels, /255.
    fn differ(a: &[u8], b: &[u8]) -> (f64, u8, u8) {
        let mut d: Vec<u8> = a
            .chunks(4)
            .zip(b.chunks(4))
            .flat_map(|(p, q)| (0..3).map(move |c| p[c].abs_diff(q[c])))
            .collect();
        let mean = d.iter().map(|&x| f64::from(x)).sum::<f64>() / d.len() as f64;
        d.sort_unstable();
        let p999 = d[((d.len() - 1) as f64 * 0.999) as usize];
        (mean, p999, *d.last().unwrap_or(&0))
    }

    /// The difference of two pictures times `gain`, as a picture.
    fn difference(a: &[u8], b: &[u8], gain: u32) -> Vec<u8> {
        a.chunks(4)
            .zip(b.chunks(4))
            .flat_map(|(p, q)| {
                let d = |c: usize| (u32::from(p[c].abs_diff(q[c])) * gain).min(255) as u8;
                [d(0), d(1), d(2), 255]
            })
            .collect()
    }

    /// Pictures of one size laid `columns` to a row, `rows` rows, at their own size.
    fn grid_sheet(
        frames: &[Vec<u8>],
        size: (u32, u32),
        columns: u32,
        rows: u32,
    ) -> (Vec<u8>, (u32, u32)) {
        let gap = 8;
        let total = (
            size.0 * columns + gap * (columns - 1),
            size.1 * rows + gap * (rows - 1),
        );
        let pieces: Vec<Piece<'_>> = frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let (col, row) = (i as u32 % columns, i as u32 / columns);
                (
                    f.as_slice(),
                    size,
                    (col * (size.0 + gap), row * (size.1 + gap)),
                )
            })
            .collect();
        (canvas(total, &pieces), total)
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
        scene.prepare(gpu);
        assert!(scene.ready(), "the scheme was made on this GPU");
        read_back(gpu, viewport, |pass| scene.draw(pass))
    }

    /// What `draw` draws in a pass cleared to black on `viewport`, as RGBA rows.
    fn read_back(
        gpu: &Gpu<'_>,
        viewport: Viewport,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) -> Vec<u8> {
        let (width, height) = viewport.size;
        let texture = target(gpu, viewport.size, true);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = begin(&mut encoder, &view);
            draw(&mut pass);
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
