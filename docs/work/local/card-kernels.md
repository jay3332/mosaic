# Kernels on the graphics card

Status: working
Updated: 2026-12-29 18:13 UTC
Paths: crates/mosaic_c/src/code/{card,kernel}.rs, crates/mosaic_c/runtime/include/mosaic/card.h, crates/mosaic_rt/src/kernels.rs, crates/mosaic_check/src/{kernels,shaders}.rs, the parser and the formatter for kernels, spec/src/chapters/17-kernels.typ

By the eighth machine, on top of `local/joined`. **Taken from the list:** steps 3, 4 and 6 of [gpu.md](../../design/gpu.md), "In finished programs".

## Done

- **`impl gpu`**, without code, and **`within n`** behind `verify`. The code for cards is made from the reference. What a card can't do is `gpu.unsupported`, with the calls that lead there. A kernel with `float` or `float32` and without `within` is `kernel.within`, with a fix. `impl gpu = …`, `impl metal` and the like say what to write.
- **Native programs compute such kernels on the card**, if a work calls `over`: SPIR-V on Linux and Windows, Metal's text on systems of Apple, nothing with musl and on Android. A thread "kernels" of the library owns the card. The thread of the work asks it and waits.
- It is opened when kernels have run on the processor for as long as opening takes (0.2 s), so short programs never open it. Then both are measured for each kernel, and the faster one gets the call. The loser has another try from time to time, less and less often.
- Items with `uint8`, `bool`, enums, `float`, structs and tuples are written word by word. Lists whose items are words already are sent as they lie there.
- If an item stops, the card is lost, an item takes too long or there is no card, the processor computes the call. So a stop has the same code, message and place. A work that nobody waits for is left, also while the card computes.
- At the end of the program the card is closed before the driver cleans up.
- A program built with `--develop` compares the first 1,000 items of each call with the reference, and stops with `kernel.refuted` if one is something else than `within` allows.
- `MOSAIC_KERNELS=processor`, `card` or `both` for tests. With `card`, the program says on the error stream which kernel the card hasn't done. Without that, nobody would notice.
- Only programs with such a kernel in a work have any of it. `MOS_INTERFACE` is unchanged: the new functions are declared in `mosaic/card.h`, which only these programs include.

## Measured

Finished program for the command line, GCC, Linux, 4 threads of a processor, a card of NVIDIA (Blackwell). 240 calls over a million `int`, each with 100 rounds of a random number generator, and then 400 calls that only multiply and add:

| Who | s |
| --- | ---: |
| The processor | 11.3 |
| The card, opened at once | 1.3 |
| Left to itself | 1.2 |

## Not built

- Lists that stay on the card between two calls (step 7). Each call sends and gets its lists.
- Kernels in a row as one (step 2), and pages (step 5).
- A list that every item reads (`field: List<int>`) works on the card. On the processor, such a kernel still runs on one thread.
- Libraries (`--lib`) and native test programs leave kernels to the processor.

## How it was tested

- `crates/mosaic_c/tests/whole/card.mos`, as a finished program and one with `--develop`, with all four settings: results, the stop, and that every other kernel was really done by the card.
- Cases for the checker, the examples of the codes, the grammar of tree-sitter.
- By hand: a work that is left while the card computes, and the end of the program right after it.
- Not yet: Windows, macOS, and Linux with Mesa's drivers.

## Questions

- A program with `impl gpu` needs about 100 MB more memory once the card is open: that is the driver of NVIDIA. Is that all right without asking, as the kernel says `impl gpu`?
