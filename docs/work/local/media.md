# Sound for native programs

Status: ready
Updated: 2026-12-25 00:58 UTC
Paths: `crates/mosaic_media`

On [the third machine](machine-3.md): a container with x86-64 Linux and without a sound card. Sound servers run in it with a device that only records.

## Done

The crate `mosaic_media` knows nothing of Mosaic. Its [README](../../../crates/mosaic_media/README.md) says how it is used, what it decodes and how it works.

- **Decoders** for WAV, FLAC, MP3 and Ogg Vorbis, in safe Rust and without dependencies. Each is a feature.
- **What the system knows**, behind the feature `system`: AAC, Opus, ALAC, the sound of videos. GStreamer on Linux, Media Foundation on Windows, AudioToolbox on Apple's systems, `AMediaExtractor` and `AMediaCodec` on Android. The system is asked only when none of our decoders knows the file.
- **Short sounds**, up to 32 at once, with volume, speed and side. One that can't be heard within 200 ms is left out.
- **A player** with a queue, places, volume, speed from 0.25 to 4 with the same pitch, and no gap between two tracks. The thread that paints only sends messages and reads numbers. A change of what comes next, of the speed or of the device goes on at the same frame.
- **Outputs**: PulseAudio, then PipeWire, then ALSA on Linux; WASAPI; CoreAudio on the Mac and on iPhones; AAudio. When a device goes, the next is taken. Without any, the time runs in silence until one comes. `Output::Memory` is for tests: a test hears exactly the frames that it asks for.
- **Lock screens and media keys**: MPRIS, `SystemMediaTransportControls`, `MPNowPlayingInfoCenter` with `MPRemoteCommandCenter`, `MediaSession`. On phones they also say when a call or another program interrupts, and when headphones are pulled out.
- **Nothing is linked that may be missing.** The libraries of Linux, Media Foundation and Android's newer functions are loaded when the first sound needs them.

**Size.** What a program with the real runtime grows by (`desktop`, `x11`, `wayland`, `accessibility`, linked with `lld` as in the README of `mosaic_rt`, x86-64 Linux). The budget was 60 kB and 150 kB for the first two:

| | `balanced`, 2354 kB without sound | `size`, 1419 kB |
| --- | --- | --- |
| Short sounds, WAV | 57.7 kB | 40.0 kB |
| Short sounds, MP3 | 93.2 kB | 67.3 kB |
| Short sounds, FLAC | 71.8 kB | 47.3 kB |
| Short sounds, Vorbis | 115.8 kB | 74.3 kB |
| Player, WAV | 91.0 kB | 64.9 kB |
| Player, MP3 | 126.6 kB | 92.2 kB |
| Everything, with controls | 256.9 kB | 174.3 kB |

**Cost.** Playing takes 0.35 % (WAV), 0.40 % (MP3) and 0.60 % (Vorbis with another rate than the device) of one core at 2.3 GHz, with PulseAudio, and 1.9 to 2.4 MB of memory. Five seconds after a pause the device is closed, and then no thread wakes up: the number of switches of each stayed the same for ten seconds.

## How it was tested

Linux with x86-64, 4 cores, other work running at the same time. *Tried* means that the code ran, *compiled* that nothing more is known.

| | Linux | Windows | macOS, iOS | Android |
| --- | --- | --- | --- | --- |
| Our decoders, mixer, player | tried | tried, on GitHub's Windows and in Wine | compiled | compiled |
| Output | tried: PulseAudio 16.1, PipeWire 1.0.5, ALSA through its plugin for PulseAudio | tried in Wine 9 | compiled | compiled |
| Controls | tried with `playerctl`, `gdbus` and `busctl` | tried in Wine, which shows no lock screen | compiled | Java part tried on an ordinary JVM with stand-ins for the classes of Android 6, 11 and 14 |
| What the system decodes | tried: GStreamer 1.24.2 | tried: Media Foundation on GitHub's Windows, and Wine, which uses GStreamer inside | compiled | tried on Linux with a stand-in for `libmediandk.so`, made with the libraries of `ffmpeg` |

