# Lines in scenes

Status: ready
Updated: 2026-12-30 15:30 UTC
Paths: `crates/mosaic_3d/src/line.rs`, `std/ui/scene3d.mos`, `crates/mosaic_space`, `crates/mosaic_check/src/body/view/space.rs`, chapter 21

Step 7 of [space](../../design/space.md), its first part. Begun by the eighth machine, and taken over from it.

## Done

- `Line(points, color:, width: = 2px)` in `scene3d`. It is as wide from afar as from near, has exactly its color, and is round at its corners. Of what things accept it has `at`, `animate`, `enter`, `exit` and `id`. Presses go through it, it casts no shadow, and the camera finds it like other things.
- Neither painter knows about it. Before each picture, `mosaic_3d/src/line.rs` lays a ribbon toward the viewer, so the processor and the card show the same. `View.scale` and `Shot.scale` say how many pixels a px has, also while something moves and the processor paints fewer pixels.
- Other words have messages: `thickness`, `material`, `path`, `from` and `to`, `turn`, `opacity`, `label`, `on click` and children.
- `MOS_INTERFACE` was planned as 60. The common state has 63 meanwhile, and so has this branch. `local/seven-together` has 65.

Found when it was read again:

- The case of the checker expected five warnings about `color.text` that the checker doesn't give: they were left from a time when the case had `#ff0000`. The columns were wrong as well.
- On a card, each movement of the camera makes a new ribbon, and each of them stayed there for 120 pictures. Now it goes after the next one.
- A closed line whose first two points are the same, or lie behind each other for the viewer, had no corner where it closes.
- `Line` had no example in the documentation, which a test asks for. `polyline` finds it now.

## How it was tested

By the tenth machine, on Linux with 16 threads:

- `mosaic_3d` with `gpu`, `mosaic_space` and `mosaic_abi`: all pass. The card was Mesa's `llvmpipe`, which is Vulkan in software; no test was left out. **No real card has painted a line.**
- `mosaic_interp --test space` (27), and the cases of the checker (4).
- **The first native programs with lines**: `mosaic_c --test programs` with `scenes` and `blocks_with_scenes`, which build `walk.mos`.
- `mosaic_tools`, with `every_component_can_be_shown` and `the_gallery_is_right`, and the golden files of `mosaic_c`.
- `mosaic_rt` with `space` compiles for macOS, iOS, Android and Windows, with clippy.

**Repaired:** `mosaic/abi.h` had no number for `path`, and a test of `mosaic_scene` didn't know the field `scale` of `Shot`, so it didn't compile.

By the ninth machine, with the program that *Tool* 52707250276 made of `3292e0bcc`: pictures of a grid, a closed line in two widths, and the walk from two sides, seen by eye, painted on the processor. `mosaic docs` finds `Line` for "polyline".

No test counts how many ribbons stay on the card while the camera moves.

**Needs a look:** a line in a window on a real screen while the camera turns, on the processor, where fewer pixels are painted meanwhile, and with a card.

## Questions

None.

## For others

- Pages and terminals have no scenes yet, so they have no lines either. A build for one of them says so, as for every `Scene3D`.
- The guide has no chapter about scenes. `walk.mos` can be its program for lines.
- `mosaic render` says of a `Mesh` with a label and `on click` that it is "0x0px, too small to hit", though it is large in the picture and can be pressed. A program without lines, made by an older state, gets the same message.
