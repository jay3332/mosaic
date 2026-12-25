# Pieces of kernels that are short enough for the screen
Status: ready
Updated: 2026-12-25 14:23 UTC
Paths: `crates/mosaic_compute`, without Vulkan and CUDA

## Done
**The cause.** With OpenGL nobody asked the card how long a piece took. The time was taken from one look to the next, and when two pieces were done at the same look, the second one seemed to take no time at all. The crate learned 1 to 10 ps for an item that takes 2,400, so only the limit of 4 million items kept a piece short. A wrong number that was remembered made the first pieces of the next run too long as well.

1. **The card says it itself** (`6966e5f3b`, and `3ce747c3e` for browsers): two marks of `GL_TIMESTAMP` around each piece, `EXT_disjoint_timer_query` in OpenGL ES and WebGL 2, `timestamp-query` in WebGPU. Nobody waits for them, and they are thrown away after a disjoint event. They cost 1.5 µs for each job.
2. **Without a clock** (`6966e5f3b`) there are two limits for a piece, from the looks at which it surely hadn't begun and surely was done. What is seen done together is measured together. The size follows from both, so a piece takes 24 ms at most, and doesn't get tiny for a program that looks 60 times a second.
3. **A bound that needs no memory** (`6966e5f3b`): the first piece of a kernel in each run of a program is the smallest that there can be (64 items, a row of 2,048 in WebGL 2), whatever was remembered, and a piece is planned to take at most eight times as long as the one before.
4. **A card does many items at once** (`2004ce8be`, `68aefdc1d`), so a few items take as long as 200,000. Sizes and decisions keep apart what the smallest piece takes and what each item costs beyond that. Otherwise long lists took a thousand pieces, and short lists kept long ones away from the card.
5. **A number for all items that has grown** (`51a43957c`), such as a count of rounds, makes the first pieces shorter by as much. Without this, a list with a thousand times as many rounds got one piece of 480 ms in the test.
6. **Small lists that are only on the card are computed there** (`321865483`), because bringing them here takes longer than the work. For 100,000 additions the choice took 9 to 11 times as long as the best one before, and takes 0.8 to 1.0 times now.
7. **A result is copied once instead of twice** (`b4a398eed`).
8. `speed poll` (`61147d823`, `23b8f96a3`, `96cfd2e7a`) shows how long a whole job takes, and the same with a driver that seems to have no clock. It also counted the time in which the processor sends the list as work of the card. The 28 ms in the README and the 67 ms in the task contain that: the card worked for 20 ms in each call.

## Numbers
`cargo run --release -p mosaic_compute --example speed poll`: 12 million items with 10,000 rounds each, 29 ms of work for the card. OpenGL ES, RTX PRO 6000 Blackwell Max-Q, driver 580.159.04. Three runs of each program in turns, 12 threads for them alone. The program from before has the same example. A call of `poll` gives the card two pieces.

| In milliseconds | Longest call, before | After | Whole job, before | After |
| --- | ---: | ---: | ---: | ---: |
| Asks again at once, first job | 15.2 | 11.9 to 12.6 | 33.7 to 35.2 | 36.4 to 45.4 |
| The next jobs | 20.1 to 20.2 | 11.9 to 12.0 | 29.0 to 32.2 | 30.1 to 34.0 |
| Asks every 16 ms, first job | 15.2 | 11.9 to 12.0 | 82.2 to 86.2 | 130 to 136 |
| The next jobs | 20.1 to 20.2 | 11.9 to 12.0 | 36.6 to 40.6 | 67.3 to 70.1 |
| Without a clock, at once, first job | | 15.1 to 19.2 | | 32.8 to 40.5 |
| The next jobs | | 13.3 to 20.0 | | 29.5 to 32.3 |
| Without a clock, every 16 ms, first job | | 13.8 to 15.9 | | 198 to 202 |
| The next jobs | | 20.1 to 23.9 | | 36.5 to 44.5 |

So the longest piece takes 6.0 ms instead of 10. Before, only the limit of 4 million items kept it at that: with items that are ten times as expensive it would be 100 ms. A program that asks every 16 ms gets 12 ms of work done at each look, and that is why its job takes 1.8 times as long as before.

These runs are of `321865483`. The last state was measured again when other programs used the card as well and made it slower (mostly 3.4 to 4.1 ns for each item instead of 2.4). The longest call then mostly took 12.0 to 12.8 ms, and with the program from before 33 to 40. With both programs, some calls took 52 to 158 ms, also for a kernel that needs 0.03 ms: something else had the card then.

**All kernels**: `speed` with the program from before and with `51a43957c`, one right after the other, 6 threads for each alone. New divided by old, in the middle:

| Items | Sent, computed and read | Of that, reading | Stays on the card | Where the crate wants, list on the card |
| --- | ---: | ---: | ---: | ---: |
| Up to 10,000 | 1.10 | 1.07 | 1.14 | 0.81 |
| 20,000 to 500,000 | 0.89 | 0.70 | 1.18 | 1.14 |
| From a million | 0.67 | 0.54 | 1.09 | 1.06 |

So a short list needs more time on the card than before: 3 to 4 µs more of 20 if it stays there, and 5 more of 47 with sending and reading. Only a part of that is known (below). The worst choice for lists that are only on the card went from 18.0 times the best to 1.1. For lists that are here it is the same as before: 3.5 times (`rounds` with 1,000 items, 0.19 ms on the processor and 0.05 on the card), because work of less than 0.2 ms stays on the processor.

