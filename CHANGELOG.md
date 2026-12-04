# Changelog

## 0.3.0 (2026-12-03)

Two schemes (the user, 2026-12-03: "then lets split the ball from mystify and have them as two schemes", "lets have the
ball as the first scheme"). Still against liminal-xiu's `xiu/crates/xiu-scheme` at 7519b3e8 (the interface unchanged:
liminal-xiu needs only the new `rev`). No new dependency.

- **`ball`, first and the default** (`ball_scheme.rs`, was `scene.rs`): the ball, its light, the invisible cube and its
  ripples, on black, as 0.2.0 drew them; the 0.4 dimming under Xiu's text, the quality controller and the host's
  refresh (`set_refresh`) as they were. Its numbers are its own: `ball_scheme::numbers(seed)`, a fork of the seed's
  stream, from which the ball's start and then the light's phases are forked (0.2.0 forked them after Mystify's, so a
  seed's ball now starts elsewhere; the light test adds seed 52, the one of 1 to 120 that brings the light closest to
  the ball, 1.63 radii, as seed 14 did before).
- **`mystify`, second** (`mystify_scheme.rs`): Mystify's lines alone, as Xiu drew them from 0.22.0 to 0.22.3 (the
  seed's first numbers), one pipeline and one buffer, the same whether the text is shown or not.
- **Nothing of the other's cost**: each scheme makes, writes and draws only its own parts (no ball shader under
  `mystify`, no line updates under `ball`), and the host drops the one before at a switch. What both draw with is
  `gpu.rs` (`OnGpu`: parts made inside error scopes and dropped if the GPU refuses them; `Growing`; `uniform`;
  `pipeline`). `Scene::set_mystify` is gone.
- **Tests**: 105 in all with the six WebGL2 ones (0.2.0: 97): the registry's order and each entry's scheme, the ball's
  own numbers (none of them one of Mystify's), its quality hearing the host's refresh, Mystify's scheme drawing exactly
  Mystify's lines, to every edge at any size, scale and after resizes, the same under the text, its lines' width at
  each scale, the error scopes' late answers (now `gpu.rs`'s).
- **`examples/shots.rs`**: `scheme-ball.png` and `scheme-mystify.png` drawn through xiu-scheme's host, chosen by name;
  `switch-to-mystify.png` and `switch-to-ball.png`, a host switched after 6 s beside the other scheme alone (no pixel
  differs); Mystify every 1.5 s; the lone hits searched for ten minutes (the ball's new start has no lone floor hit in
  the first four); `--bench --scheme NAME`. On the RTX 5090 Laptop GPU at 3840x2160 with Vulkan, more than a clear:
  `ball` 0.27 ms, `mystify` 0.05 ms.
