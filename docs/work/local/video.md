# Pictures of video, and the camera

Status: under way
Updated: 2026-12-30 08:50 UTC
Paths: std/core/{media,camera}.mos, std/ui/video.mos, crates/mosaic_media/src/{picture,camera,decode/system}, crates/mosaic_rt/src/{images,ops}.rs, crates/mosaic_rt/src/services/{tape,camera}.rs, crates/mosaic_js/runtime/src/{video,camera}.js, docs/design/video.md

On `local/video`, which builds on `local/sound`. The design is [video](../../design/video.md).

## Done

- Library, tests and interpreter: `Video`, `player.picture`, `CameraView`, `camera`, `TestCamera`, `Snapshot`, `camera_reason`, the lint `access.captions`.
- Pages.
- Written, but not compiled yet: native programs on Linux, and the decoders and cameras of macOS, iOS, Windows and Android.

## How it was tested

- Library tests in the interpreter: camera 4, media 7, microphone 6, player_bar 3, video 7.
- Pages in Chromium with its false camera: video 7, sound 9, microphone 6.

## Open

Compiling and testing the native part, then specification, guide, examples and skill.
