# Renderer for Metal
Status: ready
Updated: 2026-12-24 20:25 UTC
Paths: as on the board. Outside of them, in commits of their own: `crates/mosaic_shell/src/apple` and three comments and lines around it

## Done
- `mosaic_gpu` has a `Device` for Metal, and `mosaic_shell` uses it for its feature `gpu` on macOS and iOS. `Choice::Best` takes it.
- There is one source for each shader: `build.rs` translates the GLSL into Metal's language, and each system gets only its own. The test `all_programs_work` shows what the compiler says when a new shader doesn't work there. It has already found two.
- On Apple's systems a window can change between pixels and the graphics processor while it is open. Windows go on with pixels when the device is lost too often.
- The size, 118 kB, and the times are in the README of the crate. On an M1 Max a blur of 30 pixels at 4K takes 3.3 ms instead of 42, everything at once 1.7 instead of 11.5. The processor paints a few plain boxes and lists faster than that at 1080p, but both take less than half a millisecond.
- A review found 15 mistakes. All are corrected, most with a test in `tests/device.rs`. The worst: Metal ends the program when a texture is too large, so a window of more than 16384 pixels would have crashed; and iOS forbids painting in the background, where the shell did it.

## How it was tested
On an M1 Max with macOS 26.3, other work running at the same time:
- `cargo test -p mosaic_gpu`, for release, and for debugging with `MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1`: all pass, none says `skipped`. `x11` has no tests on a Mac.
- 12,000 random pictures, 6,000 random parts of pictures. Before the last merge also 12,000 random sequences of calls.
- `cargo clippy --all-targets --no-deps -- -D warnings` for `mosaic_gpu`, and for `mosaic_shell` with and without `gpu`. The code compiles for iOS, Linux, Windows and the web; it didn't run there.
- `probe` on macOS and in the simulator of iOS 26.5: the same screenshots with pixels and with Metal, a lost device, a window 18,000 pixels wide, a display that has no room for a frame, and going to the background and back on an iPhone and an iPad.
- In the simulator all tests of the crate passed before the last corrections. They weren't repeated there since.

Not tested: a real iPhone, a Mac with an Intel or AMD card, a graphics processor that can't keep samples while it averages them (A8), and a window that moves between displays with different scales.

Two of the 14 tests of windows in `mosaic_shell` don't work on this Mac, with and without this change. `pictures_are_the_right_way_up_and_waiting_costs_nothing` fails because a window manager changes the size of all windows. `displays_with_many_pixels` takes a picture of the second display, which is a real one here, so I leave it out.

## Questions
1. The first start of a program compiles the shaders, which takes about 170 ms, and 270 ms more at the first blur. The system remembers them, and later starts take about 30 ms for everything. Compiled shaders in the program would avoid that, but need Xcode where Mosaic is built. Shall `mosaic_bundle` do it when Xcode is there? Until then it stays as it is.
2. Files of Mosaic: Jay wants both endings to work, and left it to me which one this repository uses. I propose `.mos` here, which all files have already, and that everything accepts `.mosaic` as well. The packages for editors do. Still only `.mos`: `mosaic_check/src/package/load.rs:164`, `mosaic_check/build.rs:36`, and in `mosaic_tools/src` `format.rs:75`, `workspace.rs:225` and `241`, `watch.rs:56`. `a.mos` next to `a.mosaic` should be a mistake that the checker reports. I can do this if you want; nothing is changed yet.

## For others
- `mosaic_rt/src/front/desktop.rs`: call `self.graphics.trim()` at `Notice::Suspended` too, as at `LowMemory`. It also makes sure that the last frame is on its way before iOS forbids it. Otherwise the device can be lost then, which costs one frame.
- `device.rs` now says what was only assumed: textures are written outside of passes, and both areas of a copy have to exist. `Device` has a new method `rest`, which does nothing with OpenGL.
- `blur.frag` compared vectors with `!=`, which means something else in Metal's language. It says `any(notEqual(…))` now. GLSL's functions that Metal lacks are at the top of `build.rs`.
- `Slots` moved from `gl` to `slots.rs`, because both devices use it.
- The bound for the mean difference of random pictures is 0.03 instead of 0.02: graphics processors blend colors that aren't rounded yet.
- No job of CI runs the tests of `mosaic_gpu` on a Mac. GitHub's have a graphics processor, as far as I know, but I haven't tried it.
- `cargo clippy` with Rust 1.98 complains about `crates/mosaic_paint/tests/exact.rs:830`.
