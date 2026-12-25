# The interpreter is quick where most programs spend their time
Status: working
Updated: 2026-12-25 05:00 UTC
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

## How it was tested
## Questions
1. `sin`, `exp` and `pow` of a `float32` give a `float32`, and `pow` takes a `float` as its exponent, so `x.pow(0.41666667)` has all digits of the exponent. The design doesn't say so. Done like this meanwhile.
2. The other functions (`cos`, `ln`, `sqrt`, `abs`) aren't there for `float32`. Section 18 of the additions wants `sqrt`, `abs` "and the others". Should they come with the same change as `sin`, or with those? Not done meanwhile.

## For others
