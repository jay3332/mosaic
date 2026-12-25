# Playground
Status: joined
Updated: 2026-12-25 11:25 UTC
Paths: as on the board: new crate `crates/mosaic_play`, new folder `playground/`. Outside of them: two steps in `.github/workflows/pages.yml`, one line in `editors/prism/mosaic.js` and in `crates/mosaic_tools/src/bind.rs`, and small commits in `mosaic_check`, `mosaic_tools`, `mosaic_interp`, `mosaic_js` and `mosaic_locale`, see *For others*

## Done

The compiler for the page, how the page asks it, the page, and **a second module in which programs run and become web pages**, which the page loads when somebody looks at the preview for the first time.

### The compiler

- `crates/mosaic_play`: checker, fixes, formatter, outline and explanations as a WebAssembly module with JSON in and out, without `wasm-bindgen`, without imports, and without `unsafe` blocks. It uses `mosaic_tools` with a package that is only in memory. Its documentation has all requests.
- `playground/build.mjs` builds the module and says its size. No packages are needed. `wasm-opt` was tried with `-O2`, `-Os` and `-Oz`: it takes 8 to 10 % off the size on the disk, but nothing off the size with brotli, and needs 1 to 3 minutes. So it isn't used.
- `playground/compiler/`: a class with promises, the thread behind it, and the module by itself. Questions that are out of date get no answer, and those that still wait are never begun. After a stop, or after 10 seconds, it goes on with a new module or thread.
- [`playground/README.md`](../../../playground/README.md) says all that a page has to know.

