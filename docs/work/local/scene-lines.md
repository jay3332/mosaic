# Lines in scenes

Status: working
Updated: 2026-12-30 08:09 UTC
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
- `Line` had no example in the documentation, which a test asks for. `polyline` finds it now.

## How it was tested

With the program that *Tool* 52707250276 made of `3292e0bcc`, on Linux, painted on the processor:

- `crates/mosaic_interp/tests/space/walk.mos`, a new program with lines: its two tests pass. A press goes through a line to the land behind it, and a line grows and begins again.
- The program of the checker's case has the nine errors that the case expects, at the same places.
- Pictures of a grid, a closed line in two widths, and the walk from two sides: corners, ends, width and what hides what are right, seen by eye.
- `mosaic docs` finds `Line` for "polyline", and "line chart" and "line clamp" still find what their test expects.

By the eighth machine, before the newest state was taken in: all of `mosaic_3d` with `gpu`, on the processor and on a card, `mosaic_space`, `mosaic_abi`, and `lines_are_as_wide_from_everywhere` in `mosaic_interp`.

**Not run since the newest state was taken in:** every test of the workspace. These say most about lines:

- `mosaic_3d` with the feature `gpu`, on a card too: ribbons are freed there in another way now. No test counts how many stay.
- `mosaic_space` (`made::tests::lines` and `what_moves` are new), `mosaic_interp --test space`, and the case `space` of `mosaic_check --test golden`.
- `mosaic_c --test programs` with `scenes` and `blocks_with_scenes`, which make a native program of `walk.mos`. No native program with a line has run yet.
- `mosaic_tools` with `every_component_can_be_shown` and `the_gallery_is_right`, and the golden files of `mosaic_c`.

**Needs a look:** a line in a window on a real screen while the camera turns, on the processor, where fewer pixels are painted meanwhile, and with a card.

## Questions

None.

## For others

- Pages and terminals have no scenes yet, so they have no lines either. A build for one of them says so, as for every `Scene3D`.
- The guide has no chapter about scenes. `walk.mos` can be its program for lines.
- `mosaic render` says of a `Mesh` with a label and `on click` that it is "0x0px, too small to hit", though it is large in the picture and can be pressed. A program without lines, made by an older state, gets the same message.
