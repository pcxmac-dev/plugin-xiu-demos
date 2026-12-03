# Design

The user, 2026-12-03: "also for the background on xiu, lets create a plugin called demos for the terminal, and they
will be different render schemes, that are selectable, for the current scheme with mystify, add a 3d ball bouncing
against a cube who is bounded by the window, show an slight impact grid effect when bouncing, make the ball look like a
soccer ball, with good detail, to include the texture a physical ball has as it works away from the seams it was
stiched with".

This file is the proposal for how the plug-in and Xiu fit together (the repositories, the interface, what changes in
each when the interface does), then how the first scheme works.

## The pieces

| Where | What |
| --- | --- |
| liminal-xiu, `xiu/crates/xiu-scheme` | The contract: `Scheme`, `Gpu`, `Viewport`, `Theme`, `Event`, `Registry` and `Entry`, `Host` and its `Clock`, `Rng` and `SEED`. It depends on wgpu (no backend named) and log only, and knows nothing of Xiu's window, text or shell. |
| plugin-xiu-demos, `crates/xiu-demos` | The schemes, and `register`, which adds them to a registry. It depends on xiu-scheme, wgpu and log. |
| liminal-xiu, `xiu/crates/xiu-render` | The painter holds a `Host`: each frame it moves the chosen scheme on and draws it in the frame's first pass, before the text's. It knows the interface, not the plug-in. |
| liminal-xiu, `xiu/crates/xiu-app` | The executable names the plug-ins (`src/schemes.rs`: `Registry::new().with(xiu_demos::register)`) and hands the registry to the renderer and the names to the shell, whose `scheme` command chooses. |

So the crates form a line, xiu-scheme, then xiu-demos, then xiu-app, while the repositories form a loop: liminal-xiu
holds the first and the last, the plug-in the middle.

## How the repositories depend on each other

```
liminal-xiu @ A           plugin-xiu-demos @ P              liminal-xiu @ B
crates/xiu-scheme   <---  xiu-scheme = { git = liminal-xiu,
                            rev = A }
                          crates/xiu-demos            <---  xiu-demos = { git = plugin-xiu-demos, rev = P }
                                                            [patch."https://github.com/pcxmac-dev/liminal-xiu"]
                                                            xiu-scheme = { path = "crates/xiu-scheme" }
```

Each dependency names a commit (`rev`, a full hash), never a branch: a build is the same every time, Cargo.lock
holds the same commit, and a push to one repository changes nothing in the other until it names the new commit.

**The patch.** Without it, Xiu's build would hold two xiu-scheme crates: its own (a path) and the plug-in's (liminal-xiu
at commit A, from git). Rust counts them as two crates even with the same source, so a `Box<dyn xiu_scheme::Scheme>`
the plug-in makes would not be the `Box<dyn xiu_scheme::Scheme>` Xiu's host takes, and the build fails. The
`[patch]` in liminal-xiu's `xiu/Cargo.toml` replaces every xiu-scheme from liminal-xiu's git URL with the workspace's
own crate: one trait in the build, whatever commit the plug-in names. Inside Xiu the plug-in is therefore always
built against Xiu's current interface; on its own (its tests, its CI) against the commit it names.

**What Cargo does with it** (cargo 1.99.1, seen while building these commits): a patched dependency's original source
is still loaded when the graph is resolved without a lock entry for it: the first `cargo update` (or an unlocked
build) in liminal-xiu fetches liminal-xiu at the plug-in's commit from GitHub, only to replace it. So that commit
must be on GitHub (or redirected to a local clone, below). A build with the lock (`--locked`, as CI builds) fetches
the plug-in alone. A patch that ends up unused is recorded in Cargo.lock (`[[patch.unused]]`) and warned about: the
sign that the plug-in names xiu-scheme from another URL.

**The order of commits and pushes**, the first time and whenever the interface changes:

1. liminal-xiu: the change to `xiu/crates/xiu-scheme` alone, in a commit that builds by itself (A). Push it.
2. plugin-xiu-demos: `rev = "A"` in `Cargo.toml`, `cargo update -p xiu-scheme`, the schemes adapted (P). Push it.
3. liminal-xiu: `rev = "P"` in `xiu/Cargo.toml`, `cargo update -p xiu-demos`, Xiu adapted (B). Push it.

A change to the schemes alone (the interface unchanged) is steps 2 and 3 only. A rebase or a squash of A after the
plug-in names it leaves the plug-in naming a commit no branch holds, which a fresh clone may not find: the plug-in
must then be moved to the new hash (step 2 again), and B to the plug-in's new commit (step 3). So liminal-xiu's
commits that the plug-in names are best merged, not rebased.

**Before the pushes** (building A, P and B on one computer): the manifests and the locks name GitHub and the real
commits from the start, so nothing is switched afterwards. Cargo is pointed at the local clones by the environment
of the shell that builds, never by a file:

