# A second look at mosaic_gpu
Status: working
Updated: 2026-12-25 01:30 UTC
Paths: `crates/mosaic_gpu`, this report

## Done
Mistakes, the most serious first. Each has a test that fails with the old source.

1. **Pictures longer than a texture were blurred.** A picture with more than 16384 pixels on a side (Metal), or 4096 to 8192 in many browsers, was halved
   until it fitted, also when it was shown at its real size: a long screenshot or comic in a scroll view had half of its detail or less. Now only the part
   that can be seen is sent, in steps of at most 1024 texels, so that scrolling sends something only now and then. It is still halved if even that part is too
   large. Test: `limits`, `pictures_that_are_longer_than_a_texture_stay_sharp`.
2. **Large pictures were sent again in every frame.** Pictures that one frame didn't use went at once when they had more than 64 MB together. Two windows with
   a photo of 18 megapixels each, or repainting a corner next to such photos, sent 68 MB per frame. If something comes back within 120 frames, more is kept
   now, up to 512 MB, and 64 MB again after 1000 frames in which that was of no use. Test: `large_pictures_are_not_sent_again_and_again`.
3. **Memory of one huge frame stayed for ever.** `Renderer::trim`, which programs call when the system has little memory, left the buffers for shapes and the
   numbers for shaders: 64 MB after a million shapes. Without `trim`, neither they nor the pages of the atlas ever became smaller: 128 MB after a gallery with
   1500 thumbnails. `trim` frees everything now; buffers become smaller after 120 frames that send something, pages after 1000 to 2000 frames. Test:
   `memory_for_very_much_is_given_back`.
4. **A window that had no size for a while could show old parts.** What changed while its width or height was 0 was forgotten if it then got the same size as
   before. The shells of this repository don't paint such windows, so only other users of `Window` could see it. Test: `windows`.
5. **One refused shader took the others with it.** After a driver had refused, for example, the one for adding colors, no other was made, and blurs were
   missing, too. Test: `a_refused_shader_does_not_take_the_others_with_it`.

`tests/windows.rs` is new: it paints windows of Metal on a Mac without showing any, through a view that only says what a window would.

What was tried and held:

- 20,000 random pictures of `torture` and 5,000 of `limits` from new seeds, and 2,500 each at scales of 1.1, 1.25, 1.5, 1.75 and 3: none differs from
  `mosaic_paint` by more than the tests allow. The same for 4,000 pictures of up to 1000 by 1020 pixels.
- 3,000 pictures with up to 60 calls and numbers like NaN, infinity and 1e30: 13 differ. In those that were made shorter and looked at, a picture or shadow has an infinite edge, or a
  shape is slanted and longer than 1e8 pixels; `mosaic_paint` itself isn't exact there. Nothing panicked. Left as it is.
- Rectangles, borders and shadows of 1e3 to 1e37 pixels, upright and turned: right. Slanted ones up to 1e7.
- One device that paints four targets of different sizes in turns, only parts of them, with `trim`, unfinished frames and unchanged ones between: over 1,000 runs
  of up to 60 frames, compared with a fresh device. Right with textures up to 16384.
- 14 frames on their way without waiting, on three threads with a device each, and `trim` in the middle: over 300 rounds, no buffer was written too early.
- 3,000 pictures larger than a texture, turned, mirrored, clipped and in blurred layers.
- Two windows for 1,000 frames from each of eight seeds, which change size and scale, get larger than a texture, and miss frames.
- A context that is lost at any call, full atlases and thousands of frames: the tests that were there, all right.
- Metal's validation of calls and shaders found nothing in any of these where it was used (see below).

What remains: if a window is nearly as large as a texture may be, a very large blur of a turned shape misses what is around the picture, and painting only a part
of it can differ from painting all by up to 17 of 255. It takes 1,000 pixels with a limit of 1024 to see it; with 16384 it wasn't seen.

## How it was tested
Not finished.

## Questions
None.

## For others
Nothing so far.
