# Scenes in pages

Status: ready
Updated: 2026-12-30 17:06 UTC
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
| Script of a page with one ball | 16 124 | 7 052 |
| The same with a camera for people | 28 493 | 11 670 |
| Script of a counter, and with a ball to click and that camera, too | 3 484 and 29 308 | 1 607 and 11 980 |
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

## How it was tested

On Linux, in Chromium, with the state of `six-together` from 48714cafe.

- **Pictures against those of the interpreter** (`mosaic_js --test scenes`, 12 passed): four programs made for this, with things that stand still, motion, hands and pins, and the scenes of `chart.mos` and `themes.mos`. The gallery is compared in `--test views`. With the processor, a color may differ by 3 of 255. With WebGL it is 40, and 200 pixels may differ more.
- **Test blocks on pages**: those of `reach`, `rain`, `tower`, `model`, `product` and `preview` pass, 21 in all. Their pictures aren't compared.
- **Random scenes with random hands**: 120 programs with 12 steps each, seeds 0 to 59 and 500 to 559, are the same after every step. Those from 500 on ran before the last merge. Half of them had WebGL and half the processor. `SCENES` and `SEED` ask for others. In this comparison, 1 ms passes after each step, and the row under the scene is a layer. Without the first, the two were asked at different moments of a motion, and without the second, pins outside of their scene differ as said above.
- All of `mosaic_js`: 257 passed, 6 are ignored. The tests of the page runtime (`runtime/tests/run.mjs`) passed.
- `mosaic_interp --test space` 26, `mosaic_c --test programs` with `scenes` and `blocks_with_scenes`, `mosaic_cli --test program` with `space`, `scene` and `model`, the test of scenes in `mosaic_play`, `mosaic_c --test golden`, and all of `mosaic_tools`, `mosaic_scene`, `mosaic_space`, `mosaic_motion`, `mosaic_stage` and `mosaic_ir`: passed. The new test in `reach.mos` fails without the repair.
- By hand, before the last merge: a scene gets a new size with its window, and has the same picture after the browser took the context away and gave it back.
- An installed `mosaic`: with the four files from `tools/libraries.py` beside it, and without Cargo and Python, it builds pages with exactly these files.
- Two builds of the module at the same time took the module of each other, and `soft.wasm` was the one with WebGL. Each choice of features has a folder of its own now. Four at once, twice, were right.
- `cargo fmt --check` and `clippy -D warnings` for all crates that changed, with Rust 1.101 and with 1.100.1, which GitHub has.

### Other browsers

`MOSAIC_ENGINE=firefox MOSAIC_PLAYWRIGHT=window` takes Playwright's own Firefox now, and `webkit` its WebKit. Neither needs a driver.

- **Firefox 162**: the 11 scripted tests of `mosaic_js --test scenes` and 60 random programs (seeds 0 to 59) passed, with the same limits as Chromium, with WebGL and without. On Linux it has WebGL 2 only with a window, so it ran under `xvfb-run`, with Mesa painting in software. Random drags stay in the window there: Playwright's Firefox tells a page nothing of a mouse outside of it, nor that it is released, also a page without Mosaic. So a drag out of the window wasn't tried in Firefox.
- **`tower`, `product` and `rain`** look the same in the interpreter, Chromium and Firefox. I looked at all three, with WebGL and without. In the parts without words, no pixel of what the processor paints differs by more than 16 % of a color, nor does one of Firefox with WebGL. In Chromium with WebGL, up to 29 do, at edges. Words have another font in browsers.
- **WebKit** doesn't start here. Its build without a window lacks `libenchant-2.so.2`, `libepoxy.so.0`, `libevent-2.1.so.7`, `libharfbuzz-icu.so.0`, `libhyphen.so.0`, `libmanette-0.2.so.0`, and of GStreamer `allocators`, `app`, `audio`, `codecparsers`, `fft`, `gl`, `pbutils`, `tag` and `video`. In Ubuntu 24.04 these are the packages `libenchant-2-2 libepoxy0 libevent-2.1-7t64 libharfbuzz-icu0 libhyphen0 libmanette-0.2-0 libgstreamer-plugins-base1.0-0 libgstreamer-gl1.0-0 libgstreamer-plugins-bad1.0-0`. `playwright install --with-deps webkit` on GitHub has them.

**Nobody has tried** Safari or another WebKit, a phone, a real graphics card, or a screen reader. How smooth many scenes are wasn't measured. No release was packed. No run on GitHub was started: `whole.yml` with the parts `web`, `command`, `tools`, `interp` and `native` would be good, after the change to workflows below.

