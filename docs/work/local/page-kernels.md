# Kernels on the graphics card in pages

Status: working
Updated: 2026-12-29 21:29 UTC
Branch: `local/page-kernels`, from `local/joined`
Paths: `crates/mosaic_js/src/code/{card,apart,intrinsics}.rs`, `crates/mosaic_js/runtime/src/{card,apart}.js`, `crates/mosaic_js/tests/{workers.rs,browser/cards.mjs,programs/cards.mos}`, `crates/mosaic_js/runtime/tests/card.node.mjs`, `docs/design/gpu.md`

Step 5 of [gpu.md](../../design/gpu.md#in-finished-programs): a kernel with `impl gpu` in a work (`await in_background(() => …)`) is computed with WebGPU, if that is faster.

## How

A worker can't wait in the middle of a work. It can already leave one at a loop that others do in pieces, and run it once more with the result. An `over` does the same now: the first items show how long one takes; if the card is worth it, the work is left, the card makes the list, and the work runs again and gets it. Works are pure, so nobody can tell. [The README of the runtime](../../../crates/mosaic_js/runtime/README.md#workers) has the rules.

- `app.js` has nothing of it. `work.js` has the WGSL of the kernels that works use, and `card.js`, only if there is one.
- The new list of a kernel stays on the card for the next one, also for a third that reads both.
- Items can be numbers, colors, `bool`, enums without parts, structs and tuples of these. A kernel can read a whole list. The same kernels as natively: with floating-point numbers they need `within`.
- If an item stops, the card is lost or full, or there is none, the processor does it.

## A mistake that was there before

The pieces of a loop were joined where they lie, so a work that ran a third time got lists with items twice. Nothing ran a third time until now.

## Tests

- `workers.rs`, `kernels_on_a_card`: seven programs in Chromium, whose WebGPU computes with the processor. They print the same as without a card, in release, in development, and with every kernel and loop given away; also with no card, one that is lost at the third step, and one without memory.
- `card.node.mjs`: when a list goes to the card, with a clock of the test.
- All tests of `mosaic_js` that need no pictures passed: its own, `golden`, `left_out`, `needed`, `runtime`, `workers`, `again`, `leaving`, `foreign`, `fuzz`, `random`, `pages`, `places`.

## To decide

- The work runs again after each kernel. The design had async functions made of works. That would allow long simulations (more than 30 million items in all lists of a work), and needs a pass in `mosaic_ir`, and slower code for everything that such works call.
- `card.js` has its own 90 lines for WebGPU and doesn't share `mosaic_compute/web/compute.js`, which is made for asking again and again from WebAssembly.

## Open

- Safari and Firefox: nobody has tried them. Where a worker has no WebGPU, the processor computes as before.
- While developing, nothing compares the lists of the card with the processor. Native programs do.
- A kernel for which the card has failed once stays with the processor in that worker, also for shorter lists.
- What a page gains on a real card isn't measured: no browser here gave a page the real one. A software card was 1.5 to 2 times slower than the processor, so pages refuse those.
