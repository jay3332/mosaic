# The rest of the findings about chapters 2 and 3

Status: working
Updated: 2026-12-29 21:46 UTC
Paths: `crates/mosaic_check/src/{body,imports.rs,project.rs}`, `crates/mosaic_ir/src/opt/eval.rs`, chapters 2 and 4

The draft of `local/attack-2-3-check-rest` of 25 December, on today's state. It had never been compiled.

## Done

- **`True` and `False` in a pattern** (31) are reported with a certain fix. Before, `case True => 1` made a new name that matched everything, and what was said about it had to do with other things.
- **`1e308min`** (43) is the error `number.range`. Before, it was an endless time without a word.
- **`const a = -(-2147483647 - 1)`** (46) says that the number doesn't fit in its type. Before, it said that an index isn't in its list.
- **`mosaic explain syntax.brace_line` and `naming.case`** (57) name everything that they are about.
- **An import from a file that isn't UTF-8** (58) says nothing any more, because the file has its own error. The same goes for warnings about what isn't used.

- **Conditions that double** in the prover, found by [solver-review](solver-review.md): `let b = a + (y + a)` took the conditions of `a` twice, so each line of this kind doubled them. A part that is there already is left out, in formulas and in clauses. The clauses say the same.

## How it was tested

Not yet.

## Questions

None.

## For others

Nothing.
