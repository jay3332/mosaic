# Repairs 2, 3 and 5 of `next.md`
Status: working
Updated: 2026-12-28 07:27 UTC
Paths: crates/mosaic_check/src/body, crates/mosaic_check/src/refine, crates/mosaic_ir/src/uses

From `local/green`, by the eighth machine. Join `green` first.

## Done

- **Repair 2, `mosaic fix --all` hides mistakes.** No repair writes `max(…)`, `min(…)`, `clamp(…)`, `?? 0` or `?? ""` any more, as section 6 of `guarded-memory.md` decides. The message says how to ask: an `if` with the condition, `Place.from(i)`, `if let` or `let … else`. **One thing more than decided:** `names.value ?? []` for something that is loaded is gone too, because it also shows a failure as an empty list. `count[key] = (count[key] ?? 0) + 1` stays.
- **Repair 3, a constant's name as a pattern.** The new warning `match.constant` stands in place of `name.unused` when nothing uses the name, a constant is called like it, and its type is that of the value. `mosaic fix` writes no `_` there, and no longer offers to remove the arms behind it.

## Being done

- **Repair 5, lists are copied without need.** `xs.push(i - (xs.last ?? 0))` copied the whole list, because the `self` of `last` counted as needed until `push` was done. A call begins when its arguments are there, and a number doesn't point into a list. So names that were declared to make a number are over by then: `each_local_of_numbers` in `uses/keep.rs`.

## To do

- The rest of repair 5: `grouped`, `m[k] ?? []`, `sorted` copies twice, `xs.indices` builds a list.
- Repair 6.

## How it was tested

Not finished yet.

## Questions

None.

## For others

None.
