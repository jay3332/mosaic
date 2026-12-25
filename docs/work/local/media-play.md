# Short sounds at a moment

Status: working
Updated: 2026-12-25 05:20 UTC
Paths: `crates/mosaic_media`

The part of the crate for `sounds.play(…, at:)` and `Playing` from sections 15 and 20 of `docs/design/additions.md` (finding 166). **It is only written: nothing of it has been compiled or run**, because the computer had to be quiet. Please don't merge it yet. `local/media-mac` is contained in it and is finished on its own.

## Done

1. `How` has `at: Option<Instant>`. The sound begins at the frame that belongs to that moment, also in the middle of what the device asks for at once.
2. `Sound::play` gives a `Playing`, which is a number. Dropping it changes nothing. `Sound::stop(playing, fade)` ends the sound with a fade of any length, but at least 10 ms, or it would crack. A sound that waits for its moment or is still being loaded isn't heard at all then. If it is over, nothing happens.
3. `play/clock.rs` turns a moment into a frame. It counts the frames that the device took and compares them with the clock of the computer. Devices ask early and late, so it goes by the most that they were ahead in the last one or two seconds, and corrects itself only from 2 ms on. In between, the distance of two sounds is meant to be exact to the frame.
4. A sound goes to the mixer one second before its moment. Until then the engine keeps it, and no device is open for it. In that second it keeps the device open.
5. Those that wait don't count among the 32. At most 128 wait in the mixer; more in the same second are left out.
6. `Memory::now()` is the time for tests. It passes with the frames that are heard.

Limits: a sound that can't begin within 200 ms after its moment is left out. After a device stood still, sounds come late by as much as it stood still for up to two seconds, until the clock follows.

## How it was tested

Not at all. `rustfmt` can read the files, which says nothing about types. These tests are written and have never run:

- `clock.rs`: a steady device, one that asks up to 7 ms late, one that stands still for 0.1 s.
- `mix.rs`: beginning at the exact frame, a bit late and too late, many that wait, ending with a fade.
- `tests/play.rs`: moments up to 20 s ahead with the device closed in between, and ending a sound that is heard, waits or is being loaded.

Left to do: compile, run these and all others, clippy also for Windows, Linux, Android and iOS, and measure on a real device, with silence, how far the frames are from their moments.

## Questions

1. **What does the moment mean, given to the device or heard?** Now it is the first: a sound with `at` is heard as late as one without it that is played at that moment, about 30 ms on the loudspeakers of this Mac and more without a wire. So a click and a beat fit together. The other way would fit the picture better, but needs sounds to be asked for earlier than the latency, which programs don't know.
2. **The first beat after a silence.** If the device is closed, opening it took 129 to 223 ms here. With `at`, that counts, unlike without it: a first beat 37 ms ahead begins late or is left out, while the others are in time. I would leave it so and tell programs to begin half a second ahead, because moving one beat breaks the rhythm. Or shall the program be able to open the device before?

## For others

- **`docs/design/additions.md`, section 15**, still says "No result and no `stop`", and section 20 says otherwise. Proposal: "`sounds.play` gives a `Playing`. `playing.stop(fade: 20ms)` ends it, also before it has begun. With `at:` it begins at that moment. One that would begin more than 200ms late is left out. Those that wait don't count among the 32."
- **The connection with `mosaic_rt`**, built in the cloud: `clock.now()` stands still within a turn, so the runtime has to turn a `Moment` into an `Instant` by the same pair of clocks each time, or the beat gets the error of every conversion.
- **`background_sound`** isn't in the crate. It never knows whether a window is visible, so the runtime has to hold sounds back.
- **`TestSounds`** needs the moment and the end of each sound besides `played`, or a metronome can't be tested.
