# Somebody new, the second time
Status: working
Updated: 2026-12-29 05:29 UTC
Paths: the report, docs/guide, crates/mosaic_check/src, crates/mosaic_tools/src, crates/mosaic_locale/src/number.rs, std/ui/{buttons,charts,fields}.mos, std/core/numbers.mos

## Done
Four programs with only the guide and the command of 29 December: a week planner with a shopping list, a calculator for a loan, the weather from a server, and a drawing with mirrored strokes. Each has 260 to 380 lines and 3 to 7 tests, and was looked at in 390 pixels and wide, in the dark, with text at double size, and used with the keyboard alone. All pass `check` and their tests. `audit` finds nothing in three. In the loan it finds two things that are not the fault of the program: the `Donut` (7) and the shadow of a toast (at the end).

What a newcomer meets, first what most of them do and what costs the most time:

| | What | Now |
| --- | --- | --- |
| 1 | `audit` and `tree` ask for text at double size, and nothing says how. Lengths in `px` stay, `.fit(min: 160px)` breaks words, and the icon of an `IconButton` and the thumb of a `Slider` stayed small (3 of 4 programs) | Chapter 7 says how to measure. Icons and thumb grow |
| 2 | A `Map` with a struct as its key can't be saved. The message says why, but no way out, and the guide says "any plain value" | Message, chapter 10 and `docs Codable` name `entries` and `Map.from` |
| 3 | `render Shop()` with an `app`: "`Shop` is none". The guide doesn't say how a program with routes is tested | Message and chapter 14 |
| 4 | "Nothing found" stands there while the answer is on its way, copied from chapter 11 | Chapter 11 asks for `.ready` |
| 5 | The recipe for whole cents in `AmountField` stops the program for amounts above 21 million, and its `high` is a billion. There is no obvious way from `float` to `int64` | The recipe, `round`, `int64.from`, chapter 4 and the message for a `float` in the place of an `int64` say it |
| 6 | `12.345,60` in an English `AmountField` silently became 12.35 | It is 12345.60 |
| 7 | A `Donut` with short amounts sticks out in 320 pixels, and nobody but the library can change it | The list goes below the ring |
| 8 | `import std.files.{files}`: "`files` is in `std.markdown`" | It says that it is a service |
| 9 | A `NumberField` in a `Flow` had less room than its number at double size | It has a least width with its label |
| 10 | `--after 'click button "Save"'` with two of them didn't say how to take one | A hint says it |
| 11 | "not tried" in `audit` had the whole screen in one line | Only the reason |
| 12 | `TestClock(at: Date(…))` didn't name `.start()` | A fix (likely) |

## How it was tested
Nothing yet by a run.

## Questions
None.

## For others
Larger things, with a proposal each:

- **Lengths that grow with the text.** `font.label.longest_word("…") + 2 * space.lg` is what every grid of cards needs, and nobody finds it. `Grid(columns: .fit(min: .hug))` could take the widest least width of the children.
- **Nearest whole `int64`.** `int64.from(x.rounded(to: 0)) ?? 0` is long for something that the guide recommends for money. A `round_to_int64()`, or `int64.round(x)`.
- **`AmountField` and money.** It could take `int64` cents itself, so that nobody has to round.
- **`mosaic fix` beside other errors** leaves unused imports, although `check` marks them with `fix:`. It should say so: "3 more after the errors are corrected".
- **`files.save_as` in a test** gives `false` and nothing can be read back. A `FakeFiles` in `std.test`, like `TestClock`. Until then a service of one's own `for files` works, which chapter 14 could show.
- **Fields in a `Flow`.** `NumberField` and `Switch` take the whole line: 750 pixels for one digit. A field for a number could hug by default where the parent is a `Flow`.
- **Shadows of a toast.** `audit` counts text under the shadow of a toast as too little contrast in the dark (4.21:1). The rule for open layers should hold for `Toasts`, too.
- **Lines of a `Chart`.** If `format` rounds, the same words stand beside several lines: 8 °C, 8 °C, 7 °C. The step could grow until all words are different.
- **`x.get(i) ?? 0` with a list of values that may be missing** is still a `float?` after one `??`, and the note proposes `??`, which is there already. It should propose a second one.
- **`files.save(text, name: …)`** suggests `write`, and `save_as` is meant.
- **The page itself has no name to scroll.** `--after 'scroll 900'` needs a view, and `tree` names none for the `Scroll` of the page.
- **`mosaic docs`**: `play a sound` and `audio` find nothing useful, and `undo` names `History.undo` without a word about `History`.
- **`view.key`** proposes to give a struct an `id`, although a unique field such as `name` is there.
