//! Every shader runs on WebGL2: each is parsed and validated by naga, then written as GLSL ES 3.0
//! for a WebGL2 context the way wgpu's GL backend writes it (`Version::Embedded { version: 300,
//! is_webgl: true }`, the coordinate space adjusted, the point size forced, each binding given a
//! slot), for both of its entry points. A shader WebGL2 cannot run (a storage buffer in a fragment
//! shader, a feature GLSL ES 3.0 lacks, a derivative out of uniform control flow) fails here,
//! without a browser or a GPU.

use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn shaders() -> [(&'static str, &'static str); 3] {
    [
        ("lines.wgsl", xiu_demos::lines::SHADER),
        ("grid.wgsl", xiu_demos::ball_scheme::GRID_SHADER),
        ("ball.wgsl", xiu_demos::ball_scheme::BALL_SHADER),
    ]
}

fn glsl_es_300(name: &str, source: &str) -> Vec<String> {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    // what a WebGL2 device offers: no storage, no extra capabilities
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    let mut binding_map = glsl::BindingMap::default();
    let mut slot = 0u8;
    for (_, global) in module.global_variables.iter() {
        if let Some(binding) = global.binding {
            binding_map.insert(binding, slot);
            slot += 1;
        }
    }
    let options = glsl::Options {
        version: glsl::Version::Embedded {
            version: 300,
            is_webgl: true,
        },
        writer_flags: glsl::WriterFlags::ADJUST_COORDINATE_SPACE
            | glsl::WriterFlags::FORCE_POINT_SIZE,
        binding_map,
        zero_initialize_workgroup_memory: true,
    };
    let mut written = Vec::new();
    for (stage, entry) in [
        (naga::ShaderStage::Vertex, "vs"),
        (naga::ShaderStage::Fragment, "fs"),
    ] {
        let pipeline = glsl::PipelineOptions {
            shader_stage: stage,
            entry_point: entry.to_string(),
            multiview: None,
        };
        let mut out = String::new();
        let mut writer = glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .unwrap_or_else(|e| panic!("{name} {entry}: {e}"));
        writer
            .write()
            .unwrap_or_else(|e| panic!("{name} {entry}: {e}"));
        written.push(out);
    }
    written
}

#[test]
fn every_shader_is_written_as_glsl_es_3_for_webgl2() {
    for (name, source) in shaders() {
        let written = glsl_es_300(name, source);
        assert_eq!(written.len(), 2);
        for glsl in written {
            assert!(glsl.starts_with("#version 300 es"), "{name}: {glsl}");
            // uniforms only: WebGL2 has no storage buffers
            assert!(!glsl.contains("buffer "), "{name}");
        }
    }
}

#[test]
fn the_ball_reads_its_32_panels_from_a_uniform_block_small_enough_for_webgl2() {
    let [vs, fs] = glsl_es_300("ball.wgsl", xiu_demos::ball_scheme::BALL_SHADER)
        .try_into()
        .unwrap();
    assert!(fs.contains("uniform Ball_block"), "{fs}");
    assert!(fs.contains("[32]"), "{fs}");
    assert!(vs.contains("gl_VertexID"));
    // WebGL2's smallest uniform block is 16 KiB; the ball's is 720 bytes (0.1.1's 656, then the
    // light, the lamp, the quality's counts and weights)
    assert_eq!(xiu_demos::ball_scheme::BALL_FLOATS * 4, 720);
    const { assert!(xiu_demos::ball_scheme::BALL_FLOATS * 4 <= 16 * 1024) };
}

#[test]
fn the_ball_computes_its_skin_at_one_place_and_takes_no_derivatives() {
    // one copy of the surface's radius in the compiled code (FXC, under WebGL2 on Windows,
    // inlines every call), and no derivative anywhere, so the trace's loops may end per pixel
    let source = xiu_demos::ball_scheme::BALL_SHADER;
    let code: String = source
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    let calls = code.matches("skin(").count() - code.matches("fn skin(").count();
    assert_eq!(calls, 1, "skin( is called {calls} times");
    for d in ["dpdx", "dpdy", "fwidth"] {
        assert!(!code.contains(d), "{d}");
    }
    // and the loop's bound comes from the uniform, under a hard cap
    assert!(code.contains("ball.quality"));
    assert!(code.contains("const TURNS: i32 = 96;"));
    let [_, fs] = glsl_es_300("ball.wgsl", source).try_into().unwrap();
    assert!(!fs.contains("dFdx") && !fs.contains("fwidth"));
}

