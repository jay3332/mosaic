# Corrections for chapters 14 and 15, execution and async
Status: ready
Updated: 2026-12-25 21:26 UTC
Paths: `spec/src/chapters/14-execution.typ`, `spec/src/chapters/15-async.typ`, `spec/model`, `docs/design/choices.md`, `crates/mosaic_interp/src/runtime`, `crates/mosaic_ir/src/text.rs`, `crates/mosaic_fuzz/src/machine`, `crates/mosaic_check/src/body/async_.rs`, `std/core/services.mos`

**Taken over by the seventh machine at 18:20 UTC**, and joined into `local/join`. It has both parts of the ninth machine, `attack-14-15-fixes` and `attack-14-15-fixes-2`. The findings are those of [`chapter-14-15.md`](../findings/chapter-14-15.md).

> **Taken back in the shared branch at 21:20 UTC of 25 December (`c57554a13`)**: what the findings 2, 3, 8, 9 and the putting off of 1 and 11 changed, until pages and native programs do the same. [`stopped.md`](../stopped.md#unfinished-work-of-the-cloud) says where it is. The rest is there.

## Done

| Findings | What is right now |
| --- | --- |
| 1, 11 | **A value that can't be worked out doesn't stop a program while something only asks whether it has changed.** It is out of date then, and the program stops where the value is read. So `let person = people[i]` in a list that gets shorter works, and so does the `watch` of an item that goes away |
| 2, 3, 8, 9 | **The inputs of an `async computed`** are what its text names, also in the functions of its own that it calls. A computed value is an input itself and is compared by its value. What the call can write is none |
| 4 | `window.close()` closes the window of the instance that calls, and the first one if a service calls by itself |
| 6 | A pause that nothing waits for and a loop that starts tasks without an end get a warning |
| 14 | `random.int` gives numbers for every range, and `low` if the range is empty |
| 18, 19, 21 to 25, 28 | What the chapters say about view code, cancelled tasks, calls without `await`, the end of a program, contexts of a removed instance, and the causes of a turn |
| 13, 26 | Work in pieces goes on while somebody uses the program, and tests and tools have the stack for a thousand values that need each other |
| 35 | Proposals after `watch {`, `onMount {` and `emit done()` |

[`choices.md`](../../design/choices.md) says what this implementation chose where the specification leaves a choice.

## What isn't here
- **Pages and native programs don't follow the rule of 1, 2, 3, 8, 9, 11 and 18 yet**, so for once they differ from the interpreter: they stop where they stopped before. Four scenarios of `spec/model/scenarios` show it, and `stops.mos` of the interpreter's tests. The tests of `mosaic_js` (`tests/views.rs`) and `mosaic_c` (`tests/programs/blocks.rs`) leave these out by name; take a name out of the list to see what is missing. This is for the cloud, see *To go on*.
- **Since 29 December pages follow the rule of 1 for `let`s and computed values** (`view-names.md`), so `values_that_nobody_needs` and `stops.mos` run there. In native programs, `let`s wait until a view asks, and computed values still stop when something only asks whether they have changed.
- 5, 7, 10, 12, 15, 16, 17, 20, 27 (the message), 28 (the check), 29 to 34 and 36: nobody has begun them. 5 and 7 are serious. They are all in `mosaic_check`, except for 10 and 29.

## To go on
**For whoever has `mosaic_js` and `mosaic_c`** (both had the same four scenarios wrong at 19:30 UTC):
1. **Asking isn't reading.** A computed value, a `let` or a default whose code stops while something asks whether it has changed gets a mark, *no value*, which counts as a change. The program stops where it is read. The interpreter does it in `still_stops` and `refresh_here` in `runtime/cells.rs`, with `NO_VALUE`. For C, `MOS_TRY` in `include/mosaic/base.h` catches a stop already, for refinements.
2. **Putting off.** A `watch` whose value can't be worked out, and an `async computed` whose inputs or arguments can't, are left for the next round. If a round had nothing else to do, the first of them starts all the same. `put_off` in `runtime/turns.rs`, `load_has_all` in `runtime/tasks.rs`.
3. **The inputs of an `async computed`**: `mosaic_ir/src/text.rs` gives them to every generator, so only a value that is missing is new.
4. **View code depends on what its text names**, and not on what it has read last: `a_condition_names_more_than_it_reads.mos`.

## How it was tested

It is in the shared branch since 20:24 UTC.

On Linux, joined with the shared branch `9cfcf4c7` of 20:00 and [chapters 18 to 20](attack-18-20-fixes.md), as `f585a5b0`:

- **Passed:** Clippy of everything, the playground for browsers, `mosaic_check` with its golden files, `certain`, `shown` and `nesting`, `mosaic_tools`, `mosaic_c` (`programs`, `std`, `compilers`, `kernels`), `mosaic_js` (`views`), `mosaic_interp` (`blocks`), `mosaic_fuzz` (`parts`, `corpus`), `mosaic_cli` (`terminal`), `mosaic_tui` (`terminal`), and the server for coding agents.
- **Failed, and not because of this:** `numbers` in `mosaic_js` and a test of the editor server, both corrected since. The prover on the library, and the browser's kernels without a graphics card, as [`whole`](whole.md) says.
- **All of `mosaic_interp` passed later**, 391 tests with the shared branch of 21:00, but seven of them only after corrections that aren't in it yet and wait in `local/whole`. All seven were tests, and none a mistake of the interpreter:
  - `random_programs.py` still had the old rule about inputs. With the one of chapter 15, the model and the interpreter agree in all 36 programs.
  - `a_load_has_the_inputs_that_its_text_names` let the call write what its input is made from, which doesn't count any more. A press writes it now.
  - `values_that_nobody_needs`, and three new scenarios that no list had, need the library. They run in `library.rs`, with the real checker.
  - `values_that_stop` expected a line break between two texts beside each other, where chapter 19 says a space.
  - `work_in_pieces_goes_on…` counted on 10,000 pieces of work at one time, and two of them happen at once by now. It takes work without an end.
  - `a_window_closes_itself` lacked the service `window` of the library.
- Four scenarios are left out by name in pages and native programs, as *What isn't here* says.
