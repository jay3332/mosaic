# `mosaic build`: programs

Status: ready
Updated: 2026-12-25 09:37 UTC
Paths: `crates/mosaic_tools/src/build/`, `crates/mosaic_cli/src/commands/build.rs`

## Done
The second step, on top of `local/build`, which is in it: join this one instead.

- `--target macos`, `windows` or `linux`, each on its own system, and `--target terminal`.
- macOS: `.app` and `.dmg`, with `--develop` only the `.app`. Windows: `.exe`, or `.msi` if the program has files. Linux and terminals: the program, its files in `assets`, and `licenses.txt`.
- Notices of everything inside go with each. Icon, name, version and `LICENSE` come from the app and the package. A file without an `app` gets its own name instead of "App".
- The library with windows is built from the source of Mosaic once and kept in the cache. Computers without the source take `MOSAIC_LIBRARY` or `../lib/mosaic/<target>/libmosaic_rt.a` beside the tool, for whoever makes the installer.
- For the web, it says which first screens aren't in the page and what they need, such as `localStorage`.
- Messages for a missing C compiler, a missing C library, a program that uses JavaScript, and a line after five seconds that it is still building.

## How it was tested
- The seven tests of `build` in `mosaic_cli`, with the one that is left out usually, `makes_programs`. All 59 of `program` passed before the last join. It compiles for macOS, Windows and Linux, and clippy says nothing about these files.
- The web once more after the last join: 27 of 40 examples are built, and all but `ray_weekend` start in Chromium.
- All 40 examples on a Mac: 33 were built as `.app`, and 33 for terminals. Not built: `compass`, `drawing_board` and `jetsnack` ("`canvas.clip_rect` needs a component"), those without something to show, and those that aren't made for the target.
- All 33 for terminals were started in a pseudoterminal, showed their screen and ended with Ctrl+C. `sheet`, `orca` and `piano_roll` didn't end at the first one; I didn't press it twice.
- **Not tested:** no `.app` was opened, because no windows may appear here. Nothing was run on Windows or Linux, and nothing with a certificate.

Sizes: `counter.app` 2.5 MB, the largest (`uptime`) 3.9 MB, `todo.dmg` 1.4 MB. On a Mac with a load average of 90, most took 2 to 15 s; an unchanged one takes 0.6 s of processor time. The budget of two seconds has to be measured on a quiet computer.

## Questions
1. Packages for Debian need an address for mail, and an AppImage downloads its runtime. Where shall the address stand, in `mosaic.toml`? And may a build use the network for the runtime?
2. Publisher, category, languages and permissions aren't in the `app`. Shall they be in `mosaic.toml` too?

## To go on
- `.deb` and AppImage after question 1. `--explain-size`, `--lib`, iOS and Android, other systems than its own.
- Times on a quiet computer, and what Slint needs.
- A job on GitHub that builds and starts the examples: `cargo test -p mosaic_cli --test program makes_programs -- --ignored` is a beginning.

## For others
- `mosaic_play` doesn't compile for `wasm32-unknown-unknown`: `mosaic_tools` needs `mosaic_tui`, which has no terminal there. That isn't from here.
