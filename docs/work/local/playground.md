# Playground
Status: working
Updated: 2026-12-24 22:44 UTC
Paths: as on the board: new crate `crates/mosaic_play`, new folder `playground/`. Outside of them: small commits in `mosaic_check` and `mosaic_tools`, see *For others*

## Done

The compiler for the page, how the page asks it, and the page. Programs can't run yet, because there is no generator.

### The compiler

- `crates/mosaic_play`: checker, fixes, formatter, outline and explanations as a WebAssembly module with JSON in and out, without `wasm-bindgen`, without imports, and without `unsafe` blocks. It uses `mosaic_tools` with a package that is only in memory. Its documentation has all requests.
- `playground/build.mjs` builds the module and says its size. No packages are needed. `wasm-opt` was tried: it takes 8 to 12 % off the size on the disk, but nothing off the size with brotli, so it isn't used.
- `playground/compiler/`: a class with promises, the thread behind it, and the module by itself. Questions that are out of date get no answer, and those that still wait are never begun. After a stop, or after 10 seconds, it goes on with a new module or thread.
- [`playground/README.md`](../../../playground/README.md) says all that a page has to know.

**Size:** 4648 kB, with gzip 1535 kB, **with brotli 1116 kB** of the 1.5 MB. With brotli, each part by itself: `mosaic_check` 378 kB, `mosaic_syntax` 190, the library `std/` 151, `core` 97, `mosaic_ir` 75, `mosaic_solver` 57, `alloc` 30, `mosaic_tools` 27, `mosaic_play` 13. The rest is texts and tables.

**Speed:** checking 200 lines takes 19 to 25 ms once the browser has optimized the module, of the 50 ms. The first check, with loading, took 263 ms, and **the second one 74 ms, which is above the budget**. One in twenty was too, with other programs running. See *How it was tested*.

**Not there:** `compile` answers "not yet" with a reason, in the form that stays. With the feature `web` it goes through `mono`, `opt` and `mosaic_js`. That can't be built on the branch, because `mosaic_js` neither compiles at the commit that this one starts from nor exports `generate`. It was tried in a copy of the shared branch with five more lines in its `lib.rs`: it builds, the tests of `mosaic_play` pass, and each of three examples gives "an app with views" as missing.

### The page

