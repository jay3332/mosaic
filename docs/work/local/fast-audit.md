# A faster `mosaic audit`

Status: working
Updated: 2026-12-30 17:52 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_tools/src/stage, crates/mosaic_interp/src/tools/session.rs, crates/mosaic_interp/src/runtime/pixels.rs, crates/mosaic_scene/src/pixels.rs, crates/mosaic_scene/src/input/focus.rs, crates/mosaic_cli/src/progress.rs

## Done

- **One program for all tests** (`stage/script.rs`), where each test had its own.
- **Each test runs once** (`audit/states.rs`). The audit looks at its end with one thing around it after the other. In between it goes back to the window that the test had, and compares the state, the views, the focus, the pointer and what is scrolled with what they were. Only if something is different, the test runs again.
- **Several threads**, up to eight, each with a copy of the program. What is found, and in which order, doesn't depend on them.
- **Programs that paint for long.** Three limits, and the answer says under `not tried` what wasn't looked at because of the first two:
  - A drawing with `pixel` that would take more than 1 million steps isn't painted, and nothing is said about the contrast of what is on it.
  - The way through a window with Tab and the pointer ends after 10 million steps.
  - A test that takes more than 10 million steps until its end only runs again if the program was stopped.
- **It says what it does**: the bar has the name of the state that is being tried. Without a terminal there is a line on stderr after 5 s, and then every 20 s. `--quiet` and `--json` leave it out.
- **Edges of controls under the pointer** (1.4.11), a commit of its own: in light and dark the pointer goes onto one field, checkbox, radio button and switch of each kind. The contrast of edges and icons now counts for 1.4.11. It was under 1.4.3, which is only about text.
