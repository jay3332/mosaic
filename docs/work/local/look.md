# Look

Status: ready
Updated: 2026-12-25 04:01 UTC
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
- **`Link(to:)` and `NavItem(to:)` are `href` now**, as the board has decided, with all programs, the guide and the skills. The checker proposes `href` for `to`, `url`, `link` and `destination`.
- `NavItem(lead:)` shows something else than an icon, such as an `Avatar`.
- `Page` has `back: () => router.push("/albums")`, an arrow before the title, and `max_width`, 960px without it.

**Lists**

- `RowGroup { ListRow(…) ListRow(…) }`: rows that are written one by one, such as settings. A `RowList` needs data.
- `RowList` has `selectable`, `selected` with the key of the chosen row, and `select(item)`, as `Table` and `Tree` have. `Table` has `selected` and `empty`. Without `empty`, both say "Nothing here".
- `least_width` of a `Table` is 112px for each column, and no longer always 560px. For five columns it is the same as before.
- A `RowList`, a `RowGroup` and a `Table` in a `Card` use its surface, and don't bring one of their own.
- `Table(row: i => ListRow(…))`: where the table has no room, it is a list of these, with the same choice and the same order. Before, every program needed a second list for phones.
- `Table(sorted_by: "Issued", descending: true)` begins sorted, and `on sort(column, descending, order)` lets a program with pages sort the whole list.
- A `Switch` or a `Checkbox` straight in a `RowGroup` is a row by itself, which can be pressed anywhere.
- `ListRow(max_lines: 2)`: how many lines its title and its text may have.
- A `Table` with a `row:` has a "Sort" button above its list on a phone, for each column that can be sorted. `TableColumn(descending: true)` begins with the greatest, as people expect it for amounts, and `TableColumn(hide_title: true)` keeps a title such as "Actions" for screen readers.
- `Disclosure(title, text:, end:)` is a row by itself straight in a `RowGroup`, as a `Switch` is: questions and answers, or reports with their state at the end.
- **New: `Timeline(label:, items: [TimelineItem("Handed over", time: "Mon 16:20"), …])`** for what happened one after the other: stops, a parcel, a failure. A `TimelineItem` has `text`, `tone`, `icon` and `to_come`.

**Choosing**

- `ListBox(label:, items:, name:, value: bind chosen)`: a list to choose one thing from, with the keys that people know from their system (ports 39). `Select`, `Combobox` and `CommandPalette` choose the same way.
- `row: (T) -> View` for `Select`, `Combobox`, `ListBox`, `RadioGroup` and `Segments`: a view for each choice, while `name` is still there for the keyboard and for screen readers (ports 48).
- `Segments` are as wide as their words, and share out what they get beyond that (ports 69). Programs that relied on them to fill a toolbar need a `Spacer()`.
- The arrow keys choose in `RadioGroup` and `Segments`. Before, they only moved the focus.
- `count:` for `Tabs` and `Segments`: `count: t => people_in(t).count` writes a number after each name, which isn't a part of the name for tests. Where it gives `none`, no number stands, so that one of several tabs can have one.
- `Select(use Quiet)` has no outline until the pointer is over it, and `use Small` is lower. That is for one in each row of a table.
- With `hide_label: true`, a `Select`, `NumberField`, `DateField` and `TimeField` are only as wide as they have to be. With a label they fill, as before. So they can stand in a toolbar or at the end of a `ListRow` without a `width`.
- `search` leaves out matches whose letters are scattered when there are better ones.
- `RadioGroup` and `Segments` take a `value` of `T?`, for a question that nobody has answered yet. `name` and `change` still get a `T`. Where `none` is itself one of the options, the type has to be written: `RadioGroup<Light?>(…)`.
- `ListBox` has `on choose?(item)` beside `change`: Enter or a press, and not each arrow key. A list in a `Sheet` closes with it.

**Fields**

