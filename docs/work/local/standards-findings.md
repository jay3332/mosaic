# The ten findings about standards

Status: working, only runs of `mosaic_fuzz` and `mosaic_c` are missing
Updated: 2026-12-28 10:58 UTC
Paths: crates/mosaic_js, crates/mosaic_check, crates/mosaic_interp/src/testing, crates/mosaic_scene/src/access, crates/mosaic_prove/src/spec/meaning.rs, crates/mosaic_fuzz/src/mistake, crates/mosaic_cli, crates/mosaic_tools/src/docs, std/ui/lists.mos, std/ui/navigation.mos, std/core/style.mos, examples/mail, examples/todo.mos, site/previews, skills, spec, docs

The findings are the table in section 1 of [standards.md](../../design/standards.md), in its order.

## Done

1. **Controls inside of an option.** A `RowList` or `TileList` whose rows can be pressed or chosen is a `.table` of `.table_row`s with a `.cell` in each. On the web it is a `grid`, in which the arrow keys belong to the program. A row that can be pressed and has no label is called by the texts in it, in tests, natively and on the web.
2. **Lists without a name.** `access.no_label` asks for a `label` on a list that can be used, also through components. The mail example, the previews, the galleries and the skills have one now.
3. **Another name than what is written.** New warning `access.other_name`. A `NavItem` with a `count` is called by both, as in "Inbox 3".
4. **Only by dragging.** New warning `access.only_drag`.
5. **Contrast.** `color.low_contrast` asks for 4.5, and for 3 only where the font is large or can't be known.
6. **Levels of headings.** `Heading("a", level: 3)` is an `<h3>`. A level that only the running program knows is `aria-level`.
7. **Links.** A view that is a link or a button, depending on the program, is an `<a>`, unless something in it can be used.
8. **The main part.** A page has one: what has `role: .main`, or else the outermost view, or what stands beside the bars.
9. **What a page is about.** `description` of `page(…)` is in the HTML of each place.
10. **No icon.** Without an `icon` the page says so, and browsers don't ask for `/favicon.ico`.

## How it was tested

Newest code commit: 43c5d3745. Runs of *Try*:

| Run | Crates | Commit | Result |
| --- | --- | --- | --- |
| 52268207925 | `mosaic_js mosaic_check mosaic_cli` | 43c5d3745 | Only known tests fail: `edges`, `parts`, `states_look_as_if_written_down`, `what_nobody_uses_may_be_impossible`. Format and Clippy pass |
| 52251858485 | those, and `mosaic_interp mosaic_scene mosaic_prove mosaic_tools` | 1ef4b7f6d | In the last four only known tests fail, three of the prover and `every_function_of_the_library_is_known`. Four tests of the first three failed and were corrected after it |
| 52257800380 | `mosaic_js mosaic_check mosaic_cli mosaic_c mosaic_fuzz` | 43c5d3745 | Stopped after 60 minutes, without a log |
| 52272259665 | `mosaic_fuzz` | 43c5d3745 | GitHub lost the machine after 51 minutes, without a log |

Not tested: `mosaic_c`, which has the changed lists of the library in its programs; `mosaic_fuzz`, whose tables have three new mistakes, for `access.no_label`, `access.other_name` and `access.only_drag`; and a real screen reader.

## Questions

1. Tests that looked for `.option` in a `RowList` have to look for `.table_row`. All rows that can be pressed are rows of a table, also where nothing in them can be used, so that a button more doesn't change what the list is. Right?
2. A list that can be used and has no label is an error, as it is for controls. A warning would be milder for programs that exist.
3. A key counts as another way to do what dragging does. WCAG 2.5.7 asks for one with the pointer.
4. `access.other_name` warns only if none of the texts is in the label. "Save it" with the label "Save" stays without a word.
5. If two things stand beside a bar, the page gets no main part, because only the program knows which one it is. A warning could say so.

## For others

- A page with a `RowList` that can be pressed has no first screen in its HTML. `mosaic build` says that it "needs .", without saying what. It was so before.
- Without an `app`, a file has no theme, so the size of `font.body` isn't known there and `access.contrast` asks for 3.
