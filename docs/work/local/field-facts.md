# Facts about a field outlast changes of other fields

Status: needs runs
Updated: 2026-12-28 14:37 UTC
Paths: crates/mosaic_check/src/refine/{part,facts,look}.rs, crates/mosaic_check/src/body/{changes,assigned,proof,order}.rs, crates/mosaic_fuzz/src/facts/stmt.rs, spec/src/chapters/04-types.typ

## Done

- In `if left > 0 { sold += 1; … }`, `left > 0` still holds after the assignment, in a function of a struct, for `stock.left`, and in loops. Until now a new value for one field ended the facts about all fields, although states of a component were told apart.
- A `Part` is a variable with the fields that lead to what changes. An item, a key of a map and a mutating function change the whole list, map or value that they are called on.
- "The loop can change …" names the field and no longer the whole variable.
- The random programs of `facts` expect this as well.

## How it was tested

- Case "a field that gets a value keeps what is known about others" in `refine.txt`, and `mosaic_check::refine::tests`.

## Questions

- The specification said "ends where the variable is assigned". It now says what counts for fields. Is that welcome? Programs that were accepted stay accepted.
