# What a new reader of the guide found: the guide and the library

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `docs/guide/{04,12,14,20}-*.md`, `std/ui/{lists,charts,overlays}.mos`, `std/core/{test,text}.mos` (comments), `site/previews/src/toasts.mos`

By the ninth machine. Somebody wrote two programs with the guide alone, an expense tracker and a command. Their findings about messages are on `local/newcomer-checker`, those about tools and tests on `local/newcomer-tools`.

## Done

- **"Undo" in the guide lost data.** It put back the whole list from before, so whatever was added while the message stood there was gone. Chapters 12 and 20 and a preview of the site put back the one item now. The example *board* had something like it, repaired on `local/carry`.
- **A number at the end of a `ListRow` no longer breaks.** What doesn't fit beside the words goes below them, if a line of its own is enough.
- **A `Chart` that leaves out names keeps the last one**, which is today or this month.
- **`Dialog(cancel: "Done")` without `actions` has this one button**, and no cross. Before, the words were ignored. `cancel` is a `Words?` now.
- The guide says how "1 book, 2 books" is written, how large an `int` is, where a text in `"""` ends, what a test sees while a dialog is open, and how a row is found.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- With the command of Tool 52427135009: the tests in the three files of the library, all programs of the four chapters with their tests, and the case with the lost book. Pictures of rows in three widths and of two charts were looked at.
- Not run yet: the tests of the crates.

## Questions

- None.

## For others

- There is no field for an amount of money: `NumberField` takes only an `int`, and `float.parse` only a point. It is in `additions.md` now.
