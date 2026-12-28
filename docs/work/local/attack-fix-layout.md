# Corrections for chapter 11, the first part

Status: ready
Updated: 2026-12-25 19:33 UTC
Paths: crates/mosaic_layout, crates/mosaic_scene/src/{frame,node,scene,scroll,tree}.rs, crates/mosaic_check/src/comps/rules/{sizes,paths,hugs}.rs and their cases, crates/mosaic_prove/src/{boxes,scene,replay}, tests in crates/mosaic_interp, crates/mosaic_fuzz/src/mistake/rules_views.txt, spec/model, spec/src/chapters/{09-views,11-layout,20-apps}.typ, the sentences about sizes in docs and skills, docs/design/css-mapping.md, crates/mosaic_js/src/css (`web.rs`, `state.rs`, `look.rs`, `layout.rs`, `setting.rs`, `cascade.rs`, `page.rs`, `finish.rs`) and its tests, examples/apps/stack

*Taken over by the fourth machine on 25 December, 18:05 UTC.*

What [`findings/chapter-11.md`](../findings/chapter-11.md) found in these files. First the rule that the board has accepted for 11.1 to 11.12, then the rest.

## Done

**A component may show something else for each size, and that never decides the size.** If it uses `self.width`, its root view is *contained* sideways, which is what `container-type: inline-size` does in CSS: it takes the width that there is and asks for none. Only its padding, its border and its limits count for what is around it. The same goes for `self.height` and heights. So a component always comes to rest, and the same window gives the same places, whatever was there before.

| Finding | Now |
| --- | --- |
| 11.1 to 11.5, 11.7 to 11.9 | At rest, with the boxes that the document asks for. No question about the least width of the content is left, so `floors.rs`, which tried to answer it, is gone with its 445 lines |
| 11.6, 11.12 | `layout.cyclic`: the size decides itself through a property, a context, a theme, `when` or a function, and the message shows the way |
| 11.10 | A root view with only `fill: true` fills along both axes. See question 1 |
| 11.11 | `layout.cyclic` at the call that takes the width away with `fill: false`, `fill: 0fr` or `width: .hug` |
| 11.13 | With `axis: .both` and `stick_to_end`, only the lower end counts, so a move sideways changes nothing |
| 11.14 | A `Scroll` that a `layout` leaves out for a while keeps its place |
| 11.22 | Accepted: a root view that clips, and one that is a `Layer` |
| 11.23 | A sticky view in a sticky view moves from where the outer one has taken it, as in Chromium |
| 11.24 | What is too large for a `Scroll` begins at its start, whatever `align_self` says. A sentence in the chapter |
| 11.29 | A new layer is put at its place among the others, and all are sorted once in a frame if a `z` changed, instead of all of them for each one |
| 11.34, 11.35 | One list of conditions in the chapter, and the same rule in both views counts as the same |
| 11.36, 11.37, 11.41, 11.44, 11.45, 11.46 (and so 9-10.45), 11.50 | Sentences for the chapters 9, 11 and 20 and for `language.md` |

**A new error, as the board wants it.** In a parent that hugs, nothing gives such a component a width:

```text
error[layout.cyclic]: nothing gives `Flip` a width here
  6 | component InColumn { Column(width: .hug) { Flip() } }
```

It names the `.hug` or the `Layer` and the `self.width`, and offers `.fill`. It is only said where it is certain from the text of one component, and the chapter says for which programs every implementation has to find it.

**Where the rule is written.** Two questions in the `Tree` of `mosaic_layout`, `uses_width` and `uses_height`, which the scene answers by what the program watches. So `mosaic_interp` and the native runtime needed no change, and neither did the interface between them. The prover has the same rule in its own copy of the layout, and so has the model in `spec/model/layout.py`. `css-mapping.md` says what a page needs for it.

**A size that is only used in a handler** counts as used too. It would be possible to leave that out, but then the width of a component would change when somebody adds a line to a handler.

## What the rule means

Written down before it was built, by reading. All of it was seen afterwards, as it stands here.

The rule: a component that uses `self.width` counts for the natural and the least width of what is around it as if it showed nothing. Its padding, its border and its limits count, but not the padding of a `Scroll`, which is part of what scrolls. The same goes for `self.height` and heights.

