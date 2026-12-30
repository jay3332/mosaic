# Pictures of video, and the camera

Status: under way
Updated: 2026-12-30 11:00 UTC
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

## Open

- Nobody has run it on macOS, iOS, Windows or Android, nor with a real camera on Linux.
- Step 8 of the design: the portal for cameras in a sandbox, photos in the full size of the sensor, recording, choosing one of several cameras, playing while loading, frames without a copy.