- `hide_label: bool = false` for each control with a `label`, for where the name can already be seen, such as in a `ListRow` or a table. It is still said to screen readers (site 11).
- `NumberField` can be typed into: a value of 48 took 46 presses. It has `hint` and `error`, as `TextField` does.
- `Slider` takes a `float`, an `int` or a `px`: `Slider(label: "Guests", low: 1, high: 12, value: bind guests)` (49). For that there is the trait `Steppable`.
- `Field` has `named`, for a control that says the same name itself, and `label_click`, for what should happen when the label is pressed.
- Every control in a form has `hint` and `error`: also `Checkbox`, `RadioGroup` and `Segments`.
- `TextField(input: .password)` has a button that shows what is typed.
- `TextArea` has `on submit`: Command or Control with Enter, or with `enter_submits: true` Enter alone, as in a chat.
- `Slider` takes a `Duration`, too, for the position in a piece of music.
- In a `Calendar`, the title of the month opens the months and the years. A `DateField` whose limits are far back begins with the years, so a date of birth takes three presses and not two hundred.
- `DateField` has `week_starts`, `DateField` and `TimeField` have `placeholder`. The keys of a `Calendar` stay on days that can be chosen (ports 133).
- `allowed: d => !d.weekday.is_weekend` for `Calendar` and `DateField` leaves days out, and the arrow keys go past them.
- `clear: () => due = none` for `DateField` and `TimeField` puts a "Clear" button below the calendar or the times.
- `TimeField` shows the hours in two halves, AM and PM, where people count to twelve. In a test an hour is called `Time(18).text()` then, and not "18".

**Buttons**

- `Button` has `icon_end`. `icon_size` and `room` are set by `use Small` and `use Large`, so that the room beside an icon is right in each size.
- `IconButton(active:)` is `bool?`. Only a button that can be on or off says so to screen readers. There is a `use Large` for it.
- `MenuButton(icon: .ellipsis, label: "More", hide_label: true)` shows only its icon.
- `MenuButton` takes `use Primary`, `use Quiet`, `use Small` and `use Large`, and `shows:` puts something else into it than its label, such as the picture of a person (96).
- `MenuItem(checked:)` is `bool?` for the same reason.
- `Button(active: on)` for something that is on or off, such as a filter.
- `CardButton(active: bool?)` for a card that is chosen, or whose details are open: outlined in the accent.

**In front of the page**

- A `Dialog` without `actions` has a cross to close it, and no "Cancel" (site 3).
- `Sheet` comes from below on a narrow window, unless it has an `edge`.
- `toasts.hold(true)` keeps messages while somebody is about to press their button. The component `Toasts` does it by itself.
- `toasts.show(…, key: "cart")` takes the place of the message with the same `key`, or with the same words. Before, ten presses left ten messages.

**Frames**

- `Bar(title:, back:, lead:, edge:, max_width:, …)`: a line at the top or the bottom of a window or a pane. Nine of ten screens had written it by hand, each in another way.
- `Bar(max_lines:)`: how many lines its title may have, 1 without it. A `Bar` that has only a title needs no `{}`.
- `DetailLayout(title:, open:, details:, actions:, on close)`: details beside the content where there is room, and a sheet where there is none.
- `Section(actions:)`: buttons or a link at the end of its title.

**Showing**

- `Card` and `CardButton` have `gap`.
- `Section(level: 3)`, 2 without it (ports 57). In the navigation of a `SidebarLayout`, a `Section` is a group with a small title.
- `Skeleton`: with one row, `size` and `radius` go to the bar itself, so `Skeleton(size: 36px, radius: radius.full)` stands for an `Avatar`.
- `Stat` shows its change as text beside the number, and not in a `Badge`. `note` says what it is compared with: "than last week".
- `Divider(label: "or")`.
- `ErrorNote(busy: loading)`: the button "Try again" shows that something goes on, and keeps the focus.
- `Sparkline` has a `label`. `Chart` and `Donut` write 1.5k and 2M, unless they have a `format`.
- `Rating(average: 4.3)` shows parts of stars and can only be read. `value` is 0 without it.
- `DropZone` has a button that chooses files, unless it has `children`.

