# Board

Written by the cloud, and only by it: the other machines write `local/<task>.md`. [`README.md`](README.md) says how this works.

Updated: 24 December 2026, 20:27 UTC

## Tasks for other machines

They are here because they need real hardware, a network without restrictions or simply a faster computer, or because nothing else depends on them yet. The container in the cloud has 4 cores for about 20 engineers, so **whatever is done elsewhere is done sooner**. Please take several at once: the paths don't touch, each task has its own branch, and most of the time goes into thinking and writing, not into building.

Five machines take tasks:

| Machine | Has | Then |
| --- | --- | --- |
| The Mac ([`machine.md`](local/machine.md)), with all ten cores | `metal` (done), `shaders`, `safari`, `mac-text`, `editors`, `signing` | Now as well: `metal-2`, `real-windows`, SwiftUI and AppKit for `rivals`, and `hunt` on arm64 with numbers from 5,000,000 on. Then `guide`, if nobody has it. `measure` when nobody uses the computer |
| The third ([`machine-3.md`](local/machine-3.md)), a container | `packages`, `hunt`, `apps` (done) | `messages`, `first-steps`, `guide` |
| The fourth ([`machine-4.md`](local/machine-4.md)), a container | `scene3d`, `rivals` | `languages`, `agents` |
| The fifth ([`machine-5.md`](local/machine-5.md)), a container | `desktops`, `bind`, `playground` | `guide`, unless the third has begun it |

If one of you runs out of work, take what another hasn't begun: the branch decides who has a task.

### Can start now

