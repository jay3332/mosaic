# Sound

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: std/core/media.mos, std/ui/player.mos, crates/mosaic_media/src/{about,deck}.rs, crates/mosaic_media/src/record, crates/mosaic_media/tools/pretend.py, crates/mosaic_check/src/{assets,body}/media.rs, crates/mosaic_interp/src/{platform/tape.rs,intrinsics/media.rs}, crates/mosaic_js/runtime/src/{sound,microphone}.js, crates/mosaic_rt/src/services/{tape,microphone}.rs, crates/mosaic_c/src/whole/sound.rs, crates/mosaic_tools/src/run/system/tape.rs, examples/memos.mos

## Where it stopped, 2026-12-30 06:48 UTC

Finished but for the last round of tests. `local/menus` up to its repairs for iPads is taken in, the workspace compiles, and clippy is clean. The six failures of the run on Linux are repaired (2e4cb1127), and the golden file for views in C is written anew. **Next:** a run of `try.yml` on Linux and macOS, then the merge into `local/menus`, which takes `MOS_INTERFACE` 57 or higher.

Whoever goes on: read [the handover](https://github.com/jay3332/mosaic/blob/local/menus/docs/work/local/handover.md) first.

Sections 15 and 22 of [additions](../../design/additions.md), on `local/sound`.

## Done

1. `Media`, `asset("song.mp3")` with its length, `sounds` and `player` in `std/core/media.mos`, `TestSounds`, `TestPlayer`, the messages `media.long`, `media.format` and `access.unasked_sound`.
2. Pages: Web Audio for short sounds, a media element for a player.
3. `PlayerBar` in `std.media`.
4. Native programs, over `mosaic_media`. The parts of the library are chosen: `sound`, `wav`, `flac`, `mp3`, `vorbis`, `system-sound` by the endings of the recordings, and all decoders if an address isn't a file of the program. `mosaic run` plays too.
5. Lock screens, media keys and headphones: `navigator.mediaSession` on pages, `Controls` of `mosaic_media` elsewhere. They belong to the player that is heard, if it doesn't have `mix`. `Player(background: true)` puts the mode `audio` for iOS and the service for Android into the bundle.
6. `microphone.record()` in every runtime, with `TestMicrophone`, and `Media.bytes(data)`.

`examples/memos.mos` plays and records.

## Decided, and why

- All behaviour is in Mosaic, once, over the private service `tape`, as `Socket` is over `wire`. A platform only plays, and tells what has happened.
- `player`, `sounds` and `microphone` are their own default implementations, so `consume player` is enough. `Player()` gives a program one of its own.
- The enum for repeating is `Replay` and not `Repeat`, because motions have a `Repeat` already.
- `provide sounds = Sounds(background: true)` in place of a field of the app, as for `Player`.
- A problem sets `playing` to false, as `blocked` does, so that the button says "play" and tries again.
- Tests and pictures for developers hear nothing. The platform says so, and then the library goes by the clock.
- `mosaic_media` has `Deck` and `Recordings`, which know players and recordings by number. `mosaic run` and built programs share them.
- A recording has 24 000 samples a second, because every system gives them without a conversion of ours, and a voice has no more.
- A recording has the data in the `Media`, so nobody has to give an address back.
- A recorded run of a program (`mosaic log` and tools around it) has silence in place of what was said.
- `MOS_INTERFACE` is 57, since `local/menus` has 56. No event was added.
- Programs for Android get the permission for the network now also for sockets, and for recordings that don't come with the program. Before, only `http` counted.

## For the merge with `local/location`

- What the program tells people before they allow the microphone is `microphone_reason` in the `app`, with the error `app.reason` and the table `ASKS` in `mosaic_base`. Nothing of it is written here. The `intrinsic` functions are called `microphone.open`, `.close` and `.news`, by which that table finds them. **Until then, bundles for macOS, iOS and Android don't declare the microphone: a Mac or an iPhone ends such a program at `record`, and Android says no without a question.**
- `examples/memos.mos` needs a `microphone_reason` only if it gets an `app`. It is a component now.
- `Services.java` can ask for any permission with `ask(permission)`. If `location` has its own, one of them is enough.

## Found after the first run on a Mac

- `a_long_one_plays_to_its_end` failed there within 19 ms, so nothing had waited. The test compared the sound with `sin` bit for bit, and for the last 12 frames the compiler had worked out the sine itself, which the program for a Mac shows. Four of these lie almost in the middle between two numbers, where Apple's `sinf` may round in the other way. Its own values can't be seen here. The compiler doesn't know the place any more, and the comparison stays exact.
- **A real gap, found while reading:** if the device ran dry at the very moment when the last frames came, the end of a recording could stay silent for ever. Two threads could each miss what the other had just written. `what_is_complete_stays_ready` lost 4,818 of 200,000 ends before, and none now.
- `a_slow_disk_leaves_nothing_out` reads from a disk that takes up to 20 ms each time, and every frame arrives.

## Found in the work of others

- Models above 1 MB were refused where the bytes of a file are read (`crates/mosaic_check/src/assets/reading.rs`). Repaired.

- `mosaic_play` didn't compile for WebAssembly, because the lines of `mosaic log` (`stage/logged.rs`) ask `mosaic_tui` for the time of day. A page has no running program to ask, and nothing there used them, so they are left out as `build` and `run` are. The command of `ci.yml` passes.
- `crates/mosaic_c/tests/golden/views.c` wasn't written anew on `local/menus`, where the examples of `std/ui` got three themes called `Twice`. Themes that a program doesn't use have no table, only a name.
- Tests in native programs waited for ever for news that perhaps never comes. No service could show it before, since sockets fail in tests. Repaired in `crates/mosaic_rt/src/testing`.

## How it was tested

- Rules: `media.mos`, `player_bar.mos`, `microphone.mos` and `media/rules.mos` in the tests of the interpreter, each in the interpreter, as pages (`mosaic_js --test views`) and as native programs (`mosaic_c`, `blocks_of_the_library`). `rules.mos` puts a stand-in for `tape` under the library, and tries news of a system, lock screens and several players.
- Chromium without a window: `sound.page.js` (8) and `microphone.page.js` (5), full and minified: blocked without a press, pause, seek, next, volume, both ears, overlap, end of an instance, and the microphone with Chromium's fake device. A built page recorded a tone, played it, showed its title to `mediaSession`, and cancelled.
- `needed.rs`: a page without sound has no code of it, one with only `sounds` has no player, and only one that records names `getUserMedia`.
- Linux: `mosaic_media` (45) against outputs in memory, and `tools/pretend.py` records a tone from a PulseAudio, a PipeWire and an ALSA without a device. A built program played into a file and recorded from one (`mosaic_c --test programs sound::`).
- What phones are told: `what_a_program_plays` for the facts.
- Windows, macOS, iOS, Android: `cargo check` and `clippy` of `mosaic_media` and `mosaic_rt` with sound and the microphone.

## Sizes

A program with one button and a text, as a release build:

| | Page, script | gzip | Linux, program |
| --- | --- | --- | --- |
| no sound | 3.5 kB | 1.9 kB | 2.99 MB |
| `sounds`, one `.wav` | 7.3 kB | 3.7 kB | 3.07 MB |
| `player`, one `.wav` | 14.2 kB | 6.5 kB | 3.16 MB |
| `microphone` | 10.4 kB | 5.0 kB | 3.04 MB |

## What isn't verified

- The tests of `mosaic_media` ran on a Mac and on Windows at GitHub. They play into memory and decode AAC with the system. **No output and no microphone was opened there.**
- Windows, macOS, iOS and Android: what talks to devices is compiled, never run. That is WASAPI, CoreAudio and AAudio in both directions, `SystemMediaTransportControls`, `MPNowPlayingInfoCenter`, `MediaSession`, and all questions for the permission.
- MPRIS (media keys on Linux) from a built program: compiled, not run, because it needs a program with a window.
- No sound of this work was heard by a person, and no real microphone was opened. Loudness and clicks were only measured.
- Safari and Firefox: not tried. Safari records MP4 and Chromium WebM; both are read by the browser that has made them.

## Open

- The picture on a lock screen of a native program is there for files of the program and for data. One from the web isn't loaded for it.
- `.vtt` (subtitles), videos and a camera aren't part of this.
- A program that is painted on a canvas in WebAssembly has no sound: `.unsupported`.
