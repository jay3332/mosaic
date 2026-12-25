# Sound on a Mac

Status: ready
Updated: 2026-12-25 05:11 UTC
Paths: `crates/mosaic_media`

On a Mac with an M1 Max and macOS 26.3. The code for Apple's systems ran for the first time, and played at once. What was wrong was mostly around it, and three of the mistakes were on every system.

## Done

Each is a commit of its own, with a test unless it says otherwise.

1. **After five seconds of silence, nothing that was begun could be heard any more, on every system.** The device is closed then. A player that began while it was closed never heard which rate the device has, and waited for ever with `is_waiting`. Only `resume` of an old player worked. The second song of most programs would have been silent.
2. **The place of a player moved while it was paused**, on every device that says how long the way to the ear is: 28 times in 0.4 s, back and forth by up to three frames. It could also go back while it played. Now it never goes back, the last frames before a pause count as heard when they are, and then it stands.
3. **The latency was 14 ms too short on the Mac's own loudspeakers.** They have 70 frames in the device and 690 in its stream, and only the device was asked. Now it is 28 ms in all, as the system says.
4. **A player woke up 43 times a second**, on every system. Once its ring had been full, it topped it up by one piece each time. Now it fills half of it at once and sleeps for 0.7 s.
5. **The example `play` had no media keys and was missing in Control Center.** MediaPlayer does everything through the loop of the first thread, and the example waited there for a channel. It turns the loop now, and the documentation of `Controls` and the README say that it is needed. A program with a window does so anyway. Tried by hand, no test.
6. **A damaged part in the middle of a file ended the sound there, on Apple's systems only**, without a problem in `state`. A song of 20 s with a hole of 20 kB was over after 8.6 s. AudioToolbox reports an error there, or says that the file is over. Now that part is silent, and what comes after it is where it belongs. If nothing can be read any more, it still ends at once. `tests/files/tone-6s.m4a` is new, 17 kB, a tone made with `afconvert`.
7. Tests for the Mac: the callback of the real device with silence, all seven commands, and what Control Center is given, with its picture. They call the commands inside the process, so they take nobody's place in Control Center. Where there is no output, the one for the device does nothing.

## How it was tested

The Mac was very loaded all the time, with a load of 170 to 280 on 10 cores. No dropout was seen: the place never fell behind. About 40 seconds were audible, everything else was silence or had the volume 0.

- `cargo test -p mosaic_media`: 64 tests, twice with the final code after taking in the shared branch, and four times just before the last correction (6). All passed. Clippy for macOS, iOS, Windows and Linux.
- **Start:** 130 ms for the first sound of a program, 50 ms when the device was closed, 20 ms while it is open. A jump arrives after 21 ms, resuming after 11 to 25.
- **Place:** over 30 s it is at most 10 ms, one buffer, behind the clock of the computer, and doesn't drift. A track of 2 s ended after 2.10 s, start included.
- **Rates** of 22,050, 44,100 and 96,000 on a device with 48,000, one after the other, with pause, jump, volume, speed and a short sound over them.
- **Quickly many times:** 500 beginnings in under a second, 80 whole `Sound`s dropped while they played. The slowest drop took 0.2 ms, once 3 ms. The threads are gone afterwards, and memory stays at 20 MB. 16 players at once stay together to the millisecond. A program that is killed while it plays leaves nothing running.
- **Another default output**, eleven times to a virtual device with 44,100 Hz and once to a display, and back each time: it goes on from the same place after 0.1 to 0.4 s, nearly all of it in the system's own change. Opening the device again for its rate adds about 50 ms. Once it took 2.9 s, the very first time that the virtual device was used, and never again.
- **Cost**, silence in WAV, compared with a bare output unit without this crate:

| | Processor time in a second | Timers that woke it | Memory |
| --- | --- | --- | --- |
| Bare | 1.6 ms | 0.15 | 4.2 MB |
| Before | 7.1 ms | 58 | 5.7 MB, the same over 200 s |
| Now | 4.9 ms | 5 | 5.6 MB |
| Now, 6 s after a pause | 0.04 ms | 0.4, and the probe is part of that | 5.7 MB |

- **Sleep:** the system keeps the Mac awake while it plays, and lets it sleep as soon as the device is closed.
- **Control Center:** the system, asked from another process, shows title, length, place, speed and picture, both for a bundled program and a bare one. After `show(None)` or the end of the program, the entry of another program came back each time. A real `pause` that was sent through the system arrived, in a program with a bundle and in the example. The other six commands were called inside the process only, because through the system they could have reached that other program.
- **What AudioToolbox decodes:** AAC in M4A, MP4, 3GP and without a container, HE-AAC, mono, six channels, ALAC, AIFF, IMA4, CAF and Opus. 40 random jumps in each arrive at the right frame, lengths are exact, and the channels of 5.1 go where they belong. 37,168 files with random damage, 11,477 of them with the final code: no crash and no hang, and none took longer than 0.2 s.
- **Broken files:** missing is `NotFound`, text, an empty file and an M4A that was cut in half are `Unsupported`, a folder is `Failed`. Apple's own `afinfo` refuses that M4A too.

**What only a person can check**, with `cargo run --release -p mosaic_media --example play -- a.mp3 b.mp3`:

1. Control Center: the entry has the name of the file, "Somebody", a bar that moves, and after typing `cover <picture>` the picture. Its buttons for play, pause, next and back work, and so does dragging the bar.
2. The keys F7, F8 and F9, and the button of headphones: the terminal prints `Previous`, `Toggle` or `Pause`, `Next`.
3. Pull out headphones while it plays: it should go on from the loudspeakers after about half a second (see question 2).
4. Choose Bluetooth headphones in the sound menu while it plays: it goes on there. Type `pause` and `resume`: nothing cracks.
5. Close the lid or choose Sleep while it plays, and wake it after a minute: it should go on by itself within a few seconds, from where it was.
6. Type `pause`, wait ten seconds, `resume`: no crack when the device closes and opens.

**Not verified:** a Mac without any output, a device that disappears, the changed rate of a device that stays the default, sleep, Bluetooth, and everything on iPhones, which only compiles.

## Questions

1. **A short sound on an output that starts slowly is never heard.** With a display as the output, a bare unit takes 230 ms to start and the first sound of a program was ready after 340 to 570 ms. What is over 200 ms late is left out. So a click that comes more than five seconds after the last one is always silent there. Section 15 says "if the data isn't there within 200ms", which could mean only the file. Shall the time that the device takes not count? The click would be 0.25 to 0.5 s late there, once. I left it as it is.
2. When headphones are pulled out, an iPhone gets `Pause`, and a Mac plays on over the loudspeakers, as the README says. Shall the Mac pause too? I left it as it is.

## For others

- `sounds.play(at:)` and `Playing`, which the board gives to `media-mac`, are not in here: this was only about running what exists.
- **For `second-look` at `mosaic_media`:** `play/engine.rs`, `play/feed.rs`, `play/track.rs`, `play/ring.rs` and `output/apple.rs` changed here. Not looked at: a 17th player at once gets no place in the mixer.
- **For all who measure memory on a Mac:** a large `Vec` that was made and freed in another thread still counts in the footprint. It looks like a leak of the whole size each time, and a program of ten lines without this crate does the same.
