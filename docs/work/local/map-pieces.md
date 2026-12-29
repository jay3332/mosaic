# Several web workers do one long loop together
Status: ready
Updated: 2026-12-29 05:20 UTC
Paths: crates/mosaic_ir/src/pieces.rs, crates/mosaic_js, crates/mosaic_c (only where the pass is now), crates/mosaic_fuzz, docs/design/cores.md

The rest of step 13 of [cores.md 19](../../design/cores.md#19-order-of-building), on top of [works in web workers](web-workers.md).

## Done

- **A long `map`, `filter`, `flat_map` or `compact_map` in a work is shared among the workers**, and so is a loop that is written like one: it only adds to a list. It may be the whole work or stand somewhere inside it, but not in another loop.
- **Both orders of the task are one mechanism.** The worker leaves the work at the loop, others do the pieces, and then the page joins the lists if the loop is the whole work. If not, the work runs once more from its beginning and gets the finished lists.
- **One pass for native programs and pages** finds the loops. It moved from `mosaic_c` to `mosaic_ir`.
- **Same values, lines and stops** as in one worker. If a piece stops, all others are dropped, and the work runs in the page, where the first stop counts.

## Decisions

- **Once more instead of generators.** The design wanted functions with such loops to become generators. Works are pure, so running again comes to the same place. It costs the time before the loop, and that is part of the decision.
- **The first 4 ms of a loop decide.** They say how long an item takes. The loop is only cut if this saves more than running again and sending the lists cost. A worker remembers loops that weren't worth it.
- **Up to four pieces for each worker**, so that one with dear items doesn't hold up the others for long.
- **Each worker gets a long list once.** Of the list that the loop goes through, it gets only its parts.
- **Only finished pages.** In development `map` is a call with a function, and a function can't go to a worker. There a work runs in one worker, as before.

## Measured

Finished pages in headless Chromium with 4 processors, so 3 workers. "Before" is the commit this branch began with (1a51d5ccb). The middle one of several, in ms:

| | Before | Now |
| --- | --- | --- |
| `darkroom.mos`, a step of a slider, 480x300 | 100 | 60 |
| The same with 1920x1200 | 1,250 | 700 |
| A `map` over 100,000 numbers with something to compute | 1,085 | 390 |
| A `map` over 100,000 structs, which go there and back | 1,000 | 400 |
| Two such loops in one work, with sorting between them | 2,010 | 770 |
| A cheap `filter` over 100,000 structs, which isn't cut | 25 | 29 |

- The longest frame stays as it was: 17 to 21 ms for the small photo, 36 to 66 for the large one (before 43 to 69).
- The first photo doesn't gain: 344 for 350, and 2,960 to 3,060 for 2,870.
- **Scripts of `darkroom.mos`**, with brotli in brackets: `app.js` 43,050 (17,213) to 44,470 (17,781), `work.js` 9,809 (4,143) to 13,490 (5,385).
- **33 other examples** are the same in every byte: whoever has no such loop pays nothing.

## How it was tested

- **All suites of `mosaic_js`** are right, `library` with 10 inputs each. After the last merge, these ran again: the unit tests, `workers`, `runtime`, `golden`, `left_out`, `needed`, `tests` and the corpus.
- **`workers.rs`** runs ten works of its own (`programs/pieces.mos`) in the page, in workers, and with every loop cut that can be: lists that grow and shrink, `Bytes`, lines, stops in several pieces, a long list that all pieces read, several works at once. The works of `cases.mos` and `threads.mos` run like that, too. Cancelling ends workers in the middle of a piece, and pieces that wait never begin.
- **Corpus:** all 120 programs, two of them new (`pieces_print_in_order.mos`, `pieces_stop_in_order.mos`).
- **Random programs:** 1,500 `pure` and 700 `nested`, of which 440 and 199 could run in workers, with every loop cut, and 300 `ui`. Nothing that they do was different. The checker refused three `pure` ones (seeds 981259, 980128, 980196: `const.stops` and `match.unreachable`), before anything of this work.

- **Whether the random programs would notice:** in a build that joins the lists in the wrong order, 4 of 99 of them and two programs of the corpus were wrong.
- **Nothing in the tests asks how fast the computer is.** The decision to cut is tested with a clock of the test (`runtime/tests/pieces.node.mjs`). How often lists are sent, and that all workers are gone after a cancel, is tested with every loop cut, or by waiting for it.
- **Native programs:** `works_in_pieces` is right with GCC, and `works_on_threads`, `random_tasks`, `random` and `std` with `MOSAIC_WAYS="clang -O2,gcc -O2"`.

## Open

- **The checks of memory and of threads (sanitizers) for native programs** can't run on this computer. The pass has moved, so the job *Native* should run once. `core` can't be right here for the same reason: its builds without a sanitizer are.
- Only Chromium was measured. A worker of Safari or Firefox may have other prices for sending.
- Loops inside other loops, `fold` and `sorted` aren't cut on pages.
