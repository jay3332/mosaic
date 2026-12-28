# Effects, part 5: the last picture stays, and SVG is sharp in every size
Status: ready
Updated: 2026-12-25 15:26 UTC
Paths: `mosaic_scene`, `mosaic_rt`, `mosaic_interp` (pictures and their record), one test program of `mosaic_c`, `docs/design/runtime.md`, and this report

## Done
- **A picture that changes stays until the next one is decoded**, in `Image`, in backgrounds and behind a modal `Layer`, with its size. The place takes over a picture that arrives when it already wants a newer one, so a program that shows a new one in every frame shows them a little later, and never nothing. Those that are older than what is shown are left out. If the next one can't be shown, the last one goes.
  - The scene does it, so `mosaic run` and the preview do it too, whose pictures from the network come later as well.
  - The place keeps the pixels themselves. So the library can forget the picture, and nothing about owners changes. It only waits now until a picture that is being decoded is there before it forgets it.
- **SVG pictures are sharp where they are shown larger than they are**, in `Image` with each `fit`, in backgrounds and in `canvas.image`, also through `scale` and on sharper screens. The scene finds out in each frame that paints something how many pixels are needed, and asks the host (`Host::larger_image_wanted`). In native programs another thread draws them, and until then the enlarged pixels stay. The interpreter has them at once, so its first picture is sharp.
  - Nothing is asked for up to 5% more. The first time it is the exact size, after that at least half as much again as before: a drawing that grows from 20 to 300 px is asked for at most 8 times. The longest side is 4,096 pixels.
  - Where it is shown in its own size it has the same pixels as before, and `pixel` still reads a picture in its own size.
- `mosaic.h` didn't change, so `MOS_INTERFACE` stays at 17, and 19 is free.

## How it was tested
On an Apple M1 Max with macOS, with the shared branch at `dd9724077` taken in.

| | passed | failed |
|---|---|---|
| `mosaic_scene`: `lib` | 521 | 0 |
| `mosaic_rt`: `lib`, `core`, `layout`, `programs` | 33, 9, 2, 9 | 0 |
| `mosaic_interp`: `lib`, `library`, `pixels`, `programs`, `sessions`, `tool_runs`, `windows` | 117, 42, 6, 22, 11, 7, 14 | 0 |
| `mosaic_c`: `lib`, `driver`, `programs` | 19, 4, 6 | 0 |
| `mosaic_tui`: all | 33, 115, 2 | 0 |
| `mosaic_js`: `pixels`, in the headless browser | 4 | 0 |

`core` ran five times. Left out in `mosaic_c`: what has `ports` or `blocks_of` in its name, `a_file`, and the test programs that show no views. `mosaic_rt` also compiles for WebAssembly and with `desktop,accessibility,gpu`, and `mosaic_tools` and `mosaic_preview` compile with their tests. Clippy says nothing about the changed crates.

Each of these fails without the change:
- `images` in `mosaic_scene`, six tests: the last picture, one that changes in every frame and comes three frames late, backgrounds, how many pixels are asked for, how often, and in which places. Tried with each half turned off in the scene.
- `late` in `core` of `mosaic_rt`: pictures of different sizes arrive late, in another order, or can't be decoded, and the width of the node says which one it shows. Tried in the same way.
- `pictures.mos` as a native program, with SVG in six places: the same pixels as in the interpreter after each step. With the library of the shared branch 9,376 pixels are wrong in the first picture, and all other programs of that test are right.
- `drawings_are_sharp_in_every_size` in `mosaic_interp`: an edge in an SVG of 8 px is one pixel sharp at 80 px. Not tried without the change.

Not tried:
- `ports/fluid`, where the first point was found. It makes its pictures with `image.pixels` now, which are there at once, so it can't show it any more.
- A real window, a phone, and other systems than macOS. The library is the same there, but nobody has looked.
- How long it takes to draw large SVG files. The interpreter does it in the frame.

## Questions
None.

## To go on
- A drawing with `canvas.image` still shows nothing until its picture is there. That is as in browsers, so it stayed.
- In terminals SVG pictures still have the pixels of their own size.

## For others
- Whoever makes a `mosaic_scene::Picture` by hand has two new fields, `drawing` and `larger`; `..Picture::new(image)` leaves them out.
- A host that finds out that a picture can't be shown should call `Scene::no_image`, or the last one stays.
