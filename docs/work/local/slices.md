# Parts of a list with `xs[a..<b]`

Status: working
Updated: 2026-12-28 09:54 UTC
Paths: crates/mosaic_check/src/body/{parts,place,position,call}.rs, std/core/collections.mos, spec chapters 4 and 6, skills

By the ninth machine, on top of `local/expect-items`. **Taken from the list:** step 6 of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

- **As a value:** `xs[a..<b]` and `xs[a..b]` call `List.part`, which only the library knows. It is `slice` with a check, so no generator needed anything. It stops unless `0 <= a <= b <= count`.
- **As a place:** `xs[a..<b] = ys`, `rows[2].cells[a..<b].swap(0, 1)` with any mutating function, `xs[a..<b][0] += 1`, and parts of parts. The checker takes a copy of the part, changes it and puts it back with `List.set_part`, and `xs[a..<b] = ys` needs no copy. Positions are evaluated first and once, then the arguments, then the copy is taken.
- Another count than before stops the program. `xs[a..<b] += [1]` isn't offered `push` as a repair, because that would stop.
- A text still has only `slice`, with its certain repair.
- **Not done:** a part behind a `?.` (`doc?.rows[0..<2] = ys`) can be read and not changed. That is `assign.target`, and the message says what to do. `&xs[a..<b]` comes with step 7.

## How it was tested

- `parts.mos` with six tests: values, new items, mutating functions, fields and `self`, the order of evaluation, texts. The same file runs in the interpreter, in JavaScript and in C.
- `arguments_that_stop` has ten calls more, inside and outside of the list and with a wrong count.
- `positions.txt` has the messages.
- 150 random programs with 900 steps on parts give the same as slices in Python (interpreter only).
- RUNS

## Questions

None.

## For others

- **Native code** lends `slice`, and `part` is a function around it. In a release build it is put into its caller, and the C text has the check and the same `slice` (read, for a loop over a part). So `parts.rs` of `local/layout` should lend it too, once both are joined. Nobody has tried that.
- When a part stops, the message shows the line in the library, as for `insert_all`. For `xs[i]` it is the line of the program.
