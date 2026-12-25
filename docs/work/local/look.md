# Look

Status: working
Updated: 2026-12-25 01:45 UTC
Paths: `std/ui`, the looks of `examples`, what `skills/` says about design, `KNOWN` in `crates/mosaic_interp/tests/components/main.rs`, and one line of tokens in `docs/guide/08-look.md`

Every component of the library is looked at in every state, corrected, and looked at again. Then screens are written from the skills alone, to see what comes out without effort.

## Changes of interfaces

What a program can write differently after this. Everything old stays right, unless it says so here.

### In the theme, done

- `color.fill`: a quiet ground that shows on every surface, for marks, tracks and wells. `surface_sunken` was used for them, and it can't be seen on itself or on a card in the dark.
- `color.track`: what is left of the track of a `Progress` or a `Slider`.
- `control.small` never goes below 24px, also with a low `density`.
- `color.text_success` and `color.text_warning`, beside `text_danger`.
- `font.subheading`, 16px, for `Heading(level: 3)`, which was smaller than the text below it. `font.heading` is 20px, it was 18px.
- `shadow.focus` and `color.focus_edge`: the ring of the focus, drawn inside, for rows and tabs whose ring would be cut off.
- `accent_strong` and `danger_strong` are darker than `accent` and `danger` in the dark too. They were lighter, and then the text on them turned black under the pointer.
- `warning` is darker on light surfaces (3.1:1 on white, it was 1.8:1), `success` is lighter on dark ones, `line_strong` is a little softer in both and still has 3:1.
- `data_2` to `data_6` are a fixed ring of six colors that starts after the one closest to the accent. For any accent, two neighbors stay apart for people with every kind of color blindness: the least distance was 1 and is 8.6 (OKLab, times 100; 8 is the usual goal).

### In the components

**Going somewhere**

- `Button(href: "/pricing")` is a link that looks like a button (ports 94, site 23), and so is `CardButton(href: …)`. With an `href`, nobody has to handle `click`: a rule of the checker, so that `Button { "Save" }` without a handler is still a mistake.
- `ListRow(href: "/language")` is a link with an arrow at its end.
- `Page` has `back: () => router.push("/albums")`, an arrow before the title, and `max_width`, 960px without it.

**Lists**

- `RowGroup { ListRow(…) ListRow(…) }`: rows that are written one by one, such as settings. A `RowList` needs data.
- `RowList` has `selectable`, `selected` with the key of the chosen row, and `select(item)`, as `Table` and `Tree` have. `Table` has `selected` and `empty`. Without `empty`, both say "Nothing here".
- `least_width` of a `Table` is 112px for each column, and no longer always 560px. For five columns it is the same as before.
- A `RowList`, a `RowGroup` and a `Table` in a `Card` use its surface, and don't bring one of their own.

**Choosing**

- `ListBox(label:, items:, name:, value: bind chosen)`: a list to choose one thing from, with the keys that people know from their system (ports 39). `Select`, `Combobox` and `CommandPalette` choose the same way.
- `row: (T) -> View` for `Select`, `Combobox`, `ListBox`, `RadioGroup` and `Segments`: a view for each choice, while `name` is still there for the keyboard and for screen readers (ports 48).
- `Segments` are as wide as their words, and share out what they get beyond that (ports 69). Programs that relied on them to fill a toolbar need a `Spacer()`.
- The arrow keys choose in `RadioGroup` and `Segments`. Before, they only moved the focus.
- `search` leaves out matches whose letters are scattered when there are better ones.

**Fields**

- `hide_label: bool = false` for each control with a `label`, for where the name can already be seen, such as in a `ListRow` or a table. It is still said to screen readers (site 11).
- `NumberField` can be typed into: a value of 48 took 46 presses. It has `hint` and `error`, as `TextField` does.
- `Slider` takes a `float`, an `int` or a `px`: `Slider(label: "Guests", low: 1, high: 12, value: bind guests)` (49). For that there is the trait `Steppable`.
- `Field` has `named`, for a control that says the same name itself, and `label_click`, for what should happen when the label is pressed.
- `DateField` has `week_starts`, `DateField` and `TimeField` have `placeholder`. The keys of a `Calendar` stay on days that can be chosen (ports 133).

**Buttons**

- `Button` has `icon_end`. `icon_size` and `room` are set by `use Small` and `use Large`, so that the room beside an icon is right in each size.
- `IconButton(active:)` is `bool?`. Only a button that can be on or off says so to screen readers. There is a `use Large` for it.
- `MenuButton(icon: .ellipsis, label: "More", hide_label: true)` shows only its icon.
- `MenuButton` takes `use Primary`, `use Quiet`, `use Small` and `use Large`, and `shows:` puts something else into it than its label, such as the picture of a person (96).
- `MenuItem(checked:)` is `bool?` for the same reason.

