# 7GUIs

The seven tasks that toolkits are compared with: a counter, a temperature converter, a flight booker, a timer, a list of names, a drawing with undo, and a small spreadsheet. Each task is one file that exports one component. `src/main.mos` shows them side by side, or one below the other in a small window.

## Where it comes from

- Original: [`examples/7guis`](https://github.com/slint-ui/slint/tree/8c40384/examples/7guis) in Slint, commit `8c40384` of 23 December 2026, written in Slint and Rust.
- Copyright © SixtyFPS GmbH <info@slint.dev>
- License: MIT, see [`LICENSE`](LICENSE).
- The tasks themselves are described on [7guis.github.io/7guis/tasks](https://7guis.github.io/7guis/tasks). Where the original is simpler than its task, this port follows the task.

## Lines

| Task | Slint | Rust | Slint + Rust | Mosaic |
| --- | --: | --: | --: | --: |
| Counter | 15 | 0 | 15 | 7 |
| Temperature converter | 30 | 0 | 30 | 19 |
| Flight booker | 51 | 21 | 72 | 31 |
| Timer | 46 | 0 | 46 | 29 |
| CRUD | 73 | 72 | 145 | 62 |
| Circle drawer | 83 | 127 | 210 | 98 |
| Cells | 62 | 182 | 244 | 96 |
| All tasks | 360 | 402 | 762 | 342 |
| The app around them | | | | 42 |

Counted the same way on both sides: no blank lines, no lines that are only a comment, no tests, and in `cells.slint` not the component `Cell`, which only feeds the preview. In characters without indentation, the seven tasks are 18,985 in the original and 8,740 here. In the original each task is a program with a window of its own. Here one app shows all of them, so its 42 lines stand apart.

Two things make the numbers less equal than they look. The Slint files with Rust pay for the border between two languages, which other programs in Slint pay only once. And the port does more in some places, listed below, and less in none that the tasks ask for.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `counter.slint`: `LineEdit { enabled: false }` | `Text` in `Counter` | Nothing can be typed there, so it isn't a field. |
| `tempconv.slint`: two `edited` callbacks that set `text` of the other field | `value: bind celsius` and `on change(text)` in the same call | `bind` keeps what is typed, the handler changes the other field. Only what a person types calls `on change`, so there is no loop. |
| `tempconv.slint`: `is-float()`, then `to-float()` | `if let c = float.parse(text)` | The test and the value are one step. |
| `booker.rs`: `NaiveDate::parse_from_str`, called through `validate-date` and `compare-date` | `day(text) -> Date?` and `in_order` | One language, so the logic is a function that the view calls. No callbacks and no default answers for the preview. |
| `booker.slint`: a red `Rectangle` over each `LineEdit` | `error:` of `TextField` | The field shows it, and screen readers hear why. |
| `booker.slint`: `message-visible` and a yellow `Rectangle` over the window | `toasts.show(…)` | A message that needs no answer is a toast. It goes away by itself, so there is no state for it. |
| `timer.slint`: `Timer { interval: 10ms }` that always runs | `watch on_screen && elapsed < duration`, with a loop over `clock.frame()` | It counts the time that has really passed, and does nothing when the time is up. The wait stands on a line of its own: in `elapsed += await …` the old value is read before the wait, and "Reset" would do nothing. |
| `crud.rs`: `VecModel`, `MapModel`, `FilterModel`, and `reset()` when the prefix changes | `computed shown` | It is worked out again when `names` or `prefix` change. Nobody has to say so. |
| `crud.rs`: `unfiltered_row(current_item)` | `clicked`, the place in `names` | The choice is kept as a place in the whole list, so there is nothing to translate back. |
| `crud.slint`: `StandardListView` | `Scroll(role: .list_box)` with `Text(role: .option)` | The library has no list to choose from. `focus_group` moves the focus with the arrow keys, and `on focus` makes them choose. |
| `circledraw.rs`: `UndoStack` and `enum Change` with three cases, each with its reverse | `Drawing.steps: List<List<Circle>>` | Lists are values. A step is the whole list, so nothing has to be reversed. |
| Not there, but in the task: a menu for the right button | `Menu` in a `Box` in a `Layer(modal: true)` | A menu alone lets the press through that closes it, which would draw a circle, and doesn't take the focus. The `Box` is needed because a press on what a menu is directly in doesn't close it. |
| `circledraw.slint`: `undoable`, `redoable`, set again after each action | `disabled: drawing.at == 0` | Worked out from the drawing. It can't be forgotten. |
| `circledraw.slint`: a `Rectangle` over the window, a `TouchArea` behind it that closes it, and an empty one that stops clicks | `Layer(modal: true, on dismiss { … })` | A layer closes by a press outside and by Escape, and keeps the focus. |
| `cells.rs`: `parse_formula` and `enum Expr` | `terms`, `signed` and `cell_name` | A formula is a sum. A list of terms with signs is enough, and it is added up from left to right. |
| `cells.rs`: `DepGraph` with two maps, `make_deps`, `update_cell` | `Sheet.forget` and `Sheet.value` | A change forgets the values that need it, then the missing ones are worked out. What depends on what is read from the formulas. |
| `cells.rs`: `RowModel`, `CellsModel`, `ModelNotify`, `Weak`, `RefCell` | `struct Sheet` in a `state` | The view shows what is in the state. A model that reports its changes isn't needed. |
| `cells.slint`: a `Text`, a `TouchArea` and a `LineEdit` for each cell, and `active-cell` | one `TextInput` in `CellField` that shows `draft ?? shown` | The field knows whether it has the focus. Tab and a click work without code. |
| `cells.slint`: positions as `20px + idx * cell-width` | `Column(lazy: true)` with `Row`s, and `sticky` heads | Only the rows that can be seen are made. |

## What was left out, and what is different

Nothing that the tasks ask for is left out. These things are different from the original.

**All tasks**
- One window with seven cards in place of seven programs. The look is Mosaic's own theme, light and dark, as the original uses the standard look of Slint.
- Numbers have a point in every language. Slint shows and reads them with the decimal separator of the system.
- The code for WebAssembly isn't needed, and the pictures in the original's README aren't copied.

**Temperature converter**
- A result has at most 5 decimals. The original shows a 32-bit number, which has about as many: 100 °F is `37.77778` in both.
- While somebody types `5.` or `.5`, the other field waits, because `float.parse` accepts neither. In the original both are numbers.

**Flight booker**
- The second date shows an error only when it counts. The original colors it red also while it is disabled.
- `007.03.2014` and `+7.3.2014` are days here. The original allows two digits and no sign.

**Timer**
- The elapsed time is shown as a number, as the task asks. The original shows the duration there. The duration stands at the slider.
- The slider goes from 1 to 30 in whole seconds. In the original the keys do that too, but dragging gives any fraction, and it begins at 0, where the progress is 0 / 0.
- The clock stops when the time is up. The original goes on ticking 100 times a second.

**CRUD**
- The original keeps the row in the filtered list. After deleting, or typing in the filter, the same row stays chosen with another name in it, and "Update" changes that one. Here the name itself is chosen. After deleting nothing is, and a name that the filter hides can't be changed.
- The arrow keys choose, as in the original, but go on from the last name to the first. Page Up and Page Down only scroll. Control with an arrow, which moves without choosing, isn't there.
- As in the original: the filter looks at the beginning of "Surname, Name" and tells capital letters from small ones, choosing a name doesn't fill the fields, and "Create" doesn't clear them.

**Circle drawer**
- The nearest circle under the pointer is gray, and a right click opens a menu with "Adjust diameter…", as the task asks. The original has neither. It opens the panel with a plain click, which is kept, because it is the easiest way for fingers and keys.
- One visit to the panel is one step for "Undo", as the task asks. In the original each move of the slider is one.
- The slider moves by whole pixels, also when it is dragged, and the place of a circle is written in whole pixels.
- The canvas takes Enter as a click and draws in its middle.
- Circles let what is behind them shine through, as the task asks. In the original they are white.

**Cells**
- A cell opens with a single click, as in the original. The task says double click, which works too. So does Tab.
- The sheet changes when somebody leaves a cell or presses Enter, as the task says. The original changes with each letter.
- `10 - 3 - 2` is 5. The original reads it as `10 - (3 - 2)` and shows 9.
- What can't be worked out shows itself, so a cell can hold a title. That goes for words, for formulas with a mistake, and for those that need such a cell. The original shows 0 for the first two and counts them as 0.
- Cells that need each other in a circle show their formulas until the circle is gone. The original goes around once and shows what it has then.
- A number can begin with a sign. In the original `-5` is a mistake, and 0. `1e3` is a number here, and `5.` and `.5` aren't.
- Values have at most 6 decimals and are 64-bit numbers inside. The original's are 32-bit.
- The heads of rows and columns stay in sight.

## How it was tested

- 28 tests. The 13 that only call functions have run with an interpreter, and all passed. The other 15 render a view. **They have not run**, because Mosaic can't run such tests yet, and are only checked for types.
- The seven tasks were painted and used with a small program around Mosaic's own engine, until `mosaic run` and `mosaic render` are there, at 1280 and 390 px, light and dark: counting, both temperatures, a flight with a wrong date, names, circles with their menu, undo, and a sheet with formulas. All of it works, except that the menu of a circle is as wide as the window. That is a mistake of the library.
- `parse_formula` is the original's only test. It has the same formulas, compared with a list of terms in place of a tree.
- Outside of this folder, 60 random sheets with 40 changes each, among them words, mistakes and circles, were compared with what another program worked out in another way. All were equal.
- The original wasn't run. What this page says about it was read from its source, and from that of Slint's list and slider.

## Worth reading

- `Drawing` in [`src/circle_drawer.mos`](src/circle_drawer.mos): undo and redo in 14 lines, because a list is a value.
- `Sheet` in [`src/cells.mos`](src/cells.mos): how to keep results, forget exactly those that a change touches, and find circles by the way that led there.
- `Temperature` in [`src/temperature.mos`](src/temperature.mos): two fields that change each other without a loop.
