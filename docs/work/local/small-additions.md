# The state of the additions, and the small ones that were missing

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `docs/design/additions.md`, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_lsp`, `std/core/numbers.mos`, `std/core/input.mos`, `std/ui/fields.mos`, and the specification, guide, skill and tests for these

## Done

**The table** in `docs/design/additions.md` says for 1 to 14 and 17 to 20 what is there, and a line in each partly built section names what is missing. What wasn't shown by a program is listed there as such.

**Built**

- 3: `Ratio.of(part, whole)`, and a proposal of it where `int / int` stands for a share.
- 6: `on open` alone passes an event on (`event.forward`, `event.parameters`). An event with a result is an error (`syntax.event_result`).
- 7: `key e { … }`. It is read as a loop over one item, so nothing behind the checker is new.
- 8: a lambda with effects is refused where a `mutating` function could keep it. The help for a missing `key` proposes the `id` of a part, such as `x.song.id`.
- 2: the warning `focus.no_view`, for an `id` that is written out.
- 13: `NumberField(step: 5)`.
- 1: `k.types("n")`, and nothing else of it.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- Compiled here: only `mosaic_syntax` with its tests. `mosaic_check`, `mosaic_lsp` and the test files of `mosaic_interp` and `mosaic_js` were not compiled, and **no test in Rust has run**. The expected texts of the new cases and goldens were written by hand.
- The new functions of the library ran in programs of their own with a finished command. The new syntax ran in its long form only.
- `spec/check_grammar.py` finds no problems, and `spec/diagnostics.py` says nothing about the new codes.

To run: `mosaic_syntax`, `mosaic_check`, `mosaic_interp --test library`, `mosaic_js`, `mosaic_c`, `mosaic_fuzz`, `mosaic_lsp`, `mosaic test std`, and the workflow `Grammar`.

## Questions

- Limits (19, 72): the specification says that the minimum wins, the design that the smaller one does. Which?
- `min_width: .hug` means different things in the specification and in the design (19, L 13). Which counts?
- `storage` with values (10) renames functions that programs use. May it?
- `Motion.ease`, `insert_all` and the corners of `Anchor` (17): the library has the first two under other names. Should the names of the design come too?

## For others

- `editors/tree-sitter-mosaic/grammar.js` knows `on open` alone, but its `src/` has to be made again with Node. `key e { … }` isn't in that grammar yet.
- `mosaic fmt` doesn't shorten `on open(e) => open(e)`.
- In an editor, a rename at `on open` alone is refused, because the name stands for two events.
- `focus.no_view` is silent where any `id` in the component is computed, and where the component itself can be given one. A computed `id` that finds nothing is still not mentioned in `mosaic run` and in tests.