**In front of the page**

- A `Dialog` without `actions` has a cross to close it, and no "Cancel" (site 3).
- `Sheet` comes from below on a narrow window, unless it has an `edge`.
- `toasts.hold(true)` keeps messages while somebody is about to press their button. The component `Toasts` does it by itself.

**Showing**

- `Card` and `CardButton` have `gap`.
- `Section(level: 3)`, 2 without it (ports 57). In the navigation of a `SidebarLayout`, a `Section` is a group with a small title.
- `Skeleton`: with one row, `size` and `radius` go to the bar itself, so `Skeleton(size: 36px, radius: radius.full)` stands for an `Avatar`.
- `Stat` shows its change as text beside the number, and not in a `Badge`.
- `Sparkline` has a `label`. `Chart` and `Donut` write 1.5k and 2M, unless they have a `format`.
- `Rating(average: 4.3)` shows parts of stars and can only be read. `value` is 0 without it.
- `DropZone` has a button that chooses files, unless it has `children`.

## Done

- The theme: the colors and fonts above. A theme without `vividness` has an accent close to the color of its text, because a middle gray looks disabled. `density` also reaches the entries of menus, tables, tabs and bars.
- All components of `std/ui`, each looked at before and after: light and dark, 390px and 1280px, right to left, in a terminal, in warm, round and gray themes, under the pointer, pressed, focused, disabled and busy, with long and with missing words.
- The examples use what is new, and those of the branch `site` that were corrected there are taken over.
- `Scene::problems` no longer finds two things that weren't mistakes: a ring that is cut although the view draws it inside, and a layout that reaches out by the same on both sides.
- `KNOWN` in the test of the components had nine entries. Three are left, and they are meant: a day of a calendar and a button of a stepper, which are reached with the arrow keys of what is around them, and the search field of the `CommandPalette`, which has a hairline instead of an outline.

## How it was tested

