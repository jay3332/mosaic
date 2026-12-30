# Sound

Status: ready
Updated: 2026-12-30 19:07 UTC
Paths: std/core/media.mos, std/ui/player.mos, crates/mosaic_media/src/{about,deck}.rs, crates/mosaic_media/src/record, crates/mosaic_media/tools/pretend.py, crates/mosaic_check/src/{assets,body}/media.rs, crates/mosaic_interp/src/{platform/tape.rs,intrinsics/media.rs}, crates/mosaic_js/runtime/src/{sound,microphone}.js, crates/mosaic_rt/src/services/{tape,microphone}.rs, crates/mosaic_c/src/whole/sound.rs, crates/mosaic_tools/src/run/system/tape.rs, examples/memos.mos

Sections 15 and 24 of [additions](../../design/additions.md), on `local/sound`.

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
- `MOS_INTERFACE` was planned as 57. The common state has 63 meanwhile, and so has this branch. `local/seven-together` has 65. No event was added.
- Programs for Android get the permission for the network now also for sockets, and for recordings that don't come with the program. Before, only `http` counted.

## How it goes together with the other services

- `microphone_reason` in the `app` is what people read before they allow the microphone, as `location_reason` is for the place. The build asks for it, and declares the microphone for macOS, iOS and Android. Android shows no reason itself, so there the program shows it to somebody who has said no before.
- What a phone has to know of a program is in one place, `crates/mosaic_tools/src/build/uses.rs`: the network, also for recordings from somewhere else, and sound in the background. `Media.bytes` needs no network.
- `examples/memos.mos` needs a `microphone_reason` only if it gets an `app`. It is a component now.

## How a program ends

| | Native | `mosaic run` | Pages |
| --- | --- | --- | --- |
| The last window, or `window.close` | the device is closed before the program ends | the same | |
| A stop | silent after its message is written, also in a library, whose program goes on | silent, while the window still shows why | silent |
| A signal | the sound is the program's own, so it ends with it | the same | |
| Phones | when the shell lets go of the program | | |

The microphone does the same, and the lock screen shows nothing any more.

## For people who don't hear or see it

- `PlayerBar` is a group with the name "Player", all of its controls have names, and the place is said as "1:05 of 3:20". If something can't be played, it says why, also to screen readers.
- `access.unasked_sound` (1.4.2) warns of `sounds.play` too, if a sound of more than 3s begins with the program.
- `mosaic audit` asks for a text for what is only heard (1.2.1) where a program uses `player` or `sounds`, and whether texts name something only by its sound (1.3.3). Captions (1.2.2 to 1.2.5) are asked for nowhere, because no film is shown yet.

## Found after the first run on a Mac

- `a_long_one_plays_to_its_end` failed there within 19 ms, so nothing had waited. The test compared the sound with `sin` bit for bit, and for the last 12 frames the compiler had worked out the sine itself, which the program for a Mac shows. Four of these lie almost in the middle between two numbers, where Apple's `sinf` may round in the other way. Its own values can't be seen here. The compiler doesn't know the place any more, and the comparison stays exact.
- **A real gap, found while reading:** if the device ran dry at the very moment when the last frames came, the end of a recording could stay silent for ever. Two threads could each miss what the other had just written. `what_is_complete_stays_ready` lost 4,818 of 200,000 ends before, and none now.
- `a_slow_disk_leaves_nothing_out` reads from a disk that takes up to 20 ms each time, and every frame arrives.

## Found in the work of others

- Models above 1 MB were refused where the bytes of a file are read (`crates/mosaic_check/src/assets/reading.rs`). Repaired.

- `mosaic_play` didn't compile for WebAssembly, because the lines of `mosaic log` (`stage/logged.rs`) ask `mosaic_tui` for the time of day. A page has no running program to ask, and nothing there used them, so they are left out as `build` and `run` are. The command of `ci.yml` passes.
- `crates/mosaic_c/tests/golden/views.c` wasn't written anew on `local/menus`, where the examples of `std/ui` got three themes called `Twice`. Themes that a program doesn't use have no table, only a name.
- Tests in native programs waited for ever for news that perhaps never comes. No service could show it before, since sockets fail in tests. Repaired in `crates/mosaic_rt/src/testing`.

## Finished by the tenth machine

`local/six-together` is in here. A processor with 16 threads on Linux, shared with others, and Chromium without a window.

