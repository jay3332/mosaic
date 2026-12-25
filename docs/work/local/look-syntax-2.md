# Corrections of the second look at the syntax
Status: working
Updated: 2026-12-25 16:49 UTC
Paths: `crates/mosaic_lsp/src/formatting.rs` and `closed.rs`, `crates/mosaic_check/src/comps/rules/labels.rs`, `crates/mosaic_base/src/render.rs`, their tests, and this report. The answers of the board to the questions of `look-syntax.md` are built on this branch as well, in `crates/mosaic_syntax`; somebody else does that, and says more about it

What [`look-syntax.md`](look-syntax.md) names under *For others*, corrected. B1, B3 and C4 are the places in the lists there.

## Done

- **Typing `}` deleted or repeated code** (B1). Of the changes for the whole item only those between the opening line and this one were sent. Now nothing is chosen from changes by lines: `closed.rs` cuts the old and the formatted text into tokens, comments and strings, and the thing that was closed takes over what stands *between* them. So nothing can get lost or come twice, however the lines around it are broken. What is around it stays. If the formatter would begin the first line somewhere else, all lines move with the one that is there. The result is read again before it is sent, and only sent if it has the same tokens, comments and tree. In one case nothing happens although something could: an item with `static async`, which the formatter turns around, or an import whose names change places.
- `range` doesn't have this mistake: it sends all changes of the items that it formats.
- **Line breaks of Windows stay** (B3) in `whole`, `range` and `on_type`. A tidy file has no edits.
- **Buttons in buttons took twice as long with each level** in the checker. The shared branch has corrected `Name::add` at the same time, in the same way, so its version stands. New is `crates/mosaic_check/tests/nesting.rs`: the forms of `mosaic_syntax/tests/nesting.rs`, which stand in `tests/common/forms.rs` there now, and 31 forms with views in one another, up to 60 and 120 levels, all of a kind in one project. The limit is 10 seconds, and each step takes about one. With the old `Name::add` it stops at 24 levels. Nothing else was found that doubles.
- **Messages show what characters do** instead of doing it: `<U+202E>` for those that turn text, control the terminal or end a line, in the line of source, the message, notes, fixes and the path. The marks below stand at the right columns. `mosaic check` was safe before: it has its own way in `mosaic_tools/src/report`, which writes U+FFFD for each.
- **`set when = hover(…)` had messages already** (C4). The report was wrong there: `template.property` says that `Button` has no property `when`, and `name.unknown` that there is no `hover`. The same for `View` and `Row`, and inside of a `when`. There is a case in `templates.txt` now, and nothing else has changed.

## How it was tested

All on the shared branch of 15:51, on Linux, beside the work of others.

- `cargo test -p mosaic_lsp -p mosaic_base`: all pass, 31 tests in the modules, 85 sessions, and 13 of `mosaic_base`.
- `cargo test -p mosaic_check --lib --test nesting`: all pass, 90 and 3. `--test golden` for `CASES=templates,components,views,habits`: passes. The other files of cases weren't run on this state.
- `cargo test -p mosaic_syntax --test nesting`, whose forms have moved: all 7 pass. The other tests of that crate belong to the other part of this branch.
- `cargo clippy -p mosaic_lsp -p mosaic_check -p mosaic_base -p mosaic_syntax --all-targets --no-deps -- -D warnings` and `cargo fmt --check`: clean.
- `src/closed/tests.rs` types `}` in 1,500 random programs and in items from all files of `std` and `examples`, with line breaks, comments, `,` and `;` put in or taken out in random places: about 10,500 places. The check asks neither the lexer nor `closed.rs`: without white space and what the formatter may take away, both texts are the same, and so are their trees. Once with other seeds: 69,000 places in the library, and random programs for a minute; nothing was wrong. In 62 of 5,300 places in random programs nothing happens although the formatter has something to say, all of them because of `static async`.
- With the lines of a closed block in random columns and tidy code around it, the result is the tidy code each time, with both kinds of line breaks.
- With the old `Name::add`, `things_around_others` ends at 24 levels after 11 seconds.

**What nobody tried**: a real editor, with the extension; `mosaic_play` with these sources; fixes and completion in files with Windows line breaks, which still write `\n`.

## Questions

None.

## For others

- **`mosaic_js`**: `src/code/view/plan.rs:17` and `:19` have three imports that nothing uses, on the shared branch too.

## To go on

- **Finished**: the five corrections, each with its test. Nothing is half done.
- **Next**, for anybody: whether the editor should turn the line breaks of fixes and completions, see above. Nobody looked which editors do that by themselves.
