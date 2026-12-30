# Scenes in pages

Status: ready
Updated: 2026-12-30 20:25 UTC
Paths: `crates/mosaic_stage` (new), `crates/mosaic_motion` (new, out of `mosaic_scene`), `crates/mosaic_js` (scenes only), `crates/mosaic_space`, `crates/mosaic_ir/src/scenes.rs`, `crates/mosaic_tools/src/build`, `crates/mosaic_c/src/whole/library.rs`, `tools/libraries.py`, `docs/design/space.md`

The rest of step 8 of [space.md](../../design/space.md): `Scene3D` and all things in space for web pages. `MOS_INTERFACE` 62 was kept for this and isn't needed. Lines (`Line`) work on pages, too.

## How it is built

- **Things are elements.** A scene is a `<div>` with a `<canvas>`, and each thing in it a `<div>` without a box. So `if`, `for`, handlers, names, roles, the focus and keys are those that pages had already. What a thing shows is told to a WebAssembly module as numbers.
- **The module is `mosaic_stage`**: `mosaic_space`, which the interpreter and native programs use, the motion of `mosaic_scene`, which is a crate of its own now (`mosaic_motion`), and a list of messages. It keeps, moves and paints things, and says what is at a point.
- **It comes with the first scene in sight.** `scene.wasm` paints with WebGL 2 into one canvas that isn't in the page, and each scene copies its picture from there. Where there is no WebGL 2, `soft.wasm` paints with the processor. A page loads one of them.
- **Pins** are layers that `transform` moves. A thing with a name, a role or a place for Tab gets a box around its picture that no pointer meets, for screen readers and for the ring.
- **An event of a scene** becomes one of the thing under the pointer, before anybody hears of it.

### How the module gets into the compiler

An installed `mosaic` has it finished, as it has the libraries of native programs: `tools/libraries.py` puts four files into `lib/mosaic/wasm32-unknown-unknown`, with and without WebGL, and with and without what reads models. `mosaic build` copies the two that a program needs.
Without them, as after `cargo install` or in a checkout, `mosaic build` calls `crates/mosaic_stage/tools/build.py` once and keeps the result, which is what it does for native programs too. That needs Rust's target `wasm32-unknown-unknown`. `/rust-toolchain.toml` asks for it now, so rustup gets it by itself with the next command in the source, also for a toolchain that was there before. It doesn't if `RUSTUP_TOOLCHAIN` names one, if `RUSTUP_AUTO_INSTALL=0`, or if Rust isn't from rustup. Then the message says `rustup target add wasm32-unknown-unknown`. The addresses in the script have a number for what is in the files, so no browser takes an old one.

Two other ways are worse: a file in the repository would be half a megabyte more with every change, and nobody would see whether it fits the source. A `build.rs` would make everybody who builds `mosaic` wait for it and need the target.

## Done

- Everything of space.md that is built works on pages: things, lines, lamps, pins, figures and limbs, cameras, motion, `enter` and `exit`, pictures and models, presses, drags, the wheel and camera hands, the focus, names, and `cursor` of things. `ModelData.read` works in programs without a scene, too.
- The refusals for pages are gone. Terminals and the playground still refuse, with words of their own.
- **Repaired in the interpreter and in native programs:** when something else came to be under a mouse that stays, a scene without pins didn't look again, so `hovered` and `on hover` came only with the next move. The random comparison has found it. The new test is in `reach.mos`.

### Sizes

With every file compressed with Brotli. The modules are those of the package that *Tool* 52823805840 has made for Linux. The other systems' differ by up to 140 bytes. In a checkout without `rust-src` they are larger, `scene.wasm` 448 355.

| | Bytes | Compressed |
| --- | --- | --- |
| Script of a page with one ball | 16 128 | 7 041 |
| The same with a camera for people | 28 583 | 11 747 |
| Script of a counter, and with a ball to click and that camera, too | 3 484 and 29 398 | 1 607 and 12 025 |
| `scene.js`, which connects WebGL | 4 254 | 1 684 |
| `scene.wasm`, with models | 370 307, 586 220 | 133 684, 216 086 |
| `soft.wasm`, with models | 337 517, 557 625 | 127 161, 211 528 |

A page without a scene has none of this: all golden files of `mosaic_js` are as they were. A program that nobody can press or turn leaves out what finds things under the pointer.

### Where pages differ

- Edges that WebGL paints differ by a pixel here and there, as on every graphics card. What `soft.wasm` paints is the same as in the interpreter.
- A pin that sticks out of its scene is over what comes after the scene. In the interpreter, that is over the pin.
- When somebody presses what already has the focus by a key, browsers go on to show the ring. That is so for all views.

### Not built

From the plan in [gpu.md](../../design/gpu.md): pictures of scenes far from the screen aren't given back, so each scene that was seen keeps its canvas. Scenes that were never in sight are empty on paper. The first picture isn't in the HTML: until the module is there, and without scripts, a scene has its size and its background.

## How it was tested

