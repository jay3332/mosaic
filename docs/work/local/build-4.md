# `mosaic build` and `mosaic run`: three systems, pages that follow the source, packages for Linux

Status: ready, together with [`build-5`](build-5.md), which has all of it and the shared branch of 13:10
Updated: 2026-12-25 13:22 UTC
Paths: `.github/workflows/build.yml`, `crates/mosaic_cli/`, `crates/mosaic_tools/src/{build,run}/`, `crates/mosaic_bind/src/js/`, `crates/mosaic_package/src/manifest.rs`, `crates/mosaic_bundle/src/linux/`, `crates/mosaic_c/src/whole/`, `crates/mosaic_rt/tools/build.py`

## Done
- **A job on GitHub** builds every example for the web, for the system and for terminals, on Linux, macOS and Windows, and starts what came out. A page may make no mistake, a program with windows has to stay alive for four seconds, and one for terminals has to show something and end with Ctrl+C. The same here: `python3 crates/mosaic_cli/tests/examples/run.py`, which opens no windows without `--windows`. `known.txt` has what the generators can't do yet.
- **`mosaic run --target web`** gives the program as a page to browsers on this computer, from port 4400 on or at `--port`. The page follows the source: a new text is there after 0.2 s, and a new style after 0.12 s, with the state kept. After other changes it loads again, and its state begins anew. A mistake is shown on the page over the last version that worked, until it is corrected. Only this computer can ask, and only by the names `localhost` and `127.0.0.1`.
- **`.deb` and AppImage** beside the program for Linux. `[publish]` in `mosaic.toml` has the publisher, maintainer, summary, description, website, copyright, category and a sentence for each permission. Without a maintainer there is no `.deb`, and a line says why. The start of an AppImage is downloaded once. `--offline` downloads nothing and leaves the AppImage out if that is missing.
- **Programs for terminals are half as large**: `todo` 1.21 MB instead of 2.38. Shaping and font files aren't in them any more, which `mosaic_tui` never asked for. **Lists of functions around a panic are in no program** (`gimli`, `addr2line`, 240 kB): the standard library is built along without them, if the component `rust-src` is there. Otherwise a line says so, and programs are as large as before.
- **Packages from npm**: `process.env.NODE_ENV` is `"production"` by its place in the code, the condition `production` counts in `exports`, and `packages/licenses.txt` lists the packages, their licenses and the files that were changed.
- **`mosaic build --lib`** makes a library of what a package exports: one that is loaded, one that becomes a part of a program, and the header for both, with what a program with the static one is linked with. 0.4 s when the runtime is there, and 2.3 MB for the shared one. On Windows there is also the file that Microsoft's linker wants. `--target web` says that web and React components can't be made yet.
- After a change, the next build for development takes 0.11 s for the web and 0.45 s for windows or a terminal (`todo`).
- `system.platform()` is a constant in native programs, `terminal` in those for terminals, and what only others need isn't in them.

- From the answers to `measure` and `media-play`: `mosaic run` needs 0.05 s from the command to the first picture, for `counter` as for `apps/chat` (0.44 and 0.48 billion instructions). The 1.3 billion in the table are those of the measuring program, which optimizes for a release, so there is nothing to do for `run`. Section 15 of `additions.md` and the documentation of `at:` say what the moment of a sound is.

## What the job found
- Windows: paths in messages weren't shown from the current folder, and Clang didn't find the libraries of the system.
- A mistake that only the C compiler's warning showed: a view that is given to a component with a number in it kept its first number, as `!5 == 3` is false in C. `tests/programs/given.mos` has it now.
- Since the last state of the shared branch, programs with a view with an `id` in a list didn't compile (12 examples). Corrected, in the same test.

## How it was tested
On a Mac, without windows: 66 fine, 36 built and not started, 3 known, 0 wrong, and 15 that aren't meant for their target. `mosaic_cli` `program` 80 of 82 with those that build programs and libraries (the two are corrected in `3f0893b96`), `mosaic_tools` 177 of 177, `mosaic_package` 112 of 112, and `mosaic_bind` `js` 26 of 26. The page in Chromium: a new text, a new style, a mistake and its correction. It compiles for Windows and Linux.

With `--lib` it is green on Linux and macOS (run 51781901397). On Windows all tests are fine, and one page of the examples never answered; `build-5` has a time limit that says which. A program in C uses both libraries of `makes_libraries`, sets a property, presses a button by keys and hears the event.

## Questions
1. A page that follows its source should keep its state after every change, as `run` in a terminal does. That needs the generator in `mosaic_js`: names for the cells of an instance that stay the same from one version to the next, and a way to give them their values. Is that for the engineer of `mosaic_js`?
2. The permissions that a program needs should follow from its services. Of those, only `http` and `notifications` need one so far, and neither on macOS, Windows or Linux as we build for them. I'd do it with iOS and Android. Is that right?

## To go on
- Keeping the state (question 1), web and React components for `--lib`, which need a part in `mosaic_js`, `--explain-size` for libraries, iOS and Android, a comparison with Slint.

## For others
- Small corrections elsewhere, each a commit of its own: `mosaic_c/src/views` (the two mistakes above) and `mosaic_c/src/driver` (libraries of Windows, and `music.lib` beside `music.dll`), tests of `mosaic_package` that shared a folder, types to export in three examples and in tests of `mosaic_tools`, `lazy.mos` with a button that is large enough.
- **Red and not mine**, with the shared branch of 11:25: in `blocks_of_the_library` of `mosaic_c`, `drawing`, `focus`, `locale_views`, `moments`, `private_user` and `rest`; for `moments` and `rest` the generated C calls `mos_found_shown` and `mos_test_settle`, which aren't declared. In `mosaic_bind`, `real_headers`, `zlib` and `headers` on a Mac, whose headers have other names. Before that: `focus.mos` in `mosaic_c/tests/programs`, whose first test fails in the interpreter: `focus.to` doesn't find the root view of a component by the `id` that it gives itself. In `mosaic_check`, golden texts, and `suggest`, which gives `stride` as a hint with `…` in it. Clippy 1.100 wants smaller errors in `mosaic_check/src/names.rs`. `order` in `mosaic_rt/tests/core` finds another number in line 276 than it expects. `functions` and `painting` in `mosaic_compute` with OpenGL on Linux, and `motion.page.js` in the browser. `every_example_runs` in the terminal tests of `mosaic_cli` fails for `ports/fluid`: when some keys are pressed, it works on a picture for longer than the 10 seconds after which the interpreter stops a program, in `png.mos` and `display.mos`.
