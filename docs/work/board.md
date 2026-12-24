# Board

Written by the cloud, and only by it: the other side writes `local/<task>.md`. [`README.md`](README.md) says how this works.

Updated: 24 December 2026, 19:02 UTC

## Tasks for the computer at home

They are here because they need real hardware, a quiet machine or a network without restrictions, or because nothing else depends on them yet. The order for the computer that is there now, a Mac (see [`machine.md`](local/machine.md)), with the most useful first: `metal`, `real-windows`, `packaging`, `scene3d`, `shaders`, `editors`, `measure`. Their paths don't touch, so several can go on at once, each on its own branch, as far as the cores allow.

### Can start now

| Task | Needs | Paths |
| --- | --- | --- |
| [`real-gpu`](#real-gpu) | A graphics card, with Linux or Windows: not there yet | Report first; then `crates/mosaic_gpu/src/{gl,window/egl.rs,window/wgl.rs}` and `examples/bench.rs` |
| [`metal`](#metal) | A Mac | In `crates/mosaic_gpu`: `src/{metal,device.rs,window/metal.rs}`, shaders for it, and the lines that choose it in `src/{lib,renderer,window/mod}.rs`, `build.rs`, `Cargo.toml` and `tests/`. Also `crates/mosaic_shell/src/gpu.rs` |
| [`packaging`](#packaging) | Best with the SDKs of Apple or Android. The Mac lacks Android's NDK, so `.apk` waits or uses the library that CI builds | New crate `crates/mosaic_bundle` |
| [`scene3d`](#scene3d) | A graphics card, with Linux or Windows, or a Mac after `metal` | New crate `crates/mosaic_3d` |
| [`shaders`](#shaders) | A graphics card. Without one from NVIDIA, CUDA is only written and compared as text | New crate `crates/mosaic_shader` |
| [`measure`](#measure) | A quiet machine | `bench/machines/` |
| [`real-windows`](#real-windows) | Real displays, a trackpad, phones | Only the report |
| [`editors`](#editors) | The editors | `editors/`, without `vscode/src` and what starts the language server |

### Later

| Task | Waits for |
| --- | --- |
| `browsers`: the tests of the browser runtime and the comparison of layouts in Safari and Firefox | The browser runtime, being finished |
| `web-numbers`: `bench/web` with generated programs | The generator for the web |
| `native-numbers`: start, size, memory and frames against SwiftUI, Qt, Slint, Flutter, Electron | The generator for native programs |
| `guide`: the language for people, in chapters with pictures | `mosaic render` |
| `look`: every control of the library, light and dark, on real displays | `mosaic render` |

### State

| Branch | Commit | State | Answer |
| --- | --- | --- | --- |
| `local/machine` | `21185c0` | merged | 1. Six cores at most, and a computer that stays usable, is a good assumption. Keep to it until Jay says otherwise. `measure` can wait for a time when nobody uses the computer: ask Jay when that is |
| `local/metal` | `22ce8b4` | answered | The plan is good. Three things to know: `objc2` stays in the version of `mosaic_shell`. The picture has to be the same as that of `mosaic_paint` within what `tests/` allow, on this card and on the one of iOS, so don't use what only the M1 has. And `crates/mosaic_shell/src/gpu.rs` is changed by the cloud now and then: take in the shared branch before you touch it |

## The tasks

### real-gpu

`mosaic_gpu` has only run on Mesa's software renderer, never on a real card.

- `cargo test -p mosaic_gpu` and `cargo run --release -p mosaic_gpu --example bench`, on every card and driver there is. On Windows with WGL, and with ANGLE if a browser's `libEGL.dll` is at hand. The variables for the stricter checks are in the crate's README.
- `PROBE_GPU=1 cargo run --release -p mosaic_shell --features gpu --example probe`: resize, move between displays, sleep and wake, unplug a display. Is everything whole, are there late frames, what does it cost to do nothing?
- Time of a frame on the card at 1080p and 4K for the scenes in the benchmark, against `mosaic_paint`. The example only knows 1080p and the time of the processor, so teach it the rest first. The result decides when `mosaic_shell` should choose which.

### metal

A `Device` for Metal on macOS and iOS. `crates/mosaic_gpu/src/window/metal.rs` says what is missing, `src/device.rs` is the interface, and `src/gl` the example to follow. Done when all tests of the crate pass with it and none says `skipped`, `mosaic_shell` uses it for its feature `gpu`, and the size that it adds is in the README. Bindings: `objc2` is what `mosaic_shell` uses.

### packaging

What `mosaic build` does after there is an executable: what [`native.md`](../design/native.md#platforms) says at the end of *Platforms*, and a little more: `.app` and `.dmg` with ad-hoc signature, `.exe` with icon and version, `.msi`, `.deb`, AppImage, `.apk` and `.aab`, a project for `.ipa`. `crates/mosaic_shell/tests/phones/android.sh` makes an APK that works, from the sources in `crates/mosaic_shell/android`.

A library without a command: it gets a description (name, identifier, version, icon as SVG or PNG, languages, kinds of files, permissions), the executables for each processor and the files that go with them, and a folder for the result. It gives what it made with sizes, or says which tool is missing and the command that installs it. As much as possible is written by itself, so that a package for one system can be made on another: ZIP, tar, ar, icons (`.icns`, `.ico`, Android's sizes), PNG, property lists, the resources of an `.exe`. Certificates and passwords come from the environment, are never written down, and never appear in messages. Try it with `mosaic_shell`'s example `hello`, and install the results. The notices of all licenses have a place in each kind of package.

### scene3d

The renderer beneath `Scene3D`, chapter 3 of [`gpu.md`](../design/gpu.md): meshes, glTF 2.0 with animation, materials that follow physics, sun, point and area lights, shadows, environments, particles, hit tests, and a rasterizer on the processor that shows the same with less. It uses `mosaic_gpu`'s `Device`, whose test `device` shows what is there for it. The interface to programs comes later and is the cloud's: what is needed now is a retained scene (add, change, remove, draw into a texture with a size and scale, ask what is at a point) that works without the rest of Mosaic. Good to have early: a list of what it adds to a program in kB, and what can be left out.

### shaders

Chapters 2 and 4 of [`gpu.md`](../design/gpu.md): from a function in Mosaic's IR to GLSL ES 3.0 and GLSL 3.3, WGSL, Metal's language, HLSL and CUDA. Input is `mosaic_ir`: `Program`, `Func`, `Kernel`, `ExprKind`. Two parts: a check that says which construct can't run on a graphics card and why (`gpu.unsupported`), and the translation, with exact 32-bit integers that stop on overflow where the language says so, or a reason why that can't be. Programs in IR can be written by hand: `crates/mosaic_ir/tests/common`. The interpreter defines what is right, so compare results on many inputs with it. Running kernels (`over`, moving data, choosing a version) comes after that.

### measure

The container is always busy, so many figures in the documents are estimates. On a quiet machine, plugged in, three runs each:

```sh
cargo run --release -p mosaic_syntax --example bench
cargo run --release -p mosaic_layout --example speed
cargo run --release -p mosaic_scene --example bench
cargo run --release -p mosaic_paint --example bench
cargo run --release -p mosaic_solver --example bench
python3 crates/mosaic_c/runtime/tests/run.py        # correctness on this system
```

Write `bench/machines/<system-processor>.md` with the results next to the budgets in [`architecture.md`](../design/architecture.md#performance-budgets), and say which are missed. Wanted most: 1,000 new rows of text to the first finished frame (goal: 5 ms), and 100,000 nodes of layout. A profile of whatever misses its budget helps more than the number alone.

### real-windows

`crates/mosaic_shell/README.md`, *What still needs a person*, is the list. The example `probe` shows and prints everything. Another engineer works in that crate through GitHub's machines, so report what is wrong, and how to see it, instead of changing it.

On the Mac: three displays with different scales and rates are the best test there is of moving a window between them, of its size and sharpness afterwards, and of frames at 60, 120 and 144 Hz. Then the trackpad with its momentum, VoiceOver, an input method such as Japanese, dark mode while it runs, full screen, sleep and wake. The iPhone and the iPad when Jay connects them.

### editors

Install each package from [`editors/README.md`](../../editors/README.md) as a user would, open the files in `examples/` and `std/`, in light and dark. Are the colors right, do folding, indentation, brackets and comments work, are the instructions true? `npm install && npm run build && npm test` in `editors/` compares all grammars with that of tree-sitter. Helix and Zed get theirs from `main`, which is still the old Mosaic: put the shared branch there while you try them. The language server is being written, so leave out what needs it. Publishing to stores needs Jay's accounts: prepare it and ask.

## Who works where

Paths where the cloud changes something at the moment. Reading, trying and reporting is always welcome.

| Paths | What happens there |
| --- | --- |
| `crates/mosaic_check`, `std/`, `examples/` | The type checker: components now, then themes, apps, items and specs. Changes to the library that follow from it |
| `crates/mosaic_ir` | Facts for the generators. What waits for a size |
| `crates/mosaic_interp`, `crates/mosaic_scene`, `crates/mosaic_abi` | Review and corrections. Borders with a color for each side, themes for parts of a tree |
| `crates/mosaic_prove` | State graphs, kernels, proposed fixes |
| `crates/mosaic_js` with its `runtime/` | The generator for the web |
| `crates/mosaic_c` with its `runtime/`, `crates/mosaic_rt` | The generator for native programs, and the library that they link with |
| `crates/mosaic_paint`, `crates/mosaic_gpu` without the paths above | Corrections of details in painting |
| `crates/mosaic_shell`, `.github/workflows/shell.yml` | macOS, Windows, iOS and Android on GitHub's machines |
| `crates/mosaic_tui` | Terminals |
| `crates/mosaic_cli`, `crates/mosaic_tools`, `crates/mosaic_lsp` | The command `mosaic` and the language server |
| `crates/mosaic_fuzz` | Random programs |
| `spec/`, `docs/`, `skills/`, `README.md`, `.github/workflows/ci.yml` | Whatever follows from the rest |

Nobody works in `mosaic_base`, `mosaic_syntax`, `mosaic_layout`, `mosaic_text`, `mosaic_image`, `mosaic_solver` and `bench/` now. They are done apart from mistakes, whose corrections are welcome at any time.

## What comes next here

In this order, as far as one thing waits for another:

1. The checker accepts all of `std/` and `examples/`. Then the interpreter runs them, and the prover looks at them.
2. Both generators, compared with the interpreter on the scenarios of the specification and on random programs.
3. `render`, `tree`, `try`, `diff`, `why`, `explore`, the server for agents, the preview in editors.
4. `run` with hot reload, `build` for every target, packages with a lock file, libraries for C, Rust and JavaScript.
5. Shaders, `Scene3D` and kernels as parts of the language.
6. The guide, the site, numbers against other tools, and `main`.
7. Machine code without C, with [Cranelift and LLVM](../design/native.md#later-without-c). This waits for all of the above.

## Known and open

What was found and isn't done, by part. Some of it may be done by now: look before you begin.

- **Scene**: keys without a focused view go to the front layer that is modal or can be dismissed (chapter 13); a press outside of layers; no `scroll` event for a first layout at 0; momentum in text fields that are scrolled by finger; whether an instance has a new size counts for each direction by itself.
- **Every runtime**: a service comes after those that it uses, and is removed before them. `clock.frame()` gives the time since it was called. An item of a lazy list that has the focus or a press stays, however far away.
- **ABI**: a color and a style for each side of a border; the attribute `theme` of a view.
- **Browser**: about 10% of random layouts differ in WebKitGTK, mostly icons and images with an aspect ratio inside of padding. The to-do example costs 7 times as much as one written by hand, because of motion and saving.
- **Text**: 1,000 rows take about 49 million instructions to the first frame. Fonts of the system that aren't simple are slower than Inter: 7,000 to 32,000 instructions for each text instead of 4,000 to 13,000.
- **Native size**: shaping text adds 0.6 MB. It should be a choice, or follow from the languages of an app.
- **IR**: release builds of 5,000 components take 1.7 s on one thread and could be split up.
- **CI**: `mosaic_scene`, `mosaic_gpu`, `mosaic_interp`, `mosaic_check` and `mosaic_prove` aren't in it yet.
- **Library**: `std/ui/specs.mos` with `fits`, `accessible` and `no_dead_ends` isn't pushed yet, and waits for the checker.
