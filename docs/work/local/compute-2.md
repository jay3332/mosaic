# Long items of kernels
Status: ready
Updated: 2026-12-25 00:51 UTC
Paths: this report, and `crates/mosaic_compute` and `crates/mosaic_shader` where the limit for rounds is

## Done

- A graphics card does at most 1,048,576 rounds for one item (`mosaic_shader::MOST_CARD_ROUNDS`). The limit of the language stays at 16,777,216 (`MOST_KERNEL_ROUNDS`).
- When an item needs more, the processor computes the whole list from its start, and finds the first item that stops, if there is one. So the results and the stops are the processor's, and nobody is told that a card was asked.
- The card isn't asked again for this kernel until the program ends. Otherwise each call would do the work twice. That isn't remembered for the next start of the program.

## How it was tested

- With a made-up card: no item stops, one before the long item does, or one after it, by waiting and by asking again and again. The second call doesn't reach the card, and no memory is left.
- On Metal, and in Chrome with WebGPU and WebGL 2: an item with exactly as many rounds stays on the card, one with one more doesn't, and both have the right results. All other tests pass there, too. **Not run:** OpenGL, which CI does.
- An item with the most rounds takes 53 ms on Metal and 80 ms with WebGL 2, on an M1 Max with other work running. Before, it was about 0.9 s.
- `mosaic_shader` and `mosaic_gpu` pass. Format and Clippy are clean.

## Questions

1. **Who counts on the processor?** The function that a generator writes for it has no limit, so there a loop with more than 16,777,216 rounds goes on, against `gpu.md`. I propose that the generators and the interpreter count for kernels that run with `over`, or that the sentence in `gpu.md` only speaks of cards. Meanwhile the processor goes on.

## For others

Nothing.
