# Controls next to each other

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:48 UTC
Paths: std/ui/{charts,dates,lists,navigation,overlays,pickers}.mos

Four screens (settings, an inbox with a detail, a dashboard with a table and charts, a checkout) and a row of all controls, looked at in light and dark, 390 and 1200px wide, with text of 200 %, and from the right in Arabic.

At the usual text size nearly everything fits together. Buttons and fields in one row are 36px high (28 with `Small`, 44 with `Large`), `Switch`, `Checkbox` and `Slider` 24px, and the words of all have one middle. What was wrong came with large text: some sizes were fixed in px and stayed small while everything around them grew.

## Done

Each number is from `mosaic tree` or a test, before and after. "Test" means that a new test fails without the repair.

| What | Before | Now | |
| --- | --- | --- | --- |
| `SelectionBar` with small buttons | their middle at 14px, that of the words at 18px | both at 18px | Test |
| `MenuButton` beside a `Button`, 200 % | 64px and 72px high | both 72px | Test |
| `Page` and `Section`, a title beside buttons, 390px, 200 % | "Setti ngs", "Notificatio ns" | the buttons go below the title | Test |
| `TimeField` with `hide_label`, 200 % | 136px, shows "10:0" | 232px, shows "10:00 PM" | Test |
| Minutes in a `TimeField`, 200 % | each one says ":…" | ":05", ":10"; four in a line at 320px | Test |
| `ListRow`, a title beside a control, 390px, 200 % | "Keep messag…" | the control goes below the title | Test |
| `Table`, 200 % | "May 13, 2…", "€1,240.…" | columns grow with the text, and it scrolls | Picture |
| Marks of `Chart` and `Donut`, 200 % | squares | round, as at 100 % | Picture |
| `Select` with `hide_label`, its least width | 7px for each letter at any size | grows with the text | Read |

Settings and dashboard at 1200px and 100 % are the same picture as before, pixel by pixel, and in the inbox only the two buttons of the `SelectionBar` moved. A title with a word wider than 120px has its buttons below it now at 100 %, too, where they used to break the word.

**Keyboard.** Tab goes through all four screens in the order in which they are read, and back to the start. One thing is wrong, under *For others*.

**`mosaic audit`.** The checkout is clean. In the other three it names mistakes of my screens (a `Row` that should be a `Flow`) and one of the library, the contrast below. It doesn't see:

- a narrow window with large text: it tries 200 % only at 1280px. The broken titles were at 390px. `mosaic tree --size 390 --text-scale 2` names them.
- words cut in a text field ("10:0"), and words that are only "…".
- what is behind a press, if no test opens it: the minutes.
- controls in a row that are not equally high.

## Proposals

They change the usual look, so nothing is done.

1. **One focus for all.** *Now:* a button has a blue ring of 2px with a gap around it; a field has a blue edge of 1px with a pale glow of 3px and no gap. Side by side they look like two libraries. *Then:* a field that the keyboard has reached shows the ring of the buttons, and the glow stays for the pointer.
2. **Buttons that wrap.** *Now:* "Show codes" in two lines is 46px high, and "Delete account" beside it 44px, because `Primary`, `Danger` and `Quiet` have no edge. *Then:* a clear edge of 1px, all 46px high. Each of them gets 2px wider everywhere.
3. **Room in a `Card`.** *Now:* 12px between two fields in a `Card`, and 16px in a `Section`, so labels in a card seem to belong to the field above. *Then:* 16px in both.
4. **Small differences of state.** `Select`, `DateField` and `ColorField` get a ground under the pointer, but none while they are pressed, as a `MenuButton` does. A `DateField` keeps its blue edge while its calendar is open, and a `TimeField` loses it. A `Primary` button gets smaller when it is pressed, and a `Primary` `MenuButton` doesn't.

## How it was tested

- `mosaic check`, `fmt` and `test` on copies of the changed files, with the command of an earlier build: 4 tests in `navigation`, 20 in `overlays`, 25 in `dates`, 49 in `lists`, 5 in `charts`, 17 in `pickers`. The screens were rendered again in a package that takes these copies.
- Rendered: focus, pointer over it, disabled, and seven things that open. Pressed was only read in the code, because `--after` can't hold a button down.
- Not tried: a build with these files in it, and so the tests of `crates/`, a page, a native program and a terminal.

## Questions

None.

## For others

- **Two time fields in a `Row`** need 472px with text of 200 %, and stick out of a phone. Before, they stayed inside and nobody could read them. In a `Flow` in a `ListRow`, the end of the first still sticks out, because `RowParts` leaves what is longer than a line beside the words.
- **Tab in tables and lists** (engine, `input/order.rs`): the arrow keys go from row to row, and Tab to the buttons in the row. But the buttons of every other row are a stop, too: `Edit a`, `Edit b`, `Edit c`. A table with 200 rows needs 200 presses to leave it. Only the row that has the focus should have a stop.
- **Themes:** in dark, the edge of a checked box in a chosen row has a contrast of 2.9 (`#296cd8` on `#1b2a43`). Repaired in [keys-rest](keys-rest.md): the row is darker now, `#16253d`, which makes 3.1.
- **High contrast:** the shell reads `high_contrast` from the system, but no theme and no program gets it. So there was nothing to look at.
- **`mosaic tree`:** an open `ChipField` gets "listens to `pointer_down`, but can't be reached with the keyboard". That is wrong, because its field keeps the keyboard on purpose.
