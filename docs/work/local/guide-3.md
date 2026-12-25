# Descriptions of all arguments of views, and one more example

Status: working
Updated: 2026-12-25 01:30 UTC
Paths: `std/ui/views.mos` (only descriptions), `docs/guide/`, `crates/mosaic_tools/src/docs`

On [the third machine](machine-3.md).

## Done

**`std/ui/views.mos`**

- All 125 arguments and 24 events of the 13 primitive views have a description. Before, 29 had one, of which 23 say more now, and one was imprecise: the `gap` of a `Layer` is the space to its anchor, or to the edges that the anchor names, and never between its children. On average it is 111 characters, the longest has 287.
- Nothing but lines with `///` is different in this file.
- They follow `language.md` and chapters 9 to 14. What can be measured was tried as well, with the real library and the layout engine. That found a mistake in a draft: a height in `%` counts as the content's only in some of the containers whose height follows from their content.
- What will change soon isn't described as if it would stay: `clip` in a row that is too narrow (58), the order of layers (22), and `focus_ring` that can't be seen (72). Whoever builds these also has to look at the descriptions of `clip`, `z`, `focus_ring`, `max_lines` (93) and `href` (102).

**`mosaic docs`**

- The pages about `pad, gap` and `align, justify` are gone. Their names lead to the arguments.
- What a container, a `Text` or an `Image` takes is found by its name, as before what every view takes. If several have it, the first is shown in full and the others with a line each, so one sees how they differ: `mosaic docs gap`. For `align`, `justify` or `overflow`, the values come right after it.
- `mosaic docs View` shows the first sentence for each argument and says how to get the rest. With everything it would have 237 lines, now it has 151.
- `View` itself isn't found any more by words that are only in the description of one argument. Without this, "center a view", "open a link" and "tree view" led to `View` and to nothing else.

The table of names from elsewhere still has 167 rows, and all lead to the right place. Ten rows changed:

| Name | Was | Is |
| --- | --- | --- |
| `Padding`, `Modifier.padding`, `padding`, `margin` | `pad` | `View.pad` |
| `gap` | `pad` | `Row.gap` |
| `SizedBox` | `View.width`, `pad` | `View.width`, `Row.gap` |
| `Center` | `align` | `Box.align` |
| `align-items` | `align` | `Row.align` |
| `justify-content` | `align` | `Row.justify` |
| `overflow` | `Scroll`, `Overflow` | these two, `Text.overflow` and `View.clip`, all among the first four |

**The guide**