## Done

- The theme: the colors and fonts above. A theme without `vividness` has an accent close to the color of its text, because a middle gray looks disabled. `density` also reaches the entries of menus, tables, tabs and bars.
- All components of `std/ui`, each looked at before and after: light and dark, 390px and 1280px, right to left, in a terminal, in warm, round and gray themes, under the pointer, pressed, focused, disabled and busy, with long and with missing words.
- **Ten screens from the skills alone**, by people who had never seen the library's source and got no picture: a sign-up, a form, a dashboard, invoices, a shop, a chat, a player, an editor, settings, a landing page. They worked and looked decent at once. What wasn't good, or took fifty lines each time, is a default, a component or a line of a skill now.
- **Ten more screens** in a second round, by others who knew as little: trains, a recipe, files, a team, a checkout, a page of service states, a week, an article, energy and a board of cards. All ten pass `mosaic check` and their own 33 tests. Five have no look of their own at all, and the others set a radius, a line or a ground in one or two places. What they still wrote by hand is under *Changes of interfaces* now: a timeline, numbers in tabs, a quiet choice in each row, sorting on a phone, a date that can be taken away.
- **Ten more screens** in a third round: a house with its rooms, a plan of seats, an account of a bank, a claim after a burst pipe, words to learn, a match, help pages, a conference, photos and travel costs. All pass `mosaic check` and their own tests, painted wide, narrow and dark, and in 34 states such as chosen, open, wrong, empty and failed. I looked at each picture. No screen needs a look of its own, and the painter had one complaint: a `Badge` on a photo is too faint (its description says now what to do there). What the authors missed was smaller than before: `count` with `none`, `busy` for `ErrorNote`, fifteen lines of the skills, and the list under *What a third round has wished for*.
- **`skills/mosaic/screens/`**: eight whole programs without any look of their own, one for each kind of screen, with a test each. An agent opens the nearest one and changes it. `skills/check.py` checks them like the examples in the texts.
- The examples use what is new, and those of the branch `site` that were corrected there are taken over.
- **The tests of the apps and ports that render a view have run for the first time**, now that `blocks.rs` can. They found five mistakes of the engine, which are corrected under *For others*, and some of the programs themselves.
- `Scene::problems` no longer finds two things that weren't mistakes: a ring that is cut although the view draws it inside, and a layout that reaches out by the same on both sides.
- `KNOWN` in the test of the components had nine entries. Four are left, and they are meant: a day of a calendar and a button of a stepper, which are reached with the arrow keys of what is around them, the search field of the `CommandPalette`, which has a hairline instead of an outline, and a field to draw in by hand.

## How it was tested

After the shared branch of 03:28 UTC (c4bad279) was taken in:

- The tests of all programs, with the engine's own test runner: the library's own, the eight screens of the skill, all examples, apps and ports, 48 programs. Everything passes but one test of `sonner` (ports 67) and four of `syncups` (a link with `href` leads nowhere in a test, section 71 of the additions).
- `cargo test -p mosaic_interp --features check`: `components` passes. `blocks` fails because of those five tests, and so do `library::numbers` and `sessions::a_shader_is_painted_without_a_graphics_card`.
- `cargo test -p mosaic_check`: everything passes but `lowered` and a part of `golden`. The cases of `golden` that belong to the library's names, colors and tokens are up to date now. Those of `components`, `consts`, `files`, `gestures` and `gestures_more` aren't mine, and I left them.
- `cargo test -p mosaic_scene`: 464 pass, `keys_without_a_focus` fails. This branch changes nothing there.
- **All of these failures are the same on the shared branch without this one**, in a clean copy. There, `components` fails as well, and `golden` in nine cases more. `lowered` stops with `index out of bounds` in `crates/mosaic_check/src/kept.rs:94`: a function was added after `does` was counted.
- `skills/check.py` and `docs/guide/check.py`: no problems.
- 360 pictures of the site, painted with the new library, wide, narrow, light and dark. I looked at each. That found two more mistakes, which are corrected: the hours in the margin of the calendar broke into two lines, and `TimeField` offered 24 hours beside a value of "9:30 AM".
- Eight themes on two screens, light and dark: no text and no outline with too little contrast.

