# Mistakes that were known and could be repeated

Status: working
Updated: 2026-12-30 02:26 UTC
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

- **The runtime** (`event.js`): the first `pointerover` of a mouse in a program that listens for hovering starts it. After a frame in which the page may have changed, `lookUnder` asks `elementFromPoint` and sends the two events that a browser would. A press that is claimed keeps what is hovered. Programs without hovering don't get this code.
- **A view that moves away when it is hovered** would come and go forever. The scene looks three times in a frame. Pages do so in three frames one after the other, then leave it until something else is under the mouse or it moves.
- **Tests on pages** (`hands.js`) do the same when everything is at rest. They also have a frame at the end of `clock.advance` if the time has changed the page; before, only windows with motion had one.
- **The stand-in** has `document.elementNearPoint`, which looks through its boxes. `elementFromPoint` is still missing on purpose, because its places aren't exact.

