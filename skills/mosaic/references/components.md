# Which component to use

`mosaic docs <name>` shows properties, events and an example. All of these follow the theme, work with keyboard and assistive technology, and look right in light, dark and in a terminal. Prefer them to your own from `Box`. All components here are in `std.ui`, except the plain views such as `Row`, `Text`, `Icon` and `Image`, which need no import.

| Need | Use | Not |
|---|---|---|
| The one main action | `Button(use Primary)` | Two of them side by side |
| Other actions | `Button`, `Button(use Quiet)`, `IconButton(icon: .pencil, label: "Edit")` | A clickable `Text` |
| Something that is on or off: a filter, a reaction | `Button(active: on, on click => on = !on)`, `IconButton(active: …)` | Two looks with an `if` |
| Destroying something | `Button(use Danger)` in a `Dialog`, or do it and offer "Undo" in a toast | A dialog for everything |
| Going somewhere | `Link`, `NavItem`, `Breadcrumbs`, and `href:` of `Button`, `ListRow`, `CardButton` | `router.push` in a `Button` |
| Parts of one page, pages of one list | `Tabs`, with `count: t => …` for a number beside each, or `none` for no number, `Pagination` | "People (9)" as a name |
| A whole card that can be pressed | `CardButton`, with `active: …` where one is chosen or open. A button in it does only what it does | |
| A code from a message or an app | `CodeField("Code", value: bind code, on finish(code) => check(code))` | Six fields with one digit each, which break pasting, filling in and screen readers |
| A price, a weight, a length | `AmountField("Price", value: bind price, currency: "EUR")` with a `float?`; it reads `12,50` and `12.50` | `TextField` and `float.parse`, which knows only the point |
| Short text, or a number: `NumberField(label: "Minutes", value: bind minutes, high: 120, step: 15)` | `TextField`, `SearchField`, `NumberField` | `TextInput`, which has no look |
| Long text, a message | `TextArea`. With `enter_submits: true` Enter sends it, as in a chat | |
| What is selected in a field, names after `@`, a smiley at the caret | `selection: bind selection` with `state selection = TextRange()` on every text field, `selection.after(more)` for the caret, and `Layer(anchor: .caret)` for the list, whose rows have `role: .option` and `selected:` | `Popover` for such a list, which takes the focus |
| Yes or no in a form, several of a few things | `Checkbox` | |
| A setting that acts at once | `Switch` | A switch that needs "Save" |
| One of 2 to 5 short choices | `Segments`, or `RadioGroup` when they need explaining: `row:` shows a view for each | `Select` |
| One of up to about 15, one of many | `Select`, `Combobox`. `Select(clear: () => city = none, …)` lets people take the choice away. In each row of a table `Select(use Quiet, use Small, hide_label: true, …)` | `Select` with 200 entries |
| Several of many, or several that people type, such as labels and addresses | `ChipField(label, options: all, name: l => l.name, value: bind chosen)`. `make: text => …` takes new ones; without it, text that fits nothing goes away when the field is left | A `Checkbox` for each of 50 |
| One of many, always in sight, beside its details | `ListBox` | |
| A date, a time of day | `DateField`, `Calendar`, `TimeField`, which also takes "930" or "9:30 pm" from the keyboard. `clear: () => due = none` lets people take it away, `allowed: d => …` leaves days out | Number fields |
| From one day to another | `DateRangeField("Period", value: bind period)` with a `DateRange?`; `presets:` for "Last 7 days"; `allowed: d => !d.weekday.is_weekend` for its ends, and `unbroken: true` if no day between them may be missing, as for a room | Two `DateField`s that can contradict each other |
| A color | `ColorField("Label", value: bind tint, swatches: [("Red", #dc2626), …])`; `only_swatches: true` for a fixed choice | A `TextField` for the code alone |
| Cards or photos side by side, of which a few are seen | `Carousel("Rooms", item_width: 240px) { for room in rooms { RoomCard(room) } }` | A `Grid`, where all can be seen: people miss what is out of sight |
| A row with something to do for a finger, such as "Delete" | `SwipeRow(mail.title, actions: [SwipeAction("Delete", icon: .trash, act: () => remove(mail), danger: true)]) { ListRow(…) }` | Swiping alone: the row has a menu with the same actions. In a `RowGroup`, or as `row:` of a `RowList`, whose `on select` still hears a press. `closes_others: true` lets only one be open |
| A list that gets what is new | `PullToRefresh(fill: true, busy: loading, on refresh => load()) { … }` in place of the `Scroll`. It has a button for everybody who can't pull | `on pull` of a `Scroll` alone |
| An amount where the exact number doesn't matter | `Slider`, for an `int`, a `float`, a `px` or a `Duration` | |
| Several actions behind one button | `MenuButton(icon: .ellipsis, label: "More", hide_label: true)` with `MenuItem`s; `shows:` for something else than the label | |
| Actions for what is under the pointer | `on context_menu => open = true` and `if open { Menu(at_pointer: true, on close => open = false) { … } }`; `Submenu("Move to") { … }` in it. Offer the same in a `MenuButton` | |
| Something needs an answer first | `Dialog` | |
| Unsaved work, and somebody closes the window or goes to another page | `UnsavedChanges(when: draft != saved, on save => save())` anywhere in the form | A dialog of your own at each way out |
| A longer side task | `Sheet`, which comes from below on a phone, where a `Dialog` stays in the middle | A dialog that scrolls |
| Details of something in the content: a thread, an invoice | `DetailLayout(title: …, open: …, details: …, on close => …) { … }` | A column on wide windows and a `Sheet` on narrow ones, by hand |
| Something attached to a control | `Popover` | |
| A few words about a control | `Tooltip` inside it. An `IconButton` shows its `label` by itself | Important information in it |
| It worked | `toasts.show("Saved", tone: .success)`, with one `Toasts()` in the app. `key: "cart"` replaces the one before | A dialog |
| Something on this page needs attention | `Callout("…", tone: .warning)` | |
| Loading, first time | `Skeleton(rows: 4)` | A spinner in an empty page |
| Loading after a press | `Button(busy: saving)` | |
| Nothing there yet | `EmptyState` with the action that changes it | An empty area |
| It failed | `ErrorNote(message: …, busy: loading, on retry => …)` | "Something went wrong" |
| Things with a title and a line of text | `RowList` with `ListRow`, and `on select` if one can be chosen | A `Table` |
| Settings, facts about one thing (day, reference, total), or other rows written one by one | `RowGroup` with `ListRow`s, and each `Switch`, `Checkbox` or `Disclosure` straight in it | A `Card` with `Divider`s |
| Questions and answers, reports, more on demand | `Disclosure("…", text: …, end: Badge(…)) { … }`, several of them in a `RowGroup` | A list of bare ones |
| What happened one after the other: stops, a parcel, a failure | `Timeline(label: …, items: [TimelineItem("Solved", time: "12:26", text: …, tone: .success)])` | A `Row` for each, by hand |
| Several of many, for one action | `chosen: bind picked` on a `RowList`, `Table`, `TileList` or `Tree`, and a `SelectionBar` in the place of the toolbar while some are chosen | A `Checkbox` in each row by hand, or a button in each row alone |
| Moving rows or items of a tree to other places | `on move(row, before) => tasks.place(row, before: before, by: t => t.id)` on the `Table`, `on move(id, into, before)` on the `Tree`. For cards and rows of your own, `carry` and `on drop`: [input.md](input.md) | `on drag` with sums of heights |
| Photos, files, covers side by side | `TileList(…, tile: p => …)`, which knows the arrow keys and `chosen` | A `Grid` of things that can be pressed |
| Things with the same facts to compare | `Table`, with a `row:` that it shows on phones, and there with a button to sort | Cards, or a second list for phones |
| Photos over the whole window, to look through and enlarge | `PhotoViewer(photos: album, first: 3, on close => …)` with `Photo(picture, label: …)` | A `Dialog` with an `Image` |
| A picture, plan or wide table that people look at more closely, in its place | `Zoomable(label: "Plan", height: 400px) { Image(…, size: 100%, fit: .contain) }` | Two buttons and a `scale` by hand |
| How long it is until something | `Countdown(until: sale.ends, on end => …)`, with `tiles: true` for an opening | A `state` that counts by hand |
| One number that matters | `Stat` | A chart |
| Change over time, comparison, parts of a whole | `Chart`, `Sparkline`, `Donut` | `Donut` for more than 5 parts |
| State of a thing | `Badge("Paid", tone: .success)`, `Dot` | Color alone |
| A program, a command, a file | `Code(text, block: true, language: "sh")` with colors, `Code("ls")` between words | `font.code` and spans by hand |
| A frame around related things | `Card` | Cards in cards |
| Where somebody is in a task of several steps | `Steps(titles: …, current: at)` above a form, with `numbered: true` on a page of its own, and `on select(i)` to go back | "Step 2 of 4" alone |
| The page itself | `SidebarLayout`, with `main_places: Row { NavItem(…) … }` for a bar at the bottom on phones, `Page` with `actions` and `back`, `Section` and `Section(level: 3)` in it, both with `actions` | |
| Text with headings, lists and links in it: the answer in a chat, a note, a page of help | `Markdown(answer)` after `import std.markdown.{Markdown}`, see below | A parser by hand |
| A line at the top or the bottom | `Bar(title: …) { … }`, `Bar(edge: .bottom) { … }` | A `Row` with a height and a border |