- **`set_refresh`'s doc** (the review): the host names the monitor's rate natively; liminal-xiu 0.22.8's page leaves it
  `None`, as the README says (it said the browser's shortest frame interval, which no host measures).

## 0.2.0 (2026-12-03)

The ball under a moving light, traced per pixel (the user, 2026-12-03: "also to the soccer ball, lets use a moving
light source and use ray tracing to render the ball if possible"). Still against liminal-xiu's `xiu/crates/xiu-scheme`
at 7519b3e8 (the interface unchanged: liminal-xiu needs only the new `rev`). No new dependency.

- **One light, moving** (`light.rs`): a point light (a bulb a fifth of the ball's radius, never drawn) on a slow
  Lissajous path inside the cube (periods 47, 29 and 61 s, mostly in the front half, at most 0.085 window heights a
  second at 16:9), its phases from the seed after Mystify's numbers and the ball's (both unchanged). It keeps a place
  of its own, moved in fixed substeps of 1/240 s of the scene's time against a copy of the ball stepped exactly there:
  it follows its path calmly (at most 0.2 window heights a second), makes way when the ball comes within 3 radii (out
  of the way and off the ball's line), is never closer than 1.25 radii to the ball's centre (pressed against a face,
  it goes round the ball within the face), and stays inside the box. The same for the same scene time whatever the
  frames' lengths.
- **Traced per pixel** (`shaders/ball.wgsl`): all of a pixel's rays are one loop with phases, the surface's radius
  computed once a turn (one copy in the compiled code instead of 0.1.1's four): the march through the shell (its
  crossing now halved and then interpolated), a shadow ray to the light (a soft shadow from the bulb's size, never
  sharper than a pixel except right at the surface, so the pillows shade the seams under a grazing light and the
  terminator is soft), the horizons across the seams (two pairs of samples; the occlusion set to agree with 0.1.1's
  shade on average), and one reflection in the clear coat against a faint environment: the bulb (the highlight that
  moves with the light), its glow, the room's gradient. The light falls off softly with distance; 0.1.1's fixed key,
  fill and rim lights are gone (the room the light lights keeps the far side readable). A shoulder above 0.8 in linear
  light rolls a close light off. Deterministic: no randomness, nothing kept between frames. No hardware ray tracing
  (WebGPU and WebGL2 have none); the uniform is 720 bytes (0.1.1: 656), WebGL2's GLSL ES 3.0 still.
- **Quality stepped down unseen** (`quality.rs`): three levels (march turns 48/40/32, shadow steps 24/12/none, horizon
  samples 4/2/none), chosen from the frames' lengths alone (no GPU clock on Xiu's device): a descent when a quarter
  of the frames have been late (a refresh missed) for a whole second, a level every 2 s while that does not help and
  the frames are still late, back to where it started if even its lowest level did not help (then none for 30 s), up
  after 8 s calm (longer after a failed step up). Late against a refresh slow frames cannot raise: the shortest
  steady step seen (forgotten after two minutes without a frame near it), at most 1/50 s until a display shows
  otherwise, or the host's (`xiu_demos::set_refresh`, new, like `set_text_shown` outside the interface; liminal-xiu
  calls it when it names this version). What could be seen fades over 0.75 s; the counts change at once and fewer
  steps land within 2e-4 of the radius. `Scene::set_quality` pins a level.
- **The CPU twin** (`trace.rs`): the shader's march, shadow ray and horizons in f64 over `shape.rs`, which now gives
  the surface's slope and normal too.
- **Tests**: 37 new (97 in all with the six WebGL2 ones; two of those read the shader's `Ball` struct's offsets and
  hold its trace's constants and rules to the CPU twin's). Each new rule was broken on purpose and its test failed
  (the light let into the ball, not going round it in a face, its substeps tied to the frames, a level skipped, a fade
  made a jump, a useless step down kept, a descent stopped after one level, slow frames raising the refresh, no
  ceiling, the host's refresh ignored, an undo to one level up, the outer horizon pair left out, a second call of the
  surface in the shader, the uniform's light, the march's crossing, the struct's light and lamp swapped, the
  shadow's lift changed in the shader alone, the shadow phase dropped).
- **`examples/shots.rs`**: the light sheet, the quality's ladder, 12 s of motion, the light's path; `--bench` with
  `--size`, `--quality` and `--worst`; `--make` times making the ball's pipeline. On the RTX 5090 Laptop GPU at
  3840x2160: 0.29 ms a frame more than a clear with Vulkan (0.1.1: 0.21), 0.39 ms with the ball at its largest; about
  1.0 ms more with OpenGL; the pipeline made in about 3 ms.

## 0.1.1 (2026-12-03)

For Xiu 0.22.6, which tells the schemes whether its text is shown before every frame it draws (still against
liminal-xiu's `xiu/crates/xiu-scheme` at 7519b3e8: nothing in the interface changed).

- **Under the text, dimmer**: the ball is drawn at 0.4 of its brightness while Xiu's text is shown over it
  (`BRIGHTNESS_UNDER_TEXT`, was 0.55, which a review measured at only 2.4 to 2.9:1 for the text against the ball), and
  the cube's ripples are dimmed the same way (their strength times the same factor, `scene::ripple_strength`). With the
  text hidden, as Xiu starts, both are at full brightness.
- **Hidden until told**: `set_text_shown` now starts false (`TEXT_SHOWN_AT_START`, the text hidden), as Xiu 0.22.4
  and later start with their overlay hidden; Xiu 0.22.6 sets it every frame.
- **What a frame writes, testable without a GPU**: `Scene::written` is `prepare`'s CPU half (Mystify's lines in clip
  space on the scene's own viewport, the ripples, and both uniforms with `text_shown()` read at that frame); `prepare`
  only hands it to the GPU. Tests hold it after resizes and after `set_text_shown`, so writing the grid's uniform
  as if the text were hidden, not reading `text_shown()`, or mapping the lines on another size each fail one; a
  `TEXT_SHOWN_AT_START` of true does not build. The tests that set the one process-wide value hold a lock.
- **The edges, tested at any scale** (the user, watching Xiu in a browser at device scale 1.25: "where the lines are
  bouncing, they don't reach the limit of the blackness"): Mystify's polygons bounce in the surface's physical pixels,
  the size the scheme is given, and the lines are drawn on that same size, so there was no bound to correct here. New
  tests hold it: over 90 s the lines reach the last pixel on every side, and never pass it, at 1455x1298 (1.25),
  1280x720, 2560x1440 (2), 1001x892 (0.859) and 640x1138 (1.5); after a resize (900x600, then 1455x1298, then 640x360)
  they reach the new edges and only those; what the frames write (`Scene::written`) reaches the edges in clip space,
  within a pixel and past them by no more than the line's half width, at 1455x1298, 1280x720 and 2560x1440 and after
  resizes (900x600, then 1455x1298, 1280x720 and 640x360 at scale 2); the cube's front face is the window and the ball's
  pixel a physical one at any scale, and the ball touches all six faces. Each test fails with the bound made wrong on
  purpose (the logical size, a stale size after a resize, a bounce at 86% of the width, the ball's pixel in logical
  pixels).

## 0.1.0 (2026-12-03)

The first release: background render schemes for Liminal Xiu, selectable in its shell (the user, 2026-12-03: "lets
create a plugin called demos for the terminal, and they will be different render schemes, that are selectable").
Built for Xiu 0.22.5, against liminal-xiu's `xiu/crates/xiu-scheme` at 7519b3e8 (DESIGN.md: how the two repositories
depend on each other).

- **`mystify`**, Xiu's default: Mystify's lines as Xiu drew them itself from 0.22.0 to 0.22.3 (moved here; a test
  compares them with the old code's numbers), and behind the window an invisible cube whose front face is the window,
  with a padded soccer ball bouncing about inside it (the user: "a 3d ball bouncing against a cube who is bounded by the
  window, show an slight impact grid effect when bouncing, make the ball look like a soccer ball").
  - The ball is real geometry (the user, with a reference picture: "it should show the padding on the ball, so when it
    renders its not perfectly round, its padded, look for the divots around the stitching", "yes please use real
    geometry, not just a texture"): the 1970 Telstar pattern, 12 black pentagons and 20 white hexagons; each panel
    pillowed from its seams to its crown, each seam a groove with its stitches in it, so the outline is gently
    scalloped; ray-marched per pixel through the thin shell the surface lies in, its normals and light from that shape;
    smooth and glossy under a clear coat; anti-aliased at its edge.
  - Its flight: 0.42 window heights a second, perfectly elastic bounces off the six faces at the padded shape's outer
    radius (never sinking into a face), found exactly at any frame rate; the spin taken from each touch (80% of the
    slip at the contact point taken away).
  - The cube is invisible: each face a grid of crossing lines a quarter of the ball's diameter apart, dark at rest. A
    bounce lights its face as a drop of water lights a pond: a few concentric crests run out from the contact point to
    three or four ball diameters, the first leading, fading with distance and time, gone in about 1.5 s; only the lines
    light up, nothing at the contact point itself; on the window the waves are drawn in front of the ball.
  - The ball is dimmed (as Mystify's lines, 0.55) while Xiu's text is shown over it, at full brightness while the text
    is hidden (`set_text_shown`).
  - Drawn back to front in Xiu's first pass, no depth buffer; WebGL2's limits everywhere. The pipelines are made in
    wgpu error scopes: a GPU that refuses them leaves the scheme drawing nothing rather than ending Xiu.
- **Tests** (52, no GPU): the ball's shape (crowns on the outer sphere, seams lower, the outline not a circle), the
  flight (a million steps inside the box with the energy kept; bounces at the outer radius; the spin from the touch;
  the same seed giving the same ball at any frame length), the panels (60 corners, 90 seams, 32 panels, their angles),
  the waves (crests running outward, dark troughs, nothing at the contact point, gone within their life), the grid,
  nothing drawn at rest, the dimming under the text, a GPU failure dropping the scheme, the camera, the scene's
  uniforms, Mystify against the old numbers, every shader written as GLSL ES 3.0 for WebGL2.
- **`examples/shots.rs`**: pictures drawn off-screen (no window, nothing listening): the ball close up beside a
  reference picture, the waves after a bounce, the scene at rest; and `--bench`, the scheme's cost at 3840x2160: about
  0.2 ms a frame more than a frame that only clears with Vulkan on an RTX 5090 Laptop GPU, 0.9 ms with OpenGL.
- **Licence**: 0BSD (LICENSE, LICENSE.md).
