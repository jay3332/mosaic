# Playground
Status: working
Updated: 2026-12-25 01:47 UTC
Paths: as on the board: new crate `crates/mosaic_play`, new folder `playground/`. Outside of them: small commits in `mosaic_check` and `mosaic_tools`, see *For others*

## Done

The compiler for the page, how the page asks it, the page, and **a second module in which programs run**: every view and every component, painted into a canvas by the interpreter and the engine. The page doesn't use the second one yet.

### The compiler

- `crates/mosaic_play`: checker, fixes, formatter, outline and explanations as a WebAssembly module with JSON in and out, without `wasm-bindgen`, without imports, and without `unsafe` blocks. It uses `mosaic_tools` with a package that is only in memory. Its documentation has all requests.
- `playground/build.mjs` builds the module and says its size. No packages are needed. `wasm-opt` was tried with `-O2`, `-Os` and `-Oz`: it takes 8 to 10 % off the size on the disk, but nothing off the size with brotli, and needs 1 to 3 minutes. So it isn't used.
- `playground/compiler/`: a class with promises, the thread behind it, and the module by itself. Questions that are out of date get no answer, and those that still wait are never begun. After a stop, or after 10 seconds, it goes on with a new module or thread.
- [`playground/README.md`](../../../playground/README.md) says all that a page has to know.

