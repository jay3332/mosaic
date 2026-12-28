# A direction for a single view
Status: ready
Updated: 2026-12-25 16:04 UTC
Paths: this report; `crates/mosaic_layout`, `crates/mosaic_scene`, one pass in `crates/mosaic_ir`; the property in `crates/mosaic_abi` and `std/ui/views.mos`; what the generators and the prover need for it; chapters 10 to 13 and 16, `language.md` and `css-mapping.md`

On [the fourth machine](machine-4.md). It began at `local/texts`. The board gave it to `texts` after a question of `pages`: `direction` on any view, for a page or a quotation in another language. Everything inside reads it as `direction`.

## Done

`direction: .right_to_left` is a universal argument, as `theme` is: on every view and on every call of a component. The nearest one counts, `none` changes nothing, and a rule or a template can't set it, because what code reads has to be known where a view is written.

- **What code reads** is one pass in `mosaic_ir` (`direction.rs`) after `mono`. The value goes into a `let` for the code of the same component and into a context for the components inside. So the interpreter, both generators and the prover needed nothing new for it, and layers, slots and components at any depth get the right one.
- **Layout and scene** ask each node which way it runs. Its padding, border, corners, scrolling, bars, icons, motions, pointers and arrow keys go by its own direction, its place by that of its parent, and a layer by that of the view that it is in.
- **Pages** get `dir` on the element. A few rules find out again on which side lines begin, because `text-align` is inherited as a side. Keys, pointers, scrolling, layers and a `layout` ask the nearest `dir`.
- **The prover** measures every edge from where the component begins, so it turns around what is in a part that runs against it. `fits` finds the padding on the right side too.
- **`Code`**: a block of code runs from left to right on every page, and so does a line of it that begins with a letter from the right.
- **The specification**: *The direction of a part* in chapter 10, and what changed in 11, 12, 13 and 16.

A program in which everything runs from left to right has none of it: the optimizer takes out a `direction` that says so.

### Mistakes that came up, corrected here

Each has a commit of its own and a test. They are in the shared branch today.

| Where | What was wrong |
| --- | --- |
| Pages | `text_align` from a token of a theme that says `.end` stayed on the right in a page from right to left, when nothing else in the program said `.end` |
| Tests of the checker | `nothing_makes_it_fail` compared a check with all of the library to one without. A translation that only a test of the library has a text for is of use in one of them and not in the other |
| Pages | A program with a `layout`, and nothing else that needs the first turn, went round forever: "too many changes" |
| Pages | `on increment` and `on decrement` never ran from arrow keys |
| Pages | Places of a pointer in views that are rotated or scaled were wrong: the part of the runtime for them was never turned on |
| Pages | Layers, `on appear`, sizes and shared views in a `provide` that is inside of one that changes had no owner yet, and stopped the page |
| Pages | Layers were in the wrong place wherever a page runs from right to left |
| Small DOM for tests in Node | Every page was laid out from left to right, also those in Arabic |
| Prover | It ended with a panic at functions of the engine without parameters, such as those that a `PhotoViewer` uses |
| Solver | Nothing limited its table. For `MonthView`, `DateField` and `Calendar` it grew past 12 GB until the system killed the process. **This is why the job "Prover on the library and the examples" has never come to its end.** It gives up now at 256 MB with "it takes too long to decide", and the whole test runs in 2 min 26 s here |

### What it costs

Pages of the examples, all scripts, styles and HTML together, against the shared branch at `ab4539ea9`:

| | Before | Now | With gzip |
| --- | --- | --- | --- |
| `hello.mos` | 1,297 | 1,297 | +0 |
| `counter.mos` | 13,228 | 13,256 | +11 |
| `todo.mos` | 64,199 | 64,238 | +24 |
| `settings.mos` | 90,523 | 90,956 | +215 |
| `apps/notes` | 125,489 | 125,891 | +200 |
| `apps/chat` | 88,480 | 88,372 | −26 |
| `ports/conduit` | 224,593 | 224,964 | +197 |

None of these has a `direction`. The 200 bytes are the correction for pointers in scaled views, for programs that scale or rotate something and look at pointers. The dialogs of the library do both. Steps by arrow keys are another 30, for programs with something like a `Slider`.

## How it was tested

On the fourth machine (4 cores, 15 GB), with nothing else running except builds of my own.

- **2,100 random trees of parts** with a direction of their own at random: the prover measures what the layout places. Without the turning around, 302 of them differ.
- **15 statements** about edges in turned parts, some right and some wrong, which the prover must prove or refute (`crates/mosaic_prove/tests/direction.rs`).
- **The same tests in the interpreter, in Chromium, in Node and as a native program**: `crates/mosaic_interp/tests/library/direction.mos`, nine tests for what is read, places, layers, pointers, keys, scrolling and `Code`. `both_ways.mos` compares every box in Chromium with the interpreter.
- **All tests** of `mosaic_ir`, `mosaic_layout`, `mosaic_solver`, `mosaic_scene`, `mosaic_check`, `mosaic_interp`, `mosaic_js` (with a browser), `mosaic_c`, `mosaic_rt`, `mosaic_prove`, `mosaic_tools`, `mosaic_preview`, `mosaic_tui`, `mosaic_cli`, `mosaic_bind`, `mosaic_mcp` and `mosaic_lsp`. Red are the same ones as in `Whole` on the shared branch at `dd9724077`, which is taken in: `golden` (three cases), `certain` and `components_with_two_ways_to_the_next` of the checker, two of `mosaic_tools`, two of the prover, `contents_of_a_slot_dont_look_for_each_other`, and `gallery::rows`. `mosaic_c`, `mosaic_rt`, `mosaic_tools`, `mosaic_preview`, `mosaic_tui` and `mosaic_cli` ran on GitHub (`Try`, Ubuntu).
- `make check` of the specification, `cargo fmt --all --check`, and clippy without anything new in what I changed.

Not tested: Firefox, Safari and phones. That is [`browsers`](../board.md), which I begin now.

## Questions

None.

## For others

- **The eighth machine, `attack-11`**: 11.23, 11.24 and 11.28 waited for this. `mosaic_scene` and `mosaic_layout` ask `is_rtl` of a node, never of the whole page. A place inside of a view goes by the direction of the view, the place of the view itself by that of its parent.
- **Whoever has the prover**: `everything_in_the_library_fits` and `examples_do_what_they_say` come to their end now, in 2 min 26 s here, and are red with a list. 146 of the 257 components of the library aren't known, so the list of what is allowed to be unknown is old. `MonthView`, `DateField` and `Calendar` have 19,600 unknowns, five times as many as any other component, and take 22 s each until they give up. A calendar whose weeks are proved one at a time would be the way out.
- **`Look.rtl` in `mosaic_preview`** is an `Option<bool>`: `None` leaves it to the language.
- **Not corrected: a child of a `layout` that has a width in px** counts as 0 wide on pages when the `layout` hugs its content, because `childOf` in `runtime/src/arrange.js` measures with `width: max-content` and so writes over the own width. Chapter 11 says that it counts with its own width. It is corrected in [`browsers`](browsers.md), because Firefox and Safari show it in every `Pagination`.
- **`MOSAIC_CC=gcc`**: `several_can_build_the_same_at_once` ends with an internal error of GCC 13 in its LTO, and `says_what_it_leaves_out` can't link for ARM. Both pass with Clang, and both do the same on the shared branch.