- `cargo test -p mosaic_media`: 29 tests in the code, 1 of the controls, 8 of the decoders, 15 of the player, 6 of what the system decodes. The player's tests ran 80 times with eight at once on four cores, and 40 times in Wine: all passed.
- **Decoders against `ffmpeg` 6.1**: WAV and FLAC are equal to the last bit. MP3 differs by at most 5·10⁻⁶, also in 300 files with random settings. Vorbis differs by at most 4.8·10⁻⁷ in 13 files. One more, made by `ffmpeg`'s own encoder, sounds different in `ffmpeg`'s decoder, and `libvorbis` agrees with ours within 6·10⁻⁵.
- **Damaged files**: 220,000 in release and 82,500 in debug, without a panic or a hang. For what the system decodes, 180 with GStreamer.
- **Jumps** in what the system decodes: 40 random ones in each of M4A, AAC, Opus, ALAC, MP4, six channels and AIFF arrive at the right frame, with GStreamer, in Wine and with the stand-in for Android. Exceptions: WebM is up to 1 ms off, and with the stand-in Opus and WebM are too, which says nothing about real phones.
- **Recordings of a tone** while it paused, went on, jumped, changed its speed, and while the server was ended and started with another rate: no step is larger than the tone's own. The only one was where the program itself was ended in the middle of the tone.
- **On a real Windows** (`windows-latest` of GitHub, two runs) all tests pass, without a sound card. On its Ubuntu they do too. It showed two mistakes that Wine doesn't have. In M4A, Windows gives the silence that the encoder put before the sound the same time as the sound itself, so every jump was 1024 frames off. And in `.aac` without a file around it, Windows guesses the place of a jump and was wrong by up to 1,400 frames. Both are corrected and have tests. With seven files (stereo, six channels, ALAC, Opus in WebM, WMA, `.aac`, M4A) I read what times it gives after a jump: the rest agrees with what the code expects, except that WMA's own times are off by up to 20 frames.
- `cargo clippy` with Rust 1.97 and 1.101 for Linux, Windows, macOS, iOS and Android, and with six sets of features.
- In Wine, about one of four runs of the test with damaged files never ends: all threads wait for each other inside Wine's own `winegstreamer`. None is in our code.

## Questions

1. **For the Mac:** may it run `cargo test -p mosaic_media`, then the example `play` with a song, and look at the media keys and Control Center, pull out headphones, and change the output in the menu? Nothing for Apple's systems has ever run. After merging, the checks on GitHub run the tests there, but nobody hears anything.
2. **For a phone,** later, with a program that has sound: a call that comes in, the lock screen, and `background`. The same for Windows, for its lock screen.
3. `side` is a balance here: at 0.5 the left ear has half as much and the right ear everything, so a sound in the middle isn't softer than one at the side. Web Audio's `StereoPannerNode` does it differently and is softer in the middle. Shall the web do the same as here, with two `GainNode`s? For a sound with two channels it is also what people expect.
4. A program with the feature `system` plays more, but what it plays depends on the computer. Shall `media.format` warn for everything that isn't WAV, MP3, FLAC or Vorbis when a program is built for Linux or Windows? `mosaic build` could also choose the features by the endings of all `asset`s, and take all of them if there is a `Media.url`.

## For others

- **`.github/workflows/ci.yml`** tests the crate with the others now, in a commit of its own.
- **For the table in `architecture.md`:** | `mosaic_media` | Sound: decoding, mixing, devices, lock screens. Contains a Java file | nothing |. It belongs to the crates that end up in programs, and to those with `unsafe`.
- **For `mosaic_bundle`:** `Media.java` has to be in Android's `SOURCES` (`src/android/dex.rs`), as has `Services.java` of `mosaic_rt`, which isn't there either. A program with `background: true` needs, on Android, the permissions `FOREGROUND_SERVICE` and `FOREGROUND_SERVICE_MEDIA_PLAYBACK` and the line for the service that is written above `Keeper` in `Media.java`; on iOS, `audio` in `UIBackgroundModes`.
- **For who connects it with `mosaic_rt`:** every player without `mix` needs `Controls`, because they are what takes the sound from other programs on phones and what hears of calls. `show` may be called at any change, it tells the system only what is new. On Windows, `Program::window` has to be there. Wishes and `wake` come from other threads. `position` comes from `state` and needs no timer of its own. What `player.problem` says is in `Problem`, with the same cases as in `additions.md`.
- **For all crates in programs:** `x.clamp(low, high)` with limits that aren't constant makes a program 14 kB larger, if nothing else prints numbers: its panic writes both. `x.max(low).min(high)` doesn't.
- **For `mosaic_rt`: 200 kB less for each Linux program at the level `balanced`.** `-Cforce-unwind-tables=no` in `tools/build.py` does nothing there: with `lto = "fat"`, all functions get the tables because the standard library that is linked in has them. They take 191 kB of 2,611. This line after the build takes them out: `objcopy --remove-section .eh_frame --remove-section .rela.eh_frame libmosaic_rt.a`. I tried it with `tests/c/services.c`: 2,411,752 bytes instead of 2,611,352, and it runs as before. At `size` they are gone already.
