# Keys in tables

Status: working
Updated: 2026-12-30 07:04 UTC
Paths: std/ui/lists.mos, crates/mosaic_interp/tests/library.rs, crates/mosaic_interp/tests/library/table_keys.mos, crates/mosaic_js/tests/views.rs, crates/mosaic_fuzz/corpus/keys_in_a_table.mos, docs/design/additions.md, docs/guide/{06-lists,09-input}.md, skills/mosaic/references/components.md and its copy in editors/agents

What [Controls next to each other](controls-together.md) had left for others: Tab stopped at each button in each row of a `Table`.

## Done

**A `Table` is one stop for Tab**, with its titles and the box for all rows. What each key does, and why, is in [additions.md, 22](../../design/additions.md#22-a-table-is-one-stop-for-tab). All of it is in `std/ui/lists.mos`. The scene, the runtime of pages and the ABI are as they were.

- The arrow keys, Home, End, Page Up and Page Down go through rows and cells, with Control to the first and last cell. Enter and F2 go into a cell, and Escape comes back.
- Rows that don't exist yet are reached with a column, too. Tab comes back to a row of a long table that is far away by then.
- After "Delete" in a row, the row that stands there now has the keyboard.
- A table that only shows texts gets nothing of this. For screen readers, one whose rows can be pressed or chosen is a `grid` now, and every other one stays a `table`.

**Different from before:** Down at the last row stays there, and Up at the first one goes to the titles. Both went around. One line of a test in `lists.mos` says so now.

**Found on the way:** a table with a `TextField` in a cell couldn't be built for the web ("a style that depends on whether each of several views in one has something in it"). Its rows say `width: .fill` now, and it is built.

## How it was tested

With the command of an earlier build, and `lists.mos` as a module of a package. Nothing was compiled there. No browser and no native program has run it.

Joined with the other branches (Tools 52697027435), 15 of the 16 tests in `table_keys.mos` passed. The other one opened a dialog with a cross, see the first point under *For others*. Its dialog has a button "Done" now, and all 16 pass with that command.

- `mosaic test` in the interpreter: the 50 tests of `lists.mos` and those of `table_keys.mos`. Also the tests of `uptime` (143), `sqlime` (85), the template `dashboard` (3) and the screen `dashboard` of the skill (1), with the new `Table`.
- `keys_in_a_table.mos` in the corpus is for all runtimes. What it should print comes from the interpreter.
- Pictures at 900 and 390px, and dark from the right with text of 200 %: five kinds of tables that nobody has touched are the same, byte by byte. Those with the keyboard in a row, a cell and a field were looked at.
- `mosaic build` for the web: a page with two `RowList`s and no `Table` is the same, byte by byte. A page with a table is larger, packed with gzip: 9.1 to 12.9 kB with texts only, 15.8 to 18.4 kB with 400 rows. `local/table-size` works on that.
- `mosaic profile`, 200 rows with six columns: the first frame takes 121 ms and not 85, and a key about 9 ms. That is the interpreter, one run each.

Not tried: terminals, screen readers.

## Questions

None.

## For others

Nothing here is needed for the above. The first four are for the scene and the runtime of pages.

- **A dialog or a sheet with a cross needs Escape twice when it was opened by a key** (measured in the interpreter, for `Dialog` and `Sheet`). The keyboard begins at the cross, its tooltip "Close" shows at once, and since 482a60d39 the first Escape closes only the tooltip. By its code, `layer.js` does the same on pages. An `IconButton` in a cell has a tooltip too, so there it takes one more Escape to get back to the cell. Proposal: a tooltip doesn't show when a layer that opens gives the focus to a view, only when Tab or an arrow key does.
- **Tab goes to what is checked before what had the focus last** (`entry_of` in `input/order.rs`, `stopOf` in `focus.js`). That is right for a group of radio buttons. In a table with a `Switch` in each row, Tab comes back to the first one that is on, and not to the cell that it has left. Proposal: only what is checked and has the role of a radio button, a tab, an option or a menu item goes first, and so does what is `selected`.
- **A `Slider` in a cell isn't there for assistive technology** in native programs, and `view.find(.slider, …)` doesn't find it (`is_control` in `access/meaning.rs`, and its twin in `mosaic_interp`, `testing/tree.rs`). A cell is called by its texts, and in there only what has a `click`, an `href` or is a `TextInput` counts as a control. What is `focusable` has to count, too.
- **A group in a cell**, such as `Segments` or a `RadioGroup`, is a stop of its own by the rules of chapter 13. A table with one in each row still has a stop for each. Missing is a way to say that such a group belongs to the one around it.
- **A row that a menu or a dialog deletes** leaves nothing with the focus, because the focus isn't in the table then. Tab begins at the first thing in the window. It was so with the old `Table`, too.
- **The narrow form of a `Table` with a `row`** is a `RowList`, and each of its rows with a button is a stop. The same keys would fit there, but every page with a `RowList` would get larger.
