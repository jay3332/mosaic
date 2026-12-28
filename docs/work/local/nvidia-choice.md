# Where a kernel runs, and what a wrong choice costs
Status: working
Updated: 2026-12-25 16:13 UTC
Paths: `crates/mosaic_compute`, without Vulkan and CUDA

These are findings 4, 5, 6, 10 and 13 of the review of the numbers of `local/nvidia`.

## Done
**The cause.** `Compute` believed one measurement, and measured only the place that it used. While the cost on the processor was unknown, only a piece of more than 0.3 ms counted. A cheap kernel has none, except when something else interrupted it. Then the cost was up to 850 times too high, every list that was long enough went to the card, nothing measured the processor again, and `memory` kept the cost for the next start. And nobody counted what it costs to ask a card for the first time: preparing a kernel takes 2 to 31 ms.

1. **Nothing is known after one measurement.** The least of the last two counts, for the processor, for the card and for what its smallest piece takes. Something else can make one of them too long, but hardly two in a row. What `remember` was given counts like one measurement.
2. **Short lists are measured, too.** Items and time are added up over pieces and lists until they are 0.15 ms. So a kernel whose lists take 0.5 ms on one thread gets all threads.
3. **The other place gets a try when it could have saved what that costs.** While a list is computed on the processor, the crate adds up what the card could have saved at best, if it needed no time beyond its smallest piece and the ways. When that is as much as finding the card, preparing the kernel and a try that fails cost, the card gets the next list. So a program never loses more with a card than the card could have saved until then. If a try was for nothing, the next one has to wait twice as long, up to 64 times. The same the other way round: when a kernel ran on the card for long enough, the first items of a list show again what the processor needs.
4. **A slow card is given up in the middle of a list**, when what is left would take longer there than the whole list takes on the processor. The old limit was four times as long.
5. **A card without a clock is measured exactly if the program waits.** Its pieces only have two bounds: the looks at which they weren't done, and those at which they were. The lower one was often 0, and then a card seemed to cost nothing and kept every list. But if a piece wasn't done and a program that waits for it goes on, it ended just then. So both bounds are the same, as with a clock. If a program only looks now and then (`poll`), such a card is given up when it is clear that it is slower, and not before.
6. **A driver that computes on the processor** (llvmpipe, SwiftShader and others, the same names as in `mosaic_gpu`) is only used if `only(Some(Place::Card))` asks for it, so that tests still can.
7. `speed` compares the choice for a list that is only on the card with the processor after the same rest, and shows that as its own column.

## Numbers
**In a model of both rules** (a port of `job.rs`, `pace.rs` and `costs.rs` to JavaScript with made-up times, not in the repository; it gives the same numbers as the tests with the pretended card):

| | Old rule | New rule | New rule, if the card has no clock |
| --- | ---: | ---: | ---: |
| 21,312 programs: they lost more with the card than it could have saved | 9,612 | 0 (0.73 of it at most) | 0 (0.78) |
| One pause of 5 ms, at each of some 15,000 moments: cost besides the pause, at most | 13.7 s | 30 ms | 34 ms |
| Pauses of 0.1 to 5 ms with a chance of 5 % at each step, 300 lists: more than in the faster place from the beginning, average of 1,920 runs | 229 ms | 23 ms | 32 ms |
| The same, at most | 13.3 s | 0.21 s | 0.58 s |

The programs were combinations of four costs on the processor, cards of 64 to 100,000 lanes that are 5 to 50 times slower than a core, 2 to 30 ms for preparing, 100 to 5 million items, 1 to 300 lists, 1 and 12 threads, and lists here and on the card. If `remember` gets costs that are up to 1,000 times too high or too low, 5,000 lists take at most 0.3 s longer than with the right ones.

**The new tests with the old rule** (the old `job.rs`, `costs.rs` and `pace.rs`, `cargo test -p mosaic_compute --lib`): six of them fail. The first list already lost 20.9 times what the card could have saved. After a pause at the first moment, 99 of 100 lists were in the slower place. Lists of 0.5 ms were never measured. llvmpipe was taken for a card.

## How it was tested
- In the tests with the pretended card, the processor takes made-up time now, too, finding the card and preparing a kernel take time, and something else can keep the computer busy for 5 ms at any moment. `a_try_never_costs_more_than_it_could_have_won` and `a_pause_never_decides_for_long` test the two properties, with and without a clock. The limits are those of the rule: a try is paid for before, and a pause costs at most two tries (24 ms). Every list is compared with what the processor gives.
- At first both tests failed for cards without a clock: that is the error of point 5. And a card that does many items at once was given up, because the time of its smallest piece was only known from one look. Then the model got such cards, too, and showed four more errors:
  - The short end of a list made the pieces of the next list too small, for good, also with a clock.
  - A card that is done before anybody asks counted as not tried, so it hardly got any lists.
  - The only measurement of the smallest piece could be the one with the pause.
  - A piece that can't get longer because it has the most items that are allowed was taken for the sign of a slow card.

## What isn't done
- A cost that depends on a number for all items, or on the length of a whole list (`Arg::Whole`), is still one number for each kernel. It is measured again and again, so it follows, but by at most an eighth at each measurement.
- `memory` doesn't keep how long preparing took. So the first kernel of a program waits until the card could have saved 30 ms, although it often takes 2 to 3 if the driver has kept it. That costs 30 ms once at most.
- Browsers: not measured.

## For others
- `local/vulkan` (at `46a1fdc77`) changes the same lines in two places. Joining them wasn't tried, only looked at:
  - `job.rs`, `try_card`: the lines of this branch, without `price` and `missed` (also in `lib.rs`). `with_vulkan` sets `preparing: vulkan::PRICE` instead. Then the card is opened when it could have saved that and a try, which is 12 ms. As long as another thread opens it, lists stay here and nothing is forgotten.
  - `costs.rs`, `costs_survive_a_text`: the lines of this branch, with the second argument of `key`.
  - Its test `a_card_has_its_price` sets `price`, which becomes `preparing`. With 0 it expects the card at the first list of 10 ms. It comes at the second one, because a try costs 12 ms.
