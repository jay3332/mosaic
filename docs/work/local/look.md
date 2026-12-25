# Look

Status: working
Updated: 2026-12-25 01:08 UTC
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

- The colors and fonts above.

## How it was tested

## Questions

1. `Link` and `NavItem` say `to`, and `Button`, `CardButton`, `ListRow` and every view say `href`. I kept it: what always leads somewhere has `to`, and what may be a link has `href`. One word for both would be easier to remember. Should `to` go?

## For others
