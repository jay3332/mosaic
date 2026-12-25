# Dashes that stay the same while their border moves
Status: working
Updated: 2026-12-25 15:05 UTC
Paths: `crates/mosaic_paint/src/border.rs`, a test in `crates/mosaic_paint/tests/sides.rs`, one line in `crates/mosaic_gpu/examples/web.rs`

Two small things that `nvidia` had found and left for later.

## Done
- **A dashed or dotted border changed by a pixel when it was moved by whole pixels**, for example in a list that scrolls. Dashes start and end between pixels, and where one ended
  exactly in the middle of a pixel, the way in which numbers are rounded decided which side it got. Of 3,120 borders (dashed and dotted, 1 to 4 px wide, 10 to 399 px long, moved
  by 1, 10, 37 and 64 px) 63 changed, now none does. The middle always gets the pixel, so these borders look as they did in most places before.
- **`tests/web.cjs` of `mosaic_gpu` ended with `failed` in every browser**, because its example didn't expect that the scene `faint` paints the function that stops. All its
  pictures were right.

## How it was tested
On GitHub, all tests of `mosaic_paint` and `mosaic_gpu` (with Mesa), format and clippy ([run 51797780524](https://github.com/jay3332/mosaic/actions/runs/51797780524)). The new test
is `dashes_move_with_their_border`. Without the correction it fails with the 63 borders ([run 51797467025](https://github.com/jay3332/mosaic/actions/runs/51797467025)).

Not run yet: 20,000 random pictures on the card of NVIDIA, where picture 9807 was off by one pixel for the same reason, and `tests/web.cjs` in a browser. Both are in our queue. What
they show will be in the report of `nvidia-2`.

## Questions
None.

## For others
Nothing.
