# The window comes back after signing in

Status: in progress
Updated: 2026-12-31 00:13 UTC
Paths: std/core/services.mos, crates/mosaic_interp/src/runtime/windows.rs, crates/mosaic_preview/src/preview.rs, crates/mosaic_rt/src/services/mod.rs, crates/mosaic_rt/src/front/desktop.rs, crates/mosaic_shell/src/apple/macos/window.rs, docs/design/sign-in.md

## Done

1. **When `work` of `arrivals.listen` has ended after an answer that came through its port, the window that was used last comes to the front**, once. Not for a wrong `state`, not when the task is cancelled, not when `work` ends for another reason such as its own time limit, and not if a window of the program has the keyboard. `sign_in` uses `listen`, so programs change nothing.
2. **No new function in the interface.** The intrinsic `open_window(-1)` stands for that window, and `mos_window_of_app` takes the number as it is. `MOS_INTERFACE` stays 67.
3. **`Shell::focus_window` is reused**, as for a message that was clicked. On macOS it now also calls `requestUserAttention`, because the system can refuse the front since macOS 14: the icon in the Dock moves for a second. That helps the other uses too, and does nothing in a program that is in front.
4. What each system allows, with links to its documentation, is in `docs/design/sign-in.md`.

## How it was tested

- `the_window_comes_back_when_the_answer_is_there` in `mosaic_preview`: an app with two windows, a real connection for the browser, a wrong `state`, the right one, and one while the window is in front. Written, not run yet.
- Not tested: which window `Program::come_back` in `front/desktop.rs` takes in a built program. `mosaic_rt` has no stand-in for `Shell`, whose only inside is the real system, and one just for this would be more code than the choice.
- Not tested: what people see on each system. That needs a desktop with a browser in front.

## Left

- With `schemes`, the system opens the address with the program, and the *first* window comes to the front as before, also if another one began the signing in.