**Size:** 6078 kB, with gzip 1959 kB, **with brotli 1428 kB** of the 1.5 MB, with the shared branch of 10:32. It was 871 kB on the evening of 24 December, 1156 in the night, and 1351 at 07:00: what the checker learns costs about 25 kB in an hour. **At this speed it is over the limit within this day.** What was saved is in [its own section](#where-the-bytes-went), and what would help next is there too.

**Speed:** checking 200 lines takes 21 ms of processor time in Node at best and 27 in the middle, after 116 for the first and 31 for the second check, with a load of 32 on 4 cores. Such a load alone makes it slower, but the way it goes is clear: it was 13, 105 and 21 in the night. So it is under the 50 ms on a computer, and above on a processor that is four times slower, as in a phone: 117 ms in the middle and 900 for the first, measured in the night. See [*Where the time goes*](#where-the-time-goes).

**Memory:** 23.1 MB at first, 27.6 MB after 40 different checks, and the same after 200. In the night it was 16.6 and 22.3, and the same after 1000.

### Web pages

`show.wasm` has the generator, and `compile` makes `index.html`, `app.css` and `app.js` of a program, and one document out of them for a frame.

- **It works for whole programs** since the shared branch of 06:00. A script gave every program in `playground/programs`, `examples`, `examples/apps` and `examples/ports` to `compile`, with and without `dev`, opened what came in Chromium, and pressed up to 14 buttons, links and fields of each. **41 of 51 work in both builds**, with the state of 09:50, and pressing gave no error in any of them. The others are in the table below.
- An app with routes needs an address, which a document in a frame doesn't have. The document says that it begins at `/`, and then `examples/mail` goes from place to place.
- **A program without an `app`** becomes a page of the component that `show` takes, or of the one that is asked for by name. That uses `mosaic_check::start`, as whoever builds a program does.
- **It has a thread of its own**, so the program that runs doesn't wait for it. Where the generator stops or needs more than 10 s, the page gets a sentence and not an error.
- **Time**, in Node with a load of 18 to 28 on 4 cores: half of all programs less than 0.6 s, nine of ten less than 1.5 s with `dev` and 2.2 in release. The slowest is `ports/uptime` with 7 s in release.

What doesn't become a page, or not one that works:

| Program | What happens | Whose |
|---|---|---|
| `ports/compass`, `drawing_board`, `jetsnack` | `canvas.clip_rect` isn't there for the web yet, and the page says so | `mosaic_js` |
| `ports/puzzles` | It becomes a page now, and that stops at once: "Cannot read properties of undefined (reading '$shows_cursor')", in `Pattern_picture`. So it reads a value before there is one | `mosaic_js` |
| `ports/glow` | With `dev` it works. In release it isn't ready after 60 s | `mosaic_js` |
| `ports/sqlime` | Needs a library in C | Nobody |
| `checkout`, `invite_row`, `small/10_promises`, `kernels` | Their components need a value, or there is none. The page gets a sentence that says it | Nobody |

### Programs that run

`node playground/build.mjs --show` makes `show.wasm`: the same crate with the feature `show`, which adds the interpreter, layout, text, painting and two fonts. [`playground/README.md`](../../../playground/README.md#programs-that-run) says how a page uses it: `new Stage(element)` and `show(files)`.

- **It works.** Twelve of the thirteen files in `examples/` have something to show. Eleven are painted and look right in Chromium: `album` says that there is no internet, and `files` that the folder can't be read, as they should here. `checkout` stays empty and says that nothing provides its service `payments`, because it has no `app` that does. **`examples/mail` runs as a whole**: an app of several files with routes, a theme of its own and a service that all screens share. Tried by tests: clicks, keys, Tab, typed text with emoji, cutting, timers, another size, another program with the state of the one before, mistakes while it runs, and loops that never end. Also dragging, a finger that scrolls and presses, and letters that take several keys, as in Chinese.
- **An `app` is shown as an app**, with its themes, its services, its routes and its first window. A program without one shows a component. The theme comes from the program now, and the part that borrowed it from a test of `mosaic_interp` is gone.
- **It is safe by its nature.** The module gets no function of the browser, and the program is data for the interpreter and not code of the page, so it can reach nothing, also without a frame. It runs on a thread of its own, so a loop that never ends doesn't stop the page, also in the small Chromium in which the frame can't prevent that. Other browsers should be the same, but weren't tried.
- **Size:** 13,256 kB, with gzip 4494 kB, **with brotli 3314 kB**, with the generator, of which 335 kB are fonts and about 130 the tables of all languages. The generator was 242 kB when it couldn't do views. It is only loaded when somebody wants to see a program. It isn't part of the budget of 1.5 MB, which is for the compiler: see question 4. With more than 8 MB, Chromium doesn't start it on the thread of the page any more. `Stage` has a thread for it.
- **Speed**, processor time in Chromium: the first program 300 to 355 ms, a changed one 80 to 90 ms, a step of scrolling 0.4 ms. Four times slower: 2 s, 445 ms and 8.5 ms. Painting all 1600 × 1200 pixels again takes 4 to 5 ms in Node.
- **Memory:** 57 MB after 80 changes, and the same after 200. In the night it was 40.3, and 40.7 after 1000.

**So the page has** `show` in the preview, and `compile` in *Output*, where somebody wants to see HTML, CSS and JavaScript. Both are useful: pages are real and have an accessibility tree, but the generator needs seconds for a large program, still stops at some, and doesn't survive a loop that never ends. The interpreter answers in 0.1 s and survives everything. A button *As a web page* could open what `compile` gives in a new tab.

**What it can't do:** assistive technology sees one field and not the program. Pictures with an address aren't loaded. Phones may not open their keyboard for it, which nobody has tried. Only the first window of an app is shown. Others can be asked for by their names, such as `main.Mail.Settings` for the window `Settings` of the app `Mail`.

**What would make it smaller**, not done: no shaping, which is about 90 kB (it is always on in `mosaic_interp`, so that needs a feature there), fewer formats of pictures, and a form of the program that can be sent, so that this module needs no checker: about 650 kB.

### The page

Plain HTML, CSS and JavaScript in `playground/`, without packages. [`playground/README.md`](../../../playground/README.md#the-page) says what is where, how programs get into the address, and how they are kept away from the page.

- **Editor**: a text field over a colored copy, with line numbers, the current line, brackets, indentation, comments, moving lines, and an undo of its own that also takes back fixes and formatting. Escape and then Tab leaves it.
- **Problems** are underlined and listed with place, message, code and what the code means. Each fix shows what it changes before it is made. All certain ones can be made at once. F8 goes from one to the next.
- **Right side**: preview, outline, formatted text, and HTML, CSS and JavaScript with their sizes. Without `show.wasm` the first and the last aren't there.
- **The preview** is a `Stage`: the program runs in the interpreter on a thread of its own and is painted into a canvas. It goes on where it was after each change, is light or dark with the page, and stays as it was while there are errors. One component can be shown in place of the app. What it prints and why it stops are in a console, with a button to the line. There is no frame any more, and a loop that never ends stops the page in no browser.
- ***Output*** shows the code with names and lines for people, and the size of what browsers get.
- **Programs**: eleven small ones for one idea each, and twelve of `examples/`. Colors, icons, examples and logo are taken from their folders by `page.mjs`, so there is no copy in the repository.
- **Light and dark**, a phone, the keyboard alone, letters twice as large, colors that the system forces, and less movement.

**Then others tried to break it**, before this was handed in: one with links that a stranger could send, one as somebody who writes programs for an hour, and a third one doubted what they found. All 20 findings were real, and all are corrected, each with a test. The worst:

- A program that ran was ended when its tab was in the background for 100 seconds, "in a loop that never ends". Now unanswered questions count, and not time.
- With the page open in two tabs, closing the older one put its old text over the newer one. Now both are kept.
- After *Copy link*, going on and loading again, the old program came back as somebody else's.
- A link of 430 letters could stop the page for minutes, and one of 233 broke it so that nothing was kept any more: 300,000 characters in one line. Long lines have no colors now, and one pattern in `editors/prism/mosaic.js` has a limit.
- *Run* of somebody else's program disappeared for good after a look at *Output*.
- A program could take all memory. It is ended at 512 MB now, and has a button that ends it.

**Size of the page without the module:** 27 files, 262 kB, with gzip 88 kB, with brotli 76 kB. The programs are a fifth of it.

**Is a text field good enough for 2,000 lines?** Yes. What wasn't: the undo of the browser, which took 5.2 s to replace 2,000 lines, and a copy with all lines, which cost 19 ms for each key. So undo is our own, and the copy only has the lines that can be seen. With 10,000 lines Enter becomes slow (about 0.1 s). Long lines don't wrap.

## To go on

For whoever takes over. What is said under *Done* is on the branch, and was tested as it says.

**What comes next, in this order:**

1. **The page at `/mosaic/play/`**: `.github/workflows/pages.yml` makes it after the site, and runs its tests, which nothing on GitHub did before. It is published with the next `main`. What is missing is a link to it from the site, and one from each example, `play/#todo`.
2. **What assistive technology gets of a program**: the engine knows the tree of what is shown, with roles and names, and `Stage` could keep an invisible copy of it beside the canvas.
3. `mosaic_tools::stage`, which `seeing` has made, in place of the choice of component, size and theme in `crates/mosaic_play/src/show.rs`.

**What one has to know:**

- **Nothing on the shared branch builds these modules**, and four merges in one night broke them, each in another way: the terminal in `mosaic_tools`, new fields of `Key`, `Options` and `Checked`. `cargo check -p mosaic_play --features show,web` and the same with `--target wasm32-unknown-unknown` should run with the other tests.
- After each change in the compiler: `node playground/build.mjs && node playground/build.mjs --show`, then `NODE_PATH=<where playwright is> node --test playground/test/*.test.mjs`. Tests for a module that isn't there are skipped, so look at the number.
- **The stack.** `crates/mosaic_play/build.rs` gives the module 4 MB of its own. The stack of the browser is another one and nobody can set it. `mosaic_syntax` has to stay at `opt-level` s in `build.mjs`: with z it needs twice as much of it.
- **`diagnose`** (`crates/mosaic_check/src/used.rs`) leaves out what the program doesn't use of the library. `golden` compares it with `check` in every case. If that fails with "`check` and `diagnose` differ", a new pass reads something in the library that nobody has checked: `uses` and `uses_comp` say what is used.
- In a browser `thread::spawn` fails, and `Instant::now` and `env::temp_dir` stop the module.

**Tried without success:** `wasm-opt` (nothing off the size with brotli), `opt-level` z for everything (checks take twice as long, and too much of the browser's stack), and running what `diagnose` gives (defaults of the library are missing in it).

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
| With the shared branch as of `9372352`: themes, templates, apps, tests, kernels | 4870 | 1530 | 1130 | 98 | 20.0 | 11.5 |
| **Without the tables of all languages**, which the checker doesn't need, used | 4308 | 1399 | 1034 | 97 | 19.5 | 11.7 |
| With the shared branch as of `2a2d88f`: shaders, specs, more rules | 4824 | 1570 | 1156 | 105 | 21.2 | 13.1 |
| With the shared branch as of `6cf404e4`: translations, moments, more rules. The times are with a load of 26 | 5724 | 1850 | 1351 | 108 | 29.5 | 20.8 |
| With the shared branch as of `8d041192`. The times are with a load of 32 | 5873 | 1894 | 1383 | 116 | 30.6 | 20.8 |
| With the shared branch of 09:46 on 25 December | 6019 | 1942 | 1415 | | | |
| With the shared branch of 10:32. **This is it now** | 6078 | 1959 | 1428 | | | |

`mosaic_syntax` with s is for the stack and not for the time. With z, the deepest programs needed 600 kB of the browser's stack, and with s 350 as before. Chromium has 840 on a thread, and the others aren't known.

By crate, in kB with brotli, each by itself: `mosaic_check` 483, the library of Rust 329, `mosaic_syntax` 161, `mosaic_ir` 77, `mosaic_solver` 33, `mosaic_shader` 26, `mosaic_locale` 21, the others 36, and 236 of data, most of which is the text of the library. `node playground/build.mjs --parts` says it.

**What would help next**, in this order: `opt-level` z for `mosaic_check` too, 70 kB in the table above, with checks that take a third longer. Or a smaller text of the library, which is most of the data: parts that few programs use, such as charts, could come when a program names them.

**The board has decided for `opt-level = "s"`.** What is used is smaller and nearly as fast: s only for what runs with every key, and z for the rest.

## Where the time goes

- **The first check** is about half reading the library and half checking with code that the browser hasn't optimized yet. Compiling and starting the module isn't in it.
- **Every check** looked at the whole library before. Now `mosaic_check::diagnose` only looks at what the program uses of it: 20.7 ms became 6.3 natively, and 20.4 became 7.3 in Node, both the best of many. All 13 examples took 19 to 22 ms and take 4 to 7. It says the same as `check` in all tests of the checker, in the examples and in thousands of random programs.
- **Each merge has made it slower**, by 2 ms, by 1.3, and now by some more, because new passes look at the whole library each time. In a profile no function has more than 4 %, so there is no single one to correct. Whoever adds one can ask `is_known_right(module)` and leave out the library, as the others do, and `golden` says whether `check` and `diagnose` still agree.
- **A program with a theme of its own** takes as long as with `check`, because its colors are judged by everything in the library that shows them.
- **Two more passes** could be left out in some programs, 2.5 ms together: the effects of all functions (`mosaic_ir::effects::compute`), and the values of the library's own themes. Not done, because the rules about contrast and lost changes read them.
- **What is left**: 28 % is for the signatures of all icons, which are made anew in each check, and 8 % for the hashes of names. Both are in `mosaic_check` and `mosaic_base`, see *For others*.
- **Slow programs:** nested code that isn't closed takes `fix` up to 4 s, and one random program took 6.2 s to check. The page stops waiting after 10 s.
- **A program that is shown** needs the full check, 59 % of its 60 ms. `diagnose` leaves out defaults of fields and services of the library, so what it gives can't run: 46 of 170 programs were different from those of `check`. A third way that gives everything that is needed for one component would save about half.

## How it was tested

On the machine in `machine-5.md`, with Node 22 and Chromium 159. Other tasks were compiling all the time, with a load between 4 and 15 on 4 cores, so times are upper limits and vary by a factor of two.

| What | Result |
|---|---|
| `cargo test -p mosaic_play --features show,web`, at 11:00 | 28 tests and 2 examples pass |
| `ROUNDS=6000 SEED=1000`, the test `every_place_is_there` | Passes, 564 s. Examples with random mistakes: every place fits its line and column, every fix can be made, and `changes` make the new text |
| `NODE_PATH=… node --test playground/test/*.test.mjs`, at 10:53, with both modules built from the state that is handed in | 118 tests: 115 pass, one is skipped because there is no `prismjs`, and **two failed** because of three examples: `album`, `checkout` and `invite_row` exported components with types that weren't exported, which the checker refuses since this morning. Corrected in `examples/`, the same as in `local/join`, and the two pass |
| All 26 programs with several files in `examples/`, and the 25 with one, with the module | No errors and no warnings |
| `cargo run --release -p mosaic_play --example answers \| node playground/test/answers.mjs` | See [below](#the-same-answers-as-natively) |
| `cargo clippy … --all-targets --no-deps -D warnings` for `mosaic_play` (with and without `show,web`), `mosaic_js` and `mosaic_tools`, and `cargo fmt --check`, at 11:02 | Nothing |
| `CI` on GitHub for `1361f71ba`, against the same for the shared branch at `dcc1c2a24` | Red in the same places with the same messages, and nowhere else: `order` of `mosaic_rt`, two tests of `mosaic_compute` in a browser, `springs` of `motion.page.js`, two hints in `mosaic_check`, and four programs of the guide whose exported components use types that aren't exported |
| `cargo test -p mosaic_js --test views --test places`, at 10:30, without `shows_the_same`, which wasn't run | All pass but **one, `scenarios`**: the checker refuses `spec/model/scenarios/a_root_that_is_replaced.mos` with `layout.cyclic`. One of the two has to change, and neither is from here |
| `Try` on GitHub for `1361f71ba`: all tests of `mosaic_js`, `mosaic_play` and `mosaic_tools` | Three failed. Two in `mosaic_tools::stage`, because their program exported a component with a type that isn't exported: corrected in the tests. One in `mosaic_js`, `a_ring_can_be_clear_in_one_theme_only`: **it fails in the same way on the shared branch at `dcc1c2a24`** |
| `cargo test -p mosaic_locale` | Passes, also the 123,556 texts of `icu` |
| `cargo test -p mosaic_check --no-fail-fast` | **Three fail**: `examples` (programs in `examples/ports`), `golden` (17 cases) and `lowered`. All three fail with the same cases in an untouched copy of the shared branch at `2a2d88f` |
| `cargo test -p mosaic_tools --no-fail-fast`, at 10:20 | 168 tests and 8 examples pass |

### The same answers as natively

The module as of `8d041192` gives the same answers as the crate on this machine: 8,228 programs with 34,542 problems and 9,461 fixes, `-- 2000 7`, and not one other answer. In the night it was a longer run: **22,352 programs with 111,310 problems and 45,220 fixes, and not one other answer.** They are all files in `examples/` and `std/`, all cases in the tests of the checker, each also with CRLF, with tabs, and with characters that have other lengths in UTF-8 and UTF-16, and 20,000 programs with random mistakes. For each one, every fix is made by the script at the places it was given and compared with the text that the crate makes. The slowest check took 0.2 s. Nothing stopped, nothing hung. After each of the two merges they were compared again with other random mistakes: 10,040 programs with 48,895 problems and 16,287 fixes, and with the final module 10,548 programs with 50,087 problems and 17,034 fixes. Again not one other answer, and the slowest check took 0.4 s.

Random programs found four mistakes in the checker. Three are corrected here, each with a test:

- `event e(x: A.Event)` in the component `A` made the checker run out of stack (`ecc9085`).
- `[1, 2].map(2)` was accepted without a word, and the program couldn't be made (`8146680`).
- `diagnose` judged the colors of a theme by less of the library than `check`, and offered another color. That came with the second merge, and `golden` found it too (`0ee7cd1`).
- `diagnose` and `check` say different things if a program gives a type of the library a member that hides one of its own, as in `extend Date { func Date() … }`: then `check` reports errors inside `std`. That isn't corrected, and the test only compares what is said about the program.

**Programs that run got the same treatment:** 10,100 examples with random changes, in Node with `show.wasm`, 1,500 of them with the final module. 5,959 of them could be shown, and each got 25 random clicks, drags, keys, texts, sizes and turns of the wheel. A fifth was changed once more while it ran. The module never stopped, and it was the program that stopped where one did, with a reason. In one of them the reason was `render` outside of a test: the checker says nothing about code with `render` yet, wherever it is, because it doesn't lower tests.

One of them took longer than 20 s: it shows 200,000 buttons, where a random change had made `1..5` into `1..100000`. The time grows evenly, 0.1 ms and 12 kB for each button, so nothing is wrong with it. `Stage` ends such a program after 4 s.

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

**A loop that never ends** in the program: the page goes on, and after 4 s without an answer the program is ended. A test types meanwhile.

**Deep programs.** 29 ways of nesting, each as deep as the parser accepts (84 to 300 levels), with `check`, `format`, `outline` and `fix`:

- Everything gets an answer in Node, in a thread of Chromium, and in Node with `--stack-size=350`. Node has 984 by default, and a thread of Chromium has 85 % of that. With 300 some of them stop with "the program is nested too deeply", and a new instance answers right after that. A test tries all of them with 490.
- The stack in the module itself is 4 MB, and these programs use up to 1 MB of it.
- 5300 mixed ways, put together at random from the pieces in the tests of `mosaic_syntax`, with `--stack-size=480`: nothing stops. 50 of the 20,000 questions in the longer run took more than 1 s, up to 4 s for 2800 characters, and the twelve slowest were all `fix` on nested code that isn't closed.

**Not tried:** Firefox, Safari, real phones and real screen readers. The stacks and times of the browsers are unknown, and so is whether a loop stops the page there. What phones do with the keyboard was only tried by making the window smaller, and what is read aloud only by looking at the names and roles that Chromium gives. In Playwright with twice as many pixels *and* a process for each frame, programs have half their size. That is the emulation: with `--force-device-scale-factor=2` the size is right.

## Questions

1. *Answered:* the generator goes into `show.wasm`, and `mosaic.wasm` stays the compiler alone. The page asks the other one for `compile`.
2. *Answered:* programs of strangers wait for *Run*, as they do.
3. *Answered:* the address is `/mosaic/play/`. The page works from any folder.
4. *Answered:* the page may load 2.5 MB more when somebody runs a program, with a line that says once how much.
5. *Answered by doing it:* `Stage` is in the page.

## For others

- **`mosaic_js`**, from me: **some programs took minutes or never ended**, such as `dashboard`, `uptime` and `fluid` with `dev`. The conditions of styles were written out as products, up to 256 of them inside each other. `css/when.rs` now looks for one way in which conditions can hold together instead of writing down all of them. `dashboard` needs 2 s here in place of more than a minute. The first version of this, on the branch until 10:20, left out a rule where one component is in two places, such as what a `Dialog` and a `Sheet` have inside. That is corrected. Compared with the slow search, for the 32 programs of `examples/` that become a page with both: 23 sheets are the same letter by letter. Nine are smaller, such as `uptime` (142 kB, now 83), `puzzles`, `sonner`, `board`, `syncups`, `player`, `mail` and `piano_roll`, because rules are gone that can never apply, and in `fluid` nine that say the same became one. Seven of the nine were opened in Chromium in both versions, in four widths, light and dark, with random presses, and all computed styles of all elements compared, more than 80,000 in all. Nothing is different but values that are just moving, in `sonner` and `uptime`, and those are as different between two runs of the old version. **The other two aren't covered by that**: `puzzles` stops at once in both, and `fluid` paints without a pause, so the comparison never came to an end. An earlier version of this report said that all sheets were identical, which was wrong. Somebody else has compared the search with trying out all combinations, for random conditions, and found no difference.
- **`mosaic_js`**, from me, older than that: **where a component is called twice in one box, a rule of a parent was missing for one of them**. Corrected in `css/cascade.rs`, with a test in `tests/css/source.rs`.
- **`CI` runs neither `mosaic_js` nor `mosaic_tools`**, so nobody sees it when they break. On the shared branch at `dcc1c2a24`, `cargo test -p mosaic_js --test css` has two failures. One comes from the example `album`, corrected here. The other is `a_ring_can_be_clear_in_one_theme_only`: the test wants `--ring:inherit` for the dark theme, and the sheet doesn't have it. It has `--ring` only inside of `@media(prefers-color-scheme:light)`, so the ring from outside holds in the dark anyway, and the sheet is right. Whoever wrote the test should say which of the two it shall be.
- **`mosaic_js`**, found by reading the sheets, not corrected, all seen in Chromium:
  1. **An empty text has no height on the web.** `css-mapping.md` and `typing.md` promise it one line, and the engine does it. The rule `:empty::before` waits for the class `e`, and nothing sets it. So everything below `Text(problem)` jumps when the message comes. The class has to be on the element that holds the letters, which is the inner `span` with `max_lines` or `.ellipsis`.
  2. When a rule depends on `self.width` of two components, only the first one gets into `@container` (`css/selector.rs`, `container` takes the first with `find_map`). `finish.rs` already writes such conditions inside each other, so it only has to give a list.
  3. From the 13th condition of one view on that sets a size, conditions count as never true, without a word (`MOST` in `css/web.rs`). Neighbouring ones that mean the same for the question could be joined first, and the rest needs a warning.
- **`mosaic_ir` and `mosaic_interp`**, found on the way, and worth being the first of all these: **`when self.width` in a view that is passed to a component is about that component**, and not about the one in which it is written, as `language.md` says and the web does it. It needs nothing special: `SidebarLayout { Page { Box(when self.width < 900px { … }) } }` is enough, and an `if self.width < 900px` beside it says something else. `Styles::node` in `crates/mosaic_ir/src/style.rs` always calls `Split::new(program, true, false)`. With `other_width` for nodes that are passed to a component that watches its width, the interpreter and the generator for C should be right, because they know such slots already. On the web it should stay the container query that it is. That is a contract, so I propose it and haven't changed it.
- **`mosaic_ir`**: `examples/ports/glow` doesn't finish in release, because `proofs` joins values with very many cases again and again (`Walker::rounds`, `State::join`, `Loose::or`). Comparing shared parts by their address didn't help. A limit for the number of cases would.
- **`mosaic_syntax` or `mosaic_check`**: the time for many words in *one line* grows with the square: 20,000 times `a ` takes 2 s, with line breaks a few ms.
- **Whoever builds `mosaic dev` for the web: use `OptLevel::Release` for it**, with `Options::dev` for names and lines. With `OptLevel::Dev`, `dashboard` gets 1.67 MB of CSS in place of 23 kB, and needs seven times as long. The playground does it like this.
- **`mosaic_ir` or `mosaic_interp`**: a program without an `app` is never dark, because `opt` writes the values of the light theme into it (`split_dark` in `opt/constants.rs` needs an app). `mosaic_tools::stage` and `mosaic_play` both give it an app for that, with 30 lines each. One of the two crates could do it for all.

- **`mosaic_js`**, from me, all found by making pages of every example and pressing what is in them: a function that gives views and is used in two places showed the first in the second, or stopped (`again.mos` in its tests). Values of styles were read as code of others, so release builds didn't find their fields: icons were filled where they have lines, and parts of an enum never matched. And two tests, for links in an app that never mentions the router, and for the names of fields in a release build.
- **`mosaic_js` and `mosaic_ir`**: the table in [*Web pages*](#web-pages). `node playground/build.mjs --show` and `compile` are a quick way to try a program, because nothing has to be built for each.
- **`mosaic_js`**: `runtime/src/service.js` should say that there is no storage where `navigator.storage` is missing, as in a frame. `examples/apps/commander` shows "Cannot read properties of undefined (reading 'getDirectory')" there.
- **Everybody who merges**: `cargo check -p mosaic_play --features show,web --target wasm32-unknown-unknown` should run on GitHub, see *What one has to know*.
- **`docs/guide`**: chapters could link to the page with `#name` for examples, or with an address that *Copy link* makes.
- **`mosaic_tools`**, from me: the terminal (`mosaic_tui` and the module `run`) isn't built for WebAssembly, because it can't be.
- **`mosaic_check`**, from me: `Checked` derives `Default`, so that who makes one doesn't have to change with each new field.
- **`mosaic_interp`**, from me: `runtime/pixels.rs` paints with the fonts of the program and not with all four of `Options::default()`. That was 305 kB with gzip in `show.wasm`.
- **`mosaic_check`**: "Check programs without a thread of its own where there are none, as in WebAssembly" (`05f227c`, 5 lines in `checker.rs`). Nothing changes elsewhere.
- **`mosaic_tools`**: "Open packages that are only in memory, and build the tools for WebAssembly" (`3d53838`): `Workspace::in_memory` and `Workspace::set_modules`, and no width of a terminal where there is no terminal. For that, `Loaded` in `mosaic_check/src/package/load.rs` derives `Default`. If that file moves to `mosaic_package`, the word has to move too.
- **`architecture.md`**: the table of crates gets `mosaic_play` | The compiler as a WebAssembly module for the playground | tools, js.
- **`mosaic_js`**: the feature `web` of `mosaic_play` expects `generate`, `Options`, `Entry` and `Missing` at its root. `Missing` for an app has an empty place, which the page gets as no place.
- **`mosaic_lsp`**: `formatting.rs` has a comparison of lines of its own, and `mosaic_play/src/changes.rs` another one. One of them could go to `mosaic_tools`.
- **`mosaic_tools`**: what makes `fix` slow, see above, was measured but not looked into. A page never waits for it longer than 10 s.
- **`mosaic_lsp`**: hover, definitions and completion are ready there, and the page could have them for about **125 kB with brotli**, measured with a copy that has neither threads nor a clock. What is missing is a way to ask without a thread: something like `Answers::new()` and `ask(message) -> Vec<Json>` next to `serve`, which `mosaic_play` would pass on as one more request. In a browser, `thread::spawn` fails, and `Instant::now`, `env::temp_dir` and so `Loader::default()` stop the module. I didn't build a second one of these next to it.
- **`mosaic_interp`**: a feature for shaping, and one for the four fonts of `Options::default()`, so that who wants neither doesn't get them.
- **`mosaic_check`**, for programs that are shown, in the page and by `seeing`: something between `check` and `diagnose` that gives all that one component needs. It would save about half of the time after a change, see *Where the time goes*. And the signatures of icons could be made once for each `Project`, and names in `mosaic_base` could be hashed with the fast hasher that `mosaic_check` has: together up to a third of each check.
- **`seeing`** builds a stage in `mosaic_tools` for components with their properties, sizes and themes. When it is there, `crates/mosaic_play/src/show.rs` should use it in place of its own choice of component, size and theme.
- **`mosaic_check`**, from me: `cb7f3ea` to `21b89d1` (`diagnose`, and `build.rs` that can leave comments and icons out of the library with `MOSAIC_STD_TEXT`), `ecc9085` and `8146680` (the two mistakes above). Without the variable, nothing about the library is different.
- **`mosaic_locale`**, from me: "Let a checker have only the forms of texts in it, and not the tables of all languages" (`8a8f49d`). `data/forms.txt` has the 5 kB of `cldr.txt` that a checker reads, `tools/cldr.py` writes both, and a test compares them for every language.