```
# XIU and DEMOS: the local clones of liminal-xiu and plugin-xiu-demos, as file URLs (file:///C:/src/liminal-xiu)
export CARGO_NET_GIT_FETCH_WITH_CLI=true      # cargo fetches with the git CLI, which reads the lines below
export GIT_CONFIG_COUNT=2
export GIT_CONFIG_KEY_0="url.$XIU.insteadOf"
export GIT_CONFIG_VALUE_0=https://github.com/pcxmac-dev/liminal-xiu
export GIT_CONFIG_KEY_1="url.$DEMOS.insteadOf"
export GIT_CONFIG_VALUE_1=https://github.com/pcxmac-dev/plugin-xiu-demos
```

The commits must be committed in those clones (a worktree's branch is in its repository). For quick work on both at
once an untracked `.cargo/config.toml` in liminal-xiu's `xiu/` can patch the plug-in to a path
(`[patch."https://github.com/pcxmac-dev/plugin-xiu-demos"] xiu-demos = { path = "..." }`); it changes Cargo.lock's
source lines, so it is never committed and the lock is made again without it.

**Other ways, and why not now:**

- *xiu-scheme in a repository of its own.* No loop between repositories, but Xiu and every plug-in must then name the
  very same commit of it, or the build holds two copies again: so Xiu would patch it all the same, and it is one more
  repository (a new one needs the user's yes). Worth it once several plug-ins bring schemes, or when the interface
  should be versioned apart from Xiu.
- *xiu-scheme on crates.io.* Semantic versions would unify compatible releases into one copy with no patch at all,
  the cleanest for schemes written by others; but publishing is public and lasting (the user's to decide), and nothing
  else of Liminal is published there.
- *The plug-in inside liminal-xiu's workspace, or a submodule.* No loop and no patch, but then it is not a package of
  its own (every plug-in is its own repository).
- *Schemes loaded at run time* (a native library, or a WASM module each). Rust has no stable ABI for trait objects
  across a library, a browser cannot load a native library, and WASM inside the WASM app is far more machinery; the
  schemes are compiled in.

## The interface

A scheme is made by its registry entry with a seed, then given, in this order: the GPU once (`init`: the device, the
queue, the target's format, the theme's colours), the surface's size and scale (`resize`, at the first frame and on
every change), and each frame a step of time (`update`), a chance to write its buffers (`prepare`) and the frame's
first render pass (`draw`), which is cleared to the theme's background and comes before the text's. `event` hands it
the pointer (none answers yet).

Its state is a function of its seed and the steps it was given: randomness comes from `xiu_scheme::Rng` (splitmix64,
the generator Mystify used, so the same seed gives Mystify's very polygons), never from the clock or the OS. Xiu's
snapshots and these tests rely on it.

The host's clock: a scheme made before the first frame catches up to that frame's time in one step (a snapshot's
`--time 8` is eight seconds of motion, the same each time), then moves on by the time since the frame before, never
more than 0.1 s. A window that is hidden or minimised draws no frames, a background tab gets no animation frames, and
`mystify off` stops the frames for the scheme: on the next frame the scene goes on from where it was instead of
jumping. A scheme chosen later starts at the time it is chosen.

Everything runs where Xiu runs: Vulkan or OpenGL natively, WebGPU or WebGL2 in a browser, on a device made with
WebGL2's limits. So the shaders are WGSL that naga writes as GLSL ES 3.0, read uniform and vertex buffers only (no
storage buffer: WebGL2 has none), use derivatives only in uniform control flow, and start every instance range at
0. `tests/webgl2.rs` writes each shader as wgpu's GL backend does for a WebGL2 context.

## The `mystify` scheme

### Mystify

`mystify.rs` and `lines.rs` are Xiu's own code of 0.22.0 to 0.22.3 (`xiu_core::mystify` and `xiu_render::backdrop`),
moved: three polygons of four corners, each corner bouncing off the window's edges at its own speed, six fading
copies trailing each, their colours turning through the hues; a closed form of the time and the seed. A test compares
its lines with numbers the old code wrote (`it_draws_exactly_the_lines_xiu_drew_before_the_schemes`).

### The cube and the camera (`space.rs`)

Units are window heights. The cube's front face is the window itself (x across `aspect`, y from -1/2 to 1/2, z = 0);
it goes back to z = 1. The camera stands 1.15 in front of the window's centre, its view just filling the window, so
the front face is the window's edge and the back face a rectangle 0.535 of the window's size in the middle. The cube
draws no edges of its own: it is invisible except where the ball has just hit it (the waves, below).

### The flight (`ball.rs`)

The ball (its outer radius, to its panels' crowns, 7.5% of the window's shorter side) flies straight at 0.42 window
heights a second. A step finds the face it meets first, moves it exactly there, turns round the speed towards that
face, and goes on with the rest of the step: no bounce is missed or doubled at any frame rate, a step of an hour is
exact, and the ball never leaves the box. The faces are met at the outer radius, the most the padded surface reaches,
so no part of it ever sinks into a face (a test turns the ball every way at the touch). The speed never changes (a
test runs a million steps and checks the energy). At a bounce the spin follows the touch: the contact point of a
spinning ball slides over the face, and the face's grip takes 80% of that slip away (a ball leaving with no slip would
roll along the face); the spin about the face's normal stays, as friction cannot turn it. Between bounces the spin
turns the ball (a quaternion). A resize refits the box and keeps the ball inside.

### The panels (`telstar.rs`)

A truncated icosahedron, the 1970 Telstar pattern: 12 pentagons and 20 hexagons, the solid scaled so its 60 corners
lie on the sphere. A point of the sphere belongs to the face its ray from the centre meets first: the face whose
normal over its plane's distance has the largest dot product with the point's direction. Two panels meet where those
are equal, a plane through the centre, so every seam is an arc of a great circle and every panel an exact spherical
polygon. Tests check the 32 face centres, the 90 edges (three at each corner) and the solid's angles.

### The ball's shape (`shape.rs`)

The user, with a reference picture of a glossy padded ball: "it should show the padding on the ball, so when it
renders its not perfectly round, its padded, look for the divots around the stitching", then "yes please use real
geometry, not just a texture". So the surface itself is displaced: for each direction u from the centre it has a
radius r(u), in parts of the outer radius:

- the distance from u to the seam with a neighbouring panel j is the sine of the angle to the plane where the two tie,
  `u . (w_own - w_j) / |w_own - w_j|` with `w = normal / distance`; the three panels that come next in the
  plane order are looked at (a point's nearest seams are among them);
- **the pillow** rises with a soft minimum of those three distances (rounded where seams meet at a corner), as
  `0.028 (1 - (1 - d / 0.17)^3)`: steepest at its foot, flat on the outer sphere from 0.17 in (less than a pentagon's
  inradius, so every panel's middle is a crown);
- **the groove** follows the nearest seam, 0.006 deep and 0.012 rad to each side, rounded at its floor;
- so r runs from 1 on the crowns down to 0.966 on a seam: the outline dips by up to 3.4% of the radius where a seam
  crosses it, about 8 px on a ball 500 px across.

Tests check that every crown is on the outer sphere and every seam's middle in its groove, that the surface rises
without a dip from a seam to the middle of its panel, and that the outline (found by marching rays past the ball, as
the shader does) is not a circle: it goes up and down round the ball and dips by more than 1% of the radius.

### The ball's skin (`shaders/ball.wgsl`)

Drawn per pixel on a quad that covers the ball on the screen, with no texture:

- **The rays** are parallel to the one from the camera to the ball's centre, at the size perspective gives the ball
  there: round wherever it is (a wide view's true rays would stretch it into an ellipse near the window's sides).
- **The march.** Each ray is turned into the ball's frame and marched through the thin shell between the outer sphere
  and the grooves' floor (a ray passing above the floor, through the shell to where it leaves it), each step the
  ray's distance outside r in its direction times 0.75, at least 1/40 of the way, at most 48 steps; the crossing is
  then halved down six times. r is the function `shape.rs` has, with the 32 panels from a uniform block (656 bytes in
  all). A ray that misses still comes near: how near (at its point nearest the centre) gives the outline its
  anti-aliased edge, so the scallops are smooth at any size.
- **The normal** comes from the shape: the surface's slope is the pillow's along the soft minimum's way out of the
  seams plus the groove's wall across the nearest seam (folded into the seam's shade once the groove is under a pixel
  wide), `n = normalize(u - grad r / r)`. The stitches, ten to a seam, dimple the groove's floor.
- **The light** follows that normal: a warm key light above left in front, a cool fill from the right, a rim behind,
  an ambient brighter above; the shade of the shape itself (the deeper below the crowns, the less light reaches, a
  groove's floor darker still); and a clear coat (Schlick's Fresnel, 4.5% head on) that mirrors a soft box where the
  key light is, a smaller one for the fill and the room's dim gradient, so each pillow carries its own highlight as in
  the reference. Black pentagons, white hexagons, mixed across a seam over a pixel; no grain, no wear: smooth and
  glossy as the reference.
- **The brightness**: full while nothing is over the scheme, 0.4 while Xiu's text is shown over it (0.1.1; 0.55, as
  Mystify's lines, left the text at only 2.4 to 2.9:1 against the ball), applied as the eye sees it (on the encoded
  colour). The cube's ripples are dimmed the same way (their strength times the same factor).

### The cube's grid and its waves (`ripple.rs`, `shaders/grid.wgsl`)

The user: "the cube that the ball is in is invisible, except on impact the lines that build up the cube are
brightened, and the brightness is equivalent to the shape a drop of water makes as it impacts, so there will be 'wave'
like brightness changes that radiate out 3-4 times the diameter of the ball, the grid that makes up the cube is made of
lines that cross and are about 1/4 the diameter of the ball's diameter. these lines will glow like the drop of water
impact about the place of impact for about 1-2 seconds, in a wave like fashion, radiating outward".

- **The grid** is the cube's own, fixed to the box: along each axis as near a quarter of the ball's diameter apart as a
  whole number of cells across the box allows, so lines run along every edge and adjacent faces share them. It is
  dark at rest: nothing of the cube is drawn without a ripple.
- **A ripple** is a quad lying on the face hit, as far as its wave reaches and cut to the face. Its vertices carry
  their place in the grid's cells, their place from the contact point in ball diameters, and the ripple's age.
- **The wave** (ball diameters, seconds): its first crest starts round the ball, half a diameter out, and runs out at
  2.6 diameters a second; the crests are `(0.5 + 0.5 cos 2 pi phase)^2`, a wavelength of 0.55 diameters at the hit
  growing by 0.35 a second (a drop's rings spread apart); each crest behind the first is weaker by e^(-1/1.5), four
  at most; the first crest's front edge is soft; the wave weakens as `1 / (1 + d / 4)` and is gone past 3.75
  diameters; it fades with `1 - smoothstep(0.2 s, 1.6 s, age)`, all but gone by 1.5 s. Nothing is lit inside the
  first half diameter, where the drop's crater is: the contact point may lie on a line of the fixed grid, and no bright
  cross runs through the ball's centre. `ripple::wave` and the shader compute the same; the tests check it on the CPU.
- **The lines** are a core a little over a pixel wide (`fwidth` of the cell place, taken first in uniform control
  flow) with a narrow glow, as bright as the wave makes them there (alpha up to 1, the brightest crests running a
  little white), in the theme's accent colour; the space between them stays dark; where a face's cells get under about
  four pixels on the screen (a side face seen edge on) the grid fades rather than shimmer.
- Eight ripples are kept at most; they blend over each other, so waves overlap on one face or several.

### The order of drawing

Everything is drawn back to front in the one pass, with no depth buffer: Mystify's lines, the waves on the five faces
behind the ball, the ball, then the waves on the window (the front face, in front of the ball). The box is convex and
the camera looks in through its front, so a point of the five faces behind is where a ray leaves the box: always
behind the ball, which drawing the ball after them gives exactly.

### Text over the scheme

Xiu's terminal overlay (0.22.4) shows or hides the shell's text. The interface (`xiu_scheme::Scheme`) has no word for
it at 7519b3e, so the plug-in takes it on its own: `xiu_demos::set_text_shown(shown)`, read by each scheme at each
frame, false (the text hidden, as Xiu starts) until Xiu says otherwise. Xiu 0.22.6's painter calls it before every
frame it draws, with whether its text is shown. A field of the frame in xiu-scheme would be the better place, but the
plug-in could only read it by naming a newer liminal-xiu commit (steps 1 to 3 above, both repositories pushed in
turn): until then this call stays.

### When the GPU refuses

`init` makes the pipelines inside two wgpu error scopes (validation, internal) and asks for their answers: wgpu-core
answers at once, WebGPU later, so an answer still to come is asked again at each frame. An error drops what the scene
draws with: it then draws nothing (it logs why) instead of the device's handler ending Xiu.

### The wgpu version

The trait's `draw` takes a `wgpu::RenderPass` of the wgpu xiu-scheme depends on. This crate names the same wgpu (30.0)
in its own Cargo.toml: Cargo unifies the two into one crate, and the plug-in's passes are Xiu's. A different version
would be a second crate and the build would stop at the trait. So a wgpu upgrade is an interface change (steps 1 to 3):
xiu-scheme first, then the plug-in with it. (Re-exporting wgpu from xiu-scheme, so plug-ins draw with `xiu_scheme::wgpu`
and cannot pick another, is the better shape for later; it is a change to liminal-xiu.)

## What it costs

At 3840x2160 on an RTX 5090 Laptop GPU (`cargo run --release --example shots -- --bench`, 600 frames each waited for):
0.27 ms a frame against 0.064 ms for frames that only clear with Vulkan, and 1.01 ms against 0.13 ms with OpenGL (0.1.0's
sphere drawn per pixel cost 0.065 ms and 0.66 ms more than a clear; the march through the shell costs about three times
that, still a fraction of a millisecond). The march touches only the ball's pixels, and a ray that cannot meet the
ball is discarded before it. The CPU's part each frame is the ball's step, a few hundred line vertices, the ripples'
quads and two small uniform buffers.
