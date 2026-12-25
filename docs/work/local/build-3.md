# `mosaic build`: sizes and packages from npm

Status: ready
Updated: 2026-12-25 10:08 UTC
Paths: `crates/mosaic_tools/src/build/`, `crates/mosaic_bind/src/js/{ship,imports}.rs`, `crates/mosaic_cli/src/commands/build.rs`

## Done
On top of `local/build-2`, which is in it: join this one instead.

- **Programs contained the home folder of whoever built them**, and so their user name: 96 times in `todo`, in messages of the runtime. The paths are short now (`cargo/…`, `mosaic/…`), in the runtime, in libraries in Rust, and in the maps of pages. **What was built before should be built again before it is given away.**
- **`--explain-size`**: what takes the space, for programs from the list of the linker, for pages from the map. In `--json`, with every crate and component. Microsoft's linker has no such list, and it says so.
- **Packages from npm** in pages, with everything that they import, and their licenses. Scripts of the program may import other files and packages too. Refused, with the reason: what is written for `require`, what needs Node, and what isn't a script.
- **`--base /shop/`** for a page that isn't at the top of its server.

## What takes the space
`todo` for the terminal, 2.4 MB:

| | |
|---|---|
| Text | 845 kB: `harfrust` 388, `read_fonts` 228, `mosaic_text` 206 |
| Library of Rust | 535 kB, of which about 60 only show where a program stopped (`gimli`, `addr2line`, `rustc_demangle`) |
| Views and layout | 369 kB: `mosaic_scene` 279 |
| Controls and the program | 111 kB |

A terminal doesn't shape text, so the first line is the first place to look. As a page, `todo` has 50 kB before compression: 28 for what all programs have, 18 for controls, 4 for the program.

## How it was tested
- `mosaic_tools` 171 of 171, `mosaic_cli` `program` 73 of 73 with `makes_programs`. Clippy says nothing about new code. It compiles for Windows and Linux.
- The lists of three linkers were read: Apple's, GNU's for Windows, and LLVM's for Linux. Whole programs only on a Mac.
- 19 real packages: 16 are shipped, and 15 of them load in Chromium, among them `three`, `d3`, `chart.js`, `zod`, `axios` and `lodash-es` with 641 files. `immer` asks for `process.env`, which the build had said. `dayjs`, `left-pad` and `highlight.js` are for `require`. A page with `marked` shows its HTML.
- The 40 examples give the same results for the web as in `build-2`.

## Questions
1. Many packages ask for `process.env.NODE_ENV`, and each bundler writes `"production"` there. Shall we too? The files wouldn't be unchanged then.
2. There is no `site` in an `app` yet. Who adds it to the language? The build then takes the path from there, and `--base` stays for others.

## To go on
- The two questions of `build-2`, then `.deb` and AppImage, `--lib`, iOS and Android.
- Times on a quiet computer.

## For others
- `mosaic_bind` has three red tests on a Mac, and I didn't look for the reasons. `real_headers`: `mkstemp_dprotected_np` is unavailable. `zlib`: `gzopen(text, text2)` instead of `(path, mode)`, although Apple's header has the names. `headers`: `notes.mos` is different from line 142 on.
- "Format and lint" is red because of `mosaic_check/src/finite.rs:263` (`map_entry`), also without this branch.
- `mosaic_c`: `later::functions_in_rust_run_on_other_threads` fails before anything in Rust is compiled: "this function needs a component".
- Chapters 18 and 19 of the guide still say that `mosaic build` is being written, and name a target `windows-x64`, which doesn't exist.