#[test]
fn the_grid_takes_its_lines_widths_from_derivatives() {
    let [_, fs] = glsl_es_300("grid.wgsl", xiu_demos::ball_scheme::GRID_SHADER)
        .try_into()
        .unwrap();
    assert!(fs.contains("fwidth"), "{fs}");
}

/// The ball shader's code without its comments.
fn ball_code() -> String {
    xiu_demos::ball_scheme::BALL_SHADER
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_balls_uniform_is_laid_out_in_the_shader_as_the_scene_packs_it() {
    let source = xiu_demos::ball_scheme::BALL_SHADER;
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(name), naga::TypeInner::Struct { members, span }) if name == "Ball" => {
                Some((members.clone(), *span))
            }
            _ => None,
        })
        .expect("struct Ball");
    let laid: Vec<(String, u32)> = members
        .iter()
        .map(|m| (m.name.clone().unwrap_or_default(), m.offset))
        .collect();
    // the order `Scene::ball_uniform` pushes them in, a vector (16 bytes) each, then the panels;
    // the scene's own test holds the light at float 36, the lamp at 40, the counts at 44, the
    // weights at 48 and the panels at 52
    let order = [
        "eye", "view", "centre", "quad", "axis_x", "axis_y", "axis_z", "seam", "shape", "light",
        "lamp", "quality", "blend",
    ];
    let mut want: Vec<(String, u32)> = order
        .iter()
        .enumerate()
        .map(|(i, n)| (n.to_string(), 16 * i as u32))
        .collect();
    want.push((
        "panels".to_string(),
        (xiu_demos::ball_scheme::BALL_PANELS_AT * 4) as u32,
    ));
    assert_eq!(laid, want);
    assert_eq!(xiu_demos::ball_scheme::BALL_PANELS_AT, 52);
    assert_eq!(span as usize, xiu_demos::ball_scheme::BALL_FLOATS * 4);
}

#[test]
fn the_shaders_trace_is_its_cpu_twins() {
    use xiu_demos::trace;
    let source = xiu_demos::ball_scheme::BALL_SHADER;
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let constant = |name: &str| -> f64 {
        let (_, c) = module
            .constants
            .iter()
            .find(|(_, c)| c.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("const {name}"));
        match module.global_expressions[c.init] {
            naga::Expression::Literal(naga::Literal::F32(v)) => f64::from(v),
            ref e => panic!("{name}: {e:?}"),
        }
    };
    let close = |name: &str, want: f64| {
        let got = constant(name);
        assert!(
            (got - want).abs() <= 1e-6 * want.abs().max(1.0),
            "{name}: the shader's {got}, the twin's {want}"
        );
    };
    close("LIFT", trace::LIFT);
    close("SHADOW_RAMP", trace::SHADOW_RAMP);
    close("IN_COS", trace::HORIZON[0].cos());
    close("IN_SIN", trace::HORIZON[0].sin());
    close("OUT_COS", trace::HORIZON[1].cos());
    close("OUT_SIN", trace::HORIZON[1].sin());
    // the phases the twin traces are all in the shader's loop, and its rules as the twin's
    let code = ball_code();
    for phase in [
        "phase = MARCH",
        "phase = SHADOW",
        "phase = HORIZON",
        "select(AT, HALVE, halvings > 0)",
    ] {
        assert!(code.contains(phase), "{phase}");
    }
    // the march's least step (trace::march: 1/(march - 8) of the way), the shadow ray's start and
    // the penumbra's width (trace::width)
    for rule in [
        "f32(max(march_n - 8, 1))",
        "LIFT + 0.5 * pixel",
        "max(at_t * theta, min(pixel, at_t / SHADOW_RAMP))",
    ] {
        assert!(code.contains(rule), "{rule}");
    }
    // the occlusion's strength comes from the twin through the uniform (blend.w = trace::K)
    assert!(code.contains("ball.blend.w"));
}