- `cargo test -p mosaic_interp --features check --test components`: 13 passed.
- `cargo test -p mosaic_check` and `-p mosaic_scene`: everything passes but `one_file_is_like_all_files`. That one fails in the same way on the shared branch without this one ([L 1](#findings)).
- 166 programs (all examples, ports, previews of the site and the boards of the designers) painted with the old and the new library, at 390px and in the dark at 1280px, and their problems compared. What is new are four previews of the site, which need some room around them. That belongs to `site`.
- Eight themes on two screens, light and dark: no text and no outline with too little contrast.

## Questions

1. `Link` and `NavItem` say `to`, and `Button`, `CardButton`, `ListRow` and every view say `href`. I kept it: what always leads somewhere has `to`, and what may be a link has `href`. One word for both would be easier to remember. Should `to` go?
2. `Grid(columns: .fit(min: 200px))` makes as many columns as fit, also with fewer children. Three numbers of a dashboard then leave a hole at the end of the line, and every first try has it. For a list of cards it is right. Proposal: `.fit(min: 200px, most: 3)`, never more columns than that. Until then the skill says which widths give two, three and four columns in a `Page`.

## Findings

What a component of the library needed, and what the engine or the language didn't give. Each was seen, unless it says that it was read. What additions.md has already decided isn't here.

**The most important**

- **L 1.** `one_file_is_like_all_files` in `crates/mosaic_check/tests/look.rs` fails for `std/core/services.mos`: the parameters `url` and `headers` come in another order.
- **L 2. Right to left has holes.** No component can ask for the direction, so chevrons, the arrow of `Page(back:)` and the keys Left and Right of a calendar, a chart or a tree are wrong. Icons that point somewhere aren't mirrored, and neither is a `draw` or the angle of a gradient. `Column { Text("Harbor") }` puts Latin words at the left, although `.start` is said to follow the layout. And in `Text("+12%")`, `Text("-10°")` and `Text("⌘1")` the signs change places: a text needs a way to say that it runs from left to right. Proposal: `context` of the direction that `rtl` can be asked from in conditions, `Icon` mirrors `chevron_*` and `arrow_*` sideways by itself, `.start` follows the layout, and `direction: .ltr` for `Text`.
- **L 3. `focus.to("x")` finds only views that are written in the component that calls it.** Not one inside of another component, and not a component that was given the `id`: `TextField(id: "name", …)  Button(on click => focus.to("name")) { "Go" }` leaves the focus where it is, and says nothing. The arrow keys of the old calendar never worked because of it. A warning would have shown it. It also always shows the ring, after a click, too.
- **L 4. What is marked can't be scrolled into view** where the keyboard stays in a field, as in `Combobox` and `CommandPalette`, and the chosen one of many `Tabs` may be out of sight at the start. The marked entry sticks to the edge until `Scroll(position: …)` is there. Then `sticky`, `z`, `scrolled`, `list_height` and `top_of` in `EntryPanel` can go.
- **L 5. Layers have no distance to the edge of the window** (site 18): a menu at the end of a narrow window touches it. Until `place_layer` keeps 8px, `Menu` and `Popover` have `pad_end: space.sm`, `Tooltip` has `pad`, and `MenuButton` adds as much to its width. All four have to go then.
- **L 6. A layer inherits how texts look** from where it is written: in a `Button(use Primary)`, the text of a `Popover` was white on white. The panels of the library set color, font and alignment again. A layer should begin with those of the window.
- **L 7. A component can't ask whether an optional event is handled.** `if back != none` is refused for `event back?()`. So `Page(back:)` is a property with a function, and `ListRow` and `RowList` can't show by themselves that they can be pressed.

**Keyboard**

- **L 8.** `focusable: false` does nothing on a view with `on click`: the arrow keys of a `focus_group` stop there. `tab_index: -1` works.
- **L 9.** After a click on something with `tab_index: -1`, Tab begins at the top of the window, and an arrow key at the first item of the group. Both should go on from where the click was.
- **L 10.** A `Column` inside of a menu that is focused when it opens: in the web's `focus.js`, `moveInGroup` takes `indexOf(el) - 1`, which is -2 there, so Up goes to the second last entry. (Read.)
- **L 11.** A button that removes itself leaves nobody with the focus, and then keys of the window don't arrive anywhere.

**Layout and text**

- **L 12.** Two children with `fill` in a `Row(width: .hug)` get equal widths, and the longer one is cut although nothing limits the row: `Row(width: .hug) { Text("2025", fill: true, overflow: .ellipsis)  Text("Longer", fill: true, overflow: .ellipsis) }`.
- **L 13.** A child of a `Row` can't say that it stays whole while the others get narrower. A button beside a long sentence breaks into two lines. There should be a way to say it, and `Button` should use it.
- **L 14.** `max_width` takes only lengths: "at least 256px, but never more than what is there" can't be said.
- **L 15.** `Link` and `Code` can't stand in a sentence, and a `Span(href:)` looks like the text around it. It should have `color.text_accent` and an underline (15).
- **L 16.** `children.is_empty` isn't possible, so a component can't leave out the room for children that aren't there.
- **L 17.** `Icon` is 24px everywhere, and next to words of 14px that is much too large. A size that comes from what is around it would help.

**Drawing**

- **L 18.** `Stroke` has no round corners, only round ends. `Chart` begins a new line at each sharp turn.
- **L 19.** What a `draw` paints outside of its box is shown natively and cut on the web. (Read.) Chapter 17 says that it can paint there.
- **L 20.** A menu that opens upwards grows from its top corner, because `transform_origin` can't follow where the layer was put.
- **L 21.** Toasts lie behind a dialog that opens after them, since layers are painted in the order in which they were made (22).
- **L 22.** A view without a handler that lies over another one takes its clicks. A fade at the edge of a table would need to let them through.

**The checker**

- **L 23.** A mistake in a test of a single file isn't found: `test "a" { let view = render B()  view.pressx(.down) }` gives "no problems".
- **L 24.** Templates for two components can share a name only if both are in the same file: `error[name.duplicate]`. So the looks of `MenuButton` are in `buttons.mos`. Private templates and contexts can't be shared by two files of the library at all, and what two files need becomes public, as `Outline` did.
- **L 25.** `raw` isn't possible in a branch of an `if`, only for the whole argument.
- **L 26.** `role: .menu_item` with `checked`: neither the web nor the desktop tells screen readers that such an entry can be checked. (Read.)

**Terminal**

- **L 27.** In a dark terminal with `Base`, a chosen radio is a white block. `draw_mark` in `crates/mosaic_tui/src/draw/border.rs` should ask for `!is_full` before the case of the handle.

## For others

- `crates/mosaic_check/src/body/view/call.rs`: an argument `href` gives an event `click()` that has to be handled an empty handler. In the specification it is a sentence in chapter 8, and in `language.md` one in the table of declarations. Tests in `cases/events.txt`.
- `crates/mosaic_scene/src/dump/controls.rs` and `boxes.rs`: the two rules above, with a test each.
- `crates/mosaic_check/tests/cases/style.txt` and `members.txt`, because the theme and the library have more names.
- The words for `Stepper` in `crates/mosaic_check/src/suggest/views.rs`.