**Also there:** `Avatar`, `CommandPalette`, `DropZone` for files from outside, with its own button, `Rating` for stars, `SplitPane` for two parts side by side, not on a phone (`keep: .second` or `.share` when the first part should not be the one that keeps its size), `Tree` for folders.

**Names of controls.** Every control has a `label`. Where the name can be read already, `hide_label: true` keeps it for those who listen:

```mosaic
state sounds = true
state weeks = 2

RowGroup {
  Switch(label: "Sounds", hint: "When a message comes", value: bind sounds)
  ListRow(title: "Weeks to keep") {
    NumberField(label: "Weeks to keep", hide_label: true, value: bind weeks, low: 1)
  }
  ListRow(title: "Language", href: "/language") { "English" }
}
```

**Forms.** A button straight in a `Column`, `Section` or `Card` is as wide as it. For one of its own width, put it into a `Row`. Fields next to each other need `Row(align: .start)`, or one with an error moves the others. What may stay empty says so in its label: "Company (optional)". Every control takes a `hint` and an `error`, so nothing needs a `Field` around it, except your own, `Rating`, and a list with a mistake such as "Add at least one thing".

A question without an answer yet is `state way: Way? = none` with `RadioGroup(label: "How do you arrive?", options: Way.cases, name: w => w.title, value: bind way)`. If `none` is itself one of the options, write the type: `RadioGroup<Light?>(…)`. Say a mistake after somebody has left the field, `on blur`, or on sending. Then `focus.to("email")` goes to the first one, by the `id` that you gave to the `TextField`.

