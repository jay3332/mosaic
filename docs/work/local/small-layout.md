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

- **The strip of a `Carousel` has a name**: the `label` that the program gives anyway. On pages the strip is a stop for Tab when its slides take no focus, and `mosaic audit` reported it, at a place where the program couldn't do anything about it. The region around it has the same name, so a screen reader can say it twice.

## What to know

- A page leaves holding on to the browser, so it has no code of it. Safari does it from version 27 on; before that, what is read still jumps there.
- Browsers and the scene differ in three cases. A browser doesn't hold on when a length of a view around the held one changes at the same time, such as its padding. It may follow an entry that is sorted, and the scene doesn't. In a `Scroll` with a lazy column, a page holds on only when the entries change, not when something above the list grows; the scene does both.
- Where several views fill a `Scroll` and one has a least size, that one gets its content and a share of the rest. So they aren't equal any more.
- In a `Scroll` with `axis: .both`, only the height is held.

## How it was tested

Tool 52713694780 (b1a00f3a6) compiled everything but the last two code commits. With its command, on Linux:

- `holds.mos` passes and fails with the command before it. `scroll_places`, `scrolls`, `page_scroll` and `lazy` pass. `style.gap` is said for a `Row` and a `Column`. The 10 programs of the chapter about layout are right.
- `sizes.mos`: the new tests for shares, for what overlaps and for `min_height` pass. The last of the new ones, about lines that break in a sideways `Scroll`, found a mistake of this build: `min_width` made a view as wide as its longest text there (587px in place of 300px), so a `Table` with a `least_width` would have been too wide. 28e1b0f88 takes that part back, so the code for widths is as before the branch. **That commit wasn't compiled.**
- `mosaic audit` with a page that has a `Carousel` of cards: 4.1.2 was reported. With a copy of the `Carousel` as it is now, nothing is. The tests in `panes.mos` pass with the change.
- `mosaic audit` of the site, its previews, and the examples with a `Table` or something that scrolls sideways (`jetsnack`, `sqlime`, `compass`, `glow`, `piano_roll`, `seven_guis`, `uptime`, `board`, `sheet`, `dashboard`) says nothing about names of stops, so none of them needed a change. The previews are components without an `app`, where this isn't looked for. The other findings of `glow` (21), `seven_guis` (1), `uptime` (1) and the previews (4) have other reasons.
- No bytes: `counter` and `todo` have the same HTML and styles, to the byte, as with the command before. This branch doesn't change the runtime. The script of `todo` is 133 bytes larger, uncompressed, from other branches. Only a view that fills a `Scroll` and has a `min_height` gets two more declarations.

Not run: the tests of the crates (`mosaic_scene`, `mosaic_layout`, `mosaic_check`, `mosaic_prove`, `mosaic_js`, `mosaic_tools`), and so everything on pages, where `holds.mos` and `sizes.mos` ask a browser for the same places.

## Questions

None.

## For others

- `sizes.mos`, "a text without letters is as high as one line", fails in the interpreter on one machine without the usual fonts: a `large_part` without letters is 24px high there and 41px with a word. Not touched here.
