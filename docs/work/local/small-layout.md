# Small pieces of layout

Status: working
Updated:
Paths: `crates/mosaic_scene/src/{hold,lazy,frame}.rs`, `crates/mosaic_layout/src/{widths,heights}.rs`, `crates/mosaic_js/src/css/layout.rs`, `crates/mosaic_check/src/body/view/gap.rs`, `crates/mosaic_prove/src/boxes/flex.rs`, `docs/design/additions.md` (section 19), `docs/guide/07-layout.md`

Four things that newcomers and ports missed. Each is a commit of its own.

## Done

- **Weights** (L 12) were there: `fill: 2fr`. The guide, the documentation of `fill` and the skill say so now. Equal parts that all have room for their words are a `Grid(columns: 2, width: .hug)`, because views that fill take no part in how wide a `Row` is.
- **`gap` below 0** (44) stays without effect, and the checker warns: `style.gap`. Views overlap by standing in boxes that are smaller than they are. The guide has the faces as an example.
- **`min_height` in a `Scroll`** (60) can only make a view higher, never less high than its content. Sideways, `min_width` is what it was: lines break at that width, as in a `Table` with a `least_width`. Before, `min_height: 100%` on something that fills kept a long page as high as the window, and nobody could scroll to its end. `fill: true` alone is already "at least as high as the window", and the guide shows a footer with it.
- **Holding on** (9): when something above what is seen comes, goes or grows, a `Scroll` in the scene moves along, as browsers do. At its start it stays there, and with `stick_to_end` at its end.

## What to know

- A page leaves holding on to the browser, so it has no code of it. Safari does it from version 27 on; before that, what is read still jumps there.
- Browsers and the scene differ in three cases. A browser doesn't hold on when a length of a view around the held one changes at the same time, such as its padding. It may follow an entry that is sorted, and the scene doesn't. In a `Scroll` with a lazy column, a page holds on only when the entries change, not when something above the list grows; the scene does both.
- Where several views fill a `Scroll` and one has a least size, that one gets its content and a share of the rest. So they aren't equal any more.
- In a `Scroll` with `axis: .both`, only the height is held.

## How it was tested

## Questions

None.

## For others

- `sizes.mos`, "a text without letters is as high as one line", fails in the interpreter on one machine without the usual fonts: a `large_part` without letters is 24px high there and 41px with a word. Not touched here.
