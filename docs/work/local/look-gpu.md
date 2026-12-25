# A second look at mosaic_gpu
Status: ready
Updated: 2026-12-25 01:41 UTC
Paths: `crates/mosaic_gpu`, this report

## Done
Mistakes, the most serious first. Each has a test that fails with the old source.

1. **Pictures longer than a texture were blurred.** A picture with more than 16384 pixels on a side (Metal; the limit is lower in some browsers), was halved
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
   before. The shells for Windows, Android and Apple's systems don't paint such windows, so hardly anybody can have seen it. Test: `windows`.
5. **One refused shader took the others with it.** After a driver had refused, for example, the one for adding colors, no other was made, and blurs were
   missing, too. Test: `a_refused_shader_does_not_take_the_others_with_it`.

`tests/windows.rs` is new: it paints windows of Metal on a Mac without showing any, through a view that only says what a window would.

What was tried and held:

- 20,000 random pictures of `torture` and 5,000 of `limits` from new seeds, 2,500 each at scales of 1.1, 1.25, 1.5, 1.75 and 3, and 4,000 of up to 1000 by
  1020 pixels: none differs from `mosaic_paint` by more than the tests allow. (About a quarter of these has nonsense in it, and isn't compared.)
- About 750 pictures with up to 60 calls and numbers like NaN, infinity and 1e30, now compared: 13 differ. In the 12 that were made shorter and looked at, a picture, shadow or
  border has an edge at infinity or at 1e30, where no result means much. Nothing panicked. Left as it is.
- Rectangles, borders and shadows of 1e3 to 1e37 pixels, upright and turned: right. Slanted ones up to 1e7.
- One device that paints four targets of different sizes in turns, only parts of them, with `trim`, unfinished frames and unchanged ones between: 750 runs
  of 60 frames, 150 of them after the corrections, compared with a fresh device. (With textures up to 1024 only, 5 of 500 differ: see below.)
- 14 frames on their way without waiting, on three threads with a device each, and `trim` in the middle: over 300 rounds, no buffer was written too early.
- 3,000 pictures larger than a texture, turned, mirrored, clipped and in blurred layers.
- Two windows for 1,000 frames from each of eight seeds, which change size and scale, get larger than a texture, and miss frames.
- A context that is lost at any call, full atlases and thousands of frames: the tests that were there, all right.
- Metal's validation of calls and shaders found nothing in any of these where it was used (see below).

What remains: if a window is nearly as large as a texture may be, a very large blur of a turned shape misses what is around the picture, and painting only a part
of it can differ from painting all by up to 17 of 255. It takes 1,000 pixels with a limit of 1024 to see it; with 16384 it wasn't seen.

## How it was tested
On an M1 Max with macOS 26.3, while other tasks used it, too.

- Each new test fails with the source from before, and passes now. For the memory of huge frames that was tried for both ways, with `trim` and without.
- `cargo test -p mosaic_gpu`, in both profiles: 61 pass, 1 is ignored as before (`one_picture`, for looking into problems). With `--release` also with
  `MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1`.
- `cargo test --release` of `mosaic_shell --lib`: 27 pass. `mosaic_compute`, `mosaic_3d` and `mosaic_rt`: 130 pass, 2 are ignored.
- `cargo fmt` and clippy with `-D warnings` have nothing to say. `cargo check` also for Linux, Windows, WebAssembly and iOS.
- WebGL 2: `tests/web.cjs` passes in Chrome 159 without a window, with SwiftShader and 1,100 random pictures, and takes the context away.
- The random runs named above were in a file that isn't here, except for the windows. In the ones with four targets and with frames on their way, validation
  was on for 60 and 10 of the runs. All but the frames on their way, the pictures larger than a texture and the windows were painted before the corrections, too;
  the tests of the crate, which have shorter runs of the same kind, passed after them.

The best of five runs of the benchmark, in milliseconds for a frame, and with the driver:

| | Before | After |
| --- | ---: | ---: |
| the same again | 0.096, 0.105 | 0.095, 0.103 |
| a list scrolls | 0.033, 0.040 | 0.034, 0.041 |
| one card | 0.030, 0.036 | 0.031, 0.037 |
| a box moves | 0.031, 0.039 | 0.031, 0.039 |
| all at half opacity | 0.101, 0.115 | 0.099, 0.114 |
| all blurred, sigma 6 | 0.097, 0.132 | 0.096, 0.131 |
| all blurred, sigma 30 | 0.097, 0.133 | 0.096, 0.130 |
| a blurred bar | 0.097, 0.132 | 0.096, 0.129 |

Not tried: OpenGL on Linux and Windows (EGL, WGL, X11), WebGL with a real graphics processor or in other browsers, iOS, windows on a real screen, sleep and
wake, two graphics processors in one computer. That code was only read, but for `gl/api.rs`.

## Questions
None.

## For others
- Whoever shows long pictures: their pixels are still in the memory of the process as a whole. Only the card gets parts.
- If nothing but the same picture is painted, the buffers of a huge frame before it stay until something changes, or until `trim`.
