# Design

The user, 2026-12-03: "also for the background on xiu, lets create a plugin called demos for the terminal, and they
will be different render schemes, that are selectable, for the current scheme with mystify, add a 3d ball bouncing
against a cube who is bounded by the window, show an slight impact grid effect when bouncing, make the ball look like a
soccer ball, with good detail, to include the texture a physical ball has as it works away from the seams it was
stiched with".

Then, the same day (0.3.0): "then lets split the ball from mystify and have them as two schemes", and "lets have the
ball as the first scheme" (the default).

This file is the proposal for how the plug-in and Xiu fit together (the repositories, the interface, what changes in
each when the interface does), then how the two schemes work: `ball` (the default) and `mystify`.

## The pieces

| Where | What |
| --- | --- |
| liminal-xiu, `xiu/crates/xiu-scheme` | The contract: `Scheme`, `Gpu`, `Viewport`, `Theme`, `Event`, `Registry` and `Entry`, `Host` and its `Clock`, `Rng` and `SEED`. It depends on wgpu (no backend named) and log only, and knows nothing of Xiu's window, text or shell. |
| plugin-xiu-demos, `crates/xiu-demos` | The schemes (`ball_scheme.rs`, `mystify_scheme.rs`, each its own scene; `gpu.rs`, what both draw with), and `register`, which adds them to a registry, the ball first. It depends on xiu-scheme, wgpu and log. |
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

## Two schemes, each its own scene (0.3.0)

Until 0.2.0 one scheme, `mystify`, drew Mystify's lines and the ball together. Now each is a scheme of its own, made
only while it is the one chosen (xiu-scheme's host makes the chosen scheme at `scheme set` and drops the one before
with its GPU work):

| | `ball` (first, the default) | `mystify` |
| --- | --- | --- |
| scene | `ball_scheme::Scene`: the ball, the light, the ripples, the quality | `mystify_scheme::Scene`: Mystify's polygons |
| on the GPU | the grid's and the ball's pipelines, their uniforms, the grid's vertex buffer | the lines' pipeline and vertex buffer |
| numbers | `ball_scheme::numbers(seed)`: a fork of the seed's stream; the ball's start, then the light's phases, forked from it in turn | the seed's own first numbers, as Xiu drew them (0.22.0 to 0.22.3) |
| under Xiu's text | the ball and the ripples at 0.4 (`set_text_shown`) | the same lines, capped dim as they always were |
| the host's refresh | read at each step by the quality (`set_refresh`) | not needed |

So no ball shader runs under `mystify` and no line is moved or written under `ball`. Switching keeps nothing: the new
scheme is made fresh, and the pictures (`examples/shots.rs`) show a host that ran one scheme for 6 s and then the
other for 1 s drawing exactly what the other draws alone after 1 s (no pixel differs, either way). What both draw
with (parts made inside error scopes, growing vertex buffers, uniforms, a premultiplied pipeline) is `gpu.rs`.

The ball's numbers changed with the split (0.2.0 forked them after Mystify's): its start and the light's phases for a
seed are not 0.2.0's, so its pictures show other moments; Mystify's lines are the very ones they were.

Everything runs where Xiu runs: Vulkan or OpenGL natively, WebGPU or WebGL2 in a browser, on a device made with
WebGL2's limits. So the shaders are WGSL that naga writes as GLSL ES 3.0, read uniform and vertex buffers only (no
storage buffer: WebGL2 has none), use derivatives only in uniform control flow, and start every instance range at
0. `tests/webgl2.rs` writes each shader as wgpu's GL backend does for a WebGL2 context.

## The `mystify` scheme

`mystify.rs` and `lines.rs` are Xiu's own code of 0.22.0 to 0.22.3 (`xiu_core::mystify` and `xiu_render::backdrop`),
moved: three polygons of four corners, each corner bouncing off the window's edges at its own speed, six fading
copies trailing each, their colours turning through the hues; a closed form of the time and the seed. A test compares
its lines with numbers the old code wrote (`it_draws_exactly_the_lines_xiu_drew_before_the_schemes`), and the scheme's
own scene (`mystify_scheme.rs`) draws exactly those lines and nothing else, mapped on the surface's physical pixels so
they reach all four edges at any size and scale.

## The `ball` scheme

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
- **The light** (0.2.0: one light moving in the cube, below) follows that normal; black pentagons, white hexagons,
  mixed across a seam over a pixel; no grain, no wear: smooth and glossy as the reference.
- **The brightness**: full while nothing is over the scheme, 0.4 while Xiu's text is shown over it (0.1.1; 0.55, as
  Mystify's lines, left the text at only 2.4 to 2.9:1 against the ball), applied as the eye sees it (on the encoded
  colour). The cube's ripples are dimmed the same way (their strength times the same factor).

