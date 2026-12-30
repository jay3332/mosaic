# mosaic_media

Sound for programs: decodes files, mixes short sounds, plays long ones, shows them on lock screens, and records with the microphone. It knows nothing of Mosaic.

```rust
use mosaic_media::{Controls, How, Output, Program, Shown, Sound, Source, Track};

let sound = Sound::new("Needle", Output::System);                 // Opens nothing yet.
sound.play(&Source::bytes("coin", COIN), How::default());         // A short one, at once, also over others.
let at = Some(Instant::now() + Duration::from_millis(100));
let beat = sound.play(&Source::bytes("beat", BEAT), How { at, ..How::default() });  // One in time, as music needs it.
sound.stop(beat, Duration::from_millis(20));                      // Any of them can be ended, with a fade.

let mut player = sound.player(move || wake());                    // `wake` is called when `state` has news.
player.play(Track { id: 1, source: Source::file("a.mp3") }, Duration::ZERO);
player.follow(vec![Track { id: 2, source: Source::file("b.flac") }]);  // Without a gap.
player.seek(Duration::from_secs(60));
let state = player.state();                                       // Track, place, length, waiting, end, problem.

let mut controls = Controls::new(program, |wish| ask(wish));      // Media keys, headphones, calls.
controls.show(Some(&Shown { title, by, cover, length, ..Shown::default() }));
```

No function waits, so the thread that paints may call all of them. The crate has one thread for all sounds and one for each player, and the device brings its own. When nothing has sounded for five seconds the device is closed, and then nothing wakes up any more.

`cargo run --release -p mosaic_media --example play -- a.mp3 b.ogg` is a player for the terminal.

## Files

| Feature | Decodes | How well |
| --- | --- | --- |
| `wav` | WAV and RF64: 8 to 32 bits, floats, A-law, µ-law | the same bits as `ffmpeg` |
| `flac` | FLAC | the same bits as `ffmpeg` |
| `mp3` | Layer 3 of MPEG 1, 2 and 2.5, with `Xing` and `LAME` headers for exact lengths | within 5·10⁻⁶ of `ffmpeg` |
| `vorbis` | Ogg Vorbis | within 5·10⁻⁷ of `ffmpeg` |
| `system` | what the system knows, for all other files: AAC, mostly also Opus, ALAC and the sound of videos | as the system does |

All are on by default. A feature that is off costs nothing. Our own decoders are safe Rust without dependencies. A damaged part of a file is skipped or silent, and how much memory they take doesn't depend on what a file claims.

Not supported by them: layers 1 and 2 of MPEG, MP3 with a free bit rate, Vorbis with floor 0, and several streams one after the other in an Ogg file. The system may know them.

| System | `system` uses | Limits |
| --- | --- | --- |
| Linux | GStreamer, if it is installed | jumps in WebM are up to 1 ms off, because its times are |
| Windows | Media Foundation, which the "N" editions lack | a file whose length nobody knows is read as a whole first, at most 64 MB. AAC without a file around it (`.aac`) has no table of places, so a jump decodes from the beginning |
| Apple's | AudioToolbox | the same |
| Android | `AMediaExtractor` and `AMediaCodec` | from Android 9 on |

## Where the sound goes

| System | Outputs | Controls |
| --- | --- | --- |
| Linux | PulseAudio, then PipeWire, then ALSA, all loaded when they are needed | MPRIS over D-Bus |
| Windows | WASAPI | `SystemMediaTransportControls`, which need the program's window |
| macOS, iOS | CoreAudio | `MPNowPlayingInfoCenter`, `MPRemoteCommandCenter`, and `AVAudioSession` on phones. They work only while the first thread runs its loop, as it does in every program with a window |
| Android | AAudio, from Android 8 on | `MediaSession` with a notification, in `android/java/dev/mosaic/Media.java` |

When a device goes or the person chooses another, the sound goes on there from the same frame. So a computer plays on over its loudspeakers when headphones are pulled out, as its other programs do, and a phone pauses. Without a device the time runs in silence, and one is looked for every three seconds.

On phones, a player with `Controls` takes the sound from other programs, and gives it back. A player that shall be heard together with others has none.

`Output::Memory` is for tests. `memory.hear(48_000)` lets one second pass and gives what was heard, always the same.

## What a microphone hears

```rust
let recording = Recording::begin("Needle", Microphone::System, Duration::from_secs(120), |news| tell(news));
recording.stop();  // `Captured::Done` has a WAV file. Without this, `drop` closes the device and nothing is kept.
```

With the feature `record`, and with one channel of 24 000 samples a second, which every system can give: PulseAudio, PipeWire or ALSA; WASAPI; a queue of CoreAudio; AAudio. On Apple's systems and on Android the person is asked first. A program for Android gives the function that asks to `ask_with`, because that needs its activity.

`tools/pretend.py` tries it on Linux with a PulseAudio, a PipeWire and an ALSA that have a tone in place of a device. No microphone is opened.

## Pictures of videos and cameras

With the feature `picture`, a `Deck` that was made `with_pictures` gives the pictures of what its players play. A thread for each video decodes ahead and waits for the sound. Nothing is decoded while nobody sees it. With the feature `camera` there is a `Camera`:

```rust
let mut camera = Camera::new(|ticket, seen| tell(ticket, seen), || wake());
camera.start(1, Lens::System, false);
camera.show(true);                   // Pictures are only made while somebody sees them.
let picture = camera.frame(None);    // After `wake`, with pixels as painters have them.
camera.shoot(1, 7);                  // The answer has a JPEG file.
camera.stop(1);
```

| System | Videos | Cameras |
| --- | --- | --- |
| Linux | GStreamer | Video4Linux says what there is, and GStreamer reads it, with `v4l2src` of its "good" plugins |
| Windows | `IMFSourceReader` | `MFEnumDeviceSources` and the same reader |
| Apple's | `AVAssetReader`. What isn't a file on the disk is written to a temporary one | `AVCaptureSession` |
| Android | `AMediaExtractor` and `AMediaCodec`, from Android 9 on | Camera2 in C, from Android 7 on |

All of them give brightness and color, and `picture/convert.rs` makes the pixels of them, the same on every system. On Apple's systems and on Android the person is asked first. A program for Android gives `ask_for_camera_with` what needs its activity.

## How it works

- `play/mix.rs` runs in the thread that sounds. It never waits, asks for memory or gives any back. What it no longer needs goes back through a queue.
- `play/feed.rs` is the thread of a player. It decodes into a ring that is about a second long, and remembers what was heard last, so that a small jump back, another speed or another device needs no decoding.
- `play/resample.rs` changes the rate, `play/stretch.rs` the speed without the pitch.
- `play/engine.rs` opens and closes devices, loads short sounds, and keeps those whose moment is more than a second away.
- `play/clock.rs` says which frame a moment is. Devices ask for more a bit early or late, but a rhythm mustn't hear of it.
- `threads.rs` has channels of our own: those of the standard library make a program 25 kB larger.

`play/mix.rs` has no `clamp` with limits that aren't constant, because its panic brings in all that is needed to print a number: 14 kB.
