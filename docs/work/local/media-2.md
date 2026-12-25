# Sound: smaller programs, Android's Java part, and the web's sides

Status: ready
Updated: 2026-12-25 01:36 UTC
Paths: `crates/mosaic_rt/tools/build.py`, `crates/mosaic_bundle` (Android's Java part, playing in the background), section 15 of `docs/design/additions.md`

On [the third machine](machine-3.md). What the answer to [`media`](media.md) left to me. `media-mac` is not in it.

## Done

- **Programs for Linux are 178 kB smaller** at the level `balanced`: `tests/c/services.c` of `mosaic_rt`, built and linked as in its README, has 2,160,512 bytes instead of 2,338,304. `tools/build.py` takes the tables for unwinding out of the finished library, with the `rust-objcopy` that every toolchain brings along, so nothing has to be installed. It does so for all systems but Windows, Apple's and the web. At `size` there were none.
- **`classes.dex` has `Media.java` and `Services.java`.** Without the second, the services of `mosaic_rt` that are written in Java didn't work in any package. A test compares the list with the Java files of all crates, so a new one can't be forgotten. The file has 56,936 bytes, or 28 kB compressed as in a package; before, it had 37,500 and 19 kB.
- **`App::plays_in_background`** in `mosaic_bundle`: Android gets the two permissions and the service that keeps the program alive, and iOS `audio` in `UIBackgroundModes`. `false` unless it is said, because stores refuse it to apps that don't need it. The tool is to set it for a reachable `Player(background: true)`, as [additions 16](../../design/additions.md#16-later-steps) says.
- **Section 15** says what `side` does, and that browsers do it with two `GainNode`s.

## How it was tested

On Linux, x86-64, with Rust 1.97 (and other work on the same four cores).

| | Result |
| --- | --- |
| `cargo fmt -p mosaic_bundle --check`, `cargo clippy -p mosaic_bundle --all-targets --no-deps -- -D warnings` | nothing to say |
| `cargo test -p mosaic_bundle` | all pass, 3 of them new |
| The tests of `mosaic_rt` with programs, windows and the terminal, once with cargo's library and once with one from `tools/build.py` | all 15 pass with both |
| `tools/build.py --target aarch64-linux-android` | builds; 722 tables before, none after. Linked with nothing, because there is no NDK here |
| `tools/dex.sh` | makes the file, see below |
| `side` in Chromium 159, with an `OfflineAudioContext`: one and two channels, five sides each | the two gains give the same as the formula of our mixer |

**The Java files** were compiled with JDK 21, `d8` 8.5.35 and Android 16's classes from Robolectric, not with Google's `android.jar` and `d8` of the build tools 36, which can't be downloaded here. Robolectric's have hidden functions too, so a call of one of those wouldn't be noticed.

**Not tried:** any of it on a phone. No package with `plays_in_background` was installed anywhere. The numbers of the new attribute and of its value are from Android's own classes.

## For others

- **For `mosaic build`:** `App::plays_in_background`, as above.
- **For the web's runtime:** a sound with one channel has to become two before the splitter, or the right ear hears nothing: a `GainNode` with `channelCount = 2` and `channelCountMode = "explicit"` in front of it. The gains are `min(1, 1 - side)` for the left and `min(1, 1 + side)` for the right.
- **`local/media` wasn't on the shared branch** when I made this one, only its report, so I went on from it. Both come in together.
