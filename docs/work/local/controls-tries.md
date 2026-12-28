# The new controls, tried in three programs

Status: ready
Updated: 2026-12-28 22:42 UTC
Paths: std/ui/{pickers,dates,overlays,navigation,panes,lists}.mos

A mail program, a travel planner and a page of settings were written with the controls of `local/controls`, only from the documentation. This branch begins at that one.

## Done

Each has a test in its file that fails without the repair, but for three things that a test can't see: where the placeholder begins, the key of presets, and the ring of swiped buttons. These were looked at in pictures and in what the commands report.

- `ChipField` offered "Add “mia”" also where `make` refuses it, and choosing that did nothing. It said nothing when no option fits, where a `Combobox` says "Nothing found". After Escape, a press in the field didn't show the options again. Its placeholder began 4px before those of other fields.
- `ColorField` stayed open when Tab led out of it, over the field that had the keyboard then, and Escape no longer closed it.
- `DateRangeField`: a preset could choose days before `earliest` or after `latest`. It is disabled now. Two presets with the same days, such as "This month" and "Last 30 days" on the 30th, had the same key.
- `Submenu` closed under the pointer when that had been at another entry for less than 250ms and came back.
- `SidebarLayout(main_places: …)`: long names touched each other with five places on 320px, and "99+" reached out of its place.
- `Carousel` cut off the ring of the first card. After Tab had moved it by less than half a page, "Back" was disabled.
- `SwipeRow` moved against the finger where lines end on the left. When its actions went away while they were shown, it stayed pushed aside, with nothing beside it. Three actions covered all of a row on 320px, so no press could close it. In a `RowGroup`, the line between two rows ended before the menu, and the ring of the menu was cut off.
- The ring of the buttons beside a swiped row was cut off. It is inside now.

## How it was tested

- The tests of the six files, run as programs with the command of the branch, and the new ones also with the files as they were before.
- Pictures and trees of the three programs at 320, 390, 768 and 1280px, light and dark, from right to left, and with text of twice the size. Also with 800 mails, 500 options, 300 entries in a `Submenu`, 300 cards, 120 chips, and none.
- Not tried: a browser, a phone, a terminal, a screen reader. What a screen reader is told was only read in `mosaic tree` and `view.spoken`. The files were not built into the command, so the tests of the crates haven't run with them.

## Questions

1. What is typed in a `ChipField` and is no chip stays there when somebody leaves it, and isn't in `value`. Next to chips it looks as if it counted. Should it go away, or be an error? It stays meanwhile.
2. `ColorField` has no `clear`, as `DateField` and `DateRangeField` have: a color can't be taken away again. Should it?
3. Down opens a `DateRangeField` and goes into it. In a `ColorField` it only opens, and Tab goes in. Should both do the same?
4. Any `Popover` stays open when Tab leads out of it, and may lie over what has the keyboard. The fields close theirs by themselves. Should `Popover` do it?
5. Several `SwipeRow`s can be open at the same time. Should opening one close the others?

## For others

- `Toasts()` lies over the bar with the `main_places`: on 320x500, "Saved" is at y 438 to 484, and the bar begins at 443. Most of the place in the middle is covered until the message is gone.
- Scrolling to what gets the keyboard ends exactly at its edge, so a `Scroll` cuts off its ring there, also with a `pad` of 4px. To see with the second card of a `Carousel` after Tab.
- `mosaic tree` reports the contrast of what a `Popover` covers in part: "The outline of TextInput has a contrast of 1:1", for a field that is fine without it.
- `mosaic tree` says that the chips of a `ChipField` can't be reached with the keyboard when its text is below the edge of the window. The arrow keys reach them.
- `mosaic tree` says "listens to `pointer_down`, but can't be reached with the keyboard" for a `SwipeRow` without actions.
- `mosaic try` has no action for the right button, and tests have none either. Only the key for menus opens a `Menu(at_pointer: true)` there: `press menu`, and `view.press(.menu)`.
- The documentation doesn't say: that a `SwipeRow` belongs into a `RowList` or a `RowGroup`, and how it gets along with `on select`; what happens to a text in a `ChipField` that is no chip; how a `Menu(at_pointer: true)` is tested.
