# More controls

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/ui/{pickers,dates,overlays,navigation}.mos, std/core/dates.mos, site/previews/src/{chip_field,date_range_field}.mos

By the ninth machine: a part of entry 21 in [additions.md](../../design/additions.md#what-is-still-missing).

## Done

- `ChipField`: several things in one field. It finds them among `options`, or makes new ones with `make`; a comma ends one, so several can be pasted. Backspace takes the last one away, and the arrow keys reach each chip.
- `DateRangeField` and `DateRange`: two presses in one calendar, with buttons for `presets`. The month view is the one of `Calendar` and `DateField`.
- `ColorField`: usual colors with a name, and tracks for hue, strength and lightness, which work with the arrow keys. It keeps the hue of a gray while it is open.
- `Carousel`: things of the same width in a row, with arrows and points below. Nothing moves by itself, and a swipe ends anywhere, not at the next item: `Scroll` has nothing for that.
- `SwipeRow` and `SwipeAction`: a short swipe shows buttons, a long one does the last action, and a menu at the end has the same ones for everybody who can't swipe. The examples *compass* and *jetsnack* have their own, which delete at once and could use this.
- `Submenu`, and `Menu(at_pointer: true)` for `on context_menu`. A submenu opens under the pointer or with the arrow key that leads on, and stays for a moment while the pointer crosses another entry.
- `AmountField`: a price, a weight or a length as a `float?`. It reads what people type with `Locale.number`, which was there in all runtimes and which nobody had found, and writes it as the language does, with the sign of the `currency` on its side. `TextField` has a `lead` for that.
- `CodeField`: a code from a message or an app, with a place for each sign. It is one real field over drawn places, so pasting, what phones fill in and screen readers work as in any field.
- `PullToRefresh(busy: …, on refresh => …)`, on `on pull` of the eighth machine ([pulled.md](pulled.md)): a `Scroll` with a button above its content, which `hide_button` leaves out. An arrow and words show when to let go. It can be pulled again when `busy` is false.
- `UnsavedChanges(when: …, on save => …)`, on what the eighth machine built in [holds.md](holds.md): asks when somebody closes the window or goes to another page. If the question is open and nothing is unsaved any more, it leaves, so a slow save needs nothing more, and one that fails leaves the question there.
- `SidebarLayout(main_places: Row { NavItem(…) … })`: a bar at the bottom where the window is narrow.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

- Each with tests in its file of the library, run as a program with the command of Tool 52386407382. Pictures in light and dark were looked at, the menus also in a window 330px wide.
- Not tried: a phone, a screen reader.

## Questions

- `DateRangeField` has no `allowed`, as `DateField` has: may a range go over days that can't be chosen?

## For others

- `Bar`, `Pagination` and `ChartPanel` are repaired (found by the prover), and left its exceptions on `local/profile`. `Items` in Markdown stays: with letters wider than the room, nothing fits.
- A `Scroll` with `position: bind place` tells nothing at the start while it is at 0, so `place.viewport` is 0 until somebody scrolls. The documentation says that the state always says where it is. Either could change.

- `Menu` is now `MenuPanel` inside, which `Submenu` shares.
