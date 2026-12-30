# Sound

Status: working
Updated: 2026-12-30 03:15 UTC
Paths: std/core/media.mos, crates/mosaic_media/src/{about.rs,deck.rs}, crates/mosaic_check/src/{assets,body}/media.rs, crates/mosaic_interp/src/{platform/tape.rs,intrinsics/media.rs}, crates/mosaic_tools/src/run/system/tape.rs

Section 15 of [additions](../../design/additions.md), then the microphone, on `local/sound`.

## Steps

1. `Media`, `asset("song.mp3")`, messages, the rules in `std/core/media.mos`, fakes, interpreter: **written, being compiled and tested**
2. Pages: not begun
3. `PlayerBar`: not begun
4. Native programs: `mosaic run` is written, built programs aren't begun
5. Lock screen, media keys, `background`: not begun
6. Microphone: not begun

## Decided, and why

- All behaviour is in Mosaic, once, over the private service `tape`, as `Socket` is over `wire`. A platform only plays, and tells what has happened.
- `player` and `sounds` are their own default implementations, so `consume player` is enough. `Player()` gives a program one of its own.
- The enum for repeating is `Replay` and not `Repeat`, because motions have a `Repeat` already.
- `provide sounds = Sounds(background: true)` in place of a field of the app, as for `Player`.
- A problem sets `playing` to false, as `blocked` does, so that the button says "play" and tries again.
- Tests, previews and the playground hear nothing. The platform says so, and then the library goes by the clock.
- `mosaic_media::Deck` knows players and sounds by number. `mosaic run` and built programs share it.

- What the program tells people before they allow the microphone is `microphone_reason` in the `app`, which `local/location` builds with the error `app.reason` and the table `ASKS` in `mosaic_base` ([asks-the-system](../../design/asks-the-system.md), "Why the program asks"). Nothing of it is written here. The `intrinsic` functions are called `microphone.…`, by which that table finds them. Until that branch is merged, bundles for macOS, iOS and Android don't declare the microphone.
- `MOS_INTERFACE` is 49. No event was added.

## Found in the work of others

- Models above 1 MB were refused where the bytes of a file are read (`crates/mosaic_check/src/assets/reading.rs`). Repaired.

## What isn't verified

Everything that isn't said to be tested above.