| Finding | What the program does with it |
| --- | --- |
| 11.1 | At rest. In a parent that hugs, the component is as wide as its padding, its border and its `min_width`, and that is 0 for `Flip`, for `Panel` in two_states.mos and for the `Table` in table.mos. The same state has the same width before and after opening something. `check` says "nothing gives it a width here" for `Column(width: .hug)`, `Layer(anchor: .below)` and `Row(width: .hug)`. It says nothing for a `.hug` column of a `Grid`, for a child of a `layout`, and where another view gives the parent a width |
| 11.2 | At rest. 80px high in the window of 80px, and in a `Scroll` as high as what is visible of it. What it shows sticks out where it is higher |
| 11.3 | The box begins at 360px, and each of the seven days is 100px wide |
| 11.4 | The box begins at 390px |
| 11.5, 11.7, 11.9 | At rest, all of the tests in the three files |
| 11.6 | Still without an end: the width itself changes, not what is shown. So it is an error now |
| 11.8 | The box begins at 390px |
| 11.10 | At rest. See question 1 |
| 11.11 | At rest and 0 wide, which nobody wants. So it is an error now |
| 11.12 | Still without an end, like 11.6, and an error now |
| 11.21, 11.22 | The programs are accepted, because condition 6 goes |

**Charts.** `Chart` and the kinds of charts are made of `draw` and `layout`, which get their size as an argument. None of them reads `self.width`, so nothing changes.

**`Scene3D`** (on `local/space` only) is a view of its own that doesn't read `self.width` either. Nothing changes.

**The library** has six components that read `self.width`, and none that reads `self.height`:

| | Its root view | In a parent that hugs |
| --- | --- | --- |
| `Page` | `Column(align: .center, width: .fill)` | 0 wide, and what it shows sticks out on both sides |
| `Bar` | `Column(width: .fill, min_height: height)` | 0 wide |
| `SidebarLayout` | `Row(width: .fill, height: .fill)` | 0 wide |
| `DetailLayout` | `Within(width: .fill, height: .fill)` | 0 wide |
| `PageHead` | `Flow(width: .fill)` | 0 wide, one view in each line |
| `Table` with `row:`, by `ByWidth` | `Box(width: .fill)` | 0 wide, in the narrow form |

Until now they were as wide there as their content, for the width that they had at first, or they never came to rest. A popover that shows only a `Table` with `row:` now needs a `width`, and `check` says so. Beside other views in a `Row` they get what is left, down to 0, and need no `min_width: 0px` for that.

**What can change in a program that works today**, apart from those:

- A component that uses `self.height` and has `height: .fill` in a page that scrolls, where everything else is higher than the window. It was as high as what it shows, and is 0 high now. It needs a `min_height`.
- A component that uses `self.height` and is higher than the window. It was as high as what it shows, and has the height of the window now, so that what it shows sticks out. This happened to the falling blocks in `examples/apps/stack`: in a window of 700 by 500 the page was 578px high. It leaves out the help now where that has no room.
- What nobody could rely on: components that were as wide as their content for the first width that they had, in a parent that hugs. `check` reports those that it is sure of.

## How it was tested

On the fourth machine (4 cores, Linux, other builds beside it), with the shared branch of 17:55 UTC taken in:

- `cargo test -p mosaic_layout -p mosaic_scene -p mosaic_prove -p mosaic_interp --features mosaic_interp/check,mosaic_prove/check`: all green, but `everything_in_the_library_fits`, `examples_do_what_they_say` (three examples took longer than allowed beside other builds) and `problems_are_told_in_these_words` of the prover. The three are red on the shared branch too, in `Whole` 51827584302. `library-4` corrects the first.
- `cargo test -p mosaic_js --no-fail-fast` in Chromium: all green but `rules_between_the_parts`, whose page with pictures isn't ready after 30 s, as on the shared branch. `states_look_as_if_written_down` and `test_blocks_in_node` were red in that run. Both were mistakes of the tests, and both are green after their correction: the look that is written down says now too that a view goes by its width, so random pages test this rule.
- `cargo test -p mosaic_check`: green. `cargo clippy` with `-D warnings` for the six crates and `cargo fmt --check`: green.

**Sizes of pages**, `mosaic build -t web`, raw and with `gzip -9`, on the shared branch and here. They get larger by one or two rules for components that use `self.width`, because what they show would decide it otherwise:

