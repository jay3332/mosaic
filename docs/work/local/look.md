# Look

Status: working
Updated: 2026-12-25 00:16 UTC
Paths: `std/ui`, the looks of `examples`, what `skills/` says about design, `KNOWN` in `crates/mosaic_interp/tests/components/main.rs`, and one line of tokens in `docs/guide/08-look.md`

Every component of the library is looked at in every state, corrected, and looked at again. Then screens are written from the skills alone, to see what comes out without effort.

## Changes of interfaces

What a program can write differently after this. Everything old stays right, unless it says so here.

### In the theme, done

- `color.fill`: a quiet ground that shows on every surface, for marks, tracks and wells. `surface_sunken` was used for them, and it can't be seen on itself or on a card in the dark.
- `color.text_success` and `color.text_warning`, beside `text_danger`.
- `font.subheading`, 16px, for `Heading(level: 3)`, which was smaller than the text below it. `font.heading` is 20px, it was 18px.
- `shadow.focus` and `color.focus_edge`: the ring of the focus, drawn inside, for rows and tabs whose ring would be cut off.
- `accent_strong` and `danger_strong` are darker than `accent` and `danger` in the dark too. They were lighter, and then the text on them turned black under the pointer.
- `warning` is darker on light surfaces (3.1:1 on white, it was 1.8:1), `success` is lighter on dark ones, `line_strong` is a little softer in both and still has 3:1.
- `data_2` to `data_6` are a fixed ring of six colors that starts after the one closest to the accent. For any accent, two neighbors stay apart for people with every kind of color blindness: the least distance was 1 and is 8.6 (OKLab, times 100; 8 is the usual goal).

### In the components, being built

- `ListBox(label:, items:, name:, value: bind chosen)`: a list to choose one thing from, with the keys that people know from their system (ports 39). `Select`, `Combobox` and `CommandPalette` use it.
- `row: (T) -> View` for `Select`, `RadioGroup` and `ListBox`: a view for each choice, with `name` still there for the keyboard and for screen readers (ports 48).
- `Section(level: 3)`, 2 without it (ports 57).
- `hide_label: bool = false` for controls with a `label`, for where the name can already be seen, such as in a `ListRow` or a table. It is still said to screen readers (site 11).
- `Button(to: "/pricing")`: a link that looks like a button. Every first page of a product has one.
- A `Dialog` without `actions` has a cross to close it (site 3).
- `Page` has a place for the way back (site 23).

## Done

- The colors and fonts above.

## How it was tested

## Questions

## For others