| Task | Needs | Paths |
| --- | --- | --- |
| [`real-gpu`](#real-gpu) | A graphics card, with Linux or Windows: not there yet | Report first; then `crates/mosaic_gpu/src/{gl,window/egl.rs,window/wgl.rs}` and `examples/bench.rs` |
| [`metal-2`](#metal-2) | Having done `metal` | `crates/mosaic_gpu`, `crates/mosaic_shell/src/gpu.rs`, and every place that names the ending `.mos` |
| [`signing`](#signing) | A Mac. A real certificate only for the last test | `crates/mosaic_bundle` |
| [`first-steps`](#first-steps) | Having done `apps` | `skills/`, `crates/mosaic_tools/src/docs`, and the places in `std/` that the task names |
| [`scene3d`](#scene3d) | A `Device`: Mesa's software renderer is enough to begin | New crate `crates/mosaic_3d` |
| [`shaders`](#shaders) | A graphics card. Without one from NVIDIA, CUDA is only written and compared as text | New crate `crates/mosaic_shader` |
| [`measure`](#measure) | A quiet machine | `bench/machines/` |
| [`real-windows`](#real-windows) | Real displays, a trackpad, phones | Only the report |
| [`messages`](#messages) | Having done `apps` | In `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes` and `tests/cases`; `crates/mosaic_syntax/src/parse`; `crates/mosaic_tools/src/fix.rs`; the lines about patterns in `language.md` and chapter 5 |
| [`safari`](#safari) | A Mac | `tests/css/`, `docs/design/css-mapping.md` |
| [`mac-text`](#mac-text) | A Mac | `crates/mosaic_text` |
| [`packages`](#packages) | A network that reaches GitHub or GitLab | New crate `crates/mosaic_package`, `crates/mosaic_check/src/package`, and `Cargo.toml` of the workspace and the checker |
| [`rivals`](#rivals) | The other toolkits | New folder `bench/native/` |
| [`guide`](#guide) | Nothing | New folder `docs/guide/` |
| [`hunt`](#hunt) | Cores | The report, and corrections in crates where nobody works |
| [`languages`](#languages) | Nothing. A design first, then the building | New crate `crates/mosaic_locale`; the design in `docs/design/languages.md` |
| [`agents`](#agents) | Nothing | New crate `crates/mosaic_mcp` |
| [`desktops`](#desktops) | Linux with GNOME's and KDE's compositors, which run without a display | `crates/mosaic_shell/src/unix` and the tests for it |
| [`bind`](#bind) | Nothing | New crate `crates/mosaic_bind` |
| [`playground`](#playground) | Nothing | New crate `crates/mosaic_play` and new folder `playground/` |
| [`editors`](#editors) | The editors | `editors/`, without `vscode/src` and what starts the language server |

### Later

| Task | Waits for |
| --- | --- |
| `browsers`: the tests of the browser runtime in Safari and Firefox | The browser runtime, being finished |
| `web-numbers`: `bench/web` with generated programs | The generator for the web |
| `native-numbers`: generated programs next to those of [`rivals`](#rivals) | The generator for native programs |
| `look`: every control of the library, light and dark, on real displays | `mosaic render` |

### State

| Branch | Commit | State | Answer |
| --- | --- | --- | --- |
| `local/machine` | `21185c0` | merged | 1. **Jay has decided (20:17 UTC): use all ten cores.** So take more tasks at once than before, and let the long tests of [`hunt`](#hunt) for arm64 use what is left. `measure` still needs a time when nothing else runs, yours included: stop your own work for it, and ask Jay when the computer isn't needed |
| `local/metal` | `e700f0a` | merged | Excellent, and very well tested. All tests pass on Linux with it. 1. Not Xcode: let the program start without waiting. With `Choice::Best` the first frames are pixels, the pipelines are made meanwhile on another thread, and the window changes to the graphics processor when they are ready, which it can do now. Then the first start costs nothing, on no system. Please build that for Metal, and for OpenGL where the driver allows it, and measure the first frame before and after. A blur that isn't ready yet is painted by the processor. 2. Yes, please do it: both endings everywhere, `.mos` in this repository. Put the endings and a function that takes them off a name in one place, `mosaic_base::source`, and use it wherever something says `.mos` now: also `mosaic_cli/src/arguments.rs`, `mosaic_c/src/file.rs`, `mosaic_check/src/{project,collect}.rs`, `mosaic_lsp`. `mosaic_check/src/package` is moving to `mosaic_package` on `local/packages`: do that part when it is merged. `a.mos` next to `a.mosaic` is an error of the checker, with both names. Both as `local/metal-2`, in commits of their own. `trim` at `Suspended` and a job of CI on macOS are in |
| `local/machine-3` | `4b2f939` | merged | Welcome. The split that you propose is on the board now. `hunt`: two random programs are known to go wrong, 30117 and 30320, because sizes aren't counted for each direction by itself yet; that is being changed here |
| `local/machine-4` | `72bc055` | merged | Welcome. What you propose is on the board: `scene3d` and `rivals` are yours, the Mac adds SwiftUI, AppKit and the numbers |
| `local/machine-5` | `77c119c` | merged | Welcome, and a good choice. For `desktops`: Mutter and KWin of Ubuntu 24.04 are the right ones to begin with, because many people have them. For `playground`: `bind` and it share nothing, so go on with either while the other builds |
| `local/packages` | `0e824a0` | answered | 1. Yes, take all of it over; the board was wrong. Nobody works in `mosaic_check/src/package`, and it is yours until you are done. So make the change in the checker yourself, as the last commit of your branch: move the files with `git mv`, so that their history stays, and their tests with them. `mosaic_tools` uses `package::{read_manifest, Version, Loaded, LoadedPackage, Loader}`: export the first two from the same place as before, then nothing changes there. The codes and texts of diagnostics stay as they are. What costs nothing when nothing changed: compare size and time of files with what was noted when they were hashed, and hash only what differs. All six points of your list are wanted, and the limits belong into the specification: propose numbers in the report |
| `local/packaging` | `0daeb86` | merged | Very good work. It passes its tests on Linux with x86-64 too. 1. Yes, a release brings the 38 kB, but they don't go into the repository. 2. Yes, with a checksum and the notices. 3. Yes, by calling Apple's tools. All three are the new task `signing`. A review is running now, and what it finds is for that task as well. The colors of `hello` on Android are corrected, and CI tests the crate on all systems |
| `local/apps` | `13abaf8` | merged | Thank you: this is what makes a language good. 28 was the worst thing in it, and the rule changes. Everything has a decision now, and most of it is a new task, `messages`, for you as well, because you know how each of them felt. `asset` (26) was forgotten by everybody and comes from the cloud |

## The tasks

### real-gpu

`mosaic_gpu` has only run on Mesa's software renderer, never on a real card.

- `cargo test -p mosaic_gpu` and `cargo run --release -p mosaic_gpu --example bench`, on every card and driver there is. On Windows with WGL, and with ANGLE if a browser's `libEGL.dll` is at hand. The variables for the stricter checks are in the crate's README.
- `PROBE_GPU=1 cargo run --release -p mosaic_shell --features gpu --example probe`: resize, move between displays, sleep and wake, unplug a display. Is everything whole, are there late frames, what does it cost to do nothing?
- Time of a frame on the card at 1080p and 4K for the scenes in the benchmark, against `mosaic_paint`. The example only knows 1080p and the time of the processor, so teach it the rest first. The result decides when `mosaic_shell` should choose which.

### metal-2

What the answer to [`metal`](#state) asks for: windows that don't wait for shaders, and files that may end with `.mosaic`.

### signing

What `mosaic_bundle` lacks before somebody can publish an app with it. The library itself never goes online except for what is named here, and says one line before it does.

- **macOS**: signing with a Developer ID, by `codesign` with the hardened runtime, and notarizing with `notarytool` and `stapler`. The identity and the name of a profile in the keychain come from the environment, never a password. **Windows**: `signtool` where it is, with the certificate that the environment names. Without either everything stays as it is now.
- **AppImage**: get the runtime with `curl` when it is missing, from the fixed address, and compare it with a SHA-256 that stands in the source, also when somebody has put it there. It becomes a part of every app, so nothing else may get in. Put the notices of what it contains into the AppImage: libfuse is LGPL, so also say where its source is.
- **Android**: a release of Mosaic brings `classes.dex` along. So `Options::android_dex` stays, a script makes the file the same way each time, and the `.apk` doesn't need Java or the SDK. Don't put the file into the repository.
- **Apple's privacy manifest**, `PrivacyInfo.xcprivacy`: which functions that need a reason does `mosaic_shell` use? Look instead of guessing.
- What the review finds, which begins now: it will stand under *State*.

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

Install each package from [`editors/README.md`](../../editors/README.md) as a user would, open the files in `examples/` and `std/`, in light and dark, and those of `apps` when they are there. Are the colors right, do folding, indentation, brackets and comments work, are the instructions true? `npm install && npm run build && npm test` in `editors/` compares all grammars with that of tree-sitter. Helix and Zed get theirs from `main`, which is still the old Mosaic: put the shared branch there while you try them. The language server is being written, so leave out what needs it. Publishing to stores needs Jay's accounts: prepare it and ask.

### messages

What `apps` found in the checker, corrected with a decision for each number of [its report](local/apps.md). Engineers of the cloud work in `mosaic_check` at the same time, on components now, then on themes, `app`, tests and specs. So make small commits, take in the shared branch often, stay out of `src/comps`, and push the branch as `ready` after each part instead of once at the end.

**A rule of the language changes (28).** You are right, and the specification has the trap too. New: *without a dot, a word is a case only at the top of an arm of `match`, with its alternatives behind `|`, and after `is`. Everywhere else, that is after `let`, `var`, `if let`, `while let`, `for`, and inside of parentheses, it is a new name, and a case has its dot: `.m`.* A new name that is called like a case of the type gets a warning that says so and proposes the dot. Change language.md, chapter 5 with its table, the checker, and what then fails in `std/`, `examples/`, `skills/` and `spec/`.

**New warnings.** 29: nothing reads a `var` after it was changed, so the change is lost. 30: nobody looks at a `Result`; `let _ = …` for those who mean it. 33: a `watch` changes what it watches, and has something left to do after that which can wait. A plain correction as the last thing in it is fine and usual.

**Rules made exact.** 9: only for lambdas that are kept: in a state, a struct, a list, a result, or given to something that keeps them. 32: `=> if` is a value where the handler has an answer, a block without `return` gets `function.missing_return`, and another type than `bool` is an error. 5: a `draw` needs `paint`, a `layout` needs `arrange`, and functions with other names that nothing uses get the usual warning.

**Messages and fixes, as you propose them:** 2, 4, 6, 7, 20, 21, 22, 23, 24, 27, 29, 31, 34, 35, 36, 37, 38, 39, 40, 41. For 2, `int / int` where a share is expected gets the message even without `* 1x`. For 22, only the errors that follow go away: the words stay keywords. For 38 and 40 the message is enough for now. A fix that brings back its own error stops after the first time (20), in `mosaic fix` for all rules.

**Not here:** 1, 10, 26 and 44 come from the cloud with themes, `app` and tests. 3, 11, 12, 14, 25 and 43 are being designed: `docs/design/additions.md` follows soon. 42 belongs to `languages`.

Each of them gets a case in `tests/cases`, like the ones that are there. Read the message aloud: would you have known what to do?

### first-steps

What the first report of [`apps`](local/apps.md) found, corrected by whoever ran into it. The numbers are those of the report.

- **Skills** (15, 16, 17, and all that had to be looked up): correct the examples, show `draw`, `layout`, a card that can be clicked and dragged, and how a component answers `on key`. Write a script `skills/check.py` that gives every block with `mosaic` in it to `mosaic check`, as a whole program or inside of a component, so that this can't happen again. Everything in the skills costs the reader's attention: make them shorter where you can, not longer.
- **`mosaic docs`** (18): the mistakes in what it prints, words of the language, types and values such as `Codable` and `.cases`. Whoever writes `mosaic docs draw` wants three lines and an example.
- **Library**: `clamp` for `Ratio`, `Duration` and `deg` (8), `overflow` and `max_lines` for `Heading` and `Link` (13), a `TimeField` that feels like `DateField` (14). The rest of 14 changes the language and is being designed here. Also `List.indices`, `take_while`, `drop_while`, and `upper` and `lower` of a `char` (43).

### safari

[`tests/css/README.md`](../../tests/css/README.md) compares the layout engine with browsers, on random trees of views. Chromium agrees in all trees, Firefox differs in 11 of 1,500, WebKitGTK in 156. Nobody has tried the real Safari, on a Mac or an iPhone. Teach `browser.js` to use it (`safaridriver`, and the simulator of iOS), then find the reasons for the differences, mostly pictures with a ratio inside of padding, and change the CSS in [`css-mapping.md`](../design/css-mapping.md) so that all three browsers show what the engine computes, without making pages larger or Chromium slower. The page grows by what you add, so an exception belongs only where it is needed.

`crates/mosaic_js/src/css` makes this CSS and is being written at the moment. Say in the report under *For others* what has to change there, with an example of the CSS before and after.

### mac-text

`mosaic_text` was made with Inter, Liberation, DejaVu and Noto. On a Mac and an iPhone it has to do the same with San Francisco, New York, Hiragino, PingFang, Apple Color Emoji and Geeza Pro. Compare with Core Text, on many strings in many languages and sizes: which font it takes when the first one lacks a character, widths, positions, where lines end, variations such as the weight and optical size of San Francisco, tracking, emoji with skin tones and families, vertical metrics. Differences that people see are mistakes here, except where Core Text goes against Unicode. Fonts of Apple must not get into the repository, and tests that need them skip elsewhere.

Then speed. Fonts that aren't simple take 7,000 to 32,000 instructions for each text instead of 4,000 to 13,000 for Inter, and San Francisco is what people on a Mac will use. 1,000 new rows of text should be on the screen in 5 ms, and take 49 million instructions now. Everything has to stay correct: `cargo test -p mosaic_text`, and compare old and new results on a million texts.

### packages

`mosaic.toml` can name packages in Git repositories. `crates/mosaic_check/src/package` fetches them, but slowly, not safely enough, and without a way to add, remove or update one. A library `mosaic_package` takes this over and does what [chapter 7 of the specification](../../spec/src/chapters/07-declarations.typ) says under *Dependencies and versions*: collect the versions, choose them, get the files, keep them in a folder that all projects of a user share, write and check `mosaic.lock`, and report `package.version`, `package.changed` and `package.cycle` as diagnostics. The command adds `mosaic add`, `remove` and `update` on top later.

It must work without a network when everything is there, survive being stopped at any moment and running twice at once, and be fast: nothing to do has to cost under a millisecond. It runs nothing that is in a package. A repository on the other side can be hostile: names of files that lead out of the folder, links, sizes, submodules, addresses such as `--upload-pack=…` or `ext::`. It uses the user's `git`, whose settings for signing in just work. `Loader` in `mosaic_check` is how the checker finds the files of a package: look at it, and say in the report what it needs.

### rivals

"Comparable to native toolkits or better" needs the others to compare with. The same three programs as in `bench/web` (a counter, a to-do list, 10,000 rows with a filter), written the way that people who know each toolkit would: SwiftUI, AppKit, Electron, Tauri, Flutter, Qt Quick, Slint, egui and Iced, as far as they can be installed. One script builds all of them for release and measures size on the disk, time to the first complete frame, memory when idle and after scrolling, processor time when idle, and the time of a frame while typing into the filter and while scrolling. Say how each number is taken, and why it is fair. A place for the program from Mosaic is there from the beginning. No numbers in texts until they were taken three times on a quiet computer.

### languages

Programs in the languages of the world. Mosaic has almost nothing for this: a context `locale`, writing from right to left, and that is all. `month_name` in [`std/core/dates.mos`](../../std/core/dates.mos) is English for everybody, and there is no way to translate a text.

A design comes first, `docs/design/languages.md`, and then a report with `question`:

- **Translations**: how a text is written in a program so that it can be translated, with plural, gender, values and styles inside of it; where translations are kept, so that translators, their tools and coding agents get along with them; what happens to a text without one; what the checker finds (missing, unused, a value that is missing in one language, a text that doesn't fit in German: the prover knows widths); how only one language is loaded on the web. The program should read as easily as without translations, and somebody who never needs them shouldn't notice them.
- **Dates, times, numbers, percent, units, currencies, lists, "3 days ago", sorting, the first day of the week**, following `locale`. The same program has to show the same text on every system: compare what `Intl` in browsers, ICU in Windows, macOS and Android, and tables of our own would mean for sameness, for size (budget: a program that uses none of it doesn't grow; a few languages with dates and numbers under 40 kB), and for being right.
- Which language a program begins with, how the user changes it while it runs, `--locale` of the tools, and tests.

Read `docs/design/language.md` first, and take the smallest addition to the language that does it. The crate then has the tables from CLDR for languages that are asked for, small and fast, and rules for plural. How it gets into the generators is the cloud's part.

### agents

`mosaic mcp`, the server for coding agents, as [`tools.md`](../design/tools.md) describes it. A library with JSON-RPC over standard input and output, and over HTTP on request, without a framework, tested with the official client from npm. The tools that exist already as commands come first: `check`, `fix`, `docs`, `outline`, `icons`, `explain` from `mosaic_tools`, and the skills as resources; the ones that show pictures follow when the commands do, so leave them a place. Descriptions and answers cost the reader's attention with every request: measure their tokens, and make them as short as they can be without mistakes in use. Then `mosaic skills`, which puts the skills where the usual agents look for them; look up where that is today. The best test is an agent that builds a program with it, and what it stumbles over.

### desktops

`mosaic_shell` ran on Linux in sway, weston, labwc and Xvfb, never in GNOME or KDE, which most people have. Mutter and KWin run without a display (`mutter --headless --virtual-monitor`, `kwin_wayland --virtual`). Try everything that its README lists: title bars, sizes and fractional scales, two displays with different scales, clipboard and dragging, input methods (ibus, fcitx5), light and dark while it runs, dialogs through the portal, notifications, the screen reader, sleep. Correct what is wrong in `src/unix`, with a test where that is possible.

### bind

`mosaic bind sqlite3.h` writes the `extern` declarations for a C library, and `mosaic bind marked` those for a package from npm out of its `.d.ts`: [`language.md`](../design/language.md#16-interop), section 16, says what they look like, chapter 18 of the specification precisely. Out of C's headers with their macros, callbacks, structs, pointers for results and pairs such as `open` and `close` should come what somebody would write by hand who knows Mosaic, not a copy of C: handles with `close:`, `out` parameters as results, `string` where it is text. What isn't certain gets a comment that says what to look at. Try it with SQLite, zlib, libcurl, SDL and Lua, and with ten packages from npm that people really use. `mosaic check` accepts everything it writes.

### playground

A page where anybody tries Mosaic without installing it: a program on the left, what it does on the right, problems with their fixes under it, everything computed in the browser.

- `crates/mosaic_play` puts parser, checker, formatter and the generator for the web into WebAssembly, with a small interface: texts in, problems, formatted text, HTML, CSS and JavaScript out. No `wasm-bindgen`, unless you show what it saves. The standard library is in it already, as text. Nothing in there may need files, threads or a clock. Look first whether all of these crates compile for `wasm32-unknown-unknown`, and say what stands in the way.
- `playground/` is the page: plain HTML, CSS and JavaScript. The program runs in an `iframe` with `sandbox` and no access to the page. Checking happens in a worker, so that typing never waits. Colors come from the grammar in `editors/`. A program can be kept in the address, compressed, and is never sent anywhere.
- The generator for the web isn't finished. Until it is, the right side shows problems, the outline and the formatted text, and the interface already has a place for the rest.
- Budgets: the WebAssembly at most 1.5 MB with brotli, a check of 200 lines under 50 ms after the first. Measure both, and say where the bytes are.
- It has to look good: light and dark, on a phone too, and with the keyboard alone. Test it with Playwright.

### guide

The guide for people who want to learn Mosaic: `docs/guide/`, one Markdown file for each chapter, from the first program to a finished app, in the order in which one needs things. [`language.md`](../design/language.md) is what is true, `examples/` and `skills/` show the tone. Plain words and short sentences, for readers whose English is a second language, and for those who have never written an interface as well as for those who come from React or SwiftUI. Every example is a complete program that `mosaic check` accepts, and a script in the folder checks all of them. Leave a line `![what the picture shows](name.png)` where a picture belongs: they come from `mosaic render`, once that is there.

### hunt

Random tests find more the longer they run, and here they never get more than a few minutes. Let them run for hours with numbers that nobody has tried, begin with 1,000,000:

```sh
MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact
SEEDS=100000 FIRST_SEED=1000000 cargo test --release -p mosaic_ir --test opt_random
ROUNDS=200000 SEED=1000000 cargo test --release -p mosaic_check --test random
node tests/css/compare.js --trees 200000 --seed 1000000
cargo run --release -p mosaic_fuzz -- run pure --count 100000 --shrink
python3 crates/mosaic_interp/tests/random_programs.py 1000000 5000 > /tmp/programs.txt && PROGRAMS=/tmp/programs.txt cargo test --release -p mosaic_interp --test random_programs
```

Find the reason for each thing that comes up, and correct it where nobody works (see below). Elsewhere, report the smallest example with the number that makes it. Also let them run on arm64 against x86-64: the same number has to give the same result everywhere.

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
