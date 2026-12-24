# First steps

Status: ready
Updated: 2026-12-24 20:50 UTC
Paths: `skills/`, `crates/mosaic_tools/src/docs`, and in `std/` what the task names

The numbers are those of [`apps`](apps.md).

## Done

**Skills** (15, 16, 17, and what had to be looked up)

- `python3 skills/check.py` gives every block marked `mosaic` to `mosaic check`, as a whole program or as the inside of a component, whichever it is. Warnings count too. It prints file, line and message, and ends with 1 if there is anything. It has a list of known exceptions, `KNOWN`, which is empty: nothing in the skills needs one now. An exception that doesn't come up any more is reported.
- All 23 examples have no problems. Before, there were 3 in them: a private type in an exported service (16, twice) and a name that was never used. The two of 15 stood in running text, where the script doesn't look, and are examples now.
- New examples: a `draw`, a `layout`, a card that can be clicked, dragged and moved with keys, and an editor that saves with Ctrl+S, which shows how a component answers `on key` when the work is async.
- Patterns have their dot outside of `match`, so they are right under the old and the new rule.
- `render C(…) with { … } at (…)` had its parts in the wrong order.
- **Words: 7,673 before, 7,623 now** (`wc -w` over all `.md` files in `skills/`; 46,336 and 46,247 bytes). The new examples are in there. Room for them came from introductions, from what stood in two places, and from what `mosaic docs` answers.

**Library**

- `clamp` for `Ratio`, `Duration` and `deg` (8).
- `overflow` and `max_lines` for `Heading` and `Link`, with the defaults of `Text` (13).
- `TimeField` (14): looks and opens like `DateField`, and has `earliest`, `latest`, `hint` and `error` as well. Hours are chosen first, then minutes, which closes it. `step` says how far the minutes are apart, 5min unless told otherwise. Another hour keeps the minutes. What isn't between `earliest` and `latest` can't be chosen. The arrow keys move through both groups.
- `List.indices`, `take_while`, `drop_while`, `char.upper` and `char.lower` (43). A character that becomes several stays as it is: `'ß'.upper()` is `'ß'`, while `"ß".upper()` is `"SS"`. Nothing needed an intrinsic.
- The descriptions of `insert`, `remove`, `sorted` and `NavItem` use the names that exist (18).

**`mosaic docs`** (18)

- 68 pages about the language itself, in `crates/mosaic_tools/src/docs/language.md`: every keyword, the built-in types, `Equatable`, `Hashable`, `Codable`, `.cases`, `.name` and `.with`. Each has a few lines and an example, except `intrinsic`, which has no example because only the library can use it. `mosaic docs draw` shows the one for `draw`. They are also found by other words (`loop`, `closure`, `null`, `switch statement`), and are in the overview and in `--json`.
- `mosaic docs Ratio` shows the type first and then what the library adds to it.
- No U+FFFD in place of line breaks, and `((T) -> View)?` has its first parenthesis.

## How it was tested

In the container of [`machine-3.md`](machine-3.md), with two others building at the same time, after taking in the shared branch at `36a6325`.

- `skills/check.py`: "23 examples in 8 files, no problems". To see that it finds mistakes, `state.md` got three: `on clik` in a program, two statements on one line in a block with members only, and `width: wide` in a block that is indented. It reported `event.unknown`, `syntax.same_line` and `type.mismatch`, each with its file and line, and ended with 1.
- `cargo fmt --check` and `cargo clippy --all-targets --no-deps -- -D warnings` have nothing to say about `mosaic_tools` and `mosaic_syntax`. Of `mosaic_interp`, only `.mos` files changed.
- `cargo test`:

| Crate | Result |
| --- | --- |
| `mosaic_syntax` | All 47 pass |
| `mosaic_tools` | 90 pass, `every_template_is_right` fails: the checker doesn't know `Router` yet |
| `mosaic_check` | 105 pass, `golden` fails in two cases: "what a service gives from another file" and "a wrong name of a service that is consumed" |
| `mosaic_cli` | 39 pass, `new_packages_have_no_problems` fails, for `Router` again |
| `mosaic_lsp` | Doesn't compile: it uses `Here`, `Look`, `Origin` and more, which `mosaic_check` doesn't have |
| `mosaic_interp --features check` | 166 pass, 5 are ignored, `text` in `tests/library.rs` fails: `Short.from(short) == "abcde"` compares a `Short?` with a `string` |

- The failures in `mosaic_check`, `mosaic_tools`, `mosaic_cli` and `mosaic_lsp` are the same on the shared branch alone, in a copy of `36a6325`; the output of `golden` is the same to the letter. `text` fails in the same line with the file as it was. Without that one test, the others in the file pass, with the new ones for `char`.
- New tests of `mosaic docs`: every word in chapter 2 of the specification is explained, every example is formatted and has no problems, no page has a U+FFFD, and nine questions such as `loop` and `null` find what they mean.

**What nobody has tried:**

- `TimeField`, and `max_lines` in `Heading` and `Link`, have never been seen on a screen: nothing renders components yet. `TimeField` has two tests in `std/ui/dates.mos`, which don't run yet either. The checker accepts them when they are written as functions.
- `mosaic check` doesn't look into tests, themes, `app` and specs yet, so neither does `check.py`. The two tests in the skills were checked as functions, without the lines about the clock. The names in themes and in `app` were compared with `std/ui/theme.mos` and `language.md`. The same holds for these parts of `language.md` in `mosaic docs`.

## Questions

None.

## For others

- **`crates/mosaic_syntax/src/parser/types.rs`** isn't my path, and `messages` works next to it. The place of `((T) -> View)?` began after the first parenthesis, which is why `mosaic docs` lost it. Now it begins at it; the grammar is the same. This took three commits, and with the first two of them, `f72dda1` and `59fd8a0`, `mosaic_syntax` doesn't compile: skip them when you bisect.
- **`crates/mosaic_interp/tests/library/`** has tests for the new functions of the library, in a commit of its own.
- **CI**: `python3 skills/check.py` could run there. It builds `mosaic_cli` and takes a few seconds after that.
- **`docs/design/tools.md` and the help of the command** say that `mosaic docs` shows the library and the package. The language belongs there now too. The completion of `mosaic docs dr` in a shell doesn't know the words of the language: `names` in `crates/mosaic_cli/src/complete.rs` could add those in `Library::language`.
