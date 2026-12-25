# `page-state`: what a page keeps while its program changes

Status: working
Updated: 2026-12-25 16:46 UTC
Paths: `crates/mosaic_js` (names of cells, and the part of the runtime that goes on with another program), `crates/mosaic_tools/src/run/page`, the page tests in `crates/mosaic_cli/tests/program/live.rs`, and this

The second part of what the board gave after `build-5`: `mosaic run --target web` shows a change within 0.2 s, but the page starts anew. After this, state that still has a place stays, as in a window. Web components come after it, on a branch of their own.

## Done
Nothing yet.