### The light (`light.rs`, 0.2.0)

The user, 2026-12-03: "also to the soccer ball, lets use a moving light source and use ray tracing to render the ball
if possible". One point light, a bulb a fifth of the ball's radius, inside the box and never drawn: it shows only in
what it does to the ball.

- **Its path** `P(t)` (window heights; `a` the width over the height, `r` the ball's outer radius): `x = 0.70 (a/2 -
  2r) sin(2 pi t / 47 + px)`, `y = 0.05 + 0.60 (1/2 - 2r) sin(2 pi t / 29 + py)`, `z = 0.32 + 0.20 sin(2 pi t / 61 +
  pz)`: mostly in the box's front half, so the side the camera sees is lit most of the time (from behind, a rim, about
  a third of it); periods prime, repeating after about 23 hours; at most 0.085 window heights a second at 16:9. The
  phases come from the scheme's own numbers (`ball_scheme::numbers`), forked after the ball's start.
- **Never in the ball.** The ball reaches every point of the box, so no path fixed in advance misses it, and no rule
  looking only at where the path and the ball are now can keep the light out without a jump (which way round the
  ball cannot be chosen continuously). So the light keeps a place of its own, moved in substeps of 1/240 s counted
  from the scene's start, against a copy of the ball stepped exactly to each: (1) it follows its path, `L += (P - L)
  (1 - exp(-h / 0.8 s))`, at most 0.2 window heights a second; (2) within 3 radii of the ball's centre it makes way,
  out from the ball and, when the ball comes at it, sideways off its line (`unit(w/d + 1.5 max(0, w/d . V/|V|) e)`,
  `e` the part of `w` across the ball's path), by `(3r - d)(1 - exp(-h / 0.05 s))`, which keeps it about 2.7 radii
  from a ball coming straight at it; (3) never closer than 1.25 radii (the bulb never touches the ball); (4) 0.08
  radii inside each face. When (4) undoes (3), the light pressed against a face goes round the ball within the face;
  an edge is always at least 1.30 radii from the ball's centre, a corner 1.59, so it never needs more. In two minutes
  at 16:9 it came within 2.74 radii; a ball made 14 times faster than it flies, straight at the light on a face, is
  what the last rules are tested with.
- The light's place is the same for the same scene time whatever the frames' lengths (ten seconds in one step, in 600
  or in 1440 agree), placed at the first resize at `P(t)` and, at a resize, kept inside the new box and away from the
  refitted ball. `Scene::pin_light` puts it by hand (the pictures).

### The trace (`shaders/ball.wgsl`, `trace.rs`, 0.2.0)

Hardware ray tracing is out of reach: Xiu's device has WebGL2's limits and no features, wgpu's ray queries are a
native-only experimental feature, and WebGPU and WebGL2 have none. So the fragment shader traces, as it already
marched the ball. `trace.rs` is its twin on the CPU in f64, which the tests hold.

- **One loop with phases.** All of a pixel's rays are one loop; each turn computes the surface's radius `r(u)` once,
  at the point the pixel's phase asks for: MARCH, HALVE, AT, SHADOW, HORIZON, DONE. A pixel that has finished marching
  goes on to its shadow while its neighbour at the outline still marches, and the compiled code holds one copy of
  `r(u)` (about 600 operations: the four nearest of 32 panels, three seams, three exponentials and a logarithm)
  instead of 0.1.1's four, which FXC (WebGL2 on Windows, through ANGLE) inlines. The bound comes from the uniform (at
  most 83 turns), under a hard cap of 96; `if`/`else` for the phases, no local arrays, no derivatives; the panels'
  uniform holds `normal / distance` (the search's dot products need no divisions).
- **The march** as 0.1.1's, its crossing halved down and then put where the line between the last points outside
  and inside crosses the surface: within 1e-4 of the radius.
- **The shadow ray** from the hit (raised 2e-4 radii and half a pixel along the shape's normal) to the light, marched
  to where it leaves the outer sphere (a ray meeting the grooves' floor sphere goes through the body: dark). At each
  point the light's unblocked part is the surface's distance (corrected by its slope) over the penumbra's width
  there, the bulb's angular size times the distance along the ray, never under a pixel past the first eight pixels
  of the ray (no glitter where a groove's wall shades its floor; nearer than that the surface the ray leaves would
  otherwise darken itself); between two samples the nearest approach is estimated from the two distances. The least,
  eased, is the shadow: a pillow shades the seam beside it when the light is low across it (under 0.3 with the light
  10 degrees above the far pillow, over 0.95 overhead), and the terminator is soft.
- **The occlusion**: the pillows' surface (the groove left out: its floor stays the seam's material, darkened as
  0.1.1 darkened it) sampled across the seams at +-0.035 and +-0.09 rad along the way the soft distance grows, each
  sample's height over the sphere's tangent plane at the hit (the pillow's own slope would put a crease along every
  seam); the highest on each side is that side's horizon, and `V = (1 + (cos h+ + cos h-) / 2) / 2`, `ao = 1 - K (1 -
  V)`, K = 14, set so the traced occlusion agrees with 0.1.1's shade on average over the sphere (0.956 against 0.935,
  both pairs or the inner pair alone). Where the inner pair's spacing is under two pixels it fades to 0.1.1's shade.
- **The light on the ball**: `E = 6.3 / (1 + (d / 0.5)^2)` arriving (0.1.1's key at 0.6 window heights, about 2.4
  times it at the light's nearest and 0.17 times across the whole box); diffuse `albedo E max(n.l, 0) shadow / pi` in
  0.1.1's key colour; the room the light lights (`mix(0.02, 0.15, 0.5 + 0.5 n.lc)` in 0.1.1's fill colour, a little
  brighter above), which keeps the far side readable; the sheen of the leather (0.1.1's Blinn-Phong) from the moving
  light, shadowed. 0.1.1's fixed key, fill and rim are gone.
- **The clear coat: one reflected ray** against a faint environment, analytically: how near the reflected ray passes
  the light's centre. The bulb, `30 (RB / wb)^2 exp(-(m / wb)^2)` with `wb = max(RB, 0.05 t*, 2 px)` (as bright,
  spread only where it must be), shadowed: the highlight that moves with the light; its glow, `18 exp(-(m / 0.12)^2)`,
  the broad soft highlight on each pillow; the room's dim gradient, brighter towards the light; all times Schlick's
  Fresnel (4.5% head on) and occluded as 0.1.1's.
- **Colour**: a shoulder above 0.8 in linear light (unchanged below), then 0.1.1's clamp, encoding, brightness (0.4
  under the text) and coverage. No randomness and nothing kept between frames: the same uniform, the same picture.

### The quality (`quality.rs`, 0.2.0)

| level | march turns | halvings | shadow steps | horizon samples | shadow | occlusion |
| --- | --- | --- | --- | --- | --- | --- |
| L0 | 48 | 6 | 24 | 4 | traced | traced |
| L1 | 40 | 5 | 12 | 2 | traced | traced, inner pair |
| L2 | 32 | 5 | none | none | the terminator alone | 0.1.1's shade |

The design had four levels; the bench with the ball at its largest (3840x2160, Vulkan) found the second (40 turns,
16 shadow steps) saving under 5% on the first, so it was merged: each level now saves about 15% of the scheme's time
on the one before (0.39, 0.33 and 0.28 ms a frame over a clear, in the last bench).
What could be seen changes only by fading over 0.75 s (the traced shadow to the terminator, the traced occlusion to
0.1.1's shade, the outer pair to nothing), the counts that feed a running fade kept until it ends; the counts change
at once (fewer march turns land within 2e-4 of the radius, fewer shadow steps change the shadow by 0.0001 on average,
by more than 0.08 at about 3 points in 10,000, at most 0.12).

When: Xiu's device has no GPU clock, so the controller reads only the steps the scene is given, a pure function of
them (and of the display's refresh when the host says it, `xiu_demos::set_refresh`). Not counted: the first (a
catch-up), one after a resize, 0, not finite, one of the host's 0.1 s alone (a pause; three in a row are counted).

The refresh's length: the host's when it says (or the steps' when they are shorter); otherwise the shortest *steady*
step seen (the fifth smallest of the last 120 counted, steady when a quarter of them are within 15% of it), kept while
frames still come within 20% of it and forgotten after two minutes without one (the display changed). Slow frames
cannot drag it up: the review of 0.2.0's first build found that the fifth smallest of the last 120 alone rose to the
slow frames' length within about four seconds, after which they were no longer late, and that frames slow from the
very first never were. Until a display shows otherwise, the refresh is taken as at most 1/50 s, so a 60 Hz display
drawn at 30 frames a second from the first is late too; a descent that does not help against that guess (a 30 Hz
display) drops it, at the cost of one descent. A 144 Hz display drawn at 72 needs the host's word.

A frame is late past 1.45 of the refresh. A **descent** starts once at least a quarter of the frames have been late
for a whole second (so the share it is judged by is the slow frames' own, not the ramp into them): down one level,
judged two seconds later, kept if the late share has fallen by 40%, one more level down if it has not and the frames
are still late, and, if even the lowest level reached did not help (the frames are slow for another reason), back to
the level it started from, then no step down for 30 s. It is judged as a whole, not a step at a time, because each
level saves only about 15% and a frame's length comes in whole refreshes: one level may not show where two do (the
review: L0 and L1 both at two refreshes, only L2 within one, used to undo L1 and stay at L0 for good). Up one level
after 8 s with at most 2% late, the wait doubling (to two minutes) after a step up taken back within 3 s, back to 8 s
after a calm minute. A snapshot (one catch-up) and the bench (steps of 1/60 s) stay at L0; `Scene::set_quality` pins
a level.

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

Everything is drawn back to front in the one pass, with no depth buffer: the waves on the five faces behind the ball,
the ball, then the waves on the window (the front face, in front of the ball). The box is convex and
the camera looks in through its front, so a point of the five faces behind is where a ray leaves the box: always
behind the ball, which drawing the ball after them gives exactly.

### Text over the scheme

Xiu's terminal overlay (0.22.4) shows or hides the shell's text. The interface (`xiu_scheme::Scheme`) has no word for
it at 7519b3e, so the plug-in takes it on its own: `xiu_demos::set_text_shown(shown)`, read by each scheme at each
frame, false (the text hidden, as Xiu starts) until Xiu says otherwise. The `ball` scheme dims its ball and its ripples
to 0.4 under the text; `mystify` keeps its lines as they always were (capped dim). Xiu 0.22.6's painter calls it before every
frame it draws, with whether its text is shown. A field of the frame in xiu-scheme would be the better place, but the
plug-in could only read it by naming a newer liminal-xiu commit (steps 1 to 3 above, both repositories pushed in
turn): until then this call stays.

### When the GPU refuses

`init` makes the pipelines inside two wgpu error scopes (validation, internal) and asks for their answers: wgpu-core
answers at once, WebGPU later, so an answer still to come is asked again at each frame. An error drops what the scene
draws with: it then draws nothing (it logs why) instead of the device's handler ending Xiu. Both schemes make their
parts this way (`gpu::OnGpu`).

### The wgpu version

The trait's `draw` takes a `wgpu::RenderPass` of the wgpu xiu-scheme depends on. This crate names the same wgpu (30.0)
in its own Cargo.toml: Cargo unifies the two into one crate, and the plug-in's passes are Xiu's. A different version
would be a second crate and the build would stop at the trait. So a wgpu upgrade is an interface change (steps 1 to 3):
xiu-scheme first, then the plug-in with it. (Re-exporting wgpu from xiu-scheme, so plug-ins draw with `xiu_scheme::wgpu`
and cannot pick another, is the better shape for later; it is a change to liminal-xiu.)

## What it costs

On an RTX 5090 Laptop GPU (`cargo run --release --example shots -- --bench`, 600 frames each waited for; the scheme's
time is the frame's less a frame that only clears):

`mystify` alone (0.3.0): 0.05 ms a frame more than a clear with Vulkan at 3840x2160 (0.115 against 0.068 ms); `ball`
alone 0.27 ms (0.351 against 0.077), as 0.2.0's two together were 0.29 ms.

| target | 0.2.0, as it runs | the ball at its largest, light grazing | 0.1.1 |
| --- | --- | --- | --- |
| Vulkan, 3840x2160 | 0.29 ms (0.358 against 0.067) | 0.39 ms (L0), 0.33 ms (L1), 0.28 ms (L2) | 0.21 ms |
| Vulkan, 2560x1440 | 0.24 ms | 0.22 ms | |
| Vulkan, 1455x1298 (the pane at 1.25) | | 0.20 ms | |
| OpenGL, 3840x2160 | 1.00 ms (1.14 against 0.14) | 0.85 ms | 0.88 ms |
| OpenGL, 2560x1440 | 0.93 ms | 0.77 ms | |

All within the design's budgets (Vulkan 4K: 0.6 ms on average, 1.0 at worst; OpenGL 4K: 1.6 and 2.2). With OpenGL
the GL backend's own cost per frame dominates, and the levels barely differ. Making the ball's pipeline takes about
3 ms with Vulkan (0.1.1's: about 1.5 ms once the driver's cache is warm) and 3.5 ms with OpenGL (0.1.1's: 2.5 ms). The
march touches only the ball's pixels, and a ray that cannot meet the ball is discarded before it. The CPU's part each
frame is the ball's step, the light's four substeps at 60 Hz (each with the ball's copy stepped), the controller, a
few hundred line vertices (now only under `mystify`), the ripples' quads and two small uniform buffers (the ball's 720
bytes).

The browser (WebGPU, and WebGL2 through ANGLE on Direct3D 11) was not measured for 0.2.0: the check needs a page that
drives the shader, and Xiu's own page with 0.2.0 waits for liminal-xiu to name this commit. The shader keeps to what
WebGL2 runs (`tests/webgl2.rs`).
