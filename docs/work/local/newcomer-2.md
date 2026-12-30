# Somebody new, the second time
Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: the report, docs/guide, crates/mosaic_check/src, crates/mosaic_tools/src, crates/mosaic_locale/src/number.rs, std/ui/{buttons,charts,fields}.mos, std/core/numbers.mos, crates/mosaic_js/runtime/src/locale.js, crates/mosaic_interp/src/tools/action.rs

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
| 6 | `12.345,60` in an English `AmountField` silently became 12.35 | It is 12345.60, also on pages, which read numbers with code of their own. The terminal, the prover and programs in C use `mosaic_locale` |
| 7 | A `Donut` with short amounts sticks out in 320 pixels, and nobody but the library can change it | The list goes below the ring |
| 8 | `import std.files.{files}`: "`files` is in `std.markdown`" | It says that it is a service |
| 9 | A `NumberField` in a `Flow` had less room than its number at double size | It has a least width with its label |
| 10 | `--after 'click button "Save"'` with two of them didn't say how to take one | A hint says it |
| 11 | "not tried" in `audit` had the whole screen in one line | Only the reason |
| 12 | `mosaic fix` left warnings marked `fix:` beside errors without a word | It says how many wait for the errors |
| 13 | `files.save(text, name: …)` suggested `write` | A note shows `save_as` with its two arguments |
| 14 | `x.get(i) ?? 0` with values that can be `none` themselves: the note proposed the `??` that was there | It proposes a second one |
| 15 | `mosaic docs play a sound` showed `asset.bytes`, and `audio` nothing | There is no sound yet, and it says so and names `extern` |
| 16 | `--after 'scroll 900'` needs a view, and the `Scroll` of a page has no name | `tree` ends its line with an action that works, such as `scroll heading "News" 300` |
| 17 | `TestClock(at: Date(…))` didn't name `.start()` | A fix (likely) |

## How it was tested
- Try 52475000909 for ed80c23c8, with `mosaic_check mosaic_tools mosaic_locale mosaic_interp mosaic_js`: the tests of the library, `mosaic_locale` with its comparison of pages, and clippy pass. Three failures were from here and are repaired: two cases of the checker whose fix led to another error, and a test without a `Column`. Five others were in the branches before.
- Try 52565831318 for 961d6db2f, also with `mosaic_cli`: everything ran, and nothing from here failed. `mosaic_js` and `mosaic_locale` pass completely. Four tests that failed before did so again, and are repaired in what is taken in since. A message about what is carried named types of the library, which `both-next` has repaired (6c335ed92, taken over). The run took a minute more than its hour, so it counts as cancelled.
- A last one for the newest commit, with `mosaic_check mosaic_tools mosaic_locale mosaic_interp mosaic_cli`, is on its way.
- The changed chapters with `docs/guide/check.py`, and the changed files of the library as copies with the command of 29 December, also as pictures at 1x and 2x.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions
None.

## For others
The specification says nothing about how a typed number is read, so nothing changed there.

Larger things, with a proposal each:

- **Lengths that grow with the text.** `font.label.longest_word("…") + 2 * space.lg` is what every grid of cards needs, and nobody finds it. `Grid(columns: .fit(min: .hug))` could take the widest least width of the children.
- **Nearest whole `int64`.** `int64.from(x.rounded(to: 0)) ?? 0` is long for something that the guide recommends for money. A `round_to_int64()`, or `int64.round(x)`.
- **`AmountField` and money.** It could take `int64` cents itself, so that nobody has to round.
- **`files.save_as` in a test** gives `false` and nothing can be read back. A `FakeFiles` in `std.test`, like `TestClock`. Until then a service of one's own `for files` works, which chapter 14 could show.
- **Fields in a `Flow`.** `NumberField` and `Switch` take the whole line: 750 pixels for one digit. A field for a number could hug by default where the parent is a `Flow`.
- **Shadows of a toast.** `audit` counts text under the shadow of a toast as too little contrast in the dark (4.21:1). The rule for open layers should hold for `Toasts`, too.
- **`mosaic docs undo`** names `History.undo` without a word about `History`.
- **`view.key`** proposes to give a struct an `id`, although a unique field such as `name` is there.
