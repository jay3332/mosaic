# Corrections of the second look at the syntax
Status: working
Updated: 2026-12-25 15:20 UTC
Paths: `crates/mosaic_lsp/src/formatting.rs` and `closed.rs`, `crates/mosaic_check/src/comps/rules/labels.rs`, `crates/mosaic_base/src/render.rs`, their tests, and this report

What [`look-syntax.md`](look-syntax.md) names under *For others*, corrected. B1, B3 and C4 are the places in the lists there.

## Done

- **Typing `}` deleted or repeated code** (B1). Of the changes for the whole item only those between the opening line and this one were sent. Now nothing is chosen from changes by lines: `closed.rs` cuts the old and the formatted text into tokens, comments and strings, and the thing that was closed takes over what stands *between* them. So nothing can get lost or come twice, however the lines around it are broken. What is around it stays. If the formatter would begin the first line somewhere else, all lines move with the one that is there. The result is read again before it is sent, and only sent if it has the same tokens, comments and tree. In one case nothing happens although something could: an item with `static async`, which the formatter turns around, or an import whose names change places.
- `range` doesn't have this mistake: it sends all changes of the items that it formats.
- **Line breaks of Windows stay** (B3) in `whole`, `range` and `on_type`. A tidy file has no edits.
- **Buttons in buttons took twice as long with each level** in the checker. The shared branch has corrected `Name::add` at the same time, in the same way, so its version stands. New is `crates/mosaic_check/tests/nesting.rs`: the forms of `mosaic_syntax/tests/nesting.rs`, which stand in `tests/common/forms.rs` there now, and 30 views of the library in one another, up to 60 and 120 levels, all of a kind in one project. The limit is 10 seconds, and each step takes about one. With the old `Name::add` it stops at 24 levels. Nothing else was found that doubles.
- **Messages show what characters do** instead of doing it: `<U+202E>` for those that turn text, control the terminal or end a line, in the line of source, the message, notes, fixes and the path. The marks below stand at the right columns. `mosaic check` was safe before: it has its own way in `mosaic_tools/src/report`, which writes `�` for each.
- **`set when = hover(…)` had messages already** (C4). The report was wrong there: `template.property` says that `Button` has no property `when`, and `name.unknown` that there is no `hover`. The same for `View` and `Row`, and inside of a `when`. There is a case in `templates.txt` now, and nothing else has changed.