Plain HTML, CSS and JavaScript in `playground/`, without packages. [`playground/README.md`](../../../playground/README.md#the-page) says what is where, how programs get into the address, and how they are kept away from the page.

- **Editor**: a text field over a colored copy, with line numbers, the current line, brackets, indentation, comments, moving lines, and an undo of its own that also takes back fixes and formatting. Escape and then Tab leaves it.
- **Problems** are underlined and listed with place, message, code and what the code means. Each fix shows what it changes before it is made. All certain ones can be made at once. F8 goes from one to the next.
- **Right side**: preview, outline, formatted text, and HTML, CSS and JavaScript with their sizes. Without a generator the preview says so in one line, and the last three aren't there. All of it is ready and tested with programs that were written by hand in the form of the generator.
- **Programs**: eleven small ones for one idea each, and twelve of `examples/`. Colors, icons, examples and logo are taken from their folders by `page.mjs`, so there is no copy in the repository.
- **Light and dark**, a phone, the keyboard alone, letters twice as large, colors that the system forces, and less movement.

**Size of the page without the module:** 26 files, 234 kB, with gzip 79 kB, with brotli 67 kB. The programs are a fifth of it.

**Is a text field good enough for 2,000 lines?** Yes. What wasn't: the undo of the browser, which took 5.2 s to replace 2,000 lines, and a copy with all lines, which cost 19 ms for each key. So undo is our own, and the copy only has the lines that can be seen. With 10,000 lines Enter becomes slow (about 0.1 s). Long lines don't wrap.

## How it was tested

On the machine in `machine-5.md`, with Node 22 and Chromium 159. Other tasks were compiling all the time, with a load between 4 and 15 on 4 cores, so times are upper limits and vary by a factor of two.

| What | Result |
|---|---|
| `cargo test -p mosaic_play` | 4 + 1 + 12 tests and 2 examples pass |
| `ROUNDS=6000 SEED=1000`, the test `every_place_is_there` | Passes, 564 s. Examples with random mistakes: every place fits its line and column, every fix can be made, and `changes` make the new text |
| `node --test playground/test/*.test.mjs` with Playwright | 17 tests pass, 4 of them in Chromium |
| `cargo clippy … -D warnings` for `mosaic_play` (also for WebAssembly), `mosaic_tools`, `mosaic_check` | Nothing |
| `cargo test -p mosaic_check -p mosaic_tools --no-fail-fast` | **Two fail**, and both also at `cac2c79`, before the changes here: `golden` (the fix `let B use clock`) and `every_template_is_right` (no name `Router` in the template `site`) |
| `node playground/speed.mjs`, 200 lines, 61 checks, load 5.4 | Node: first 192 ms, second 78, best 20.4, median 24.5, 95 % 41. Chromium with its thread: 263, 74, 18.6, 20.6, **95 % 74** |

**The page**, in the small Chromium of Playwright, with a load between 15 and 24 on 4 cores:

| What | Result |
|---|---|
| `NODE_PATH=… node --test playground/test/page.test.mjs` | 37 tests pass, in about 200 s |
| The other tests in `playground/test/` | 51 pass, with `prismjs` for one of them. In an earlier run **one failed**: `what takes too long is ended` in `compiler.test.mjs`. It gives a new thread 0.4 s, which is too short under this load. By itself it failed once in three runs |
| `tsc --checkJs --strict` over `page/` | Nothing. It isn't part of the tests, because TypeScript would be a package |
| `node playground/typing.mjs`, 200 lines, letters | Key to paint: best 11 ms, **median 33, 95 % 90**. The thread of the page works 6.5 ms for each |
| The same, Enter | Best 33 ms, median 63, 95 % 78, work 14.8 ms |
| 2,000 lines, letters | Best 40 ms, **median 67, 95 % 89**, work 17 ms |
| 2,000 lines, Enter | Best 72 ms, **median 144, 95 % 197**, work 38.6 ms |

- The times for keys were taken while other tasks used five times as much as the machine has, and are too long for that reason. The editor alone was measured earlier, with a load between 2 and 6: median 10 ms with 200 lines and 12 ms with 2,000, and 18 and 23 for Enter. The whole page has to be measured again on a machine that does nothing else.
- Two failures under this load were mistakes of the tests or the page and are corrected: a new program was missing from the menu for 0.3 s, and one test waited for a fixed time.
- The tests for the frame were also run without its rules, and with `allow-same-origin`. They fail then, as they should.

**A loop that never ends** in the program: with a process for the frame, as in Chromium on a desktop, the page goes on, and takes the program away after 4 s. In the small Chromium without that, **the page stops too**. What was written is still there afterwards, and nothing starts by itself.

**Deep programs.** 29 ways of nesting, each as deep as the parser accepts (84 to 300 levels), with `check`, `format`, `outline` and `fix`:

- Everything gets an answer in Node, in a thread of Chromium, and in Node with `--stack-size=350`, also with `--liftoff-only`, which needs the most stack. Node has 984 by default, and a thread of Chromium has 85 % of that. With 200 some of them stop with "the program is nested too deeply", and a new instance answers right after that.
- The stack in the module itself is 4 MB, and these programs use up to 1 MB of it.
- 5300 mixed ways, put together at random from the pieces in the tests of `mosaic_syntax`, with `--stack-size=480`: nothing stops. 50 of the 20,000 questions in the longer run took more than 1 s, up to 4 s for 2800 characters, and the twelve slowest were all `fix` on nested code that isn't closed.

**Not tried:** Firefox, Safari, real phones and real screen readers. The stacks and times of the browsers are unknown, and so is whether a loop stops the page there. What phones do with the keyboard was only tried by making the window smaller, and what is read aloud only by looking at the names and roles that Chromium gives. In Playwright with twice as many pixels *and* a process for each frame, programs have half their size. That is the emulation: with `--force-device-scale-factor=2` the size is right.

## Questions

1. How much room is there for the generator? With `mosaic_js` as it is on the shared branch, the module has **1475 kB with brotli of the 1.5 MB**, and the generator isn't finished. With `opt-level = "s"` for everything it is 1254 kB, and checking took about half as long again (31 instead of 21 ms at best). My guess is to change to that when it gets too large, or to load the generator as a second module when somebody runs the program.

2. Should somebody else's program run by itself? My guess is no, and it waits for a press on *Run*. The reasons are in the README.
3. Where will the page be? It works from any folder. If it gets an address of its own, programs could have another one, and then Firefox would give them a process of their own too.

## For others

- **`mosaic_js`**: with `dev`, a loop should look at the clock every few thousand rounds and stop with `stop('loop.endless', …)` and its place. Nothing else helps in browsers in which page and program share a thread.
- **`mosaic_js`**: the preview makes a link out of `main.mos:3:5` in the message of an error. It would be good if messages in `dev` had it.
- **`docs/guide`**: chapters could link to the page with `#name` for examples, or with an address that *Copy link* makes.

- **`mosaic_check`**: "Check programs without a thread of its own where there are none, as in WebAssembly" (`05f227c`, 5 lines in `checker.rs`). Nothing changes elsewhere.
- **`mosaic_tools`**: "Open packages that are only in memory, and build the tools for WebAssembly" (`3d53838`): `Workspace::in_memory` and `Workspace::set_modules`, and no width of a terminal where there is no terminal. For that, `Loaded` in `mosaic_check/src/package/load.rs` derives `Default`. If that file moves to `mosaic_package`, the word has to move too.
- **`architecture.md`**: the table of crates gets `mosaic_play` | The compiler as a WebAssembly module for the playground | tools, js.
- **`mosaic_js`**: the feature `web` of `mosaic_play` expects `generate`, `Options`, `Entry` and `Missing` at its root. `Missing` for an app has an empty place, which the page gets as no place.
- **`mosaic_lsp`**: `formatting.rs` has a comparison of lines of its own, and `mosaic_play/src/changes.rs` another one. One of them could go to `mosaic_tools`.
- **`mosaic_tools`**: what makes `fix` slow, see above, was measured but not looked into. A page never waits for it longer than 10 s.
- If files get the ending `.mosaic`, `check_path` in `mosaic_play/src/play.rs` has to know it.
