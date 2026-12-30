# Web components, after step 1

Status: working
Updated: 2026-12-30 19:22 UTC
Paths: `crates/mosaic_js/runtime/src/{part,sound,microphone,camera,service,stop}.js`, `crates/mosaic_js/runtime/tests`, `crates/mosaic_js/src/code/view/guest.rs`, `crates/mosaic_js/tests/parts*`, `docs/design/web-parts.md`, `docs/guide/18-other-languages.md`, `skills/mosaic/references/targets.md`

What parts of other pages do with sound, the microphone, videos and the camera, and which step comes next. The start is [web-parts-1.md](web-parts-1.md).

## Done

| What | In a part |
|---|---|
| `player` | Works. It belongs to the program and went on without the element, with nobody to stop it. Now it is paused when no element is in the page any more that uses it, the keys for media are given back, and it can't begin again before one is there |
| `sounds` | Work, and end in the same way, also those that were to begin later |
| `microphone` | Works. A recording that the element waits for ends with it already. One that a service of the program waits for ends now too, and none begins without an element |
| `camera` | Works, in the same way. The program hears `.failed` if a service of its own still waits for it |
| `speech` | Works, in the same way. A text that the element waits for ended with it already. One that a service reads ends now too |
| `LIVE`: pictures of a player and of the camera | Work in a shadow root. While no view shows a video, its element is in the `<head>` of the page, as in pages of Mosaic, because browsers pause one that is taken out. It is taken out there too with the last element |
| `asset("coin.wav")` | Refused with its place, like pictures. The message says "a file of the package" now |
| `Video`, `PlayerBar` | Refused with their place: they have an `IconButton` with its `tooltip`, or full screen |

- The build knows for each element which of the five services it uses, also through components and services inside it (`services_in` in `guest.rs`), and gives `define` what puts them to rest. So another element of the package that has nothing to do with it doesn't keep a sound alive.
- An element that is only moved goes on. A video that is shown in it is paused by the browser then, like every video that is moved.
- Pages of Mosaic get nothing of it: those lines end in `//?GUEST`.
- The test `what_touches_the_page_is_known` didn't know `frameIn`, `leaveHome` and `showTape` yet. They only read the address and the title of the page, or use its `<head>` as above.

## How it was tested

The first run (52817941699) found that a camera could still say "opened" after it was put to rest, if the element goes while the person is asked. That is repaired and has a test. The run for the repaired state is waiting. It also had two failures that aren't from here: `json` in `tests/library.rs` and `what_goes_sideways_is_a_stop_only_without_a_script` in `tests/pages.rs`.

## Questions

1. If the page has a player of its own, the keys for media belong to whichever began last, and both are heard. A page can't tell a part of its sound, and nobody has asked for that.

## Next

I would build step 3 next: layers, tooltips, `focus.back`, live regions, the size of a text and lazy lists. Without it, `IconButton`, a `TextField` with an `error`, `Dialog`, `Menu`, `Popover` and `Tooltip` are refused, so most real components can't be elements. After that come pictures, sounds and fonts of the package from step 4. Typed React (step 2) is worth less at first, because React 19 can use the elements as they are.

## For others

- A service that keeps a device or a sound needs a line in `RESTS` in `guest.rs`, and a function in the runtime that puts it to rest.
