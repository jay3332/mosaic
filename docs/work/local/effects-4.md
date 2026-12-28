# Effects, part 4: pictures that stay, and stops on a graphics card
Status: ready
Updated: 2026-12-25 14:38 UTC
Paths: `mosaic_rt`, tests and the README of `mosaic_c`, one function each in `mosaic_scene` (`Canvas::each_image`) and `mosaic_shell` (`Graphics::stops`), `tests/pixels/behind.mos` of `mosaic_js`, and this report

## Done
- **Native programs keep a picture as long as a node shows it.** `Image(asset("dot.svg"))` in a view showed nothing, because the program gave its picture back after it had made the node, and the library then forgot it. Now each `Image`, each `background` and each drawing with `canvas.image` owns its pictures itself. A picture without an owner is forgotten only when no scene shows it anymore, so a view that is leaving keeps its pictures until it is gone.
- **Stops on a graphics card are said in native programs**, with the same words and places as without a card. Only development builds ask for them, because the shader runs twice for that and each frame waits for the card.
- **A native program without a window can paint on the card**: `MOSAIC_RENDERER=gpu`, with a library that has the feature `gpu`. The tests use it.
- `behind.mos` has its pictures in the view again, where `effects-3` had to take them out.
- `mosaic.h` has no new and no changed function or struct, only a comment. So `MOS_INTERFACE` stays at 15, and the 18 that was reserved for this branch is free.

## How it was tested
On an Apple M1 Max with macOS, with the shared branch at `ab4539ea9` taken in. The load average was between 80 and 120, from others.

| | passed | failed |
|---|---|---|
| `mosaic_c`: `lib`, `driver` | 19, 4 | 0 |
| `mosaic_c`: `blocks`, `kernels`, `random`, `tasks` | 2, 2, 2, 1 | 0 |
| `mosaic_c`: `golden`, `std` | 1, 5 | 0 |
| `mosaic_c`: `programs`, with a library for the card | 6 | 0 |
| `mosaic_rt`: `lib`, `core`, `layout`, `programs` | 33, 8, 2, 9 | 0 |
| `mosaic_scene`: `lib` | 514 | 0 |
| `mosaic_js`: `pixels`, in the headless browser | 4 | 0 |

Left out in `mosaic_c`: what has `ports` or `blocks_of` in its name, and `a_file`, which needs a file. `mosaic_rt` also compiles for WebAssembly, and with the features `desktop,accessibility,gpu,shaping,images`. `tests/fronts.rs` of `mosaic_rt` didn't run, because it opens windows.

- `pictures.mos` is new: 41 pictures, some of them in a view that leaves. Before the merge, with the library from before this branch, 7,000 pixels of it were wrong, and 2,760 of `behind.mos`.
- `pictures` in `core` of `mosaic_rt` is new: it counts the pictures that the library has after each of 16 steps. None stay at the end.
- `shapes`, `behind` and `layers` as native programs on the card (Metal) are at most 4 of 255 away from the interpreter, and both stops of `shapes.mos` are said, with their lines.

Not tried:
- **The way through a real window.** `Graphics::stops` and its call in `front/desktop.rs` only compile. The tests ask the same renderer, but without a window.
- Other systems than macOS, and other cards.
- `mosaic_cli`: nothing of this branch is in it, so its tests didn't run here.

## Questions
- Should programs that `mosaic build` makes use the graphics card? They never do: `mosaic_c/src/whole/library.rs` never asks for the feature `gpu` of the library. I would add it for programs with a window, after measuring how much larger they get. On macOS they then need `-framework Metal` too; without it such a program didn't link here.

## To go on
- **The old picture should stay until the new one is decoded**, as in browsers. In native programs nothing is shown in between, and nothing at all if a new one comes in every frame. Only read, not tried. It is more than a small change:
  - A place in the scene knows one picture (`ImageNode::source`, `Paint::Picture`). It needs a second one, which is painted and gives the size until the first is there.
  - The owners from this branch have to keep that one for as long, and `each_image` has to name it.
  - With a new picture in every frame, the one that was wanted has always been replaced when it arrives. So a place has to take the newest that has arrived, even if it wants another by then, and `mosaic_rt` must not forget those that are still being decoded.
  - Tests: one in the scene, and one in `mosaic_rt` in which pictures arrive late and in another order.
- **Pictures from SVG are blurred** when they are shown larger than their natural size, in native programs, windows and on phones; browsers are sharp. `decode` in `mosaic_rt/src/images.rs` and `mosaic_interp/src/platform/pictures.rs` draw them once in their natural size. Proposed: a `Picture` says that it has more to give, the scene asks the host again when it paints it clearly larger in device pixels, and `mosaic_image::Options::target` draws it in that size on the other thread, while the old one stays. With a limit for the size, and not in every frame of a motion. This and the point above are best done together.
- Try stops in a real window, on a machine where windows may open.

## For others
- Whoever adds something to `mosaic_rt` that shows a picture has to give it an owner with `Runtime::hold`, or the picture is forgotten after the turn.
- `MOSAIC_GPU_LIBRARY` names a library with `gpu` for the tests of `mosaic_c`; without it `with_a_graphics_processor` has nothing to compare.