- Chapter 7, *One component decides* (141): a button that stands in the head or below, by two conditions with the same limit. With the layout engine, there is one button at 500, 736 and 760px, and none from 640 to 735px, so also none at 700px. With one component that decides, there is one at each of these widths. It is also in the table of what one sees and why.
- What [additions 17](../../design/additions.md#17-what-five-translated-programs-asked-for) and [18](../../design/additions.md#18-what-eight-more-programs-asked-for) say about things that work today:
  - Chapter 6, *Something for each*: a `computed` that is a map, for whoever misses a `computed` with a parameter (33).
  - Chapter 12: a list of places, each with its name, its title and the function that shows it, so that the three can't get apart (82).
  - Chapter 8: if a component has a property or a state called `selected` or `hovered`, `when` means that one (2).

**What waits.** I gave the checker a small program for each of some 60 things from the two sections. Nothing of what is new is accepted yet, because the shared branch has only the decisions so far:

- *The language* (17, 18): two parameters for a tuple (32), `{ … }` for every argument that is a `View` (68), `direction` (36), `private` (76), `#"…"#` (77), `?.` in front of a change (108), services that ask for values (109), other whole numbers as an index (111), `Point + Point` and `float2` (110), `atan2` and `asin` as a `deg` (120), patterns for lists (81), `provide color.accent` (26).
- *Views and input*: `inert` (24), `Drag.claimed` (34), `Key.base` (25), `on text` (38), corners of `Anchor` (50), `max_lines: none` (93), `href` without a `click` for `Button` and `NavItem` (94, 71), an `int` for `Slider` (49), an address with `javascript:` is still accepted (102).
- *The library*: `focus.back` (43), `clock.until` (42), `clock.utc_offset` in views (31), `rounded(to:)` (44), `base:` (54), `has(…, at:)` (46), `insert` and `remove` of several (55), `FileError.message` (47), `Motion.ease` and `curve` (51), `names:` (89), `Json` (92), `Instant.iso` (91), `Regex` (90), `image.pixels` (132), `ligatures` (135), `Path.parse` (99), `cells` (45), `trim_start` (139), `swap` and `overwrite:` (100), `float32` with `sqrt` (129), `router.back(to:)` (137), the result of `share.send` (138), `storage.changed` (97), `in_background` (107).
- *Rules at runtime* that the checker can't show: 19, 20, 22, 35, 58, 59, 65, 72, 78, 79, 95, 101, 103, 140, 142. The guide says nothing that contradicts them.

## How it was tested

The shared branch at `d3395840` is in it. The failures below are the same in a copy of the shared branch alone.

| | Result |
| --- | --- |
| `cargo fmt -p mosaic_tools --check`, `cargo clippy -p mosaic_tools --all-targets --no-deps -- -D warnings` | nothing to say |
| `cargo test -p mosaic_tools` | 102 pass, `every_template_is_right` fails: the checker doesn't know `Router` |
| `cargo test -p mosaic_cli` | 45 pass, `new_packages_have_no_problems` fails for the same reason |
| `cargo test -p mosaic_lsp --no-fail-fast` | `views_know_their_arguments` fails, about `on open` of a component in the test. The others pass |
| `cargo test -p mosaic_check --no-fail-fast` | `one_file_is_like_all_files` fails, about `std/core/services.mos`. The others pass |
| `cargo test -p mosaic_interp --features check --test library` | 5 pass, `text` fails: a type in the test itself. Compared by putting the old `views.mos` in place |
| `docs/guide/check.py`, `skills/check.py` | 77 programs in 25 chapters and 23 examples in 8 files, no problems |
| `mosaic fmt --check std/ui/views.mos`, `spec/properties.py --check`, `spec/build.py --check` | fine |
| `make -C spec check` | stops at `diagnostics.py`: appendix C is out of date, on the shared branch as well |

Two new tests: everything that primitive views take is described, and what containers take is found by its name. One old test expects something else: `infinite scroll lazy` finds `Column.lazy` and not `Column`, because `lazy` has words of its own now. Another lost a line, because no argument of a primitive view is without a description any more.

Searches with the command from before and the one from now, read by hand where they differ:

| | Asked | Another first result | Others among the first three |
| --- | --- | --- | --- |
| Ordinary searches | 79 | 11 | 13 |
| More of them | 48 | 5 | 3 |
| "… view" | 10 | 0 | 3 |
| Names of the library and the language | 341 | 4 | 54 |

The four names are `pad`, `gap`, `align` and `justify`. Most of the others are better, such as `rounded corners` (`View.radius` and not `look.roundness`) and `click outside` (`Layer.dismiss`). One is not: `hide on small screens` finds `View.hidden` first, which is only for screen readers. Before, it found `Button`, so it was wrong then, too.

**What nobody has tried:** how the descriptions look in an editor. What they say about events, the keyboard, screen readers and motion follows the chapters, and only sizes and places were measured.

## Questions

1. `mosaic docs View` shows only first sentences now, and `mosaic docs width` all about one. Is that right for agents, too? With `--json` they still get everything at once.
2. The chapters about layout and conditions were tried with a program of 50 lines, which shows the tree of a component at several widths with the real library. It isn't in the repository. Shall it go to the examples of `mosaic_interp`, until `mosaic tree` is there?

## For others

- **`spec/properties.py`** and **`spec/src/generated/properties.typ`** are changed, in commits of their own. Appendix B is made from the descriptions, so it had to be made again. The script took one description for arguments with the same name, type and default, and so gave a `Layer` the `gap` of a `Row`. Now each description has its own line. Its table `MEANING`, for arguments without a description, isn't used for anything any more.
- **`cursor`**: `.auto` is a hand over what can be clicked in the engine, and nothing special on the web. `language.md` doesn't say which one is right, so the description says neither.
- **`selection_color` and `placeholder_color`** that aren't set look different in the engine (a faint accent, half of the text's color) and on the web (what the system has, the text's color). Appendix B says `theme` and `color`.
- **Appendix C** is out of date on the shared branch: `python3 spec/diagnostics.py`.
- Still open from `guide-2`: `docs/design/tools.md`, line 29, `docs/design/language.md`, line 379, about what is inherited, and `Router` in the checker.
- **`local/guide-2` wasn't on the shared branch** when `local/guide-3` was made from it, only its report. So I have merged it into this branch, and both come in together.
