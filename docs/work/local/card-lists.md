# Lists stay on the graphics card

Status: working
Updated: 2026-12-29 20:27 UTC
Paths: crates/mosaic_c/runtime/include/mosaic/{card,work}.h, crates/mosaic_c/runtime/src/work.c, crates/mosaic_c/src/code/card.rs, crates/mosaic_rt/src/kernels.rs

By the eighth machine, on `local/card-lists`, from `local/joined`. Step 7 of [gpu.md](../../design/gpu.md), natively.

## Done

- A list that the card has already, because it was sent before or is the result of a kernel, isn't sent again. The thread of the work holds it, with one more owner, so whoever changes it gets a copy. How it works is in gpu.md, "What stays on the card, as it is built".
- `mos_card_arg` has an `id`, `mos_card_over` one for the result, and `mos_card_id` and `mos_card_forget` are new. All of this is between generated code and the library for kernels, and none of it is in `mosaic.h`.

## Found, and repaired but not tested yet

A program that ended while the card was still being opened, which takes about 0.2 s, hung or crashed in about 1 of 100 runs. Drivers register exit handlers of their own while they are opened, so those ran before ours, with another thread still in the driver. This has been so since `card-kernels`. `kernels::close()` is now called before all exit handlers, by `end_with` and by both main functions, and waits up to 3 s for a card that is being opened. It compiles; whether the hangs are gone hasn't been shown yet. That needs many starts, which belong on GitHub with Mesa.

## Checked

- `tests/whole/card.mos` with lists that are changed after a call, more of them than are kept, and results that are used again: the same with the processor, the card, both and automatically, in release and development.
- 80 works in a row with lists of 16 MB: 347 MB at most.
- 200 kernels over 4 million `int`: 1.30 s before, 0.85 s now.

Not done: lists with items that aren't words (`uint8`, structs with `bool`) are still sent each time, and a result always comes back.
