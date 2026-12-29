# Keys that are let go, and whether anybody is looking

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `crates/mosaic_scene/src/input`, `crates/mosaic_interp/src/runtime/windows.rs`, `crates/mosaic_js/runtime/src/{focus,env,hands}.js`, `crates/mosaic_js/src/code/view/surroundings.rs`, `crates/mosaic_c/runtime/src/inst.c`, `crates/mosaic_rt/src/turns.rs`, `crates/mosaic_rt/src/front`, `crates/mosaic_shell/src/event.rs`, `crates/mosaic_preview/src/shown.rs`, `crates/mosaic_prove/src/exec/cells.rs`, `std/core/test.mos`

[Section 14 of the additions](../../design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go), both halves: `on key_up` with `view.hold` and `view.release`, and `window.visible` and `window.active` with `view.hide` and `view.show`. Everything is written, and nearly nothing has been compiled.

## Done: keys that are let go

- **The rule** is the same everywhere, and in chapter 13. The view whose `key` handler gave `true` holds the key. It gets `key_up` once: when the key goes up, when the window loses the keyboard, or after a turn when keys no longer get to the view, because the focus has left it or something in the chain is `disabled` or `inert`. A view that is removed gets nothing. `blur` and `focus` come first. `k` is the key as it was pressed, with `repeated` false, so the same test finds it in both handlers.
- **The scene** remembers the keys (`Input::KeyUp`, `check_keys`). The interpreter, compiled programs, the preview, the playground and C get it from there. `mosaic_key` of the C interface is a key that goes down and up.
- **The web**: `keyup`, `focusin`, `focusout` and `blur` of the window. All of it belongs to a new part `RELEASE` of the runtime, so nothing is added to a page without `on key_up`.
- **Terminals**: with Kitty's protocol a key is let go when the terminal says so. Enter, Tab, Backspace and signs are let go right after `key`, as all keys are without the protocol.
- **Macs** don't tell a page about other keys that go up while Command is held. There all keys are let go together with Command.
- **`key_up.unused`** (warning): neither the view nor one of its gestures has `on key`. For a use of a component its outermost view counts, too.
- **Tests**: `press` does both. `hold` doesn't repeat, and `release` of a key that isn't held does nothing.

## Done: whether anybody is looking

- **The facts** are cells of components and of services, and chapter 20 says what they mean. For a service they are true if they are for any window. While no window is open they stay as they were, so nothing happens at the end of a program.
- **The order** is the same everywhere: first a turn with the new facts, then held keys are let go. So `on key_up` already sees that the window is hidden. The focus stays where it is, and there is no `blur`.
- **One input more** for the scene, `Input::WindowShown`, beside `WindowFocus`. The interpreter and `mosaic_rt` keep "shown" and "has the keyboard", and `active` is both. When a window gets the keyboard, the others of the program lose it.
- **The web**: `visibilitychange`, and `focus` and `blur` of the window. It is a part of its own in `env.js` (`sight`, `lookOut`), so a page that doesn't ask doesn't grow. For a page that is made at build time, both are true; if the page isn't in front when it is opened, it is made anew by its script, as for other things that the HTML assumes.
- **Desktops and phones**: the state of the window, and `Suspended` and `Resumed`. The turn has ended when the system gets its answer. macOS also calls a window hidden that others cover: `WindowState` has `covered` for that, and such a window is visible.
- **Terminals**: the focus, if the terminal reports it, and Ctrl+Z.
- **C**: `mosaic_visible(view, …)` beside `mosaic_focus`, and `mos_around_everywhere` for services. `MOS_INTERFACE` is 21.
- **The prover** takes both as unknown, with `active` only if `visible`. For a service another window can make them true. `mosaic states` doesn't replay runs in a window that nobody looks at, and says so.
- **Tests**: `hide` and `show` change both facts in one turn. Each window of a test has its own.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Nearly not at all: this machine can't compile the crates. `mosaic_abi` and `mosaic_syntax` passed `cargo check` for the first half; the second changes nothing in crates that can be checked here. `key_up.mos` and `looking.mos` were only tried with an older `mosaic`, with other names or a service in place of what is new.

These tests are new and have never run: `key_up.mos` and `looking.mos` in the interpreter, on the web and in native programs; tests in `mosaic_scene`, `mosaic_play`, `mosaic_rt` and `mosaic_lsp`; page tests in `event.page.js` and `leak.page.js`; `places.c` of the runtime for C; cases in `state.txt` and for `key_up.unused`. The parts for macOS, iOS, Android, Windows and Wayland were only read.

## Questions

1. **An `<iframe>` in the page has the focus.** Then `window.active` is false, because the page doesn't get the keys. Is that right for a page with a map or a video in it?
2. **Only the keyboard is gone.** `view.hide()` changes both facts, so a test can't show a window that is visible and not active. Should there be something like `view.leave()`?
3. **Wayland** says "suspended" for minimized, covered and on another desktop alike. There a window that is covered completely counts as hidden.
4. **A program that starts in the background** begins with both true in native programs, and hears right afterwards that it isn't so. On the web it knows from the start.

## For others

- **`MOS_INTERFACE`** went from 20 to 21, in `mosaic.h` and in `abi.rs`. If another branch did the same, the joined state needs 22.
- **`Hands` in `packages/game`** can use `on key_up(k)` on the view that has its `on key`, and call `let_go` there. It doesn't need `on blur` for that any more. The `on key` has to give `true` for the keys that count.
- **Windows** gives a character without a key, as from the list of symbols, as a press without a release when no text field has the focus (`crates/mosaic_shell/src/windows/keyboard.rs`). If a view uses such a character, it holds it until the focus or the window changes.
- A terminal that says it has Kitty's protocol but never tells of releases would keep keys held in the same way. None is known.
- A gesture can't handle `key_up`. The view that has the gesture can.
