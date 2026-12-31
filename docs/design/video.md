# Video and the camera

Status: decided on 30 December 2026, open for the owner's changes. What is built stands in [the report](../work/local/video.md). It replaces points 3 and 5 of [additions 16](additions.md#16-later-steps).

A video is a `Media` that a `player` plays, as a song is. What is new is its picture. The camera is a service like the [microphone](additions.md#22-the-microphone). Both give the same thing: **a live picture**, an `image` that stays the same value while what it shows changes.

## What programs write

```mosaic
import std.media.{camera, CameraView, Snapshot, Video}
import std.ui.{Button}

component Lesson {
  Video(
    asset("crane.mp4"),
    label: "Folding a paper crane",
    captions: asset.text("crane.vtt"),
  )
}

component Scan {
  event taken(photo: Snapshot)
  consume camera
  Column(gap: space.md) {
    CameraView(label: "What the camera sees")
    Button("Take a photo", on click {
      if let photo = (await camera.photo()).value { taken(photo) }
    })
    if let why = camera.problem { Text(why.message) }
  }
}
```

With a player of one's own, everything that an `Image` can do works for a video:

```mosaic
Image(player.picture, label: "The band on the stage", aspect: 16.0 / 9.0, radius: radius.lg, shadow: shadow.md)
```

## Video

| | |
| --- | --- |
| `player.picture: image` | The picture of what plays. For a recording without one it is the `cover`. Before anything is loaded there is nothing to see |
| `player.prepare(media)` | Loads it and stops at its beginning, so that the first picture is there and `length` and `size` are known. Nothing is heard |
| `Video(source, label:, captions: string? = none, muted: false, repeat: false, autoplay: false)` | The picture with a [`PlayerBar`](additions.md#15-sound), and a `player` of its own. In a component that wants its state, `player.picture` is the way |
| `captions` | A WebVTT file. For a video in which nobody speaks and nothing is heard that matters, `captions: none` is written out: then somebody has thought of it |
| `cues(of: string) -> List<Cue>` | Reads WebVTT. A `Cue` has `from`, `to` and `text` |

1. The size of `Video` comes from the `size` of its `Media`, which the tool reads for an `asset`. So nothing jumps. Without one it is 16:9 until the size is known.
2. `captions` are shown below in the picture, and a button turns them on and off. They are on if the video begins muted. They are texts of the program: they get larger with its texts, and screen readers don't say them, because they would talk over the sound.
3. `autoplay` begins when the video is shown, always muted, and not if somebody wants less motion. A press on the loudspeaker makes it loud. That is what browsers allow, and what WCAG 1.4.2 and 2.2.2 ask for. The bar with its button to pause is always there.
4. A press on the picture plays and pauses. Space does it while the picture has the focus. One button fills the screen, where `window.set_full_screen` can.
5. A video goes away with its `Video`. While no window is visible it pauses, like every player.
6. **The sound leads.** The picture that belongs to what is heard now is shown, and one that comes too late is left out. A file without sound goes by the clock of the computer.

**`access.captions`** is a warning for a `Video` that says nothing of `captions`, if it isn't `muted: true` ([WCAG 1.2.2](https://www.w3.org/WAI/WCAG22/Understanding/captions-prerecorded)). A `Player` with `picture` gets none, because there the words can be anywhere.

## Camera

| | |
| --- | --- |
| `await camera.follow(side: .back)` | Opens the camera and keeps it open as long as this waits. It gives a `CameraError`, or never ends by itself |
| `camera.picture: image` | What it sees, as in a mirror for `.front`. Nothing while it is off |
| `await camera.photo() -> Result<Snapshot, CameraError>` | The next picture as a JPEG, never mirrored. A `Snapshot` has `data`, `size` and `picture` |
| States | `waiting`: the system asks the person, or the device begins. `is_open`. `side`. `sides: List<CameraSide>`: what this device has, known once it is open. `size: Size?`. `problem: CameraError?` |
| `CameraError` | `.refused`, `.unsupported`, `.not_found`, `.busy`: another program has it. `.closed`, for a photo while it is off. `.failed(string)`. Each has a `message` |
| `CameraView(label:, side: .back)` | An `Image` of `camera.picture` that calls `follow` while it is shown. This is what nearly every program needs |

1. **It is open exactly while somebody waits in `follow` and a window is visible.** There is no `open()` and no `close()`, so nobody can forget the second one. When the view goes away, its code is cancelled, and the light at the camera goes out. Another window or a phone that is put away closes it too, and it opens again afterwards.
2. Two that wait share one camera. The `side` is that of the last one.
3. The first `follow` makes the system ask. A permission that comes when nobody waits any more opens nothing.
4. `side` is a wish. A computer with one camera gives that. The cameras of computers count as `.front`, because they look at the person.
5. The picture stands upright, however a phone is held.
6. There is no sound. `microphone` has that, and its own question.

**Why the program asks** is `camera_reason` in the `app`, as for the [other questions](asks-the-system.md). `local/location` has the table with the entry for `camera`; its rule finds the service by the names of its internal functions, `camera.start` and the like.

**Privacy.** No picture of a camera stands in a log or in a recorded run of a program, which has a gray one in its place. Tools that show a program to its developer show gray too. A `Snapshot` prints itself as `Snapshot(•••)`. Nothing is written to a disk.

**Tests.** A camera in a test is gray, with 640 by 480 pixels. `TestCamera(fails: .refused)`, or `TestCamera(sees: asset.bytes("receipt.jpg"), has: [.back])`. `camera.is_open` says in a test whether the light would be on. A built program without a window, as in tests from outside, sees gray too, or with `MOSAIC_CAMERA=640x480` gray with a white bar that goes to the right.

## How a live picture gets to the screen

An `image` in Mosaic is a value that views, styles and shaders have. A live one is a number that stays, and each frame replaces what stands behind the number. The program isn't evaluated for it, no component runs, and no layout is made unless the size of the video changes.

**On pages** the browser has the frames, and we never touch them. An `Image` whose source is live shows the `<video>` element of the player itself, so the browser can send it to the screen without our page. An element can be in one place only. Where the picture is shown a second time, there is a `<canvas>`, painted when [`requestVideoFrameCallback`](https://developer.mozilla.org/en-US/docs/Web/API/HTMLVideoElement/requestVideoFrameCallback) says that there is a new frame. The element isn't thrown away when its view goes, because the sound may go on. A live picture as a CSS background shows nothing on pages.

**Everywhere else:**

1. A thread for each video decodes one or two frames ahead, waits until the sound is there, and puts a frame into a place that has room for one. If nobody has taken the one before, that is replaced, so a slow window leaves pictures out and never gets behind.
2. Systems give pictures as brightness and color (NV12 or I420). One function of ours makes the pixels of our painters from them, in the thread of the video. If a picture is shown much smaller, the painters halve it, as every other picture; doing that in the thread of the video too is a later step. So all systems have the same colors, and tests can compare them. It is safe Rust, written so that compilers use vectors.
3. The thread wakes the window once. `Scene::set_image` marks the views that show this number for painting, and nothing else.
4. The **processor painter** reads the pixels where they are. The **card painter** keeps one texture for each live picture and writes the new pixels into it, in place of making a texture for each frame.
5. The memory of a frame goes back to the thread and is used again. So there are three frames for each video, and nothing is asked for while it plays.

That is one conversion and one copy to the card for each frame. A frame of 1920 × 1080 has 8.3 MB, so 60 of them in a second are 0.5 GB/s, which every bus of the last ten years has many times over. Without any copy (dma-buf, IOSurface, shared textures of Direct3D) each system would need code of its own in each painter, which also has to work without a card. It can come later behind the same place, for 4K.

**If nobody shows it**, the thread stops: `set_image` says whether any view has the picture. The sound goes on. When it is shown again, it begins at the place of the sound.

## What each system uses

| | Video | Camera |
| --- | --- | --- |
| Pages | `<video>`, `playsinline` | [`getUserMedia`](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia) with `facingMode` as a wish. Only with HTTPS or on `localhost` |
| macOS, iOS | [`AVAssetReader`](https://developer.apple.com/documentation/avfoundation/avassetreader) with a `timeRange` for jumps | `AVCaptureSession` with a [`AVCaptureVideoDataOutput`](https://developer.apple.com/documentation/avfoundation/avcapturevideodataoutput) that throws late pictures away |
| Windows | `IMFSourceReader` for the picture, asked for NV12. Not for RGB: that is software, and [its documentation](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-source-reader-enable-video-processing) says "not optimized for playback" | `MFEnumDeviceSources` and the same reader. Nobody is asked for programs without a package; the settings can forbid it for all of them together, and then opening fails with `E_ACCESSDENIED`, which is `.refused` |
| Android | `AMediaExtractor` and `AMediaCodec`, as for sound | Camera2 in C (`ACameraManager`, from Android 7 on) with an `AImageReader` for `YUV_420_888`, which it [always has](https://developer.android.com/ndk/reference/group/media). `CAMERA` is asked for as `RECORD_AUDIO` is |
| Linux | GStreamer, opened when it is needed. Without it `.unsupported`, as for AAC | GStreamer too, with `v4l2src`. In a sandbox the [portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Camera.html) asks the person and gives a PipeWire |
| Terminal | Sound, and the picture where the terminal can show pictures at all, at most ten in a second | `.unsupported` |
| Chips | `.unsupported` | `.unsupported` |
| Painted into a canvas with WebAssembly | `.unsupported`, as for sound | `.unsupported` |

The sound of a video stays with [`mosaic_media`](../../crates/mosaic_media/README.md), which decodes it from the same file. It has its speeds, its jumps, its volume, its devices and its lock screens already, and its place is the clock for the picture. So a system needs only two functions for pictures: "the next frame, with its time" and "go on near this time". The file is open twice; one from the web is loaded once.

**What can be played** is what `media.format` says already: `.mp4` with H.264 on every system, on Linux only with GStreamer and its plugin; `.webm` not on Apple's systems.

## Limits

- At most 4096 × 2304 pixels. Larger videos are `.unsupported`, so that a file can't ask for any amount of memory.
- Three frames of memory for each video that is shown: 25 MB for 1920 × 1080. Twice that for the decoder, which belongs to the system.
- Goals, to be measured: under 3 ms for converting a frame of 1920 × 1080 on one core, and under 1 ms in the thread of the window.
- The camera is asked for 1280 × 720 with 30 pictures a second, or what comes nearest. A photo is as large as that. The full size of a phone's sensor needs another way on each system and is a later step.
- A video from the web is loaded as a whole before it plays in a native program, as sound is today, and at most 64 MB of it. Playing while it loads is worth a step of its own, for both.
- A program without video and camera has nothing of this. The parts of the library are chosen by what a program calls: `picture` by `player.picture`, `camera` by `camera.follow`. In a library that is installed with everything, only `mos_tape_films` names what shows pictures. A program that shows them has it in its `mos_program`, and in others the linker drops it all.
- Photos are written by an encoder of our own with 300 lines, as JPEG with 4:2:0 and quality 92. So they are the same on every system, and no picture goes back to the system.

## Rejected

- **A kind of view for video**, as `<video>` is one: every property of `Image` would be there twice, and shaders, `Canvas` and backgrounds would need a second way.
- **A function that runs for each frame**: programs would copy pictures through their own values, and it would be the slowest way for what everybody wants.
- **The player of the system** (`AVPlayer`, `playbin`, `MediaPlayer`, `IMFMediaEngine`) for sound and picture: four players with four ideas of queues, speeds, ends and gaps. The rules of `player` hold because one engine plays. It would save the second opening of a file.
- **A view of the system in a hole of our window**: no corners, no motion, nothing painted above it on some systems, and nothing in tests.
- **`camera.open()` and `close()`**: a camera that stays on by mistake is the worst mistake of all here.
- **A camera that follows whether its picture is shown**, without a `follow`: a state that depends on what is painted has no place in a program that can be evaluated without a window, and `.refused` would have nobody to tell.
- **RGB from every system**: each has other colors for the same file, and two of them are slow at it.
- **Captions as a view that the program places**: then most videos have none. Whoever wants it has `cues`.
- **An enum `Captions`** with a case for "not needed": a string would need a case around it, or the language one more conversion.
- **`Clip`** for a short silent video: `Video(…, muted: true, repeat: true, autoplay: true)`, or `Image(player.picture)`.

## Steps

1. `picture`, `prepare`, `Video`, `cues`, `camera`, `CameraView`, `TestCamera` in the library, in tests and in the interpreter.
2. Pages.
3. Linux: the thread for pictures, the conversion, both painters, GStreamer; then the camera, tried with `videotestsrc`.
4. macOS and iOS.
5. Windows.
6. Android.
7. Specification, guide, examples.
8. Later: the portal for cameras, photos in the full size of the sensor, recording videos, choosing one of several cameras, playing while loading, halving large pictures in the thread of the video, frames without a copy.
