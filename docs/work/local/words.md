# `Words`: texts that people read, in their language
Status: working
Updated: 2026-12-25 02:30 UTC
Paths: this report; in `crates/mosaic_check` a module of its own (`src/language`) and the lines that call it; `crates/mosaic_ir`, `crates/mosaic_locale`, `docs/design/languages.md`, and `Words` where the library shows something. Then `mosaic languages` in `crates/mosaic_cli/src/commands`

On [the fourth machine](machine-4.md). Step 3 of [`languages.md`](../../design/languages.md).

## Done

- `raw "GitHub"` is an expression: a text that is the same in every language. Before anything but a string, `raw` in the arguments of a component means what it meant.

## How it was tested

`raw`: new cases in the golden files for trees, formatting and mistakes, and `spec/check_grammar.py`. The tests of `mosaic_syntax`, `mosaic_check` and `mosaic_lsp` fail in the same places as on the shared branch without it.

## Questions
## For others

- `mosaic_syntax` has a new `ExprKind::Raw`, and chapter 3 of the specification a production `RawText`. Whoever matches on `ExprKind` treats it like the string in it.
