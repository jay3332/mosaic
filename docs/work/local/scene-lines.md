# Lines in scenes

Status: working
Updated: 2026-12-30 07:16 UTC
Paths: `crates/mosaic_3d/src/line.rs`, `std/ui/scene3d.mos`, `crates/mosaic_space`, `crates/mosaic_check/src/body/view/space.rs`, chapter 21

Step 7 of [space](../../design/space.md), its first part. Begun by the eighth machine, and taken over from it.

## Done

- `Line(points, color:, width: = 2px)` in `scene3d`. It is as wide from afar as from near, has exactly its color, and is round at its corners. Of what things accept it has `at`, `animate`, `enter`, `exit` and `id`. Presses go through it, it casts no shadow, and the camera finds it like other things.
- Neither painter knows about it. Before each picture, `mosaic_3d/src/line.rs` lays a ribbon toward the viewer, so the processor and the card show the same. `View.scale` and `Shot.scale` say how many pixels a px has, also while something moves and the processor paints fewer pixels.
- Other words have messages: `thickness`, `material`, `path`, `from` and `to`, `turn`, `opacity`, `label`, `on click` and children.
- `MOS_INTERFACE` is 60. 57 is for `local/sound`, 58 for `local/settings-window`, and 59 for `local/video`.

Found when it was read again:

- The case of the checker expected five warnings about `color.text` that the checker doesn't give: they were left from a time when the case had `#ff0000`. The columns were wrong as well.
- On a card, each movement of the camera makes a new ribbon, and each of them stayed there for 120 pictures. Now it goes after the next one.
- A closed line whose first two points are the same, or lie behind each other for the viewer, had no corner where it closes.
- `Line` had no example in the documentation, which a test asks for. `polyline` and `axis` find it now.

## How it was tested

`crates/mosaic_interp/tests/space/walk.mos` is a program with lines and its own tests, for the interpreter (`space.rs`) and for native programs (`scenes` and `blocks_with_scenes` of `mosaic_c`).

By the eighth machine, before the newest state was taken in: all of `mosaic_3d` with `gpu`, on the processor and on a card, `mosaic_space`, `mosaic_abi`, and `lines_are_as_wide_from_everywhere` in `mosaic_interp`.

Not confirmed: everything since then, native programs with a line, and what a line looks like in a window on a real screen.

## Questions

None.

## For others

- Pages and terminals have no scenes yet, so they have no lines either. A build for one of them says so, as for every `Scene3D`.
- The guide has no chapter about scenes. `walk.mos` can be its program for lines.
