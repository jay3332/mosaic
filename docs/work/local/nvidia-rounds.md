# The rounds of loops in loops, in shaders and kernels
Status: working
Updated: 2026-12-25 14:20 UTC
Paths: `crates/mosaic_shader`, and three files of tests in `crates/mosaic_compute/tests` (see *For others*)

**This branch comes after `nvidia-negations`, which is joined.**

A shader counted a round of a loop as one, however many rounds the loops in it took that weren't counted themselves ([review-2](review-2.md), point 2). So a pixel could do
60 million rounds with `for i in 0..<60000 { for j in 0..<1000 { … } }`, where [chapter 11](../../../spec/src/chapters/11-layout.typ) stops it after 65,536 with `gpu.too_long`.
Now every round counts that has begun: in loops in loops, in functions that are called, and in what makes a constant list.

## What was decided
- **A run stops exactly if its loops take more rounds than the limit** (65,536 for a pixel, 1,048,576 for an item of a kernel on a card). 65,536 are fine, 65,537 stop.
- **It may notice that late, by about 2,000 rounds at most.** A short loop doesn't look whether there are too many, it only adds its rounds. What looks is every loop that isn't short, a
  function between two short loops after 1,024 rounds without a look, and the end of the function that is called from outside. So the result is exact, and only the time isn't.
  `run.rounds` can't pass the limit by more than that either, and stays far below 2^32.
- Only rounds that began count. A loop that `break` or `return` can leave adds 1 in each round. One that nothing leaves adds all of them at once, together with those of the
  loops in it that always take place.
- **If all loops together can't take more than the limit, as far as that is known when translating, nothing is counted at all.** Most effects are like this.
- If something else stops in the same run close to the limit, either of the two can be what is told. The specification doesn't say which comes first either.
- The interpreter doesn't count, and that is right: chapter 11 says "Where `pixel` runs on the processor, loops may go on for longer", and `gpu.md` says it of the interpreter
  and JavaScript. C has the same count as the shaders, because `mosaic_c` takes the text for CUDA.
- The masked loops for NVIDIA's compiler for Vulkan are as they were: a loop with one in it that can end anywhere goes to its last number and skips the rest.

## Ways to count, on the card
`nvidia-rounds/ways.py` beside this, twice: 200 rounds of a loop whose number the compiler doesn't know, 2^16 items, the clock of the card, the least of 60 turns, RTX PRO 6000 Blackwell
at 1,455 MHz with driver 580.159.04. In the table is the time as a part of the one before, when the inner loop wasn't counted. The same shader twice differs by up to 2 %.

| Inner loop | Not counted, once more | A check in each round | A check around the loop | Its own counter, added afterwards | **1 added in each round** | **All added at once** |
| --- | --- | --- | --- | --- | --- | --- |
| Search in 16 numbers, `break` | 1.00, 1.00 | 2.50, 2.51 | | 3.29, 3.31 | 1.05, 1.04 | |
| Search in 100 numbers, `break` | 0.99, 1.02 | 6.15, 6.31 | | 1.00, 1.03 | 1.07, 1.09 | |
| 12 steps of a ray, `break` | 1.00, 1.00 | 1.56, 1.57 | | 1.04, 1.03 | 1.04, 1.03 | |
| 40 steps of a ray in a function, `break` | 1.00, 1.00 | 1.66, 1.63 | | 1.01, 1.01 | 1.01, 1.00 | |
| 5 octaves of noise in a function | 0.99, 1.02 | | 1.02, 1.05 | | | 1.01, 1.03 |
| 3 rounds in a function | 1.00, 1.00 | | 1.45, 1.41 | | | 1.01, 0.99 |
| Matrices of 4 × 4 × 4 | 0.99, 1.00 | | 1.21, 1.21 | | | 1.02, 1.01 |
| Matrices of 6 × 6 × 6 | 0.99, 1.02 | | 0.98, 1.03 | | | 0.97, 1.01 |

So nothing looks inside of short loops, and what always takes place is one addition. Three more ways were not better: all rounds paid in advance and given back at the `break`, one
call that counts the round together with the loops in it, and each loop of a nest adding for itself.

## Not done yet
- Tests with every compiler, and what `effect` and a kernel with loops in loops cost before and after.