**Compiled for the first time:** `mosaic_rt` with `sound`, `microphone` and all decoders for Linux, macOS, iOS, Windows and Android (there also as a library without windows), each with clippy, and `Services.java` with all other files in Java, against the classes of Android 14. Nothing of it had to be changed.

**Repaired:**

1. **No native program could record.** A merge had put `microphone.news` at a wrong place in a table that is searched by halves (`mosaic_c/src/code/platform.rs`), so a build ended with "can't be waited for". `tables_are_sorted` and `a_program_records` say so, but nobody had run them.
2. **Words about a problem were too dim on dark**, in `PlayerBar` and in `memos.mos`: 3.48:1 with `color.danger`, which is for backgrounds. They have `color.text_danger` now. `mosaic audit` found it.
3. An example in chapter 15 had lost its end in a merge, and with it two tests of the syntax. The test of the specification has real recordings now, because the compiler reads how long they are.
4. `it_compiles_for_every_front` didn't compile. It also tries command lines with all sounds, windows with short sounds only, and windows with the microphone only now.
5. `position` has seven meanings in `mosaic docs`, and only six were shown. What a name means elsewhere keeps some room now.
6. `hushAtStop` belongs to what needs the page, and names stood twice in `mosaic_tools/src/fonts/letters.rs`.
7. A link in chapter 15 led nowhere, and the bindings call a type `Player` of a JavaScript library `XPlayer` now, because Mosaic has one. Their test has another example.
8. The example of `microphone` in the comments of the library said `.ok`, which `Result` doesn't have. No test compiled the examples there. `the_library` in `mosaic_check/tests/documents.rs` does it now with all that are whole programs; most are only parts of one, and those stay unchecked.
9. A test of a native program showed a place of a recording that was 16 ms too late or not, by how busy the computer was. The window without a screen let time go on before the program had heard that the recording is loaded. It hears that first now: 3040 of 3040 runs show the same place, with up to 120 at once. Before, 257 of 1500 had the other one.

**Tested** on `local/seven-together`: this branch, `local/settings-window`, `local/scene-lines` and the newest common state.

- `mosaic_interp`, `mosaic_media` (without AAC, which that system can't decode), `mosaic_check` with the specification, `mosaic_tools`, `mosaic_bind`, `mosaic_cli`, `mosaic_preview` and `mosaic_rt` with all sound: all pass.
- Pages in Chromium: `mosaic_js` with its views and `needed.rs`, and all tests of the page runtime, `sound.page.js` (9) and `microphone.page.js` (6) among them, full and minified.
- Native programs: all of `mosaic_c`. `a_program_is_heard` and `a_program_records` play into a file and record from one, `what_a_program_plays` reads the facts for phones.
- *Build* and *Test* at GitHub haven't run on this state.

**`mosaic audit examples/memos.mos` ends**, in 1.2 s: with this state, with the very program of *Tool* 52705808355 that was tried before, without a terminal, with an empty home, on one processor, and eight times in a row. With older versions of the example and one with an `app` it is the same. So what took longer than 116 s was the computer. A small program with a `PlayerBar` takes 0.6 s.

## How it was tested before the merge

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

## What somebody has to hear or see on real systems

Nobody has done any of this yet.

1. **Every system, with `examples/memos.mos`:** a tune plays without clicks, pauses, moves to a place and goes on with the next one without a gap. A memo is recorded, and sounds like the voice.
2. **Every system:** the first `record` asks for the permission. After a no, the program says so.
3. **macOS, iOS, Android, as built apps:** the question shows the `microphone_reason`. On Android that is a dialog of the program before the second question, and "Cancel" there counts as a no.
4. **Every system, `mosaic run` too:** a program that stops while a tune plays is silent, and so is the microphone. The same when its last window closes.
5. **Phones and keyboards with keys for media:** the lock screen shows the title and the picture, and play, pause and next work, also from headphones. A call pauses it. With `Player(background: true)` it goes on behind other apps, and otherwise it doesn't.
6. **Headphones that are pulled out, and another device that is chosen**, while something plays or records.
7. **Safari and Firefox:** play and record.
8. **A screen reader on `PlayerBar`:** the names of its controls, the place after a key, and why something can't be played.

## Open

- The picture on a lock screen of a native program is there for files of the program and for data. One from the web isn't loaded for it.
- `.vtt` (subtitles), videos and a camera aren't part of this.
- A program that is painted on a canvas in WebAssembly has no sound: `.unsupported`.
