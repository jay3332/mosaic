# Effects, part 7: the newest shaders on Metal, and what effects see in browsers

Status: ready
Updated: 2026-12-25 18:23 UTC
Paths: `crates/mosaic_js/runtime/src/effect.js`, its tests (`tests/pixels.rs`, `tests/pixels/{behind,words}.mos`, `tests/browser/behind.mjs`), two lines of `docs/design/gpu.md`, and this report

## Done
**The shaders of [`nvidia`](nvidia.md) are right on Metal**, so nothing had to be corrected, and no file of the eighth machine has changed. On an Apple M1 Max, at `ac64bed16`:

| | |
| --- | --- |
| `cargo test --release -p mosaic_gpu -p mosaic_3d` | All pass, and none was skipped for lack of a card |
| Random picture 12143, `one_picture` | Right |
| `torture` with `MOSAIC_RANDOM=20000`, from 0 and from 1,000,000 | 40,000 random pictures pass |
| `same` of `mosaic_3d` with `SCENES=400` | Scenes 0 to 399 pass. 645, which is always tested too, passes |
| `SEED=3285 SCENES=1` | **Fails**, as `nvidia` found on its card: here 0.563 of 255 on average, and 4.64 % of the pixels differ. So it isn't the driver of one maker. It belongs to `attack-3d` |

**In browsers, an effect now sees what it had left out**: what is in fields, with the placeholder and the dots of a password, lines under and through texts, texts that are cut off with their "…", what is selected, and pictures of other servers that allow pages to read them (CORS). Three things were wrong that nobody had written down:

- A text of one line with `overflow: .ellipsis` was squeezed onto a wrong height, not only without its "…".
- The ring of the view that has the focus was missing.
- `background: .picture(…)` from another server wasn't seen even if that server allowed it, because nothing painted the effect again when it had arrived.

## How it was tested
In Chromium without a window, an effect that gives back what is behind it is compared with the page without it, at one and two pixels per pixel of the page.

| | Pixels that were off by more than 24 before | Now |
| --- | --- | --- |
| `effects_see_words`, new | 6,340 of 193,200 | 74 to 98. With two pixels for one: 202 to 343 of 772,800 |
| `effects_see_the_page`, with two pictures of another server | 4,500 of 201,600 | 0 to 50. With two pixels for one: 199 to 221 of 806,400 |

`words.mos` tries it after the start, after typing into two fields, with a selection in a field, and with one over two lines of a text.

- All five tests of `pixels.rs` pass with the last state.
- All of `cargo test -p mosaic_js` in Chromium, with the shared branch of `dca4d6fc8`: everything passes but `rules_between_the_parts` in `seams.rs`, see *For others*. After this run, only the kerning, the search for the direction of a text and the names of a font's properties were touched in `effect.js`.
- The runtime's own tests, `node run.mjs`: all pass but one of `leak.page.js`, "sizes, scrolls, wheel and drop", which fails now and then: in 4 of 6 runs here, and in 1 of 4 on the unchanged shared branch, with numbers like these. The Mac was very busy.

## Limits
- Tried only in Chromium, not in Firefox or Safari.
- The line that shows where one types is missing: it blinks, and an effect over it would be painted again twice each second.
- A field is painted from its text in an element of the same size that nobody sees, since no browser says where the lines of a field are.
- A `draw` behind an effect that itself shows a picture of another server is still left out, even if that server allows it.
- For an `Image` of another server behind an effect, the browser asks that server a second time, in a way that allows reading.

## Questions
None.

## For others
- **`rules_between_the_parts` in `crates/mosaic_js/tests/seams.rs` is red on the shared branch** since `c5d345350`: its program gives a `float?` to `stroke_width` of `Icon`, which is a `float`, so it doesn't compile. This branch changes neither. The test is right if `stroke_width` should take `none` for the icon's own thickness, and otherwise it needs `0.0`.
- "left behind: sizes, scrolls, wheel and drop" in `leak.page.js` allows 225 kB after 1500 rounds and sometimes finds 292 to 361. It needs more room, or another look.
- `gpu.md` promised parallel bands for `pixel` only in compiled programs, and it is so. The interpreter stays on one thread.

## To go on
The plan for `effects` is built. What is left needs what this Mac may not do or doesn't have:

- Stops of `pixel` in a real window.
- Kernels with whole lists on a real driver for OpenGL, and in a browser with WebGPU.
- Effects in Firefox and Safari.
