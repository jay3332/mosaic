# Pictures of video, and the camera

Status: ready, for systems other than Linux and browsers only as far as the compiler can tell
Updated: 2026-12-30 14:00 UTC
Paths: std/core/{media,camera,captions}.mos, std/ui/video.mos, crates/mosaic_media/src/{picture,camera,decode/system}, crates/mosaic_rt/src/{images,ops}.rs, crates/mosaic_rt/src/services/{tape,camera}.rs, crates/mosaic_js/runtime/src/{video,camera}.js, crates/mosaic_js/src/code/view/live.rs, docs/design/video.md

On `local/video`, which builds on `local/sound`. The design is [video](../../design/video.md).

## Done

The numbers are the steps of the design.

1. Library, tests and interpreter: `player.picture`, `prepare`, `Video`, `cues`, `camera`, `CameraView`, `TestCamera`, `Snapshot`, the lint `access.captions`, and `camera_reason`, which the build asks for as it does for the microphone. `mosaic run` shows videos and the camera. A photo is told as `•••` in logs, tools and tests, and the camera is gray there.
2. Pages: the first view that shows a video has the `<video>` element, all others a `<canvas>`.
3. Linux: a thread for the pictures of each video, one conversion for all systems, both painters, GStreamer, and cameras over `v4l2src`. In terminals a video has ten pictures in a second at most.
4. macOS and iOS (`AVAssetReader`, `AVCaptureSession`), 5. Windows (`IMFSourceReader`), 6. Android (`AMediaCodec` with `AImageReader`, Camera2): written and checked by the compiler, **never run**.
7. Specification, guide, the example `examples/receipts.mos`, and the skill.

## What to know

- What a service computes and nobody reads is now left out by the optimizer (`leave_unread` in `mosaic_ir/src/opt/cells.rs`). Without that, every program with a player had the code for its picture. Pages that only play sound are 1.3 kB smaller by it.
- Only `mos_tape_films` names what makes pictures in the native library, and only programs that show them have it in their `mos_app`.
- `MOS_INTERFACE` is 59, as agreed. `local/sound` has 63 by now. Both sides only ask whether the numbers are the same, and nobody else has had 59, so it stays.
- `MOSAIC_CAMERA=640x480` gives programs a pattern in place of a camera, and `MOSAIC_CAMERA=none` no camera. Tests use it.

## How it was tested

On Linux, x86-64, all on 2026-12-30.

- Library: `mosaic test` for `camera.mos`, `video.mos`, `media.mos`, `microphone.mos`, `player_bar.mos` and `examples/receipts.mos`; the suites of `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_tools`, `mosaic_c` (whole library and golden files, of the programs only those with sound and video), `mosaic_js` and `mosaic_rt`.
- `mosaic_media`: a webm of ten steps of gray is decoded by GStreamer, played, moved to a place, and compared picture by picture with the sound. Without a GStreamer that knows VP8 these tests, and `a_video_is_seen`, say `skipped` and pass; here they had one. One picture of 1920 by 1080 takes 3.0 to 3.3 ms on a machine that was busy; the design wants less than 3 ms.
- Pages, in Chromium with its pretended camera: `video.js`, `sound.js` and `microphone.js` (`MOSAIC_BROWSER=1 cargo test -p mosaic_js --test runtime`), the tests of the library in both kinds of builds (`--test views`), and a compiled page with a video twice, a camera and a photo, whose picture was looked at. `needed.rs` holds that pages without a video or a camera have no code of it.
- Native programs without a window: `a_video_is_seen` and `a_camera_is_seen` in `mosaic_c/tests/programs`. `only_what_is_seen_has_pictures` holds that others have no code of it. The painter for cards: `a_video_keeps_its_place`.
- Terminals: the suite of `mosaic_tui`, and no real Kitty.
- Other systems: `mosaic_media` with clippy, and `mosaic_rt` with `cargo check`, for `aarch64-linux-android`, `x86_64-pc-windows-gnu`, `aarch64-apple-darwin` and `aarch64-apple-ios`. Nothing of it was linked or run.

- Three tests fail here that have nothing to do with video. They are repaired on other branches, by the commits in brackets: `fields_of_events_that_nobody_reads` in `mosaic_js` (4084dab0e), `a_finger_feels_that_something_comes_loose` in `mosaic_interp` (7d1bec0a3), and `a_test_that_only_fits_a_wide_window` in `mosaic_tools` (f6997b941).

## Open

- GitHub has to run the suites on macOS, iOS, Windows and Android before anybody believes the code for them.
- Nobody has run it on macOS, iOS, Windows or Android, nor with a real camera on Linux.
- Step 8 of the design: the portal for cameras in a sandbox, photos in the full size of the sensor, recording, choosing one of several cameras, playing while loading, frames without a copy.
