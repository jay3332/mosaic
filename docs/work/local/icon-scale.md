# Icons and marks grow with the text

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: std/ui, crates/mosaic_tools/src/stage/tests.rs

On top of `local/both-next`. It answers the first point under *The library* in `examples-audit.md`.

## Done

Larger text multiplies the tokens `font.*` and `control.*`, and nothing that is written in px. An icon in a usual `Button` grew because it is `control.icon` large. All others are a part of `control.icon` now, such as `control.icon * 9 / 8` for 18px, or of the line of their font. There is no second way, and the specification says nothing about larger text.

| File | What grows now |
| --- | --- |
| `buttons` | Icons of `IconButton` in its three sizes, and of small and large `Button` and `MenuButton` |
| `basics` | `Avatar` with its letters, if nobody gives it a `diameter`. The icons of `Badge`, `Callout` and `EmptyState`, `Dot`, `Spinner`, the least width of `Keys` and `Badge`, and the lines of a `Skeleton` |
| `fields` | The box and the check of a `Checkbox`, the circle and the dot of a `RadioGroup`, the way of a `Switch`, the icon of an error, the rows and the edge of a `TextArea`, the places of a `CodeField` |
| `lists` | The marks of a `Timeline`, the arrow in the head of a `Table`, the arrows and the levels of a `Tree`, the corner of a tile in a `TileList` where a press chooses it |
| `panes` | The stars of a `Rating`, the checks of `Steps`, the dots between the numbers of a `Pagination`, the icon of a `DropZone` |
| `pickers`, `dates`, `navigation`, `overlays`, `markdown_look` | The cross of a chip, the check on a color, the arrow and the dots of a `Calendar`, the arrows of `Breadcrumbs`, the icon of a `MenuButton` without words, the box of a task in a text |
| `charts` | The marks in a legend, and the room for the numbers and the names beside a `Chart` |

Not only icons were wrong at 200 %:

- The box of a `Checkbox` was 36px wide and 18px high, and stood above the middle of its line.
- The dot of a chosen `RadioGroup` nearly filled its circle.
- A `TextArea` with three rows showed one and a half, and its first line was lower than in a `TextField`.
- The names below a `Chart` touched its lowest line, and the lowest number stuck out by 14px.

### `Calendar` in little room

At 200 % a `Calendar` is 532px wide, so three days of each week were cut off on a phone, and also in the panel of a `DateField` and a `DateRangeField`, which is 400px wide at most. Now it is never wider than its place (`max_width: 100%`):

- The days get narrower, down to 24px, and keep their height. Below 168px it sticks out.
- The arrows go below the month if there is no room beside it, so its name is whole.
- Three years stand in a line and not four, which would be cut off to "20…". The arrow keys go by the same lines.
- With 280px or more at the usual size nothing changes.
- **It needs `local/size-limits`**, which is in `local/four-together`. Before it, `max_width: 100%` does nothing, and the new test in `dates.mos` fails.

There are no numbers of weeks in the library.

### Fixed on purpose

- Hairlines and edges: `Divider`, borders, the line under `Tabs`, those in a `Tree`, `Timeline` and `SplitPane`, and the bars of `Progress`, `Steps` and `Slider` (2 to 6px). They have no words to fit to.
- An `Avatar` with a `diameter` in px, as an `Icon` with a `size` in px. Whoever writes px has made room for that. The documentation of `diameter` names `control.icon`.
- Pictures: the small photos of a `PhotoViewer`, the ring of a `Donut`, lines and dots in a chart, `plot_height`.
- The most and the least width of what holds words (`Tooltip`, `Callout`, `Dialog`, `SidebarLayout`, where a long word may break). They limit the room and don't belong to a line of text.
- Ways of a finger (`PullToRefresh`, closing a photo), small shifts of 1 to 4px, and the invisible font of a `CodeField`, which has a size for phones.

## How it was tested

- **At the usual size nothing changes.** All files of `std/ui` but `views`, `theme` and the Markdown ones were copied into one module, once as before and once as now. Thirteen pages with nearly every component were drawn with both. The PNG files are the same byte for byte at 960px, at 320px, with the theme of the terminal, and dark from right to left at two pixels for each px.
- **At 200 %** the same pages were drawn at 960 and at 320px and looked at. `render` finds nothing new there, and the number below a `Chart` doesn't stick out any more.
- The 189 tests of the copied files pass at the usual size.
- `mosaic audit` on those files, before and after: the number below a `Chart` is gone from the list, and nothing is new. At 200 % it can't try one more test, "a press opens a tile, and one on its box chooses it": its tiles are 100px, and the larger `Checkbox` in the corner reaches their middle, where the test presses. That is right for tiles of a size in px.
- **`Calendar`:** no command that was built knows `max_width: 100%`, so a copy with the length that it stands for was tried: 100 and 200 % at 320px, open in both fields, dark from right to left in German, and 168 and 208px wide. With 280px and more, the pictures before and after are the same byte for byte: alone at 322, 400 and 960px, at 200 % in 700px, with the theme of the terminal, dark from right to left, and open in both fields. The model of chapter 11 on `local/four-together` says that 100% is 278px in the panel of a window of 320px. The 190 tests of the copied files pass, the new one too.
- `icons_and_marks_grow_with_the_text` in `mosaic_tools` compares each icon of 18 components at 100 and 200 %.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

None.

## For others

- **`local/newcomer-2`** has the same lines in `buttons.mos`, letter for letter. It also makes the thumb of a `Slider` and the width of a `NumberField` grow, so they are not touched here. Until it is in, the thumb is 36px wide and 18px high at 200 %. Its `Donut` counts 8px for the mark in its list, which is `control.icon / 2` here. A trial merge has no conflict.
- **`local/shortcuts`** changes `buttons.mos`, `dates.mos`, `overlays.mos` and `pickers.mos`. In `buttons.mos` both change `IconButton`: `icon`, `label` and `Tooltip` there, and here only `icon_size`, two properties below. A trial merge has no conflict in `std/ui`.
- A `CodeField` with letters and six places is too narrow at 200 % and 320px for a wide letter such as W, which reaches into the next place. That was so before. Digits fit.