## Questions

1. `Grid(columns: .fit(min: 200px))` makes as many columns as fit, also with fewer children. Three numbers of a dashboard then leave a hole at the end of the line, and every first try has it. For a list of cards it is right. Proposal: `.fit(min: 200px, most: 3)`, never more columns than that. Until then the skill says which widths give two, three and four columns in a `Page`.
2. `Grid(align: .start)` makes the cells as narrow as their content, because `align` in a `Grid` is for both directions. Seven of nine screens wrote it as they would in a `Row`, "begin at the same height", and got narrow cards each time. Proposal: in a `Grid`, `.start`, `.center` and `.end` are for the height only, and `.top_start` and the other corners say both. It is in three engines and in chapter 11, so I left it.
3. A service that a test makes *before* the `with` doesn't see the services beside it: `let files = FakeFiles()` and then `with { clock, files }` keeps the clock of the test's surroundings, waits for real time, and the test never ends. `with { clock, files: FakeFiles() }` works. All thirteen translated programs had written the first form, because a test wants to look into its stand-in afterwards. Proposal: services that are given together see each other. Until then the stand-ins take the clock as a property, and the skill says so.

## Findings

What a component of the library needed, and what the engine or the language didn't give. Each was seen, unless it says that it was read. **L 1 to L 27 have their answers in [additions 19](../design/additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for).** L 28 to L 63 are newer.

**The most important**

