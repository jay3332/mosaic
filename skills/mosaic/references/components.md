# Which component to use

`mosaic docs <name>` shows properties, events and an example. All of these follow the theme, work with keyboard and assistive technology, and look right in light, dark and in a terminal. Prefer them to your own from `Box`.

| Need | Use | Not |
|---|---|---|
| The one main action | `Button(use Primary)` | Two of them side by side |
| Other actions | `Button`, `Button(use Quiet)`, `IconButton(icon: .pencil, label: "Edit")` | A clickable `Text` |
| Destroying something | `Button(use Danger)` in a `Dialog`, or do it and offer "Undo" in a toast | A dialog for everything |
| Going somewhere | `Link`, `NavItem`, `Breadcrumbs`, `Button(href: "/pricing")`, `ListRow(href: …)`, `CardButton(href: …)` | `Button` with a `router.push` |
| Parts of one page, pages of one list | `Tabs`, `Pagination` | |
| A whole card that can be pressed | `CardButton` | |
| Short text | `TextField`, `SearchField`, `NumberField` | `TextInput`, which has no look |
| Long text | `TextArea` | |
| Yes or no in a form | `Checkbox` | |
| A setting that acts at once | `Switch` | A switch that needs "Save" |
| One of 2 to 5 short choices | `Segments`, or `RadioGroup` when they need explaining: `row:` shows a view for each | `Select` |
| One of up to about 15, one of many | `Select`, `Combobox` | `Select` with 200 entries |
| One of many, always in sight, beside its details | `ListBox` | |
| A date, a time of day | `DateField`, `Calendar`, `TimeField` | Number fields |
| An amount where the exact number doesn't matter | `Slider`, for an `int`, a `float` or a `px` | |
| Several actions behind one button | `MenuButton(icon: .ellipsis, label: "More", hide_label: true)` with `MenuItem`s; `shows:` for something else than the label | |
| Something needs an answer first | `Dialog` | |
| A longer side task or details | `Sheet` | A dialog that scrolls |
| Something attached to a control | `Popover` | |
| The name of an icon button | `Tooltip` inside it | Important information in it |
| It worked | `toasts.show("Saved", tone: .success)`, with one `Toasts()` in the app | A dialog |
| Something on this page needs attention | `Callout(tone: .warning)` | |
| Loading, first time | `Skeleton(rows: 4)` | A spinner in an empty page |
| Loading after a press | `Button(busy: saving)` | |
| Nothing there yet | `EmptyState` with the action that changes it | An empty area |
| It failed | `ErrorNote(message: …, on retry => …)` | "Something went wrong" |
| Things with a title and a line of text | `RowList` with `ListRow`, and `selectable` if one can be chosen | A `Table` |
| Settings, or other rows written one by one | `RowGroup` with `ListRow` | A `Card` with `Divider`s |
| Things with the same facts to compare | `Table` | Cards |
| One number that matters | `Stat` | A chart |
| Change over time, comparison | `Chart`, `Sparkline` | `Donut` for more than 5 parts |
| State of a thing | `Badge(tone: .success)`, `Dot` | Color alone |
| A frame around related things | `Card` | Cards in cards |
| The page itself | `SidebarLayout`, `Page` with `actions` and `back`, `Section` and `Section(level: 3)` in it | |

**Also there:** `Avatar`, `CommandPalette`, `Disclosure` for more on demand, `DropZone` for files from outside, with its own button, `Rating` for stars, `SplitPane` for two parts side by side, not on a phone, `Steps`, `Tree` for folders.

**Names of controls.** Every control has a `label`. Where the name can be read already, `hide_label: true` keeps it for those who listen:

```mosaic
state sounds = true
state weeks = 2

RowGroup {
  ListRow(title: "Sounds", text: "When a message comes") {
    Switch(label: "Sounds", hide_label: true, value: bind sounds)
  }
  ListRow(title: "Weeks to keep") { NumberField(label: "Weeks to keep", hide_label: true, value: bind weeks, low: 1) }
  ListRow(title: "Language", href: "/language") { "English" }
}
```

**Forms.** A button straight in a `Column`, `Section` or `Card` is as wide as it. For one of its own width, put it into a `Row`. Fields next to each other need `Row(align: .start)`, or one with an error moves the others. What may stay empty says so in its label: "Company (optional)".

**Toolbars.** `Segments`, `Tabs` and buttons are as wide as their words. A `Spacer()` pushes what follows to the end.

**Icons.** `Icon(.trash)`. `mosaic icons delete` finds them by meaning.

**Tones.** `.neutral .accent .success .warning .danger`, for `Badge`, `Callout`, `Dot`, `toasts` and others.

**Slots.** Properties of type `View` take one view, `Page(title: "Team", actions: Button(on click => invite()) { "Invite" }) { … }`, or several in a `Row`.
