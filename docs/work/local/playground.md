# Playground
Status: working
Updated: 2026-12-24 21:23 UTC
Paths: as on the board: new crate `crates/mosaic_play`, new folder `playground/`. Outside of them: small commits in `mosaic_check` and `mosaic_tools`, see *For others*

## Done

The compiler for the page, and how the page asks it. The page itself isn't there yet.

- `crates/mosaic_play`: checker, fixes, formatter, outline and explanations as a WebAssembly module with JSON in and out, without `wasm-bindgen`, without imports, and without `unsafe` blocks. It uses `mosaic_tools` with a package that is only in memory. Its documentation has all requests.
- `playground/build.mjs` builds the module and says its size. No packages are needed. `wasm-opt` was tried: it takes 8 to 12 % off the size on the disk, but nothing off the size with brotli, so it isn't used.
- `playground/compiler/`: a class with promises, the thread behind it, and the module by itself. Questions that are out of date get no answer, and those that still wait are never begun. After a stop, or after 10 seconds, it goes on with a new module or thread.
- [`playground/README.md`](../../../playground/README.md) says all that a page has to know.

**Size:** 4648 kB, with gzip 1535 kB, **with brotli 1116 kB** of the 1.5 MB. With brotli, each part by itself: `mosaic_check` 378 kB, `mosaic_syntax` 190, the library `std/` 151, `core` 97, `mosaic_ir` 75, `mosaic_solver` 57, `alloc` 30, `mosaic_tools` 27, `mosaic_play` 13. The rest is texts and tables.

**Speed:** checking 200 lines takes 19 to 25 ms once the browser has optimized the module, of the 50 ms. The first check, with loading, took 263 ms, and **the second one 74 ms, which is above the budget**. One in twenty was too, with other programs running. See *How it was tested*.

**Not there:** `compile` answers "not yet" with a reason, in the form that stays. With the feature `web` it goes through `mono`, `opt` and `mosaic_js`. That can't be built on the branch, because `mosaic_js` neither compiles at the commit that this one starts from nor exports `generate`. It was tried in a copy of the shared branch with five more lines in its `lib.rs`: it builds, the tests of `mosaic_play` pass, and each of three examples gives "an app with views" as missing.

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

**Deep programs.** 29 ways of nesting, each as deep as the parser accepts (84 to 300 levels), with `check`, `format`, `outline` and `fix`:

- Everything gets an answer in Node, in a thread of Chromium, and in Node with `--stack-size=350`, also with `--liftoff-only`, which needs the most stack. Node has 984 by default, and a thread of Chromium has 85 % of that. With 200 some of them stop with "the program is nested too deeply", and a new instance answers right after that.
- The stack in the module itself is 4 MB, and these programs use up to 1 MB of it.
- 5300 mixed ways, put together at random from the pieces in the tests of `mosaic_syntax`, with `--stack-size=480`: nothing stops. 50 of the 20,000 questions in the longer run took more than 1 s, up to 4 s for 2800 characters, and the twelve slowest were all `fix` on nested code that isn't closed.

**Not tried:** Firefox, Safari and phones. Their stacks and their times are unknown.

## Questions

1. How much room is there for the generator? With `mosaic_js` as it is on the shared branch, the module has **1475 kB with brotli of the 1.5 MB**, and the generator isn't finished. With `opt-level = "s"` for everything it is 1254 kB, and checking took about half as long again (31 instead of 21 ms at best). My guess is to change to that when it gets too large, or to load the generator as a second module when somebody runs the program.

## For others

- **`mosaic_check`**: "Check programs without a thread of its own where there are none, as in WebAssembly" (`05f227c`, 5 lines in `checker.rs`). Nothing changes elsewhere.
- **`mosaic_tools`**: "Open packages that are only in memory, and build the tools for WebAssembly" (`3d53838`): `Workspace::in_memory` and `Workspace::set_modules`, and no width of a terminal where there is no terminal. For that, `Loaded` in `mosaic_check/src/package/load.rs` derives `Default`. If that file moves to `mosaic_package`, the word has to move too.
- **`architecture.md`**: the table of crates gets `mosaic_play` | The compiler as a WebAssembly module for the playground | tools, js.
- **`mosaic_js`**: the feature `web` of `mosaic_play` expects `generate`, `Options`, `Entry` and `Missing` at its root. `Missing` for an app has an empty place, which the page gets as no place.
- **`mosaic_lsp`**: `formatting.rs` has a comparison of lines of its own, and `mosaic_play/src/changes.rs` another one. One of them could go to `mosaic_tools`.
- **`mosaic_tools`**: what makes `fix` slow, see above, was measured but not looked into. A page never waits for it longer than 10 s.
- If files get the ending `.mosaic`, `check_path` in `mosaic_play/src/play.rs` has to know it.
