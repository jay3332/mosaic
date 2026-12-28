# Where a Scroll is at the start, and windows that ask before they close
Status: working
Updated: 2026-12-28 23:30 UTC
Paths: `std/core/services.mos` (`router`, `window`), `std/core/test.mos` (`view.close`), what a `Scroll` tells (`mosaic_scene`, `scroll.js`), closing in `mosaic_interp`, `mosaic_preview`, `mosaic_rt`, `mosaic_c`, `mosaic_js`

## Done

**1. A `Scroll` with `position: bind place` tells where it is after its first layout.** It told nothing before somebody scrolled, in all three runtimes: `place.viewport` and `place.content` were 0. Pages also told nothing when only a size changed. Now all of them tell when the offset, the visible part or the content is another one than told last, in a turn after the layout, before the frame is over.

- Nothing is told twice: the numbers are compared with those of the last time, and a program that writes the state back changes nothing.
- A position that the program sets itself isn't told for its offset alone, as before, but its sizes are.
- Chapters 11 and 13 say so. Seven programs in the corpus: the start, sizes that change, two scrolls with one state, the end, one in another, one that begins elsewhere, one whose content gets shorter.
- The document that stands in for a browser in Node had four faults that these programs found: `scrollTo(x, y)`, `clientTop`, the height of children in a row, and a scroll whose content shrinks.

**2. A program can ask before a window closes and before a page changes.** The design is in [`asks-the-system.md`](../../design/asks-the-system.md#before-a-window-closes), the rules are in chapters 15, 19 and 20.

- `await window.closing()` ends when somebody wants to close the window, `await router.leaving()` when somebody wants to go to another page. While they wait, the window and the page stay. `window.close()` and `router.leave(way)` do it all the same.
- It isn't `window.holds(true)`: a switch belongs to the whole program, so two forms would switch it off for each other, and one that is removed would leave it on. A call that waits ends with its component.
- `view.close()` in tests.
- `MOS_INTERFACE` is 27: `mos_window_closing`, `mos_next_turn` and `mos_test_close` are new.

**For `UnsavedChanges(when: changed)`** the library needs only this, and a dialog:

```mosaic
if when { Holder(on asked(to) { way = to; asks = true }) }

component Holder {
  event asked(way: Leaving?)
  consume router, window
  mount { while true { await window.closing(); asked(none) } }
  mount { while true { asked(await router.leaving()) } }
}
```

"Discard" calls `router.leave(way)` if there is a `way`, and otherwise `window.close()`. "Save" sets `changed = false` and does the same.

## Decisions

- Another page is another path. What is behind the `?` or the `#` isn't asked for.
- Whether something holds is looked at when the turn of the wish is over, so `router.push("/list"); changed = false` in one handler asks nothing.
- With the first window the program ends, so what waits in any window is asked. `window.close()` answers only for its own window.
- A failure, the end of the session and phones don't wait. The back key of Android asks.
- In a library inside of another program the host closes, and isn't asked.

## How it was tested

TESTS

## Questions

1. The smallest page with routes is larger by 1.2 kB before compression (11.2 to 12.4 kB), also if nothing in it waits for `leaving`, because the compiler doesn't see that the service's `holders` stays 0. The functions of a service that nobody calls would have to be left out before states are looked at. Not done: is it worth it?
2. A question can appear in a window behind others, and that one isn't brought to the front. The shell would need a word for it.

## For others

- The size that a page tells for a scroll is in whole px (`clientHeight`), and a native one isn't.
- `embed.rs`: whoever embeds a program could be asked, too. Nothing there was changed.
