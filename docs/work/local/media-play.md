# Short sounds at a moment

Status: ready
Updated: 2026-12-25 08:39 UTC
Paths: `crates/mosaic_media`

The part of the crate for `sounds.play(…, at:)` and `Playing` from sections 15 and 20 of `docs/design/additions.md` (finding 166).

## Done

1. `How` has `at: Option<Instant>`. The sound begins at the frame that belongs to that moment, also in the middle of what the device asks for at once.
2. `Sound::play` gives a `Playing`, which is a number. Dropping it changes nothing. `Sound::stop(playing, fade)` ends the sound with a fade of any length, but at least 10 ms, or it would crack. A sound that waits for its moment or is still being loaded isn't heard at all then. If it is over, nothing happens.
3. `play/clock.rs` turns a moment into a frame. It counts the frames that the device took and compares them with the clock of the computer. Devices ask early and late, so it goes by the most that they were ahead in the last one or two seconds, and corrects itself only from 2 ms on. In between, the distance of two sounds is exact to the frame.
4. A sound goes to the mixer one second before its moment. Until then the engine keeps it, and no device is open for it. In that second it keeps the device open.
5. Those that wait don't count among the 32. At most 128 wait in the mixer; more in the same second are left out.
6. `Memory::now()` is the time for tests. It passes with the frames that are heard.
7. `Sound::play` gives something back now, so the example `play` had to change by a line.

Limits: a sound that can't begin within 200 ms after its moment is left out. After a device stood still, sounds come late by as much as it stood still for up to two seconds, until the clock follows.

## How it was tested

On a Mac with an M1 Max and macOS 26.3, with the shared branch at 8d041192 taken in.

- `cargo test -p mosaic_media`: 75 tests, three times, all passed. New: three for the clock (steady, up to 7 ms late, standing still for 0.1 s), three for the mixer, and two through the whole crate, with moments up to 20 s ahead and the device closed in between.
- Clippy with `--all-targets --no-deps -- -D warnings` for macOS on both processors, `x86_64-pc-windows-gnu`, `x86_64-unknown-linux-gnu` and `aarch64-apple-ios`. Not for Android: its target isn't on this computer.
- **On the real loudspeakers, without a sound.** A patched copy of the crate, which isn't in the repository, wrote down the frame of each sound and when the system says that it leaves the device. It put zeros over everything at the end, and the largest sample was 0. The computer was very busy, with a load of 20 to 100. Two runs, each with a beat every 125 ms for a minute, asked for 100 ms ahead:

| | First run | Second run |
| --- | --- | --- |
| Beats that began | 480 of 480 | 480 of 480 |
| Frames beside the exact place, counted from the first beat | 0 | 0 |
| Leaves the device after its moment | 12.130 to 12.145 ms | 12.131 to 12.155 ms |
| The same without `at`, 40 sounds | 12.2 to 22.7 ms | 12.2 to 22.7 ms |

The loudspeakers add 760 frames, 15.8 ms, so a beat is heard 28 ms after its moment, and a sound without `at` 28 to 39 ms after it was asked for.

Nobody has tried: any other real device, such as one without a wire or on another system, a change of the device in the middle of a beat, and how it sounds. Clocks of a device and a computer that drift apart by 2 ms are followed by one step of that size, which was only calculated: here it would take more than an hour.

## Questions

1. **Is the moment when the device gets the sound, or when it is heard?** Proposal, and built like that: when the device gets it. A sound with `at` is then heard as late as one without it at best, 28 ms here, so a beat and a click fit together, and the distances are exact in any case. The other way would fit the picture better, but a sound would have to be asked for earlier than the way to the ear takes, which is 0.2 s or more without a wire and which programs don't know. If a program needs to fit a picture to the sound, it could be told the latency later.
2. **May the first beat after a silence be late?** Proposal, and built like that: yes, up to 200 ms, and then it is left out. The device is closed after 5 s of silence and has to be opened. Asked for 37 ms ahead, the first beat came 3 to 11 ms later than the others in three tries, and with 250 or 500 ms ahead it was in time. Devices that take longer exist: earlier this night, opening took up to 223 ms. Moving all beats instead would break the agreement about the moment. The description of `sounds.play` should tell programs to begin half a second ahead.

## For others

- **`docs/design/additions.md`, section 15**, still says "No result and no `stop`", and section 20 says otherwise. Proposal: "`sounds.play` gives a `Playing`. `playing.stop(fade: 20ms)` ends it, also before it has begun. With `at:` it begins at that moment. One that would begin more than 200ms late is left out. Those that wait don't count among the 32."
- **The connection with `mosaic_rt`**, built in the cloud: `clock.now()` stands still within a turn, so the runtime has to turn a `Moment` into an `Instant` by the same pair of clocks each time, or the beat gets the error of every conversion.
- **`background_sound`** isn't in the crate. It never knows whether a window is visible, so the runtime has to hold sounds back.
- **`TestSounds`** needs the moment and the end of each sound besides `played`, or a metronome can't be tested.
