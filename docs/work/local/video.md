# Pictures of video, and the camera

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: docs/design/video.md

## Where it stopped, 2026-12-30 06:48 UTC

The design is finished. Begun on top of `local/sound`: `std` for video and the camera, pictures that follow the sound (`mosaic_media/src/picture`; its tests passed, with real decoding), and live pictures through the painters, the scene, the interpreter and `mosaic run`. One texture for each live stream is enough, because writes to textures are in order already.

**The last commit is a state in the middle of this, and wasn't compiled as a whole.** Next: make it compile, run its tests, then the camera (JPEG for photos was being looked at), native programs, pages, phones, in the order of the steps in the design. `MOS_INTERFACE` 59 is reserved for it.

Whoever goes on: read [the handover](https://github.com/jay3332/mosaic/blob/local/menus/docs/work/local/handover.md) first.

`Image(player.picture, label: …)`, `Video`, `Captions`, and `camera`, on `local/video`, which began from `local/sound`.

## Done

The design: [video](../../design/video.md).

## Open

Everything in the steps of the design.
