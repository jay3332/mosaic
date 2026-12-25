# Values that NVIDIA's compiler for Vulkan mixes up in short branches

Status: working
Updated: 2026-12-25 14:52 UTC
Paths: crates/mosaic_shader, docs/work/findings/nvidia-vulkan-branch.md

## Done

**What was wrong.** After `if (d) { s = s + z; y = s + 5; }`, `y` was `s + z + z + 5` in Chrome's WebGPU and everywhere else where NVIDIA's compiler for Vulkan
(driver 580.159.04) gets the shader. The machine code shows why. A short branch becomes instructions that are skipped one by one, and the old and the new `s` share a
register. Then `s + z` and `+ 5` are joined into one instruction, which reads `s` after it was overwritten.

**When it happens**, found with small programs of random statements:

- A branch changes two values or more, and one is computed from another one that changes. The order of the statements doesn't matter, and whole numbers and `float` are hit. `if`,
  `select` and `switch` end alike.
- What follows a `break`, `continue` or `return` counts as a side of the branch, and after a `break` the next rounds of the loop too.
- Branches that ask the same are one branch for the compiler, with everything between them. So are those where one asks what the other set:
  `if (d) { s = s + z; found = 1; } if (found == 1) { y = s + 5; }`. Two changed values are enough there.
- Functions are put into each other first, so all of this happens across calls.

**The cure.** `branches.rs` finds these branches in the finished text and puts `mo_keep();` into them. That is a store that never happens, under a number that is always 0 and that the compiler
can't know. With a store in it, a branch stays a branch. All others keep their text, and so do GLSL, Metal, HLSL and CUDA, which don't go to this compiler. In kernels the 0 is
the third of the numbers that `mosaic_compute` sends, which was free and always 0. Who calls `translate` for WGSL has to give `mo_keep`; without it the shader doesn't compile, so nobody can forget it.

What else was tried, on the 94 programs that were wrong of the first 13,800 through `glslang`. Two of the 94 are another mistake, see "What is left".

| Written instead | Still wrong of 94 |
| --- | --- |
| A store that never happens, in every branch and behind every early end | 2 |
| The same, only where the rule above says so | 2 |
| `OpMemoryBarrier`, which WGSL doesn't have for this | 2 |
| `atomicLoad` that nobody needs | 2 |
| A loop that is empty, or never begins | 7, 6 |
| New values in variables of their own, chosen with a mask at the end | 33: it can't be used where a branch leaves |
| `if (zero != 0) { return; }`, with the programs in a function, where 80 of them are wrong | 9 |

**Tests.** Five functions in `cases.mos` (`added_twice`, `masked_and_added`, which is `p68`, `left_with_a_value`, `asked_twice`, `asked_twice_in_functions`). The random functions make
such branches now, and a third of them give back everything that the branches change.

**For NVIDIA:** [`nvidia-vulkan-branch.md`](../findings/nvidia-vulkan-branch.md), with this, the missing products and the crash of 5e2e4521e.

## How it was tested

RTX PRO 6000 Blackwell, driver 580.159.04. Every program runs for 416 rows, and `numpy` says what is right.

TABLE

## Should mosaic_compute compare a few items with the processor?

Yes, for exact kernels, once for each kernel and card. The first items of a new kernel run on the processor anyway, to see what it costs. The card gets them again, up to 1,024 of them,
before the rest, and both results have to be the same, bit for bit. If not, the kernel stays on the processor, and the report of `Compute` says so.

- **What it costs:** one more small run on the card the first time, well below the 2 to 30 ms that preparing the kernel takes, and nothing afterwards if the answer is remembered with the costs, for the driver's
  version too. The processor may have to compute some more items until there are enough.
- **What it catches:** most mistakes like this one. Where a program was wrong here, usually a third to all of 416 rows were, and 22 at least. If 5 % of the items are wrong and don't lie together, 1,024 of them
  miss that with a chance below 10^-22. It also finds mistakes of other compilers that nobody knows yet, and cards that are broken.
- **What it misses:** branches that the first items don't take, and lists are often sorted, or zero at the beginning. So the items should come from the whole list, which means a small list of its own for the
  card. It misses mistakes that depend on how many items run at once, and those in loops with more rounds than these items have. Kernels with `float` may differ in the last bits, so a limit would be a guess: only stops and whole numbers can be compared there. And it doesn't help
  effects, which nobody computes on the processor.

So it's a net below the tests, not in place of them. I haven't written it.

## Questions

None.

## For others

Not ready: don't take it in yet.
