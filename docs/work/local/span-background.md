# A background for a part of a text

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `crates/mosaic_scene/src/{paint,restyle}.rs`, `crates/mosaic_scene/src/cells/mod.rs`, `crates/mosaic_text/src/paragraph/runs.rs`, `crates/mosaic_js/src/css/look.rs`, `crates/mosaic_check/src/body/view/text.rs`, chapter 12

`Span("lighthouse", background: color.selection, radius: 2px)`: search hits, marked words, code in a sentence. The first half of number 18 in [additions.md](../../design/additions.md#what-is-still-missing).

## Done

- `Span` takes `background` and `radius` in windows, in terminals and on pages. It changes neither lines nor widths.
- On each line it goes from the first letter to the last one, without the space that hangs past the end, and from the ascent to the descent of its font. So it is as high as in a browser. Each piece has its own corners and its own gradient, on pages with `box-decoration-break: clone`.
- Selected text is painted above it, and the letters above both. The colors are those of any `background`: gradients, pictures, `hovered`, themes.
- An effect with `pixel` sees them on pages too, on each line for itself.
- `mosaic audit` measures contrast on pixels, so it counts what is behind a part.

## How it was tested

- Pictures in windows with two lines and two colors (`marks_behind_letters`), cells in terminals, and `looks/marks.mos`: the same pixels in Chromium as in the interpreter, for two lines, a gradient, corners, another font and `raise`.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

None.

## For others

- **The prover** compares the color of a `Text` with what is behind it, and says nothing about `Span`s: neither their `color`, which was so before, nor their `background`.