| | shared | here |
| --- | --- | --- |
| hello.mos | 1297 / 742 | the same |
| counter.mos | 13256 / 5966 | the same |
| todo.mos | 64371 / 24664 | 64391 / 24669 |
| settings.mos | 91110 / 32473 | 91150 / 32481 |
| dashboard.mos | 98638 / 37501 | 98741 / 37512 |
| apps/notes | 160057 / 56893 | 160077 / 56900 |
| apps/calendar | 134993 / 47586 | 135100 / 47598 |
| apps/chat | 88580 / 33977 | 88605 / 33988 |
| ports/conduit | 259269 / 86533 | 259289 / 86537 |

**What tests what.** `mosaic_layout/tests/own_size.rs` compares random trees, some of whose views go by their own size, with a layout from nothing. `mosaic_interp/tests/library/own_sizes.mos` has a program for each finding with its place, and `scrolls.mos` those about scrolling. `cases/sizes.txt` has the messages. `spec/model/layout.py` has the same rule and is compared with the layout in `check_layout.py`.

**In pages.** `own_sizes.mos` runs in the browser too, in `test_blocks` of `mosaic_js/tests/views.rs`, with three more tests for what CSS does by rules of its own: a parent that hugs, a least height, and the columns of a grid. All of it is the same there as in a window.

## Questions

1. **11.10, a component whose root view has only `fill: true`, where that has no effect on the width.** The document proposes an error at the call. It is simpler for programmers if such a component fills: "Where its root view says no width that has an effect, it fills." `Column(align: .start) { Panel() }` is then 400px wide and right, and `fill: true` really counts for both axes, as the chapter says. It is built like this, without the error. If the error is better, it is a few lines in `sizes.rs`.
2. **A height that decides a width that decides the height.** A component that uses only `self.height` may still be wider or narrower for each height, and with `aspect` or a text that wraps beside it that can change its height again. Such a program still stops with `turn.endless`:

   ```mosaic
   component V {
     Column(height: .fill) { Box(width: if self.height > 100px { 200px } else { 10px }, height: 10px) }
   }
   export component App {
     Row { Column(width: .hug, height: 200px) { V(); Box(width: .fill, aspect: 1.0) } }
   }
   ```

   CSS excludes this, because `container-type: size` leaves out the content along both axes. I propose to keep it as it is: most components that use `self.height` are as wide as their content, and they would all need a `width`.

## For others

- **`mosaic_js`** has the rule now, in `src/css/web.rs` (`by_size`, `State::by_width`, `State::by_height`) and `look.rs`: `contain: inline-size` for the root of every component that uses `self.width`, also only in code, and `flex-basis: 0px; min-height: 0px` for one that uses `self.height` in a `Column` or `Scroll`. Queries for `self.width` don't need `has_given_width` any longer, so more conditions are CSS instead of script. **Left out:** an `Image` or `Icon` that is such a root itself, and a root with `self.height` in a `Row` that hugs, whose content still counts there. Neither is in the library or an example. All of it stands in `css-mapping.md`.
- **`library-2-fits`, `library-2-grid`, `direction` and `space`** change `mosaic_layout`, `mosaic_scene` or `mosaic_prove` in the same places. What to keep: `Tree::uses_width` and `Tree::uses_height` are asked before anything goes by the content, and `N` and `L` of such a view are its frame.
- **Limits that aren't lengths** (`MinWidthSize` and the others of `language-4`): the scene doesn't look at them yet. When it does, they count for such a view too, as its limits in px do.
- **`examples/apps/stack`** is outside of my files: one line, in a commit of its own.
- **`spec/model/layout.py`** needs more than 2 GB for a `Grid` with `columns: .fit(…)` in a `layout` that measures it at 1000000000px, because it makes a set of all cells. That was so before.
- **Not mine any longer, and not begun:** 11.33 (`local/attack-fix-syntax`); 11.32, 11.38, 11.39, 11.43 and 11.47 (attack-9-10); 11.15 to 11.17 (`local/attack-9-10-fixes`); 11.42 (attack-12-13); 11.49 (attack-7-8). 11.21 needs nothing more: with the rule, its two programs are accepted and right, and no file of the library changes.
- **Not begun:** 11.20, 9-10.42 and 12-13.36.
- **How the merge was resolved:** `sticky_shift` in `mosaic_layout/src/scroll.rs` had changed on both sides. Sticky views in sticky ones are from here, and each side goes by the direction of the view that it belongs to, from `direction`.
- The branch `local/attack-11-fixes` holds only the first commit of this one and can go.
