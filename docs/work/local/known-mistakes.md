# Mistakes that were known and could be repeated

Status: ready
Updated: 2026-12-30 03:42 UTC
Paths: `crates/mosaic_c/src/types/layout.rs`, `crates/mosaic_c/tests/blocks.rs`, `crates/mosaic_js/runtime/{src,dom,tests}`, `crates/mosaic_js/src/explain.rs`, `crates/mosaic_js/tests/views.rs`, `crates/mosaic_interp/tests/library`, `crates/mosaic_scene/src/tests/torture`, `crates/mosaic_fuzz/corpus`

Four items. Two were mistakes of what is built (1 and 4), one was a mistake of a test (3), and one was already repaired in the branch that this began with (2).

## 1. Collections of two types of handles in native programs

Every type of handle from C is the same `mos_foreign` in the C that is written, but lists, optionals and maps of them got their functions once for each type, all with the same names. clang refused that with "redefinition". Types that are the same in C already share the functions of the first one (`twins` in `layout.rs`: `Color?` and `char?`); handles are in that list now. Tasks aren't, because the specification lets no value contain one.

`collections_of_two_types_of_handles` in `tests/blocks.rs` has lists, optionals and maps of two types. It didn't compile before. It asks what is in them and that all handles are closed at the end. When exactly one is closed is the program's choice, so that isn't asked.

## 2. `page-dev` stopped in arithmetic: 80514, 80553, 81187

Not repaired here. An older build of the random programs stops with these numbers (`int.divide_by_zero`, `int.overflow`, `int.overflow`), and a build of the branch that this began with doesn't. The cause was a `let` in the body of a component that nothing reads: pages computed it all the same. Chapter 8 says that a computed value that nothing reads can't stop the program. The second part of [view-names](view-names.md) makes such a `let` wait; that this is the change is judged from dates and from the small program, not by building every commit.

New: `corpus/page_let_nobody_asks.mos`, made from 80514. It stops with the older build and is right now.

## 3. The scene that never came to rest

A mistake of the test. A random step holds something from another program at the edge of a `Scroll` with a long lazy list, and the test then waits until nothing moves. The scene goes on scrolling, as chapter 13 says, by at most 100ms' worth in a frame, however much time passes, and that takes more frames than the test allows. Before it waits, the test now lets go of what is held at an edge. Nothing in the scene has changed.

Seed 106 is another program by now and passes either way. `a_drag_at_an_edge_ends_before_the_rest` has seed 22774, which fails without the change.

## 4. Hovering after views have moved

All six numbers (65241, 68309, 72372, 72736, 73792, 74921) are about one rule of chapter 13: what is hovered is looked for when the pointer moves and *after every frame that has changed boxes or layers*. 72372 was right already in the branch that this began with. The stand-in for a browser did nothing after a frame. But neither does Chromium, so the assumption that only the stand-in was wrong doesn't hold: with real input in Chromium 131 and 159, scrolling sends `pointerout` and `pointerover` under a mouse that stays, and a changed height, a removed or added view and a `transform` don't, until the mouse moves. Built pages were wrong in the same way.

- **The runtime** (`event.js`): the first `pointerover` of a real mouse in a program that listens for hovering starts it. After a frame in which the page may have changed, `lookUnder` asks `elementFromPoint` and sends the two events that a browser would. A press that is claimed keeps what is hovered. Programs without hovering don't get this code.
- **The browser doesn't know what it was told.** If the mouse then goes back at once to where the browser saw it last, there is no `pointerover`. So each movement compares its target too. A test in Chromium found this.
- **A view that moves away when it is hovered** would come and go forever. The scene looks three times in a frame. Pages do so in three frames one after the other, then leave it until something else is under the mouse or it moves.
- **Tests on pages** (`hands.js`) have a mouse of their own and look when everything is at rest. They also have a frame at the end of `clock.advance` if the time has changed the page; before, only windows with motion had one.
- **The stand-in** has `document.elementNearPoint`, which looks through its boxes. `elementFromPoint` is still missing on purpose, because its places aren't exact. Its `MutationObserver` answers `takeRecords` for those who watch the whole page.

Decided: the runtime sends events instead of calling the handlers itself, because `self.hovered`, hints and `on hover` listen in three places.

## Tested

- Items 1, 3 and 4 have tests that failed before: `collections_of_two_types_of_handles`; `a_drag_at_an_edge_ends_before_the_rest`; in Chromium the two tests `hover: views that move under a mouse that stays` and `hover: a view that moves away from the mouse comes to rest`; in the corpus `hover_after_layout`, `hover_that_moves_away` and `clicks_after_layout` (from 65241). `hover_moved.mos` runs in the interpreter, in Chromium and in the stand-in.
- The random programs with these numbers, built from the same generator with the runtime before and after: five differ before and none after. The first three of item 2 differ in neither.
- 1200 programs from 200000: 200563 is right now, nothing new is wrong, and it takes as long as before.
- Passed on Linux: all of `mosaic_js` and `mosaic_scene --lib`; `mosaic_interp --test library`; `blocks`, `externs`, `golden`, `later` and `lent` of `mosaic_c`; all 133 programs of the corpus in the interpreter, `page` and `page-dev`; the page tests of the runtime in Chromium, except `order.page.js` (see below). `cargo check --workspace --tests` has no errors.
- Not run: the other tests of `mosaic_c`, and everything on Windows and macOS.

## Open

- **`when hovered` in a style sheet** is `:hover` of the browser. In Chromium it stays as it was until the mouse moves, though `on hover` and `self.hovered` are right by then. For this the rule would have to be written with an attribute that the runtime sets.
- While a CSS transition runs, pages don't look; they do at its end.
- Firefox and Safari weren't tried. If they send the events themselves, nothing is sent twice, because what is hovered already isn't told again.
- The stand-in finds 200722 different (places that depend on how a text wraps), and 200163 because its `click` goes to the view that is meant and doesn't notice `test.gone`. Both were so before.
- 300116 and 80889: after `render` or a key, the focus goes to another view than in the interpreter. They were so before, and nobody has looked for the cause.
- 200565: a `const` call whose bounds are wrong gives `const.stops` where the generator expects a program. This is between the checker and the generator.
- `torture` with other seeds, all in the scene itself: 1440 (scrolled out of range with a gap without end), 1560 (doesn't come to rest), 4639 and 5481 (damage: pixels differ). To repeat one, use `MOSAIC_SEED`.
- `runtime/tests`: `extern.node.mjs` (5 of 11), `order.page.js`, and `locale.node.mjs` when it runs after others fail in the same way without these changes.
- Nothing here ran with the sanitizers of clang.