On Linux, in Chromium, with the state of `local/next-main` from 4f046d073, unless something else is said.

- **Pictures against those of the interpreter** (`mosaic_js --test scenes`, 14 passed): five programs made for this, with things that stand still, motion, hands, a finger and pins, and the scenes of `chart.mos`, `themes.mos` and `walk.mos`, which has the lines. The gallery is compared in `--test views`. With the processor, a color may differ by 3 of 255. For WebGL see below.
- **Test blocks on pages**: those of `reach`, `rain`, `tower`, `model`, `product`, `preview` and `walk` pass, 23 in all. Their pictures aren't compared.
- **Random scenes with random hands** (`random_scenes`): 60 programs with 12 steps each, seeds 0 to 59, are the same after every step in Chromium and in WebKit, half of them with WebGL and half with the processor. They have lines, too. Before they did, 120 others were the same with the processor in Chromium, and 60 with each of the two in WebKit. `SCENES`, `SEED` and `BY=card` or `BY=soft` ask for more; by itself, the test takes 12. In this comparison, 1 ms passes after each step, and the row under the scene is a layer. Without the first, the two were asked at different moments of a motion, and without the second, pins outside of their scene differ as said above.
- **An earlier version of this report said that half of the 120 programs had WebGL. That was wrong.** All had the processor, and half were development builds. The test takes turns with both now.
- **What counts as different with WebGL** is stricter now. A color may be 40 of 255 beside everything between the pixels next to it in the wanted picture, and 100 pixels may be anything. Before, 200 pixels could be anything, and one upright edge alone was 130 in Chromium. In 780 pictures of Chromium it is 19 pixels at most, in WebKit none, and in Firefox 66, where a translucent and a solid face lie in each other.
- **After the merge of 4f046d073**: all of `mosaic_js` (263 passed, 6 are ignored), `mosaic_scene`, `mosaic_stage`, `mosaic_motion` and `mosaic_space` (729), `mosaic_interp` with `check` (557, 2 are ignored), the golden files of `mosaic_check`, `mosaic_c` and `mosaic_js`, which stay as they are, and all examples as pages (`run.py --target web`): 38 are fine, 10 aren't meant for pages.
- **On GitHub**, with c79a52ae5: *Tool* 52823805840 for all systems is green, and each package has the four files. The one for Linux builds a page with a scene without Rust. *Whole* 52823809856: all is green, *Web* with the scenes among it, but for *Prover* and *Random programs*. Those failed for what 4f046d073 brought, and `main` has the repairs (b511dc4f2, f2eae0526, 0a90b3430).
- With the state before that merge: `mosaic_c --test programs` with `scenes` and `blocks_with_scenes`, `mosaic_cli --test program` with `space`, `scene` and `model`, the test of scenes in `mosaic_play`, and all of `mosaic_tools` and `mosaic_ir`. The new test in `reach.mos` fails without the repair.
- By hand, before the last merge: a scene gets a new size with its window, and has the same picture after the browser took the context away and gave it back.
- An installed `mosaic`: with the four files from `tools/libraries.py` beside it, and without Cargo and Python, it builds pages with exactly these files.
- Two builds of the module at the same time took the module of each other, and `soft.wasm` was the one with WebGL. Each choice of features has a folder of its own now. Four at once, twice, were right.
- `cargo fmt --check` and `clippy -D warnings` for all crates that changed, with Rust 1.101 and with 1.100.1, which GitHub has.

### Other browsers

`MOSAIC_ENGINE=firefox MOSAIC_PLAYWRIGHT=window` takes Playwright's own Firefox now, and `webkit` its WebKit. Neither needs a driver.

