# Licence requirements: plugin-xiu-demos

## This repository's code

Everything in this repository is Liminal's own code, released under the **BSD Zero Clause License (0BSD)**: the
`xiu-demos` crate (its Rust, its WGSL shaders, its tests and its `shots` example), the manifests, the CI workflow and
the documents. The full text is in [LICENSE](LICENSE). You may use, copy, modify and distribute it for any purpose,
with or without a fee, and nothing is asked of you in return: no notice to keep, no credit to give, no conditions. It
comes with no warranty.

The copyright holder (the Liminal authors, pcxmac-dev) may release *future* versions under a stricter licence if that is
ever needed. Every version already released stays 0BSD: a copy you have under 0BSD stays yours under 0BSD.
Contributions from outside are accepted only under 0BSD terms that keep that freedom: by offering one, you license it
under 0BSD, so it can go on with the code whatever licence a later version takes.

## Third-party parts in this repository

None: every tracked file is Liminal's own. The soccer ball is drawn by our shaders from the truncated icosahedron's
geometry (no texture, model or picture of anyone else's is in the repository or compiled in). The reference picture
the ball's look was compared with is not in the repository; the pictures `examples/shots.rs` writes are made at run
time and not tracked.

## Dependencies (fetched, not included)

None of these is in this repository: cargo fetches them (`Cargo.lock`).

- What the schemes need, compiled into Xiu with them: **xiu-scheme** (liminal-xiu's `xiu/crates/xiu-scheme`, Liminal's
  own; inside Xiu's build it is Xiu's own copy), **wgpu** 30.0.2 (MIT OR Apache-2.0, no backend named here: Xiu names
  its own) and **log** 0.4 (MIT OR Apache-2.0).
- The tests and the `shots` example only, never in Xiu: **naga** 30.0.2 (MIT OR Apache-2.0), **png** 0.18 (MIT OR
  Apache-2.0), **pollster** 0.4 (Apache-2.0/MIT), and wgpu's Vulkan and OpenGL backends.

The lock file holds 125 entries: 2 are ours (xiu-demos, xiu-scheme) and 123 third-party crates. Their licence
families, as each crate declares them (counted on 2026-12-03): MIT OR Apache-2.0 in its spellings (86), MIT (14),
choices including Zlib (10), Apache-2.0 (5: codespan-reporting, gl_generator, glutin_wgl_sys, khronos_api, spirv),
Zlib (3: foldhash, slotmap, zlib-rs), BSD-2-Clause OR Apache-2.0 OR MIT (2: zerocopy, zerocopy-derive), 0BSD OR MIT
OR Apache-2.0 (1: adler2), ISC (1: libloading), and (MIT OR Apache-2.0) AND Unicode-3.0 (1: unicode-ident, Unicode
data). No copyleft licence is among them.

All of these are notice-only: building and using them asks nothing of you, and whoever distributes a binary built with
them (Xiu's executable or `.wasm`) carries each crate's copyright notice and licence text (Apache-2.0 also asks for any
NOTICE file). Xiu's release builds carry those notices for everything compiled into them, the schemes' dependencies
included (liminal-xiu's LICENSE.md).

Build tools, not shipped: the Rust toolchain (MIT OR Apache-2.0). At run time the schemes draw through the user's own
GPU driver, Vulkan loader or OpenGL, or the browser's WebGPU or WebGL2: none of them is shipped, each is under its
maker's terms on the user's machine. CI only: `.github/workflows/ci.yml` runs GitHub's `actions/checkout`,
`actions/cache` and the Rust toolchain on GitHub's runners.

Liminal's master licence summary: https://github.com/pcxmac-dev/liminal/blob/main/LICENSES.md