- **L 1.** `one_file_is_like_all_files` in `crates/mosaic_check/tests/look.rs` fails for `std/core/services.mos`: the parameters `url` and `headers` come in another order.
- **L 2. Right to left has holes.** No component can ask for the direction, so chevrons, the arrow of `Page(back:)` and the keys Left and Right of a calendar, a chart or a tree are wrong. Icons that point somewhere aren't mirrored, and neither is a `draw` or the angle of a gradient. `Column { Text("Harbor") }` puts Latin words at the left, although `.start` is said to follow the layout. And in `Text("+12%")`, `Text("-10°")` and `Text("⌘1")` the signs change places: a text needs a way to say that it runs from left to right. Proposal: `context` of the direction that `rtl` can be asked from in conditions, `Icon` mirrors `chevron_*` and `arrow_*` sideways by itself, `.start` follows the layout, and `direction: .ltr` for `Text`.
- **L 3. `focus.to("x")` says nothing when there is no such view**, and it always shows the ring, after a click, too. (That it didn't reach the control inside of a component is corrected here.)
- **L 4. What is marked can't be scrolled into view** where the keyboard stays in a field, as in `Combobox` and `CommandPalette`, and the chosen one of many `Tabs` may be out of sight at the start. The marked entry sticks to the edge until `Scroll(position: …)` is there. Then `sticky`, `z`, `scrolled`, `list_height` and `top_of` in `EntryPanel` can go.
- **L 5. Layers have no distance to the edge of the window** (site 18): a menu at the end of a narrow window touches it. Until `place_layer` keeps 8px, `Menu` and `Popover` have `pad_end: space.sm`, `Tooltip` has `pad`, and `MenuButton` adds as much to its width. All four have to go then.
- **L 6. A layer inherits how texts look** from where it is written: in a `Button(use Primary)`, the text of a `Popover` was white on white. The panels of the library set color, font and alignment again. A layer should begin with those of the window.
- **L 7. A component can't ask whether an optional event is handled.** `if back != none` is refused for `event back?()`. So `Page(back:)` is a property with a function, and `ListRow` and `RowList` can't show by themselves that they can be pressed.

**Keyboard**

- **L 8.** `focusable: false` does nothing on a view with `on click`: the arrow keys of a `focus_group` stop there. `tab_index: -1` works.
- **L 9.** After a click on something with `tab_index: -1`, Tab begins at the top of the window, and an arrow key at the first item of the group. Both should go on from where the click was.
- **L 10.** A `Column` inside of a menu that is focused when it opens: in the web's `focus.js`, `moveInGroup` takes `indexOf(el) - 1`, which is -2 there, so Up goes to the second last entry. (Read.)
- **L 11.** A button that removes itself leaves nobody with the focus, and a screen that takes the place of another one doesn't get it. The keys reach the program again now (*For others*), but Tab begins at the top.

**Layout and text**

- **L 12.** Two children with `fill` in a `Row(width: .hug)` get equal widths, and the longer one is cut although nothing limits the row: `Row(width: .hug) { Text("2025", fill: true, overflow: .ellipsis)  Text("Longer", fill: true, overflow: .ellipsis) }`.
- **L 13.** A child of a `Row` can't say that it stays whole while the others get narrower. A button beside a long sentence breaks into two lines. There should be a way to say it, and `Button` should use it.
- **L 14.** `max_width` takes only lengths: "at least 256px, but never more than what is there" can't be said.
- **L 15.** `Link` and `Code` can't stand in a sentence, and a `Span(href:)` looks like the text around it. It should have `color.text_accent` and an underline (15).
- **L 16.** `children.is_empty` isn't possible, so a component can't leave out the room for children that aren't there.
- **L 17.** `Icon` is 24px everywhere, and next to words of 14px that is much too large. A size that comes from what is around it would help.

- **L 28.** A text that hugs its content gets as wide as its longest word, also where its parent is narrower. `Text` in a column of 120px with "Rechnungsbescheinigung" sticks out.
- **L 29.** `Text(max_lines: 0, overflow: .ellipsis)` has one line, although 0 is "as many as needed".
- **L 30.** `max_width: 100%` is refused, and `Layer(gap: -8px)` counts as 0 in the scene and as -8px on the web.
- **L 31.** A layout can't ask a child for the least width that it needs. `Bar` guesses it.
- **L 32.** `focus_group: .both` in a `Grid` doesn't know its lines: Down goes to the next cell, and not to the one below.

**Drawing**

- **L 18.** `Stroke` has no round corners, only round ends. `Chart` begins a new line at each sharp turn.
- **L 19.** What a `draw` paints outside of its box is shown natively and cut on the web. (Read.) Chapter 17 says that it can paint there.
- **L 20.** A menu that opens upwards grows from its top corner, because `transform_origin` can't follow where the layer was put.
- **L 21.** Toasts lie behind a dialog that opens after them, since layers are painted in the order in which they were made (22).
- **L 22.** A view without a handler that lies over another one takes its clicks. A fade at the edge of a table would need to let them through. `hit: .children`, which ports 146 asks for, solves both.

**The checker**

- **L 23.** A mistake in a test of a single file isn't found: `test "a" { let view = render B()  view.pressx(.down) }` gives "no problems".
- **L 24.** Templates for two components can share a name only if both are in the same file: `error[name.duplicate]`. So the looks of `MenuButton` are in `buttons.mos`. Private templates and contexts can't be shared by two files of the library at all, and what two files need becomes public, as `Outline` did.
- **L 25.** `raw` isn't possible in a branch of an `if`, only for the whole argument.
- **L 26.** `role: .menu_item` with `checked`: neither the web nor the desktop tells screen readers that such an entry can be checked. (Read.)

- **L 33.** `Button(use if x { Primary } else { Quiet })` gets a correction that makes no sense. `use` can't have a condition: say so, with an `if` around two buttons, or `active:`.
- **L 34.** `RadioGroup(options: [none, .low], value: bind light)` takes `T` from `value` alone, and then `none` isn't one. The message could propose `RadioGroup<Light?>(…)`.
- **L 35.** `navigation: { … }` for a property of type `View` is read as a function. It could say: write one view, or a function that returns several.
- **L 36.** `Slot(details: if let i = n { … })` is refused, and a function with the same `if let` in it is fine.
- **L 37.** A type of one's own with the name of a component, such as `struct Order` or `Grid`, wins without a word, and the errors come elsewhere.
- **L 38.** `statement.unused` warns about a function for tests that only calls `panic`, and a function outside of a `test` can't have an `expect`, so helpers of tests have neither.

- **L 42. A warning whose correction breaks the program.** A file has a service with `consume clock` that uses it, and a stand-in for that service, which doesn't. Then `needs.unused` points at the `consume clock` of the real one, and `mosaic fix` takes it away. Three of ten people met it. **Solved** on the shared branch in the meantime.
- **L 43.** `mosaic explain turn.endless` says that there is no such code, and the message itself names neither the step nor the view that asked for a next one.
- **L 44.** `columns: [TableColumn(…)].filter(…)` loses the type that is expected, and the message speaks of `(i: int)`. `xs.enumerated().map((i, x) => …)` isn't possible, although `for (i, x) in …` is.
- **L 45.** What does nothing and says nothing: `Link(href: "#part")`, a `label` on a `Row` in a button, `theme:` on a view, `value_text` on a `TextInput`, and text that a `Badge` cuts off.
- **L 46.** `render Page<Cat>()` forgets the type. A service that isn't imported gives two messages, and neither says so. `0b` for no bytes is read as a binary number without digits, and the message doesn't propose `0kb`.

**Tests**

- **L 47.** The place in the app can only be tested with a stand-in for `router`: `consume router` in a test is an error, and `router.push` in one changes nothing in the view.
- **L 48.** The clipboard's shortcuts do nothing in tests, and there is no way to press Alt with a letter.
- **L 49.** In the tree of a failed test, thin and no-break spaces look like all others, so `find(.button, "1:00 – 2:00 PM")` fails for no reason that can be seen. They could be written as `\u{2009}`.
- **L 50.** A button that is busy is called "Save Loading". `spoken` reads what stands in a button with a `label` twice, and has an empty line for each group without a name.
- **L 51.** `log` can't have a stand-in, and a stand-in can't have the clock of its test as a property. `find(…, at: 1)` for the second of two is missing.
- **L 52.** A file with mistakes gives the runner's "2 errors: see `mosaic check`", without a file and a line.

**The commands**

- **L 39.** `mosaic fmt` writes one argument on each line as soon as a call has more than about 100 columns, so a `TableColumn` with four short ones takes six lines.
- **L 40.** `mosaic docs` finds words and not meanings: "modal", "spinner", "dropdown" and "toggle" lead to something else or to nothing, `docs string` says nothing about `words()`, and `docs tokens` doesn't say how large the fonts are. `mosaic icons bread` finds "reading", and a wrong name lists the alphabet.

- **L 53.** `mosaic docs` gives an example of something else with the same name for `Sheet`, `Section`, `Grid`, `Page` and `Result`, and answers a search without a match with words that only look alike.

**What the library hasn't got**

- **L 41.** Choosing several in a `Table` or a `RowList`; the plural of a word ("1 answer is", "2 answers are"); a marker in a text for what was searched; `scroll.to("id")`; where the caret is in a `TextInput`; a place to begin at the end of a long thread; a view that is dragged out of a `Scroll` without being cut.
- **L 54.** `focus.to` in the handler that closes a `Sheet` is lost, because the sheet gives the focus back afterwards. `watch` works.

**From the third round**

- **L 55.** `target != none && warm < target ?? 0.0` gets `warm < target` as a certain correction, and that compares a `float?`. The reason is that `??` binds weaker than `<`. The message could write the parentheses.
- **L 56.** `mosaic docs` finds nothing for "plural", "countdown", "announce", "thumbnail" and "gallery", and lists some tokens twice with different values, such as `space.section`. `mosaic icons` has nothing for "bulb", "radiator" and "open window".
- **L 57.** `text(digits: 2)` writes `1,234.50`, and `float.parse` doesn't read it. A field for amounts needs its own function for that. `decimal` and `read_number` of [`languages.md`](../design/languages.md) would do it.
- **L 58.** The size of a file, `data.count`, can't be compared with a `ByteSize` such as `10mb`, and the message for `/ 1b` says that `b` is no unit.

**What a third round has wished for**, and what would be a task of its own: choosing several rows or tiles, with Shift, a mark for each and a bar for what can be done with them; a field for amounts of money, and signed amounts; a countdown that says the time only now and then; a week or a day with rooms as columns; a viewer for photos; a grid of tiles with one stop for Tab, such as seats; numbered steps in a text; one and many (`n.text(one: "word", other: "words")`); stand-ins for `files` and `storage` in tests.

**What the pictures and the crates have shown**

- **L 59.** `TimeField` and `Calendar` ask `Locale.current()`, which also sees a `provide locale` around them. `consume locale` would do the same, but then every program that shows one needs it. Both should be said in the description of `locale`.
- **L 60.** `Scene::problems` calls a button behind an open dialog one that can't be reached with the keyboard, and finds something outside of a view although that view has `clip`.
- **L 61.** `"abc".chars.map(…)` without the parentheses of `chars()`, and `render C().text` in one line, get messages about something else.
- **L 62.** Inter draws "5x5" as "5×5" and "->" as an arrow, in every text. For what a person has typed, or for a file name, that isn't what is there. Fonts of code don't do it.
- **L 63.** A `kernel` with an `impl` is never compared with its `reference` by the tests of a program.

**Terminal**

- **L 27.** In a dark terminal with `Base`, a chosen radio is a white block. `draw_mark` in `crates/mosaic_tui/src/draw/border.rs` should ask for `!is_full` before the case of the handle.

## For others

Mistakes of the engine that the components and the first run of the tests have shown. Each is a commit of its own with a test. Two more, keys without a focus and the scroll bar in a test, were corrected on the shared branch in the meantime, and I have taken that.

- `crates/mosaic_scene/src/input/focus.rs` and `crates/mosaic_interp/src/runtime/events.rs`: `focus.to("name")` and `autofocus` at a component go to the first view in it that can have the focus. That is section 2 of [additions](../design/additions.md#2-focus-finds-the-control-inside) for the scene and the interpreter. Open there: the warning `focus.no_view`, the chosen entry of a group, and the web.
- `crates/mosaic_check/src/primitives.rs`: every program had nine warnings from the library, "nothing in `ChartPlot` uses the function …", since the shared branch leaves unused code of the library alone until something needs it. Only code that is read can say what it uses. The tests hadn't seen it, because they pass over places in the library. There is one for it now.
- `crates/mosaic_interp/src/runtime/tests.rs`, `events.rs` and `windows.rs`: when a test has changed the state of its stand-in, the next look at the view shows it. Before, it needed an `advance`. What I had changed for `clock.sleep(0ms)` is taken back, as the model says that it waits for its clock.
- `crates/mosaic_check/src/themes/literals.rs`: `.clear` was proposed for `#000000`. A color that can't be seen is no longer close to one that can.
- `crates/mosaic_check/src/comps/rules/missing.rs`: in `with { clock, files: FakeFiles() }`, the stand-in for the files was said to lack a `clock`, although it stands beside it.

And small things:

- `crates/mosaic_check/src/body/view/call.rs`: an argument `href` gives an event `click()` that has to be handled an empty handler. In the specification it is a sentence in chapter 8, and in `language.md` one in the table of declarations. Tests in `cases/events.txt`.
- `crates/mosaic_scene/src/dump/controls.rs` and `boxes.rs`: the two rules above, with a test each.
- `crates/mosaic_check/tests/cases/`: `style`, `themes`, `templates`, `views`, `events` and `members`, because the theme and the library have more names. In `events`, a `return` without a value in a handler for keys is no mistake any more: `stmt.rs` says that it means "not used".
- `crates/mosaic_check/src/templates.rs`: "there is `Outline`" and not "there are".
- `crates/mosaic_interp/tests/blocks.rs` and `components/main.rs`: a test for the above, and `KNOWN` with four entries, the last one for a field to draw in.
- The words for `Stepper` in `crates/mosaic_check/src/suggest/views.rs`.
