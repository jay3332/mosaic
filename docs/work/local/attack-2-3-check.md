# Findings of chapters 2 and 3 in the checker

Status: ready
Updated: 25 December, 21:18 UTC
Paths: in `crates/mosaic_check`: `src/primitives.rs`, `src/body/stmt.rs`, `src/checker.rs`, `tests/golden.rs`

From [chapters 2 and 3](../findings/chapter-2-3.md). Only 2-3.1 is corrected here.

## Done

- **2-3.1, the crash of `mosaic check`.** A file that ends right after a letter of several bytes, inside a declaration without its `}`, ended the
  command. `Checker::before_close` now gives the place in front of the `}`, or the end of the block if there is none. The missing function of a
  layout or drawing and the `else` of a `let` that doesn't leave both use it.

## How it was tested

- `layout 名`, `draw A(a: int = 名` and `let x = a else {` with `print(名` below it, each without an end of line, ended an older command with
  exit code 3. They are the new test `files_that_end_early`, which passes.
- `cargo test -p mosaic_check --test golden` passes, with no expected text changed. `cargo fmt --check` and `clippy` with `-D warnings` pass for
  `mosaic_check`.
- Once, not kept as a test: the programs of the golden files, cut off in front of a word and ended with `名`. 996 of the 59,801 places were
  tried, and none ends the checker.
- Not run, because the machines are being stopped: the other tests of `mosaic_check`, and those of the crates that use it.

## To go on

None of these is corrected on this branch. Places are those of the shared branch at `a43b25713`. The approaches were written once but never
compiled, so nothing about them is tested.

- **2-3.31**, `True` and `False` in a pattern. In `name_or_case` of `src/body/pattern.rs`, right after `foreign_none`: unless the role is
  `Role::Bind` or `enum_case` finds a case of this name, report `syntax.keyword` with the certain fix, and go on with the constant for a `bool`,
  otherwise with `Pattern::Any`. `None` is handled there already. Look at `True | False`, `bool?`, a tuple, and an enum with a case `True`.
- **2-3.43**, `1e308min`. In `number` of `src/body/expr.rs`, after the value with its unit is computed: if it is infinite, report `number.range`.
  Chapter 2 needs the sentence after the one on the range of `int64`, and the rule `number.range` in chapter 4 speaks only of integer literals.
- **2-3.46**, the reason for `-(-2147483647 - 1)`. In `ExprKind::Unary` of `crates/mosaic_ir/src/opt/eval.rs`: if `unary` gives `Stop::Trap`, set
  `self.why = Some(Why::Overflow)`. Whether this corrects `abs` as well isn't known.
- **2-3.57**, the explanations of `syntax.brace_line` and `naming.case`: `src/codes/syntax.rs`, `src/codes/items.rs`,
  `crates/mosaic_syntax/src/codes.rs` and the paragraph on identifiers in `docs/design/language.md`. The whole list of names is in the table of
  chapter 7 above `naming.case`. `local/attack-fix-syntax` also reports `syntax.brace_line` for a group of tokens in a theme, so the text should
  fit that too. Then write `spec/src/generated/codes.typ` again with `python3 spec/diagnostics.py`.
- **2-3.58**, imports from a module that isn't UTF-8. `Loading::module` in `src/package/load.rs` takes the file out, so `imports.rs` doesn't know
  it. One way: `Project` remembers that the file was taken out because it can't be read, `imports.rs` then leaves out
  `import.unknown_module` for it, also through a dependency, and `unused.rs` reports nothing unused, as for a file with a mistake in it.