What the marks cost: middles of 150 runs of 1,000 items in turns with and without a clock, 23.6 and 22.1 µs if the list is there and stays, 50.9 and 49.2 µs with sending and reading.

## How it was tested
| What | What came out |
| --- | --- |
| `cargo test --profile quick -p mosaic_compute --lib --tests -- --nocapture` on the card above, with the shared branch (`de9f80a08`) and `local/nvidia` (`a3b1b7e6f`) taken in | All pass: 31 in the crate, `context` 3, `functions` 2, `lists` 9, `painting` 1, `whole` 2. The output names the card |
| The same with the shared branch at `ab4539ea9` | Not run, because the queue for builds was too long. The crate is the same there, but shaders compare in another way (`mo_less`) |
| `gh workflow run try.yml -f crates=mosaic_compute`, with formatting and clippy, at `47f95af12` | Linux (51795353159) and Windows (51795355851) pass |
| The same at `d33767d09`, the last state of the code | Linux (51797001980), Windows (51797004627) and macOS (51797007744) pass. The output on macOS doesn't name the card, so nobody knows whether that was Metal |
| The tests in a browser, on a temporary branch that only changed how they start | Pass in Chrome with SwiftShader, with WebGL 2 and with WebGPU (51797807970). Both had a clock there |
| The new tests with the old `job.rs` | Three fail: a piece of 480 ms after a wrong memory, one of 364 ms for a program that asks every millisecond, and the test with expensive rows |
| `a_larger_number_makes_no_piece_longer` without its correction | Fails with 480 ms (51793632165) |
| `short_and_long_lists_go_where_they_are_faster` without its correction | Fails: a long list stays on the processor after many short ones |

The new tests have a pretended card, whose answers come late and in groups, and a clock of their own. So they don't depend on how fast a computer is. In `src/pace.rs` are those of the functions that make limits of looks, and sizes of limits.

## What isn't done
1. **The tests in a browser on a real card**, with the last `web/compute.js`: `. ~/mosaic-work/chrome.sh; MOSAIC_CHROME_ARGS="$CARD_FLAGS --use-angle=vulkan" cargo test --release -p mosaic_compute --test browser -- --ignored --nocapture --test-threads 1`.
2. **A part of a list that is far more expensive** than the items before it. Nobody knows that before, so two or three pieces are too long, by as much as the items are more expensive. Only seen in a simulation. To see it on a card: a kernel whose rounds are the item itself, with small numbers first and then large ones.
3. **A program that asks every 16 ms** needs 1.8 times as long as before for this list (table above). Three pieces at once instead of two (`AT_ONCE` in `src/job.rs`) would help, but one call would then give 18 ms.
4. **Without a clock, the first job of a kernel** takes 0.2 s if a program asks every 16 ms, and 0.9 s in a simulation if it asks every 33 ms. The next ones don't.
5. **Without a clock, a million items that are sent and read** took 5.0 to 5.6 ms, and 0.72 to 0.74 with one, in a loop that takes both in turns. Lists of 100,000 take the same time with both. Whether that is the clock or only the order isn't known. To see it: `speed` with two `Compute` in one loop, one from `connect_with(gpu, false)`, and then in the other order.
6. **Expensive items while others use the card.** 12 million items with 20,000 rounds of `y = (y * 31 + i) % 1_000_003` took 0.32 to 0.49 s, and 0.30 to 0.38 without a clock. In another run, when something else used the card, it was 0.38 to 1.27 s, and 0.32 to 0.66 without a clock. Probably that is because the times of the clock contain what others do, and pieces get smaller from it. The longest call with a clock took 12.7 to 16.5 ms, and once 60.8. Without a clock it took 26 to 32 ms, and 45 to 67 ms if the program asks every 16 ms.
7. **Short lists that go to the card although the processor is faster.** What the processor needs for an item is only learned from pieces of more than 30 µs (`compute_here`). If something else had the thread at the first piece, the value is too high, lists go to the card, and nothing corrects it. That is what the code says, and it was so before these changes. In two runs of `speed` while others used threads and card, it was `add` with 10,000 to 100,000 items and `rounds` with 100 and 200 (up to 4.9 times as long as the best), and then `hash` with 1,000 to 5,000 (up to 6.1 times), which is some 50 µs for each list. In calm runs it didn't happen. This goes on in `local/nvidia-choice`.
8. Not tried: cards of other makers, a driver that really has no clock, OpenGL ES through ANGLE, browsers other than Chrome.
9. The tables in the README are from before these changes, except for the numbers in the text that changed. The numbers of the card for small lists should be about 1.5 µs higher now.

## For others
- **Whoever brings Vulkan or CUDA into this crate**: `Answer.time` should be what the card says, because otherwise only the looks count. `Answer.words` is `Rc<[u32]>`. `answer(ticket, true)` may wait only for a moment and then give `None`. `Compute::programs` has the `Pace` of each kernel as third part. `Cost.card` is what an item costs beyond the smallest piece, and `is_for_card` gets that start as `start`. `PIECE` and `GLANCE` are in `src/pace.rs`. The way out for small work in `try_card` is only for lists that are here.
- Taking in the shared branch gave one conflict, in the table of `crates/mosaic_shader/README.md`. The rows of the shared branch are kept, because the code is its own (`mo_less` instead of `not`), and the paragraph from `local/nvidia` about the mistake that isn't worked around yet.
- `small-example.py`, `grow-example.py` (after it) and `swapped-example.py` in `~/mosaic-work/scratch/nvidia-pieces` add what points 5 and 6 need to `examples/speed.rs`: `speed small` and `speed grow`. They aren't meant for the repository.
