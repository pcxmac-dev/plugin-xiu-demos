# plugin-xiu-demos

Background render schemes for Liminal Xiu, the terminal: what Xiu draws behind its text, one scheme at a time, chosen
in Xiu's shell. The user, 2026-12-03: "lets create a plugin called demos for the terminal, and they will be different
render schemes, that are selectable".

The schemes are Rust and WGSL, compiled into Xiu's executable (native and wasm32) as a Cargo dependency: no
JavaScript, nothing loaded at run time, the same scheme and the same pictures in a window and in a browser (WebGPU, or
WebGL2's limits wherever Xiu runs).

## The schemes

Two (0.3.0; the user, 2026-12-03: "then lets split the ball from mystify and have them as two schemes", "lets have the
ball as the first scheme"), each its own scene, made and drawn only while it is the one chosen:

**`ball`** (listed first, Xiu's default): behind the window an invisible cube whose front face is the window itself,
with a padded soccer ball bouncing about inside it, on black:

- **The ball** is real geometry, not a texture: a padded leather ball of the 1970 Telstar pattern, 12 black pentagons
  and 20 white hexagons. Each panel is pillowed, its crown on the outer sphere and its sides falling towards its seams;
  along every seam the surface dips into a narrow groove where the stitches are. So it is not perfectly round: its
  outline is gently scalloped where seams cross it (about 3% of its radius), and its normals, its shade and its
  highlights come from that shape. It is traced per pixel (the surface's radius for each direction, the same
  function the tests check on the CPU), anti-aliased at its edge, smooth and glossy under a clear coat, as the user's
  reference picture shows.
- **The light** (0.2.0; the user: "lets use a moving light source and use ray tracing to render the ball if
  possible"): one small light moving slowly inside the cube, never drawn, seen only in what it does to the ball. It
  drifts along a slow path, mostly in the cube's front half, and slips aside when the ball comes, never closer than
  1.25 of the ball's radius to its centre. From each pixel the ball is traced: a shadow ray to the light (soft, so the
  pillows shade the seams under a grazing light), the horizons across the seams (their occlusion), and one reflected
  ray in the clear coat (the light's highlight moving with it, its glow, the room). When frames run late the tracing
  is stepped down (fewer steps, the shadow and the occlusion faded to simpler ones over 0.75 s, never a pop), and back
  up when they are calm. No hardware ray tracing: WebGPU and WebGL2 have none, so the fragment shader traces.
- **Its flight**: a calm speed (0.42 window heights a second), perfectly elastic bounces off the six faces (the speed
  never changes), collisions at the padded shape's outer radius (the crowns: no part of it ever sinks into a face),
  and spin taken from each touch: the face's grip takes most of the slip at the contact point away, as a real ball's
  would.
- **The cube** is invisible. Each face is a grid of crossing lines about a quarter of the ball's diameter apart, dark
  at rest. A bounce lights the face it hit as a drop of water lights a pond (the user: "the brightness is equivalent to
  the shape a drop of water makes as it impacts"): a few concentric crests, bright rings with dark troughs between them,
  run out from the contact point, the first one leading, out to three or four ball diameters, fading with distance and
  time, gone after about 1.5 s. Only the grid's lines light up, in the theme's accent colour with a narrow glow; the
  space between them stays dark, and nothing is lit at the contact point itself (no bright cross through the ball's
  centre). Several bounces' waves can overlap.
- **Under the text**: while Xiu's text is shown over the scheme the ball and the cube's ripples are dimmed to 0.4, so
  the text stays easy to read; with the text hidden (as Xiu starts) they are drawn at full brightness
  (`xiu_demos::set_text_shown`).
- The ball's radius (to its crowns) is 7.5% of the window's shorter side; the cube is one window height deep.

**`mystify`**: Mystify's moving lines across the window and nothing else, as Xiu drew them itself from 0.22.0 to 0.22.3
(moved here unchanged: the same seed gives the same lines, a test compares them with the old code's). They bounce off
all four edges of the surface at any size and scale, and are kept dim (a capped brightness and alpha) whether the text
is shown or not.

Pictures, drawn off-screen by `examples/shots.rs`: each scheme as Xiu's host runs it, a switch from each to the other
(drawing exactly what the other draws alone), Mystify's lines every 1.5 s; the ball close up from three sides beside
the reference, the ball under eight places of the light, the quality's levels and their differences, the ball's scene
every second for 12 s, the light's path, the waves on the back wall, the floor and a side wall 0 to 1.5 s after a
bounce, and the scene at rest.

## In Xiu

Xiu adds the schemes to its registry (`Registry::new().with(xiu_demos::register)`: `ball`, then `mystify`; the first is
the default); its shell lists and switches them for the session:

```
scheme             the scheme drawn now
scheme list        the schemes this Xiu has, the one drawn marked, the default said
scheme set NAME    draw NAME from now on (this session only): scheme set ball, scheme set mystify
```

Xiu tells the schemes whether its text (its terminal overlay) is shown: its painter calls
`xiu_demos::set_text_shown(shown)` before every frame (Xiu 0.22.6 on); until it does, the text counts as hidden, as
Xiu starts. (xiu-scheme's interface at 7519b3e has no word for it: DESIGN.md.)

When Xiu knows the display's refresh, it says so with `xiu_demos::set_refresh(Some(seconds))` (0.2.0 on; Xiu 0.22.8
calls it natively with the monitor's refresh rate, and leaves it unsaid in a browser, which has no way to tell it): the
ball's quality then judges late frames against it. Without it, frames over budget from the very first are told apart
by a guess (no display slower than 50 Hz), and a 144 Hz display drawn at 72 frames a second is not seen as late.

## The interface

A scheme implements `xiu_scheme::Scheme`, from the `xiu-scheme` crate of liminal-xiu (`xiu/crates/xiu-scheme`):

- `name`, `description`;
- `init` with the device, the queue and the target's format (and the theme's colours);
- `resize` to the surface's pixels and scale;
- `update(dt)`, its state a function of its seed and the steps it was given (`xiu_scheme::Rng`, splitmix64);
- `prepare` (its buffers written before the frame's pass) and `draw`, in Xiu's first pass, before the text;
- `event`, for later (none answers yet).

The `wgpu` this crate draws with must be the very version xiu-scheme's trait names (30.0 now): Cargo then builds one
copy of it, and a scheme's `RenderPass` is the one Xiu's host hands it. A different version would be a second crate
whose types do not match, and the build would stop. So the two are raised together (DESIGN.md).

Making a scheme on the GPU is checked: its pipelines are made inside wgpu error scopes, and if the GPU refuses them (a
shader the driver will not take) the scheme draws nothing, rather than ending Xiu.

Xiu's `xiu_scheme::Host` runs the chosen scheme: its clock catches the scheme up to a snapshot's time, then moves it
on by no more than 0.1 s a frame, so a hidden window, a background tab or the animation turned off pauses the scene.
How the two repositories depend on each other, and what changes in both when the interface does, is
[DESIGN.md](DESIGN.md).

## Build and test

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --target wasm32-unknown-unknown --locked -- -D warnings
cargo test --workspace --locked
```

The tests need no GPU and open no window: the registry (the ball first, then mystify), each scheme's own numbers (the
ball's a fork of its own, Mystify's the seed's first), Mystify's scheme drawing exactly Mystify's lines to every edge at
any size and scale and the same under the text, the ball's quality hearing the host's refresh, the ball's shape (the crowns on the outer sphere, the seams lower, the
outline not a circle), the flight (a million steps in the box, the energy kept, the spin from the touch, collisions at
the outer radius), the panels (32 centres, 90 seams, their angles), the waves (crests running outward, dark troughs,
nothing at the contact point, gone within their life), the grid, nothing drawn at rest, the dimming under the text, a
GPU failure dropping the scheme, the generator, Mystify against the old code's numbers, the light (never in the
ball, inside the box, slow and smooth, the same at any frame length, lighting the ball from every side), the trace's
CPU twin (rays landing on the shape, fewer steps landing in the same place, shadows across the seams, the occlusion
agreeing with 0.1.1's shade), the quality's controller (steady frames kept, late frames stepping down one level at a
time and as far as it takes, frames slow from the first or for long still late, a useless descent undone, a 30 Hz
display costing one descent, fades never jumping), and each shader parsed, validated and written as GLSL ES 3.0 for
WebGL2 (the ball's surface computed at one place in it, no derivatives, its uniform laid out as the scene packs it,
its trace's constants the CPU twin's).

The pictures, and the scheme's cost at 3840x2160 (drawn off-screen with no window and nothing listening; Vulkan, or
OpenGL with `LIMINAL_XIU_BACKEND=gl`):

```
cargo run --release --example shots -- OUT_DIR [--reference PNG]
cargo run --release --example shots -- --bench [FRAMES] [--size WxH] [--scheme NAME] [--quality N] [--worst]
cargo run --release --example shots -- --make [WGSL BYTES]
```

On an RTX 5090 Laptop GPU, 600 frames at 3840x2160 with Vulkan cost, more than frames that only clear: `ball` about
0.27 ms (0.351 ms against 0.077 ms; 0.2.0's ball and lines together 0.29 ms), 0.39 ms with the ball at its largest;
`mystify` about 0.05 ms (0.115 against 0.068). With OpenGL 0.2.0's two together cost about 1.0 ms more (1.14 ms against
0.14 ms). Making the ball's pipeline takes about 3 ms.

## Licence

0BSD: [LICENSE](LICENSE), and what that means for this repository and its dependencies in [LICENSE.md](LICENSE.md).
