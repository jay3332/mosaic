# Programs that paint themselves into a page are tested by themselves

Status: working
Updated: 2026-12-29 20:02 UTC
Paths: .github/workflows/build.yml, crates/mosaic_rt/tests, crates/mosaic_rt/web

By the ninth machine.

## Done

- From 25 to 29 December, no native program could start in a page: `web/mosaic.js` wrote six numbers into room for five. `tests/web.mjs` would have shown it, but was only run by hand. The number is repaired in `both-next`, with a test in `layout.rs` that needs no browser.
- Behind it was a second one: the core uses `calloc`, and neither the headers for pages nor the library had it, so nothing for a page compiled. It is there now, and all files of the core compile with those headers.
- `crates/mosaic_rt/tests/web.sh` builds `todo.c` for Linux and for a page, uses both, and compares the pictures. *Build* has a job for it, alone with `-f only=page`.

## How it was tested

- Build 52601685413, the first with the new job: the program for Linux runs, and the one for the page didn't compile for want of `calloc`.

## Questions

## For others