**Size:** 3603 kB, with gzip 1161 kB, **with brotli 871 kB** of the 1.5 MB. It was 1140 kB. What it took is in [its own section](#where-the-bytes-went).

**Speed:** checking 200 lines takes 10 to 12 ms of processor time in Node and in Chromium, after 85 to 100 ms for the first and 15 to 23 ms for the second check. **With a processor that is four times slower**, as in a phone, it is 45 ms at best and **80 to 85 ms in the middle, which is above the 50 ms**, and 500 ms for the first. See [*Where the time goes*](#where-the-time-goes).

**Memory:** 15.9 MB after 200 checks, and the same after 1000 different ones.

**The generator:** with `--web`, `compile` makes a page out of a function without parameters, and `run` says which. For a program with views it says "not yet" with a reason, because the checker lowers neither `app` nor themes nor tests. The module then has 5073 kB, **with brotli 1212 kB**, so there are 288 kB for all that is missing. No second module is needed for it.

### Programs that run

`node playground/build.mjs --show` makes `show.wasm`: the same crate with the feature `show`, which adds the interpreter, layout, text, painting and two fonts. [`playground/README.md`](../../../playground/README.md#programs-that-run) says how a page uses it: `new Stage(element)` and `show(files)`.

- **It works.** Twelve of the thirteen files in `examples/` have a component. Eleven are painted and look right in Chromium: `album` says that there is no internet, and `files` that the folder can't be read, as they should here. `checkout` stays empty and says that nothing provides its service `payments`, because only `app` could. Tried by tests: clicks, keys, Tab, typed text with emoji, cutting, timers, another size, another program with the state of the one before, mistakes while it runs, and loops that never end. Also dragging, a finger that scrolls and presses, and letters that take several keys, as in Chinese.
- **It is safe by its nature.** The program is data for the interpreter and not code of the page, so it can reach nothing, also without a frame. It runs on a thread of its own, so a loop that never ends doesn't stop the page, also in the small Chromium in which the frame can't prevent that. Other browsers should be the same, but weren't tried.
- **Size:** 7678 kB, with gzip 2737 kB, **with brotli 2079 kB**, of which 335 kB are fonts. It is only loaded when somebody wants to see a program. It isn't part of the budget of 1.5 MB, which is for the compiler: see question 4.
- **Speed**, processor time in Chromium: the first program 240 ms, a changed one 59 to 64 ms, a step of scrolling 0.4 ms. Four times slower: 1.3 s, 420 ms and 5 ms. Painting all 1600 × 1200 pixels again takes 4 to 5 ms in Node.
- **Memory:** 35.8 MB after 200 changes, and the same after 1000.

**My recommendation:** use it now for the preview, and keep the generator for *Output*, where somebody wants to see HTML, CSS and JavaScript. When the generator can do views, both stay useful: pages are small, real and have an accessibility tree, and the interpreter is the only one of the two that survives every loop.

**What it can't do:** assistive technology sees one field and not the program. Pictures with an address aren't loaded. Phones may not open their keyboard for it, which nobody has tried. The values of the theme are computed when it is built, with the code of a test of `mosaic_interp`, until the checker compiles themes. And `app` isn't used: the last exported component is shown, or the one that is asked for.

**What would make it smaller**, not done: no shaping, which is about 90 kB (it is always on in `mosaic_interp`, so that needs a feature there), fewer formats of pictures, and a form of the program that can be sent, so that this module needs no checker: about 650 kB.

### The page

Plain HTML, CSS and JavaScript in `playground/`, without packages. [`playground/README.md`](../../../playground/README.md#the-page) says what is where, how programs get into the address, and how they are kept away from the page.

- **Editor**: a text field over a colored copy, with line numbers, the current line, brackets, indentation, comments, moving lines, and an undo of its own that also takes back fixes and formatting. Escape and then Tab leaves it.
- **Problems** are underlined and listed with place, message, code and what the code means. Each fix shows what it changes before it is made. All certain ones can be made at once. F8 goes from one to the next.
- **Right side**: preview, outline, formatted text, and HTML, CSS and JavaScript with their sizes. Without a generator the preview says so in one line, and the last three aren't there. All of it is ready and tested with programs that were written by hand in the form of the generator.
- **Programs**: eleven small ones for one idea each, and twelve of `examples/`. Colors, icons, examples and logo are taken from their folders by `page.mjs`, so there is no copy in the repository.
- **Light and dark**, a phone, the keyboard alone, letters twice as large, colors that the system forces, and less movement.

**Size of the page without the module:** 26 files, 234 kB, with gzip 79 kB, with brotli 67 kB. The programs are a fifth of it.

**Is a text field good enough for 2,000 lines?** Yes. What wasn't: the undo of the browser, which took 5.2 s to replace 2,000 lines, and a copy with all lines, which cost 19 ms for each key. So undo is our own, and the copy only has the lines that can be seen. With 10,000 lines Enter becomes slow (about 0.1 s). Long lines don't wrap.

## Where the bytes went

Each line has everything of the lines before it, except where it says *instead*. In kB; the times are processor time in Node for 200 lines in ms, the best of several runs with a load of 16 to 20 on 4 cores, so differences below 1 ms say nothing.

| Step | Raw | gzip | brotli | First | Second | Later |
|---|---|---|---|---|---|---|
| As it was, `opt-level` 2 | 4754 | 1571 | 1140 | 90 | 13.6 | 7.0 |
| `wasm-opt -Oz` instead, not used | 4262 | 1528 | 1140 | | | |
| Icons of the library without their drawings, which only programs that run need | 4432 | 1478 | 1069 | | | |
| … and without the words to search for them | 4277 | 1447 | 1046 | | | |
| The library without comments | 4235 | 1431 | 1033 | 88 | 13.4 | 6.7 |
| `opt-level` s instead | 3582 | 1165 | 861 | 80 | 15.4 | 8.6 |
| `opt-level` z instead | 3001 | 983 | 741 | 93 | 21.9 | 13.3 |
| `opt-level` 2 that puts less code into other code (`inline-threshold=10`) instead | 3659 | 1259 | 931 | 80 | 14.9 | 7.7 |
| z, and `mosaic_check` and `mosaic_base` with s | 3241 | 1069 | 810 | 88 | 18.6 | 9.6 |
| z, and the same two with 2 instead | 3535 | 1210 | 907 | 88 | 14.0 | 7.8 |
| The same with what the shared branch has added since | 3376 | 1104 | 836 | 85 | 14.8 | 9.4 |
| **`mosaic_syntax` with s too**, used | 3603 | 1161 | 871 | 82 | 15.8 | 9.6 |

The last step is for the stack and not for the time. With z, the deepest programs needed 600 kB of the browser's stack, and with s 350 as before. Chromium has 840 on a thread, and the others aren't known.

## Where the time goes

- **The first check** is about half reading the library and half checking with code that the browser hasn't optimized yet. Compiling and starting the module isn't in it.
- **Every check** looked at the whole library before. Now `mosaic_check::diagnose` only looks at what the program uses of it: 20.7 ms became 6.3 natively, and 20.4 became 7.3 in Node, both the best of many. All 13 examples took 19 to 22 ms and take 4 to 7. It says the same as `check` in all tests of the checker, in the examples and in thousands of random programs.
- **What is left**: 28 % is for the signatures of all icons, which are made anew in each check, and 8 % for the hashes of names. Both are in `mosaic_check` and `mosaic_base`, see *For others*.
- **Slow programs:** nested code that isn't closed takes `fix` up to 4 s, and one random program took 6.2 s to check. The page stops waiting after 10 s.
- **A program that is shown** needs the full check, 59 % of its 60 ms. `diagnose` leaves out defaults of fields and services of the library, so what it gives can't run: 46 of 170 programs were different from those of `check`. A third way that gives everything that is needed for one component would save about half.

## How it was tested

On the machine in `machine-5.md`, with Node 22 and Chromium 159. Other tasks were compiling all the time, with a load between 4 and 15 on 4 cores, so times are upper limits and vary by a factor of two.

| What | Result |
|---|---|
| `cargo test -p mosaic_play`, and with `--features show` | 4 + 1 + 13 tests and 2 examples pass, and 5 more with `show` |
| `ROUNDS=6000 SEED=1000`, the test `every_place_is_there` | Passes, 564 s. Examples with random mistakes: every place fits its line and column, every fix can be made, and `changes` make the new text |
| `NODE_PATH=… node --test playground/test/*.test.mjs`, load 24 | 100 tests: 99 pass, and one is skipped because there is no `prismjs`. 11 of them are for programs that are shown, in Chromium |
| `cargo run --release -p mosaic_play --example answers \| node playground/test/answers.mjs` | See [below](#the-same-answers-as-natively) |
| `cargo clippy … -D warnings` for `mosaic_play` (all features but `web` with `show`), `mosaic_tools`, `mosaic_check` | Nothing |
| `cargo test -p mosaic_check --no-fail-fast` | **One fails**: `one_file_is_like_all_files` in `look`. It does so on the shared branch too, at `2f2b684` |
| `cargo test -p mosaic_tools --no-fail-fast` | **One fails**: `every_template_is_right` (no name `Router` in the template `site`). It did before the changes here too |

### The same answers as natively

The module gives the same answers as the crate on this machine: **22,352 programs with 111,310 problems and 45,220 fixes, and not one other answer.** They are all files in `examples/` and `std/`, all cases in the tests of the checker, each also with CRLF, with tabs, and with characters that have other lengths in UTF-8 and UTF-16, and 20,000 programs with random mistakes. For each one, every fix is made by the script at the places it was given and compared with the text that the crate makes. The slowest check took 0.2 s. Nothing stopped, nothing hung. With the final module, 5,352 of them were compared again, with other mistakes and the same result.

Random programs found three mistakes in the checker. Two are corrected here, each with a test:

- `event e(x: A.Event)` in the component `A` made the checker run out of stack (`ecc9085`).
- `[1, 2].map(2)` was accepted without a word, and the program couldn't be made (`8146680`).
- `diagnose` and `check` say different things if a program gives a type of the library a member that hides one of its own, as in `extend Date { func Date() … }`: then `check` reports errors inside `std`. That isn't corrected, and the test only compares what is said about the program.

**Programs that run got the same treatment:** 6,600 examples with random changes, in Node with `show.wasm`. 3,949 of them could be shown, and each got 25 random clicks, drags, keys, texts, sizes and turns of the wheel. A fifth was changed once more while it ran. The module never stopped, nothing hung, and it was the program that stopped where one did, with a reason. In one of them the reason was `render` outside of a test: the checker says nothing about code with `render` yet, wherever it is, because it doesn't lower tests.

**A mistake of mine** was on the branch from `ad80979` to `f3c1f8e`: a new build script had lost the line that gives the module 4 MB of stack. Deep programs then stopped it, and **Chromium lost the whole page** when that happened outside of a thread. The tests in Chromium found it, and now one in Node does too.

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

- Everything gets an answer in Node, in a thread of Chromium, and in Node with `--stack-size=350`. Node has 984 by default, and a thread of Chromium has 85 % of that. With 300 some of them stop with "the program is nested too deeply", and a new instance answers right after that. A test tries all of them with 490.
- The stack in the module itself is 4 MB, and these programs use up to 1 MB of it.
- 5300 mixed ways, put together at random from the pieces in the tests of `mosaic_syntax`, with `--stack-size=480`: nothing stops. 50 of the 20,000 questions in the longer run took more than 1 s, up to 4 s for 2800 characters, and the twelve slowest were all `fix` on nested code that isn't closed.

**Not tried:** Firefox, Safari, real phones and real screen readers. The stacks and times of the browsers are unknown, and so is whether a loop stops the page there. What phones do with the keyboard was only tried by making the window smaller, and what is read aloud only by looking at the names and roles that Chromium gives. In Playwright with twice as many pixels *and* a process for each frame, programs have half their size. That is the emulation: with `--force-device-scale-factor=2` the size is right.

## Questions

1. *Settled.* How much room is there for the generator? 288 kB of the 1.5 MB with brotli, since the module got smaller.
2. Should somebody else's program run by itself? My guess is no, and it waits for a press on *Run*. The reasons are in the README.
3. Where will the page be? It works from any folder. If it gets an address of its own, programs could have another one, and then Firefox would give them a process of their own too.
4. May the page load 2 MB more when somebody runs a program? The board's 1.5 MB are for the compiler, and this is a second file that only comes when it is wanted. My guess is yes, with a line that says how much is loaded.
5. Who puts `Stage` into the page? Everything behind it is there and tested, and the README says how. In the page it takes the place of the frame in `preview.js`. As the page is my colleague's, I didn't touch it.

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
- **`mosaic_lsp`**: hover, definitions and completion are ready there, and the page could have them for about **125 kB with brotli**, measured with a copy that has neither threads nor a clock. What is missing is a way to ask without a thread: something like `Answers::new()` and `ask(message) -> Vec<Json>` next to `serve`, which `mosaic_play` would pass on as one more request. In a browser, `thread::spawn` fails, and `Instant::now`, `env::temp_dir` and so `Loader::default()` stop the module. I didn't build a second one of these next to it.
- **`mosaic_interp`**: a feature for shaping, and one for the four fonts of `Options::default()`, so that who wants neither doesn't get them.
- **`mosaic_check`**, for programs that are shown, in the page and by `seeing`: something between `check` and `diagnose` that gives all that one component needs. It would save about half of the time after a change, see *Where the time goes*. And the signatures of icons could be made once for each `Project`, and names in `mosaic_base` could be hashed with the fast hasher that `mosaic_check` has: together up to a third of each check.
- **`mosaic_check`**: `src/body/here.rs`, `src/collect.rs` and `tests/look.rs` aren't formatted, so `cargo fmt --check` fails.
- **`seeing`** builds a stage in `mosaic_tools` for components with their properties, sizes and themes. When it is there, `crates/mosaic_play/src/show.rs` should use it in place of its own choice of component, size and theme.
- **`mosaic_check`**, from me: `cb7f3ea` to `21b89d1` (`diagnose`, and `build.rs` that can leave comments and icons out of the library with `MOSAIC_STD_TEXT`), `ecc9085` and `8146680` (the two mistakes above). Without the variable, nothing about the library is different.
