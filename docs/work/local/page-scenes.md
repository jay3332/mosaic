# Scenes in pages

Status: working
Updated: 2026-12-30 09:30 UTC
Paths: `crates/mosaic_stage` (new), `crates/mosaic_motion` (new, out of `mosaic_scene`), `crates/mosaic_js` (scenes only), `crates/mosaic_space`, `crates/mosaic_ir/src/scenes.rs`, `crates/mosaic_tools/src/build`, `crates/mosaic_c/src/whole/library.rs`, `tools/libraries.py`, `docs/design/space.md`

The rest of step 8 of [space.md](../../design/space.md): `Scene3D` and all things in space for web pages. `MOS_INTERFACE` 62 was kept for this and isn't needed. Lines (`Line`) come from `local/scene-lines` and aren't built here.

## How it is built

- **Things are elements.** A scene is a `<div>` with a `<canvas>`, and each thing in it a `<div>` without a box. So `if`, `for`, handlers, names, roles, the focus and keys are those that pages had already. What a thing shows is told to a WebAssembly module as numbers.
- **The module is `mosaic_stage`**: `mosaic_space`, which the interpreter and native programs use, the motion of `mosaic_scene`, which is a crate of its own now (`mosaic_motion`), and a list of messages. It keeps, moves and paints things, and says what is at a point.
- **It comes with the first scene in sight.** `scene.wasm` paints with WebGL 2 into one canvas that isn't in the page, and each scene copies its picture from there. Where there is no WebGL 2, `soft.wasm` paints with the processor. A page loads one of them.
- **Pins** are layers that `transform` moves. A thing with a name, a role or a place for Tab gets a box around its picture that no pointer meets, for screen readers and for the ring.
- **An event of a scene** becomes one of the thing under the pointer, before anybody hears of it.

### How the module gets into the compiler

An installed `mosaic` has it finished, as it has the libraries of native programs: `tools/libraries.py` puts four files into `lib/mosaic/wasm32-unknown-unknown`, with and without WebGL, and with and without what reads models. `mosaic build` copies the two that a program needs.
Without them, as after `cargo install` or in a checkout, `mosaic build` calls `crates/mosaic_stage/tools/build.py` once and keeps the result, which is what it does for native programs too. That needs `rustup target add wasm32-unknown-unknown`, and the message says so. The addresses in the script have a number for what is in the files, so no browser takes an old one.

Two other ways are worse: a file in the repository would be half a megabyte more with every change, and nobody would see whether it fits the source. A `build.rs` would make everybody who builds `mosaic` wait for it and need the target.

## Done

- Everything of space.md but `Line` works on pages: things, lamps, pins, figures and limbs, cameras, motion, `enter` and `exit`, pictures and models, presses, drags, the wheel and camera hands, the focus, names, and `cursor` of things. `ModelData.read` works in programs without a scene, too.
- The refusals for pages are gone. Terminals and the playground still refuse, with words of their own.
- **Repaired in the interpreter and in native programs:** when something else came to be under a mouse that stays, a scene without pins didn't look again, so `hovered` and `on hover` came only with the next move. The random comparison has found it. The new test is in `reach.mos`.

### Sizes

A build for release, with every file compressed with Brotli.

| | Bytes | Compressed |
| --- | --- | --- |
| Script of a page with one ball | 16 113 | 7 036 |
| The same with a camera for people | 28 480 | 11 647 |
| Script of a counter, and with a ball to click and that camera, too | 3 484 and 29 295 | 1 607 and 11 968 |
| `scene.js`, which connects WebGL | 4 254 | 1 684 |
| `scene.wasm`, with models | 441 454, 664 222 | 153 816, 235 589 |
| `soft.wasm`, with models | 410 490, 636 195 | 147 928, 231 167 |

A page without a scene has none of this: all golden files of `mosaic_js` are as they were. A program that nobody can press or turn leaves out what finds things under the pointer.

### Where pages differ

- Edges that WebGL paints differ by a pixel here and there, as on every graphics card. What `soft.wasm` paints is the same as in the interpreter.
- A pin that sticks out of its scene is over what comes after the scene. In the interpreter, that is over the pin.
- When somebody presses what already has the focus by a key, browsers go on to show the ring. That is so for all views.

### Not built

From the plan in [gpu.md](../../design/gpu.md): pictures of scenes far from the screen aren't given back, so each scene that was seen keeps its canvas. Scenes that were never in sight are empty on paper. The first picture isn't in the HTML: until the module is there, and without scripts, a scene has its size and its background.

## For others

- `.github/workflows/tool.yml` calls `tools/libraries.py`, which needs `rustup target add wasm32-unknown-unknown` now. So do the parts `web` and `command` of `whole.yml`. I haven't changed them.
