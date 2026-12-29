# Programs that paint themselves into a page are tested by themselves

Status: working
Updated: 2026-12-29 17:15 UTC
Paths: .github/workflows/build.yml, crates/mosaic_rt/tests, crates/mosaic_rt/web

By the ninth machine.

## Done

- From 25 to 29 December, no native program could start in a page: `web/mosaic.js` wrote six numbers into room for five. `tests/web.mjs` would have shown it, but was only run by hand. The number is repaired in `both-next`, with a test in `layout.rs` that needs no browser.
- `crates/mosaic_rt/tests/web.sh` builds `todo.c` for Linux and for a page, uses both, and compares the pictures. *Build* has a job for it, alone with `-f only=page`.

## How it was tested

## Questions

## For others
