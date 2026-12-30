# A third round as a newcomer

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:57 UTC
Paths: crates/mosaic_{check,cli,interp,js,scene,syntax,tools}, std/{core,ui}, docs/guide/{09-input,11-async}.md

Six programs, written with the guide, `mosaic docs` and the messages only: an editor for notes, a table of 5,000 orders, a chat that arrives in parts, a form for a journey, a site with a feed, and hours of work on the command line. Each has tests that pass (23 in all) and was rendered narrow and wide, audited, and used with `mosaic try`; the last one also in a real terminal.

**Nothing in Rust or JavaScript has been compiled or run yet.** The expected texts of its new cases are written by hand.

## Done

"Times" is in how many of the six programs it happened.

| What happened | Times | What I did |
| --- | --- | --- |
| A site whose `Scroll` stands around `Router()` shows nothing without its script, also the one of `mosaic new --template site`: "it needs `scrollTop` of a node" | 1 | The first picture is made with 0, and the script goes on from there |
| The program for a terminal is measured in px: "372x24px, too small" | 1 | No complaints about small controls or views outside for programs in a terminal |
| `Select`, `DateField` and `DateRangeField` shrink to 51px beside others in a `Flow` | 2 | They have a least width, and go to the next line |
| A narrow `Table` in a `Scroll` cuts the ring of its "Sort" button | 1 | Room around the button |
| No week of a day | 1 | `DateRange.week(of: day)` |
| `mosaic docs` doesn't find it: two panes, stay at the end, cancel a request, write money, a type with a condition, midnight, favicon | 5 | Words, each with a question in the tests |
| The guide has no text type with a condition and no button that cancels, and uses `color.danger` for words | 2 | Chapters 9 and 11 |
| The example of `TestView.paste` doesn't compile | 1 | Corrected |
| `time.minutes`, `n.days`: no way out | 1 | A fix each: `(time / 1min)`, `(n * 24h)` |
| `pad_start(2, "0")`: a `char` is expected | 1 | A certain fix |
| `if x == none { return }` after `let x` in the same block: the fix declares `x` twice | 1 | It changes the `let` itself |
| `Date(…).at(hour: 9)`: the fix `Date.at(hour: 9)` is nonsense | 1 | Names `d.start() + 9h` instead |
| `view.drop(…)` on the whole component: no way out | 1 | "one view in it has that", for each member of a found view |
| `func f(view: TestView)`: "as in `TestView<int>`" | 1 | Shows `func save<E>(view: TestView<E>)` |
| `func disk() -> TestFiles`: "not a type", no way out | 1 | Says what to do instead |
| `save_as(text, name: "…")`: "`name` is given twice" | 1 | Lists the parameters |
| `computed x = if … { "…" } else { "" }` in a struct "needs its type: `x: T`" | 1 | The fix adds `: string`, also `: bool` for a comparison |
| `format.currency`, `format.date`: no way out | 1 | Names `money` and `text` |
| `mosaic try 'click row "…"'` lists 50 roles | 1 | "Is it `table_row`?", also for `textbox`, `input` and others, and for typing mistakes |
| `render --component X`, `--target terminal`: no way out, "There are `device`." | 1 | Both say what there is |

No program was slow: the 5,000 orders start in 169 ms, and three letters in the filter take 248 ms.

## Proposals

- **A test can't move the clock of the functions that it calls itself.** After `test "…" with { clock: TestClock() }`, `clock` is still the service, without `advance`. The names after `with` could have the type of what stands in. `mosaic docs with` says it now.
- **Undo of typed text.** `History.step` wants what was replaced, but nothing gives the difference between the old and the new text of a `TextArea`. A function for it, or an example in the guide.
- **Pictures of programs for a terminal.** `mosaic render` and `tree` could show them in cells instead of px.
- **`max_width: 85%` in a column that hugs** breaks every line of a chat bubble, and no tool says why. A note in `mosaic why` or the audit.
- **`Select` has no `clear`**, as `DateField` has.
- **`Instant` isn't `Comparable`**, so sorting by time needs `a - b >= 0s`.
- **A view on the command line that only shows something** needs `cli.show<bool>` and an answer nobody reads, because `void` isn't `Codable`.
- **The script of a blog has 122 kB**, mostly the coloring of code, which `Markdown` brings along even if no post has code.

## How it was tested

- `std/ui/{pickers,dates,lists}.mos` as copies with a build of today, after taking in `all-together`: 18, 26 and 50 tests pass. The three new tests fail with the old files.
- `DateRange.week` as an extension in a program of its own.
- Both chapters of the guide with `check.py`: no problems.
- The code in the new messages was tried in small programs where it is a fix for types or units.
- Not run: everything in `crates/`.

## Questions

None.

## For others

- `local/prelude-switch`: the new tests in `std/` and the new cases in `crates/mosaic_check/tests/cases/{tests,members,strings,optional}.txt` have no imports, and may need them there. I left the messages about imports alone. What I missed: `import std.core.{…}` lists modules, but not in which of them each name is.
- `examples/command_line/later.mos` writes its own files in memory, though there is `TestFiles`.