## Questions

None that hold this up. Whether pictures far from the screen should be given back, and the first picture be in the HTML, can be decided later.

## For others

- `texts_of_numbers_and_dates` in `mosaic_tools/src/build/device/tests.rs:406` failed once with "text file busy", when it started the program that it had just written. It passed alone and the next time.
- **Repaired in `crates/mosaic_rt/tools/build.py`** (fc454f6ac, applies to 3ba2de91e by itself): two builds at the same time could take the library of each other. With two real builds of `command-line,kernels` and `images,terminal,kernels`, one got the wrong library in 11 of 20 rounds, and both ended well. Cargo puts all of them at the same path, and the script copied it after Cargo's lock had ended. The locks in `mosaic_c` are only for the same library. It happens when Cargo has both compiled already and the folder of `mosaic` doesn't have them. The script has a lock of its own now: 80 rounds were right. The new test is in `mosaic_rt/tests/build.rs`. On Windows, the lock is another one, which nobody has tried.
- `mosaic_gpu/web/gl.js` asks for `WEBGL_debug_renderer_info`. Firefox writes into its console that this is old, for everybody who opens a page with a scene.
- `cargo clippy -p mosaic_play --features web` alone finds `file` and `has_app` unused. With `show`, it doesn't.
- The workflows need the patch below. I haven't changed them.

### Patch for the workflows

For `local/next-main` at f4c29449f, where `git apply` takes it. It was never run on GitHub.

- `tool.yml`: `tools/libraries.py` stops without the target, so no package would be made.
- `whole.yml`: `Web` fails without it, and `Command` leaves the test of a page with a scene out. `build.yml` does, too.
- `ci.yml`: three crates that no list has, and what is only compiled for pages. Their tests ran only on Linux with x86-64 so far.
- `try.yml`: the same for branches that ask for `mosaic_js` or `mosaic_cli`.
- `pages.yml` needs nothing now, because nothing on the site has a scene. If something gets one, the line `rustup target add wasm32-unknown-unknown` in *Make the playground* has to come before `node site/build.mjs --data`.

```diff
diff --git a/.github/workflows/build.yml b/.github/workflows/build.yml
--- a/.github/workflows/build.yml
+++ b/.github/workflows/build.yml
@@ -56,2 +56,4 @@ jobs:
       - run: rustup component add rust-src
+      # For what paints scenes on pages.
+      - run: rustup target add wasm32-unknown-unknown
       - run: cargo build -p mosaic_cli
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
 
diff --git a/.github/workflows/tool.yml b/.github/workflows/tool.yml
--- a/.github/workflows/tool.yml
+++ b/.github/workflows/tool.yml
@@ -64,3 +64,3 @@ jobs:
       - if: inputs.systems == 'all' || github.ref == 'refs/heads/main'
-        run: rustup component add rust-src && apt-get update -q && apt-get install -qy python3 && python3 tools/libraries.py target/release/lib/mosaic
+        run: rustup component add rust-src && rustup target add wasm32-unknown-unknown && apt-get update -q && apt-get install -qy python3 && python3 tools/libraries.py target/release/lib/mosaic
       - run: mkdir -p target/release/lib && tar -czf mosaic-linux-x64.tar.gz -C target/release mosaic lib -C "$PWD" LICENSE
@@ -94,2 +94,3 @@ jobs:
           rustup component add rust-src
+          rustup target add wasm32-unknown-unknown
           if ! command -v python3 > /dev/null; then apt-get update -q && apt-get install -qy python3; fi
diff --git a/.github/workflows/try.yml b/.github/workflows/try.yml
--- a/.github/workflows/try.yml
+++ b/.github/workflows/try.yml
@@ -97,2 +97,5 @@ jobs:
           echo "MOSAIC_BROWSER=1" >> "$GITHUB_ENV"
+      # For what paints scenes on pages.
+      - if: contains(env.PARTS, 'mosaic_js') || contains(env.PARTS, 'mosaic_cli')
+        run: rustup target add wasm32-unknown-unknown
       - if: inputs.update
diff --git a/.github/workflows/whole.yml b/.github/workflows/whole.yml
--- a/.github/workflows/whole.yml
+++ b/.github/workflows/whole.yml
@@ -59,2 +59,5 @@ jobs:
       - run: sudo apt-get update && sudo apt-get install -y --no-install-recommends clang lld tmux ${{ matrix.packages }}
+      # For what paints scenes on pages.
+      - if: matrix.name == 'Web' || matrix.name == 'Command'
+        run: rustup target add wasm32-unknown-unknown
       # The bundler for tests of the generated code.
```
