# Small things in std/core
Status: ready
Updated: 2026-12-25 00:43 UTC
Paths: this report, `std/core`, `crates/mosaic_check/tests/library`, the intrinsics behind them in the interpreter, JavaScript and C, and the places in the specification and the skills that say otherwise

## Done

The numbers are those of [`ports.md`](ports.md).

- **42, 61**: `clock.until(moment)`. The comment at `frame()` says what it gives: the time from the call to that frame.
- **44**: `x.rounded(to: 2)`. A `float32` is written with the fewest digits that read back as the same `float32`, so `0.1` and not `0.10000000149011612`: in texts, in JSON, in what the optimizer computes, and in the prover.
- **46**: `text.has("//", at: 3)`, and at `slice` what it costs.
- **47**: `FileError.message`.
- **51**: `ease(400ms)` and `curve(400ms, 0.2, 0.0, 0.0, 1.0)`, both with `delay = 0ms`. They are functions beside the case `.curve`, because cases can't have values that may be left out.
- **53**: `float.parse` reads `5.` and `.5`.
- **54**: `int.parse("ff", base: 16)` and `255.text(base: 16)`, for the bases from 2 to 36.
- **55**: `list.insert_all(items, at: 2)` and `list.remove(from: 1, to: 3)`. Not `insert(items, at:)`: for a list of lists nobody could tell the two forms apart.
- **62**: `IconData` has `fill_rule: FillRule = .nonzero`, and `.evenodd` for icons that were made for it. The usual rule stays that of SVG, so no icon of the library changes. The runtime, the interpreter, painting and the style sheet know it. A style sheet mentions it only for filled icons whose rule isn't the usual one, or isn't known.

The specification (chapters 4, 5 and 15, appendix B) and the skills say the same.

## How it was tested

- Tests of the library in Mosaic for numbers, texts, lists and JSON. The checker can't compile the parts of the library's tests with services and components yet, so the tests of `until` and `FileError.message` are written and checked, but **haven't run**.
- The text of a `float32`: Rust, C and JavaScript write the same for 2,120,015 numbers, each 1009th that there is. A test in `mosaic_ir` reads them back and compares the number of digits with Rust's library.
- Holes: a square in a square with both rules, small, turned and large (they are painted in three ways), with the same path data. The random tests of `mosaic_scene` have filled icons with both rules now. The style sheet has a test. **It wasn't looked at in a browser.**
- With the shared branch at `d8222c15` taken in, all tests of `mosaic_scene` and `mosaic_rt` pass, and those of `mosaic_ir`. What fails fails in the same way without this branch:
  - `mosaic_check`: `one_file_is_like_all_files`
  - `mosaic_c`: `commands_are_asked_what_they_are`, `only_what_changed_is_compiled_and_linked`, `kernels_of_the_examples`
  - `text` in `library.rs` of `mosaic_interp` and `mosaic_js`, because of `Short`. The new tests for texts pass when that part is left out
  - `mosaic_prove`: `problems_are_told_in_these_words` and two of `states::tests`
  - `mosaic_fuzz`: three in `parts.rs`
  - `mosaic_tools`, `mosaic_lsp`, `mosaic_cli`: one each
  - `mosaic_tui`: ten in `ends`, corrected in `local/rest-mac`
- The unit tests in `mosaic_js/src` don't compile on the shared branch (`css/motion.rs`), so they didn't run. All its other tests did.
- Clippy finds nothing in what changed here. It does in `mosaic_js`, `mosaic_prove`, `mosaic_fuzz` and `mosaic_tui`, in lines that this branch didn't touch.

## Questions

1. Is `insert_all` the right name? Meanwhile it stays.

## For others

- **`mosaic_check`, a mistake corrected** (72972f72): of several `mutating` functions with one name, the chosen one was called without its place, so the change was lost. There is a case for it in `members.txt`. `remove(at:)` and `remove(from:to:)` need it.
- **`mosaic_abi`'s side in C**: `mos_icon` has `uint8_t fill_rule` at its end. Those that leave it out get 0, which is the usual rule.
- **`mosaic_c/tests`**: results of more than 64 MB aren't compared. A list of 104 million texts was too much to be written out as one text.
- **`examples/ports/sonner`**: `look.mos` can take the original paths of its icons with `fill_rule: .evenodd`, and `ease` for its curves. It wasn't changed.
- Appendix C is out of date on the shared branch: `python3 spec/diagnostics.py`.
