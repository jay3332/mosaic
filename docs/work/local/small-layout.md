# Small pieces of layout

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated:
Paths: `crates/mosaic_scene/src/{hold,lazy,frame}.rs`, `crates/mosaic_layout/src/{widths,heights}.rs`, `crates/mosaic_js/src/css/layout.rs`, `crates/mosaic_check/src/body/view/gap.rs`, `crates/mosaic_prove/src/boxes/flex.rs`, `docs/design/additions.md` (section 19), `docs/guide/07-layout.md`

Four things that newcomers and ports missed. Each is a commit of its own.

## Done

- **Weights** (L 12) were there: `fill: 2fr`. The guide, the documentation of `fill` and the skill say so now. Equal parts that all have room for their words are a `Grid(columns: 2, width: .hug)`, because views that fill take no part in how wide a `Row` is.
- **`gap` below 0** (44) stays without effect, and the checker warns: `style.gap`. Views overlap by standing in boxes that are smaller than they are. The guide has the faces as an example.
- **`min_height` in a `Scroll`** (60) can only make a view higher, never less high than its content. Sideways, `min_width` is what it was: lines break at that width, as in a `Table` with a `least_width`. Before, `min_height: 100%` on something that fills kept a long page as high as the window, and nobody could scroll to its end. `fill: true` alone is already "at least as high as the window", and the guide shows a footer with it.
- **Holding on** (9): when something above what is seen comes, goes or grows, a `Scroll` in the scene moves along, as browsers do. At its start it stays there, and with `stick_to_end` at its end.

- **A `Carousel` says its name once**: the strip has the `label` and is the region, and the view around it has neither. Tab leads to the strip, or to a slide in it, and never to the view around, so the name is heard in both cases. "Back" and "Next" are now beside the region, not in it. On pages, a `Scroll` with a role and a name consists of two elements, of which the second got the same name again as a stop for Tab. Now it doesn't, with and without a script.
- **`mosaic audit` looks for sideways stops in components without an `app`**, too, such as previews and libraries.
- **An old test in `sizes.mos` was wrong**, "a text without letters is as high as one line". It also wanted a line with "a" and an empty part in a larger font to be as high as with a word in that part. Browsers and the scene agree that only a part with letters makes its line higher, and `css/finish.rs` has a rule for it. This is a test of its own now.

## What to know

- A page leaves holding on to the browser, so it has no code of it. Safari does it from version 27 on; before that, what is read still jumps there.
- Browsers and the scene differ in three cases. A browser doesn't hold on when a length of a view around the held one changes at the same time, such as its padding. It may follow an entry that is sorted, and the scene doesn't. In a `Scroll` with a lazy column, a page holds on only when the entries change, not when something above the list grows; the scene does both.
- Where several views fill a `Scroll` and one has a least size, that one gets its content and a share of the rest. So they aren't equal any more.
- In a `Scroll` with `axis: .both`, only the height is held.
- When what was seen is removed and what comes next was still below the visible part, nothing is held, as in Chromium: the scroll stays at its place.

## How it was tested

Tool 52713694780 (b1a00f3a6) compiled everything but the last two code commits. With its command, on Linux:

- `holds.mos` passes and fails with the command before it. `scroll_places`, `scrolls`, `page_scroll` and `lazy` pass. `style.gap` is said for a `Row` and a `Column`. The 10 programs of the chapter about layout are right.
- `sizes.mos`: the new tests for shares, for what overlaps and for `min_height` pass. The last of the new ones, about lines that break in a sideways `Scroll`, found a mistake of this build: `min_width` made a view as wide as its longest text there (587px in place of 300px), so a `Table` with a `least_width` would have been too wide. 28e1b0f88 takes that part back, so the code for widths is as before the branch. **That commit wasn't compiled.**
- `mosaic audit` with a page that has a `Carousel` of cards: 4.1.2 was reported. With a copy of the `Carousel` as it is now, nothing is. The tests in `panes.mos` pass with the change.
- `mosaic audit` of the site, its previews, and the examples with a `Table` or something that scrolls sideways (`jetsnack`, `sqlime`, `compass`, `glow`, `piano_roll`, `seven_guis`, `uptime`, `board`, `sheet`, `dashboard`) says nothing about names of stops, so none of them needed a change. The previews were components without an `app` for that command, so nothing was looked for there. The one with a `Markdown` table, put into an `app`, has no finding. The other findings of `glow` (21), `seven_guis` (1), `uptime` (1) and the previews (4) have other reasons.
- No bytes: `counter` and `todo` have the same HTML and styles, to the byte, as with the command before. In the runtime, this branch only changes `stopSideways`, which only programs with a sideways `Scroll` have. The script of `todo` is 133 bytes larger, uncompressed, from other branches. Only a view that fills a `Scroll` and has a `min_height` gets two more declarations.

On GitHub, 00ceeec37 of this branch, without a change of an expected text:

- Try 52734223878 (`mosaic_scene mosaic_layout mosaic_interp mosaic_tools`): five tests failed. Three were from here. One was a mistake in holding on, which took hold of what is still below the visible part, and two were wrong tests. The other two, `a_test_that_only_fits_a_wide_window` and `a_finger_feels_that_something_comes_loose`, fail on other branches as well.
- Try 52738591121 (`mosaic_js mosaic_check mosaic_prove`): two tests failed, `everything_in_the_library_fits`, which is known, and `what_goes_sideways_is_a_stop_only_without_a_script`. That one had a `Scroll` alone on a page, where it is the `<main>` and says its name itself, so the stop in it no longer repeats it. The test has it in a `Column` now. In the page tests of the runtime, the new case for `stopSideways` passed.

Try 52765160229 (`local/all-next`, cc402cfa2) compiled the repairs of the scene, and everything about holding on passed but `a_list_changes_above_what_is_seen`. That test was wrong again: it asked a list that is wholly above what is visible to have its last items, but none are made while nobody can see the list, which has been so since the first `lazy`. The test now also scrolls back after the changes, and wants the items to be there in the first frame. **No run has compiled that yet.** A program that does the same passes with the command of Tool 52713694780.

## Questions

None.

## For others

- A table in `Markdown` that is wider than the window scrolls sideways, is a stop for Tab on pages, and has no name. A program can't give it one. The previews have none that is so wide.
