# A faster `mosaic audit`

Status: working
Updated: 2026-12-30 10:39 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_tools/src/stage/script.rs, crates/mosaic_interp/src/tools/session.rs, crates/mosaic_scene/src/pixels.rs, crates/mosaic_cli/src/progress.rs

## Where the time went

Measured with the command of `c38f31675` on a computer with two processors.

- **`uptime`: 55 to 60 s.** Trying the program took 42 to 45 s, making a program for each of its 146 tests 10.4 s, and checking it 2.5 s. Only about 25 tests have a window.
- The app started eight times, and each test ran four times, or eight if something runs when it goes away. A full screen computes its data for 0.4 to 0.9 s at each start, so one such test took 5 to 8 s.
- Painting for the contrast takes 5 to 6 ms for a million pixels, and the presses of Tab nearly nothing.
- `jetsnack` took 14.8 s, `todo` 3.3 s, small programs about one second.
- `glass` calls a function of the program for each pixel of its window, which takes 8 to 10 s for one look. `ray_weekend` and `fluid` compute in every frame, so each second that the audit waits costs many of theirs.

## Done

- **One program for all tests** (`stage/script.rs`), where each test had its own.
- **Each test runs once** (`audit/states.rs`). The audit looks at its end with one thing around it after the other. In between it goes back, and compares the state and all views with what they were at first. Only if something is different, the test runs again.
- **Several threads**, up to eight, each with a copy of the program. What is found doesn't depend on them: judging goes in the old order, and so does what is tried at the pointer, because that counts for all states together.
- **Programs that paint for long.** A drawing with `pixel` that would take more than two million steps isn't painted, and nothing is said about the contrast of what is on it. The way with Tab through a state ends after 20 million steps. The answer has a line `not tried` for both.
- **It says what it does**: the bar has the name of the state that is being tried. Without a terminal there is a line on stderr after 5 s, and then every 20 s. `--quiet` and `--json` leave it out.

## How it was tested

- Nothing of it was compiled or run yet. New tests are in `mosaic_scene`, `mosaic_interp`, `mosaic_tools` and `mosaic_cli`.

## Left

- Compare the findings of the fourteen programs before and after, and measure the five programs above again.
