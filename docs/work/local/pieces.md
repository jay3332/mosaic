# Lists that are made and sorted on several threads

Status: ready
Updated: 2026-12-29 06:45 UTC
Paths: crates/mosaic_c, crates/mosaic_rt/src/{abi,foreign}.rs, crates/mosaic_ir/src/{opt.rs,opt/inline.rs,intrinsics.rs}, crates/mosaic_fuzz (one option), docs/design/cores.md

*Whole* 52447904835 passed in all its parts with this in it, on deb91a294 of `local/joined`. The repair of `Order` in programs of many files came later, in `local/joined`.

By the eighth machine, on top of `local/works`. **Taken from the list:** step 14 of [cores.md](../../design/cores.md#19-order-of-building), for native programs. Kernels in a work aren't in it.

## Done

- **In a work, `map`, `filter`, `compact_map` and `flat_map` use the processors that are free**, and so does every other loop over a range or a list that only adds to one new list and reads nothing else that changes. A pass over the program (`mosaic_c/src/pieces.rs`) makes a function of the body, which makes the part of the list from one index to another.
  - The first items are done in the work, for up to 1 ms. If the rest takes longer than about 4 ms, it is cut into pieces of 1 ms, at most 4096. A loop that was short is asked less often.
  - Up to two loops inside of each other can be cut. The inner one uses what the outer one leaves free.
  - The result, the first stop with its message and line, and the lines of `print` are those of one thread.
- **`sorted`, `sorted_with` and everything made of them sort with the core** (`mos_list_sort`), in all native programs. Before, the C was that of the library's source, which gives each item a second owner at each level. The core moves the items, and compares the same ones in the same order. So the results are the same, also for an order that contradicts itself, stops or prints.
  - Where the function that gives the order is known, the sort is made for it, and the C compiler can put it into the loop.
  - The optimizer has a new option for that, `stay`: names of functions that it leaves as calls. Without it, `--optimize speed` wrote the library's source into each place that sorts.
- **In a work, a long sort uses the free processors**, if its order does nothing but compare. First, blocks are sorted beside each other, and then each level merges its runs beside each other. If a comparison stops, the sort is done again on one thread, so that it is the first stop that counts.
- **Function values can go to other threads** if what they have captured can: each kind says so (`mark` in `mos_fn_kind`), and a function value among the captures is asked while the program runs.
- `MOS_INTERFACE` is 26: `mos_help_start`, `mos_help_end`, `mos_help_stays` and `mos_help_time` in the native library. Its threads wait 50 ms for more work before they end.

## Measured

Finished programs, Clang, Linux, 8 to 12 threads of a processor with 32:

| | One thread | Several |
| --- | --- | --- |
| `map` with 40,000 heavy items | 815 ms | 91 to 104 ms |
| `filter`, then `map` | 250 ms | 36 to 40 ms |
| 8 items of 80 ms | 650 ms | 90 ms, the first time 172 ms |
| A million cheap items | 6 to 8 ms | 6 to 9 ms |
| Very many short lists | 21 ms | 22 to 25 ms |

Sorting, beside a copy of the library's source in the program. The numbers are mixed; the times are from one run of each and vary by about a fifth:

| | Source, one thread | Core, one thread | Core, 8 threads |
| --- | --- | --- | --- |
| A million numbers | 140 to 150 ms | 60 ms | 30 ms |
| 300,000 rows by a text | 440 to 510 ms | 260 ms | 100 to 120 ms |
| 300,000 rows by a number | 360 to 460 ms | 40 to 50 ms | 26 to 34 ms |
| 300,000 times 12 numbers | 75 to 95 ms | 65 ms | 45 ms |

**Not everything is faster.** The core's merge has no jumps that depend on the data. With numbers that repeat every 9,973 items, which a processor learns, the source took 14 ms for the million with `--optimize speed`, and the core 48 ms.

## How it was tested

- `tests/threads.mos`, cases 11 to 19, compared with the interpreter: stops in the middle, `print` in the body, lists in lists, function values that take others along, orders that stop, print or contradict themselves. `works_in_pieces` does it with every loop and sort cut as finely as it can be (`MOS_CUT_ALL`), `works_on_threads` as it is.
- `runtime/tests/ownership.c` compares which items the sort of the core compares, and in which order, with the source.
- The tests of the C core, of written programs, of the library in C (`std.rs`), of the optimizer, and the golden files.
- Random programs with every loop and sort cut as finely as it can be, beside the interpreter: about 3,700 before the sort was changed, and 1,200 after it, of which 344 really ran as works (seeds 930000 to 930399, 931000 to 931399, 933000 to 933399). No value differs. 400 more as they are with GCC.

**Only GitHub can say** whether the sanitizers for addresses and races are content: they can't reserve their memory on the machine used here. They haven't run on this branch yet.

## Open

- Kernels with `over` came later: [kernel-pieces.md](kernel-pieces.md).
- A sort isn't cut if its order prints or changes something, or if the program has works that call C.
- `fold`, `any`, `count` and the like go from one item to the next, as designed.
- Programs from the compiler of Visual C++ use one thread, as for works.
- Done in [leave-works.md](leave-works.md): a work that is cancelled is left, and so are its pieces and sorts.
