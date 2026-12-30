# Tables on pages

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 08:08 UTC
Paths: crates/mosaic_js/src/code/view/{element,meaning}.rs, crates/mosaic_js/runtime/src/{hands,ruler}.js, crates/mosaic_js/runtime/tests/ruler.page.js, crates/mosaic_js/runtime/CSS.md, crates/mosaic_js/tests/views.rs, crates/mosaic_interp/tests/library/{focus,lazy,rest}.mos, crates/mosaic_fuzz/corpus/keys_in_a_table.mos, std/core/test.mos, crates/mosaic_check/src/themes/shown.rs, crates/mosaic_check/tests/cases/themes.txt

What failed on pages in *Whole* 52699416154, after [Keys in tables](keys-in-tables.md).

## Repaired on pages

- **`focusable: false` that is computed still let `focus.to` reach a view.** It became `tabindex="-1"`, which takes the focus. So in a `Table`, the cell got it and not the button in it. A view that isn't a control has no `tabindex` then. A control keeps `-1`: it is only left out for Tab, as chapter 13 says.
- **`found.focused` was about exactly this element.** Everywhere else it also holds for what is around the view with the focus, as the condition `focused` does. That is why the tests saw "nothing" while a cell had the focus.
- **`Font.measure` counted spaces that hang over the left end of a line**, as in Hebrew. ce1bfbc88 had only looked at the right end.

## Repaired in tests

- `lazy.mos` and `rest.mos` had lines of 24px in rows of 20px. The last one sticks out, and a browser scrolls to that, 4px too far. css-mapping.md lists this under *Where a browser differs*. The lines are 20px high now.
- The exception for `rest.mos` stays. The test wasn't right: it printed 76px instead of 80px, for the reason above.
- `large_text.mos` asks how wide texts are, so it is in the list of those that need a browser. It passed in one in that run.
- `keys_in_a_table.mos` shows a component `App`, once with its usual values, so its windows run too. What it prints is the same as before.
- New in `focus.mos`: a view that can have the focus only at times.

## The mistake of the tables

`every_mistake_of_the_tables_is_found` failed without a word, because the checker itself stopped, and another test in the same process hides what a panic says. A `draw` without `paint` or a `layout` without `arrange` has a number of no function, and since 042439a07 the checker followed it as soon as anything in the package named a theme. Three lines were enough for `mosaic check` to say that Mosaic itself is broken. It skips that number now, and `themes.txt` has the program.

`mosaic-fuzz rules` didn't show it either: if a group of programs makes the checker stop, it tries each alone, and says nothing if all go well then. That is still so.

## Not run yet

Nothing here is compiled, and no browser has run it. The library tests that changed pass in the interpreter of fa612098e, except the one that came in with 32ca0c7cc and needs its change of the checker. That spaces over the left end are the reason in `measure.mos` follows from the numbers in the log.