**Icons.** In a button they are its `icon:`, and where one stands beside words by hand, `Icon(.star, size: control.icon)`. For a picker, `import std.icons.{icons}` is a `List<IconData>` of all of them, with `icon.name`.

**Markdown.** `Markdown(text)` shows CommonMark with GitHub's tables, boxes and notes such as `> [!TIP]`, and takes text from strangers and text that is still arriving. In a bubble with a color it needs `color: color.on_accent`, in a wide window a `max_width` of about 680px. `link: to => …` says where links lead. For the text of a stranger, `pictures: .own` loads no picture from another place. `show:` puts components into the text: `::forecast{city="Lima"}` in a line of its own is a tag.

```mosaic
import std.markdown
import std.markdown.{Block, Markdown}
import std.ui.{Badge}

component Answer {
  property text: string
  Markdown(text, font: font.small, show: tags)
}

func tags(block: Block, usual: View) -> View = match block {
  case tag("forecast", values, _) => Badge("Sunny in ${values["city"] ?? "town"}")
  case _ => markdown.notes(block, usual)
}
```

`markdown.parse`, `markdown.summary` and `markdown.parts` give the blocks, a short plain text, and the parts under each heading.

**Toolbars.** `Segments`, `Tabs`, buttons, and with `hide_label: true` also `Select`, `NumberField`, `DateField` and `TimeField` are as wide as their words. A `SearchField` takes the room that is left, so no `Spacer()` stands beside it.

**Slots.** An argument of type `View` takes one view, `Page(title: "Team", actions: Button(on click => invite()) { "Invite" }) { … }`, or several in a `Row(gap: space.sm) { … }`. For more than a few lines, write a `func details() -> View { … }`: in there, several views and an `if` are fine.

**Lists.** A `RowList` shows many of the same, and with `on select(item)` one of them can be pressed; without a handler, rows don't answer. One that can be pressed or chosen needs a `label` that says what is in it. A row of your own brings its padding: `Row(pad_x: space.lg, pad_y: space.row) { … }`. A person outside of a list is `Row(gap: space.md) { Avatar(…); Column { … } }`, because a `ListRow` is indented. `RowList` makes all rows at once, so show pages for more than a thousand. A `Table` with more than 200 rows (and no `lazy: false`, which is for a smaller page where there are always few) makes only those near the visible part of the page or of the `Scroll` around it, and its head stays in sight. So keep what must survive scrolling outside of its cells, and for a table that scrolls alone write `Scroll(height: 400px) { Table(…) }`.

**Keys of a table.** A `Table` is one stop for Tab, whatever is in its cells, so give it no `focus_group` and its buttons no `tab_index`. The arrow keys go through rows and cells, Enter or F2 goes to the first control in a cell, and Escape comes back to the cell. In a `RowList` and a `TileList`, Enter presses the row, F2 goes to what is in it, and Escape back. In a test, `view.find(.button, "Edit Ana").focus()` goes straight to one.

**Choosing several.** The set holds keys, and the list draws the boxes. Shift and a press, Shift and the arrow keys, Control+A and Escape are there without another line.

```mosaic
import std.ui.{Button, ListRow, RowList, SearchField, SelectionBar}

struct Letter { id: string, from: string, subject: string }

component Inbox {
  property letters: List<Letter>
  event archive(letters: List<Letter>)
  event open(letter: Letter)
  state picked: Set<string> = []
  state query = ""
  // Not from `picked` alone: it may still have keys of letters that are gone.
  computed some = letters.filter(l => picked.contains(l.id))

  Column(gap: space.md) {
    if some.is_empty {
      SearchField(value: bind query)
    } else {
      SelectionBar(chosen: bind picked, all: letters.map(l => l.id)) {
        Button(icon: .archive, on click => archive(some)) { "Archive" }
      }
    }
    RowList(
      label: "Letters",
      items: letters,
      key: l => l.id,
      name: l => l.subject,
      row: l => ListRow(title: l.from, text: l.subject),
      chosen: bind picked,
      on select(l) => open(l),
    )
  }
}
```

With `on select`, a press on a row opens it and the box chooses it. Without it, both choose. A tile has its box over its upper corner, so it begins with a picture or an icon and not with words. `examples/mail` has the whole of it, with "Undo".