- **WebKit 27.2** (`MOSAIC_PLAYWRIGHT=1`, without a window) has WebGL 2, so it was tried with it and without. The scripted scene tests and the random programs passed with both, with drags that go out of the window. That of the finger is left out, because Playwright has fingers that move only in Chromium. It needs `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1` here, because its other build, the one with a window, lacks GTK 4.
- **As a phone** (Playwright's iPhone 15: WebKit with 3 pixels for a px, and touch): `tower`, `rain` and `product` are sharp and fit, and a tap puts a slab down and shows the number of a bar.
- **Other page tests in WebKit**: `pixels`, `looks`, `places`, `seams`, `leaving`, `again` and all of `views` but two passed, and there the examples and the test blocks of the interpreter. `shows_the_same` needs WebDriver to ask for roles, which Playwright's WebKit doesn't have, and `measure.mos` finds a text 94.25px wide in place of 105. The tests of the page runtime (events, layers, focus, scrolling, motion) fail in the same places as in the state without scenes: see *For others*.
- **Firefox 162**: the same 14 tests with 60 random programs, half of them with WebGL. On Linux it has WebGL 2 only with a window, so it ran under `xvfb-run`, with Mesa painting in software. Random drags stay in the window there: Playwright's Firefox tells a page nothing of a mouse outside of it, nor that it is released, also a page without Mosaic.
- **`tower`, `product` and `rain`** look the same in the interpreter, Chromium, Firefox and WebKit. I looked at all, with WebGL and without. In the parts without words, no pixel differs by more than 16 % of a color, but for 29 at edges in Chromium with WebGL. Words have another font in browsers.

**Repaired:** a finger that went sideways over a scene with a camera often turned nothing. The camera lets one movement pass, so that a thing inside can take it, and by then the browser had taken the finger to scroll. A scene with a camera says now with `touch-action` what is its own before a finger moves: everything, or, inside of something that scrolls, all but up and down. The new test `a_finger_turns_a_scene` fails without it. It was found in Chromium; WebKit for Linux has no fingers that move.

**Repaired:** after a press on a thing that is no stop for Tab, Tab began at the first stop of the page in WebKit, and so in Safari, in place of the next one. Safari forgets the place of something that loses the focus, but not of something that goes away with it. Random program 56 has found it, and `hands_on_a_scene` tests it now.

**Nobody has tried** Safari itself, a real phone, a real graphics card, or a screen reader. **On an iPhone, a finger that turns the camera of `product`, and one that scrolls a page over a scene, should be tried first.** How smooth many scenes are wasn't measured.

## Questions

None that hold this up. Whether pictures far from the screen should be given back, and the first picture be in the HTML, can be decided later.

## For others

- **`works_of_native_programs`** (`mosaic_js --test workers`, the program `threads.mos`, which has no scene) hung once. Node 22.24 had three timers that were due, and never ran them, which a debugger showed. 1,200 more runs of the same cases ended, and so did the test when it was repeated.
- `texts_of_numbers_and_dates` in `mosaic_tools/src/build/device/tests.rs:406` failed once with "text file busy", when it started the program that it had just written. It passed alone and the next time.
- **Repaired in `crates/mosaic_rt/tools/build.py`** (fc454f6ac, applies to 3ba2de91e by itself): two builds at the same time could take the library of each other. With two real builds of `command-line,kernels` and `images,terminal,kernels`, one got the wrong library in 11 of 20 rounds, and both ended well. Cargo puts all of them at the same path, and the script copied it after Cargo's lock had ended. The locks in `mosaic_c` are only for the same library. It happens when Cargo has both compiled already and the folder of `mosaic` doesn't have them. The script has a lock of its own now: 80 rounds were right. The new test is in `mosaic_rt/tests/build.rs`. On Windows, the lock is another one, which nobody has tried.
- **In WebKit, tests of the page runtime fail that have nothing to do with scenes**, the same ones in the state of 48714cafe: presses that follow each other aren't counted, `on click` doesn't say that it came from the keyboard, a press outside doesn't close a layer, Enter doesn't send with `enter_submits`, moved rows lose the focus and what is scrolled, a lazy list lets go of what has the focus, and files, the clipboard and `http` in `platform.page.js`. Some may be how Playwright's WebKit is driven, and nobody has looked at each. `runtime/tests/run.mjs` only starts Chromium; I changed the name of the browser in a copy.
- `mosaic_gpu/web/gl.js` asks for `WEBGL_debug_renderer_info`. Firefox writes into its console that this is old, for everybody who opens a page with a scene.
- `cargo clippy -p mosaic_play --features web` alone finds `file` and `has_app` unused. With `show`, it doesn't.
- The workflows need the small patch below. I haven't changed them.

### Patch for the workflows

For `ci.yml` alone, at 4f046d073: the three crates that no list has, and what is only compiled for pages. Without it everything works, and these are tested only by the tests of other crates. It was never run on GitHub.

`rust-toolchain.toml` counts for the caches of `Swatinem/rust-cache`, so the first run of each job begins without one.

```diff
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -25,3 +25,3 @@ env:
   # The parts that are finished. The others join as they are, until this can be `--workspace`.
-  PARTS: -p mosaic_base -p mosaic_abi -p mosaic_syntax -p mosaic_ir -p mosaic_layout -p mosaic_text -p mosaic_paint -p mosaic_image -p mosaic_solver -p mosaic_bundle -p mosaic_package -p mosaic_shader -p mosaic_compute -p mosaic_3d -p mosaic_locale -p mosaic_media
+  PARTS: -p mosaic_base -p mosaic_abi -p mosaic_syntax -p mosaic_ir -p mosaic_layout -p mosaic_text -p mosaic_paint -p mosaic_image -p mosaic_solver -p mosaic_bundle -p mosaic_package -p mosaic_shader -p mosaic_compute -p mosaic_3d -p mosaic_space -p mosaic_motion -p mosaic_stage -p mosaic_locale -p mosaic_media
 
@@ -40,2 +40,4 @@ jobs:
       - run: cargo check -p mosaic_play --target wasm32-unknown-unknown --features show,web
+      # The same for what paints scenes on pages.
+      - run: cargo check -p mosaic_stage --lib --target wasm32-unknown-unknown --no-default-features --features card,models
 
```
