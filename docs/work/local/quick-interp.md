# The interpreter is quick where most programs spend their time
Status: working
Updated: 2026-12-25 05:33 UTC
Paths: `crates/mosaic_interp`; for the functions of `float32` also `std/core/math.mos`, `crates/mosaic_ir/src/math.rs` with its test, and three names in `crates/mosaic_shader/src/lower/call.rs`

Everything in the example `bench` takes less than 40 times as long as C, without `unsafe`, and values are as large as before. What is written to a cell but is still the same in memory isn't a change any more, `==` looks at the memory first, sorting by a tuple doesn't make tuples again and again, and `float32` has its own `sin`, `exp` and `pow`.

The numbers in the tables were taken while many others used the computer, so they are the least instructions and cycles of several runs. They will be taken once more when it is quiet.

## Done
**Fields of items** (`all[i].v = all[i].v - all[i].x * 0.01`) are read and written where they are, without taking the item out of its list. While statements beside each other use numbers of the same item, these stay in registers. Sums of products are one instruction.

Millions of instructions / millions of cycles, with the start of the process, which is 9.1 / 5.7 for C and 28.8 / 13 for the interpreter. The last column is cycles without the start.

| | C | before | now | times C, before and now |
|---|---|---|---|---|
| `collatz` | 107 / 57 | 2734 / 1098 | 1376 / 536 | 21, 10 |
| `mix` | 350 / 267 | 5731 / 1141 | 2831 / 715 | 4, 3 |
| `fib` | 90 / 32 | 2844 / 796 | 2517 / 589 | 30, 22 |
| `waves` | 129 / 165 | 4594 / 971 | 1873 / 541 | 6, 3 |
| `sieve` | 132 / 47 | 5236 / 2181 | 2522 / 1370 | 53, 33 |
| `bodies` | 15.4 / 7.8 | 3406 / 644 | 452 / 87 | 314, 37 |
| `words` | 494 / 91 | 2490 / 556 | 2368 / 520 | 6, 6 |

**Rows** (`views`). One row, made and removed, in instructions / cycles:

| | before | now |
|---|---|---|
| without frames | 41,761 / 9,339 | 37,336 / 8,734 |
| with frames | 68,757 / 14,292 | 64,365 / 13,989 |

What a row costs is spread out. Of the part that is the interpreter's, making the item is about half and removing it a fifth. The nodes of the scene are a sixth, and memory is a quarter. Entering the loop of the interpreter costs about 400 instructions for each small piece of code, such as `"row $row"`. So texts and reads that are one step don't enter it any more, about ten of the 37 allocations are gone, and integers in texts are written without a text of their own. Nothing that is left is large. The largest thing outside is the hit test, see below.

**What has changed.** A list, struct, map, set or text that is the same block of memory is unchanged, and so is a struct that was made anew of a few parts that are the same. A larger thing that is equal but not the same block still counts as changed, as before. Values whose type can have a function or a view in it are never identical to anything, as chapter 4 says. The plans know this from the types.

**`==`** takes the same short way for types without `float`, `float32`, dimensions, functions, views and handles.

**Sorting** with `sorted(by: …)` works out each key once if the function that gives it only looks at the item and calculates, and if the key is a number, text, `bool`, `char`, dimension or a tuple of those. Then nobody can tell the difference. Otherwise, or when a key stops the program, the library sorts as before, so the same thing is printed equally often, and a stop has the same place.

**`float32`** has `sin`, `exp` and `pow`. It had none before, so `float(x).pow(…)` was the only way. They are written in Mosaic like the rest of `math.mos`, with a port in Rust that gives the same bits.

The example `library` times all of this (`cargo run --release -p mosaic_interp --features check --example library -- --plain` for programs as `mosaic run` optimizes them).

| ms, while the computer was busy | before | now |
|---|---|---|
| 5,000 structs sorted by a tuple of two `int`, 20 times | 2127 | 18 |
| the same by one `int` | 1795 | 11 |
| the same with `sorted_with` | 1430 | 406 |
| `==` for two names of a list of 5,000 structs, 1,000 times | 289 | 0.3 |
| 1,000 clicks on `pair = pair`, on which a `computed` with a loop over 5,000 items depends | 252 | 4 to 40 |
| `pow` of 100,000 `float32` | 1739 | 352 |
| `sin` | 706 | 140 |
| `exp` | 238 | 95 |

## How it was tested
On a Mac with an M1 Max, with some ten others building beside it (a load of 200 to 260). All with `nice` and at most four jobs.

- `cargo test -p mosaic_interp` before the last merge: all pass but the two in `tests/incremental`, which the shared branch has corrected since.
- `cargo test -p mosaic_interp --features check` after the merge with a517ea97: these fail, and the same ones fail in a517ea97 alone: `examples` in `blocks`, `library` in `components`, `seams` in `library`, `services_take_their_places`, `tasks_of_a_service` and `the_time_between_two_frames` in `model`, `each_service_ends_in_a_turn_of_its_own` in `programs`, `a_stopped_program_can_be_corrected` in `windows`. All others pass.
- `cargo clippy -p mosaic_interp --all-targets --features check --no-deps -- -D warnings`: nothing before the merge. After it, one `match` in `src/runtime/services.rs`, line 115, which came with the shared branch.
- `mosaic_ir` and `mosaic_shader`: all pass after the merge. `mosaic_js`: the same tests fail as in a517ea97 alone, most of them for the table of style sheets.
- 1,000,000 random programs of statements that change fields of items, against the reference (`SEEDS=1000000 cargo test --release -p mosaic_interp --lib items_change`): no difference. They had found one mistake before: a product that belonged to a field was taken into the sum that used it, and the field was never written.
- `MATH_ROUNDS=40000000 cargo test --release -p mosaic_ir --test math float32 -- --nocapture` compares the functions of `float32` with the more precise ones, rounded: no wrong result in 120 million for `sin` and in 80 million for `exp`, and one in 160 million for `pow`, which was the number beside the right one.
- New tests: `the_same_again_is_no_change` in `tests/rules/turns.rs`, `sharing_memory` in `value/compare.rs`, `sorting` and `a_key_that_stops` in `tests/library.rs`.

## Questions
1. `sin`, `exp` and `pow` of a `float32` give a `float32`, and `pow` takes a `float` as its exponent, so `x.pow(0.41666667)` has all digits of the exponent. The design doesn't say so. Done like this meanwhile.
2. `cos`, `ln` and the rest aren't there for `float32`; `sqrt`, `abs` and some others are since `core-2`. Shall they come too? The design names only three, so not done meanwhile.

## For others
1. `mosaic_scene/src/input/hit.rs`, line 145: the hit test looks at every new row of a long list, about 3,500 instructions for each. `geometry.visible` can leave out children only after a layout, and `update_hover` (`hover.rs`, line 25) runs in the turn of the click, when the new rows have none yet. That is a quarter of what 1,000 new rows cost without a frame. To see it: `views again 100` under a profiler. Nodes without a layout can't be hit, so they should be left out.

## To go on
Finished: fields of items, rows, what counts as a change, `==`, sorting by a key, and `float32`. Nothing is half done.

Still to do:
- The numbers on a quiet computer, old and new in turns, for both tables above.
- The tests of `mosaic_c`, `mosaic_check`, `mosaic_gpu`, `mosaic_fuzz`, `mosaic_prove`, `mosaic_tools` and `mosaic_compute` with the new functions of `math.mos`.

Tried and dropped: reading a cell of a `computed` without a call of its own. It saves a frame, so a recursion that is too deep would stop later than before.
