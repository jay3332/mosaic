# Limits of a size that aren't lengths

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: crates/mosaic_layout, crates/mosaic_scene/src/{look,restyle}.rs, crates/mosaic_js/src/css, spec/model, spec/src/chapters/11-layout.typ, docs/design/css-mapping.md

`max_width: 100%`, `min_width: 50%`, `min_width: .hug` and the same for heights were accepted since 25 December and did nothing, in every target.

## Done

- `mosaic_layout::Limit` is a length, a part, or as large as the content, in 4 bytes: a style is still 128 bytes large. The rules are those of chapter 11, which says now what `.hug` is exactly: what `fit-content` is in CSS.
- The scene gives the layout what isn't a length. It doesn't matter which of the two properties of a limit comes first.
- Pages use percentages and `fit-content` of CSS.
- The model of chapter 11 (`spec/model/layout.py`) knows them. *Try* compares it with `mosaic_layout` on 18,000 random trees whenever that crate is tested; before, somebody had to start that by hand.

## How it was tested

- Random trees with such limits: after changes against a new layout (`incremental.rs`), against the model, and in Chromium (`mosaic_js`, `css`).
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

- Should `Button`, `Badge` and `Switch` have `min_width: .hug` from the start (L 13 of `additions.md`)? A button would never break because of a long sentence beside it. A `max_width` of the program would lose against it, as a minimum always wins.

## For others

- **The prover** knows such limits of widths (`local/prove-limits`). For heights, and for `.hug` of a `Layer`, any size is still possible there.
- **Left out on pages:** a view that fills a `Box` in which others say how wide it is, with `max_width: .hug`, is as wide as the box.
