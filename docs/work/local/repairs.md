# Repairs 2, 3, 5 and 6 of `next.md`
Status: working
Updated: 2026-12-28 08:52 UTC
Paths: crates/mosaic_check/src/body, crates/mosaic_check/src/refine, crates/mosaic_ir/src/uses, crates/mosaic_c, std/core/collections.mos

From `local/green`, by the eighth machine. Join `green` first.

## Done

- **Repair 2, `mosaic fix --all` hides mistakes.** No repair writes `max(…)`, `min(…)`, `clamp(…)`, `?? 0` or `?? ""` any more, as section 6 of `guarded-memory.md` decides. The message says how to ask: an `if` with the condition, `Place.from(i)`, `if let` or `let … else`. **One thing more than decided:** `names.value ?? []` for something that is loaded is gone too, because it also shows a failure as an empty list. `count[key] = (count[key] ?? 0) + 1` stays.
- **Repair 3, a constant's name as a pattern.** The new warning `match.constant` stands in place of `name.unused` when nothing uses the name, a constant is called like it, and its type is that of the value. `mosaic fix` writes no `_` there, and no longer offers to remove the arms behind it.
- **Repair 5, lists are copied without need.**
  - `xs.push(i - (xs.last ?? 0))` copied the whole list, because the `self` of `last` counted as needed until `push` was done. A call begins when its arguments are there, and a number doesn't point into a list. So the reads for a number are over by then: `arguments` in `uses/last.rs`.
  - `for i in xs.indices` counts and makes no list.
  - `grouped` keeps its groups in a list and changes them in place.
  - **Left as they are:** the second copy of `sorted`, which is small beside the sorting, and `m[k] ?? []`, which needs an entry that can be taken out of its map.
- **Repair 6, each access in a loop is checked by itself.** `mosaic_c/src/code/sure.rs` works out which positions a counted loop can ask for. One check stands before the loop, and behind it the loop without checks. When the check says no, the loop runs as it is written, so it stops at the same place, after the same effects. A loop is written twice only if it has at most 4,000 bytes of C, and not at all for development and for `--optimize size`. Lists in fields of structs are opened for loops as those in locals now, also in fields of fields and in tuples.

| 1000 × 1000, 50 times; matrix 300 × 300 | before | now | C |
| --- | --- | --- | --- |
| Blur over bytes | 173 ms | 16 ms | 13 ms |
| The same in a struct, `mutating func blur()` | 200 ms | 15 ms | 13 ms |
| Product of two matrices | 24 ms | 11 ms | |
| Heat, numbers of 4 bytes | 97 ms | 35 ms | |

  The sizes are arguments of the program. When Clang knows them, it takes most checks out by itself.

- **Found on the way:** newer Clangs refused the C of tests that use services, because `mos_test_keep` gave a pointer of another type. A wrong position says `position 3 is outside of a list with 3 items` in native programs too, as in the interpreter.

## How it was tested

On Linux: `golden`, `certain`, `library`, `lowered` of `mosaic_check`, all of `mosaic_interp`, `uses` and `uses_random` (1,500 seeds) of `mosaic_ir`, `golden` and the blocks of `programs` of `mosaic_c` without the address sanitizer. `loops.mos` is new there, with 17 cases: what stops, where, and what was printed before are compared with the interpreter. The sanitizers run on GitHub: `Whole` passed *Native* with repair 5, and runs again with repair 6.

## Questions

None.

## For others

- Lists in the `state` of a component aren't opened for loops yet. `let cells = cells` before the loop does it.
- The web says `3 is outside of a list with 3 items` without `position`, to keep scripts small.
