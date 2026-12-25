# Where a kernel runs, and what a wrong choice costs
Status: in progress
Updated: 2026-12-25 15:25 UTC
Paths: `crates/mosaic_compute`, without Vulkan and CUDA

These are findings 4, 5, 6, 10 and 13 of the review of the numbers of `local/nvidia`.

## Done
**The cause.** `Compute` believed one measurement, and measured only the place that it used. While the cost on the processor was unknown, only a piece of more than 0.3 ms counted. A cheap kernel has none, except when something else interrupted it. Then the cost was up to 850 times too high, every list that was long enough went to the card, nothing measured the processor again, and `memory` kept the cost for the next start. And nobody counted what it costs to ask a card for the first time: finding it and preparing a kernel take up to 30 ms.

1. **Nothing is known after one measurement.** The least of the last two counts, for the processor, for the card and for what its smallest piece takes. Something else can make one of them too long, but hardly two in a row. What `remember` was given counts like one measurement.
2. **Short lists are measured, too.** Items and time are added up over pieces and lists until they are 0.15 ms. So a kernel whose lists take 0.5 ms on one thread gets all threads.
3. **The other place gets a try when it could have saved what that costs.** While a list is computed on the processor, the crate adds up what the card could have saved at best, if it needed no time beyond its smallest piece and the ways. When that is as much as finding the card, preparing the kernel and a try that fails cost, the card gets the next list. So a program never loses more with a card than the card could have saved until then. If a try was for nothing, the next one has to wait twice as long, up to 64 times. The same the other way round: when a kernel ran on the card for long enough, the first items of a list show again what the processor needs.
4. **A slow card is given up in the middle of a list**, when what is left would take longer there than the whole list takes on the processor. The old limit was four times as long.
5. **A driver that computes on the processor** (llvmpipe, SwiftShader and others, the same names as in `mosaic_gpu`) is only used if `only(Some(Place::Card))` asks for it, so that tests still can.
6. `speed` compares the choice for a list that is only on the card with the processor after the same rest, and shows that as its own column.

## How it was tested
In the tests with the pretended card, the processor takes made-up time now, too, finding the card and preparing a kernel take time, and something else can keep the computer busy for 5 ms at any moment.

## What isn't done
- A cost that depends on a number for all items, or on the length of a whole list (`Arg::Whole`), is still one number for each kernel. It is measured again and again, so it follows, but slowly.
- Another program that needs the card at the same time only shows as longer measurements.

## For others
- `local/vulkan` adds a price for connecting to job.rs and lib.rs (`price`, `missed`, `PRICE`). With this branch, it can set `Compute::preparing` to that price instead: `Cost::choose` waits until the card could have saved it.
