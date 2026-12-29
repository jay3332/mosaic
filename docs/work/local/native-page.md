# Programs that paint themselves into a page are tested by themselves

Status: ready
Updated: 2026-12-29 20:28 UTC
Paths: .github/workflows/build.yml, crates/mosaic_rt/tests, crates/mosaic_rt/web

By the ninth machine.

## Done

- From 25 to 29 December, no native program could start in a page: `web/mosaic.js` wrote six numbers into room for five. `tests/web.mjs` would have shown it, but was only run by hand. The number is repaired in `both-next`, with a test in `layout.rs` that needs no browser.
- Behind it was a second one: the core uses `calloc`, and neither the headers for pages nor the library had it, so nothing for a page compiled. It is there now, and all files of the core compile with those headers.
- `crates/mosaic_rt/tests/web.sh` builds `todo.c` for Linux and for a page, uses both, and compares the pictures. *Build* has a job for it, alone with `-f only=page`.

## How it was tested

- Build 52601685413, the first with the new job: the program for Linux runs, and the one for the page didn't compile for want of `calloc`.
- Build 52606585590 on 9707bb292 passes: `todo.c` is used in Chrome with the pointer, the keyboard and composed text, keeps what it should, and not a pixel differs from the program for Linux.

## Questions

## For others

- **Emoji are empty boxes** in programs that paint themselves into a page: they only have the fonts that come with them, and Inter and JetBrains Mono have none. A page can't read the fonts of the system, but it could paint such signs with the canvas of the browser and give the picture to the program. That is for whoever has `front/web.rs`.
- Only Chrome was used, and only one program. Firefox and Safari have never run one.
