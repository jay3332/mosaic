# Keys that are let go, and whether anybody is looking

Status: working
Updated: 2026-12-28 11:55 UTC
Paths: `crates/mosaic_scene/src/input`, `crates/mosaic_js/runtime/src/focus.js`, `crates/mosaic_check/src/problems/keys.rs`, `crates/mosaic_tui/src/run/input.rs`, `std/ui/views.mos`, `std/core/test.mos`

[Section 14 of the additions](../../design/additions.md#14-is-anybody-looking-and-keys-that-are-let-go). The first half is written: `on key_up` with `view.hold` and `view.release`. The second half isn't begun: `window.visible`, `window.active`, `view.hide` and `view.show`.

## Done

- **The rule** is the same everywhere, and in chapter 13. The view whose `key` handler gave `true` holds the key. It gets `key_up` once: when the key goes up, when the window loses the keyboard, or after a turn when keys no longer get to the view, because the focus has left it or something in the chain is `disabled` or `inert`. A view that is removed gets nothing. `blur` and `focus` come first. `k` is the key as it was pressed, with `repeated` false, so the same test finds it in both handlers.
- **The scene** remembers the keys (`Input::KeyUp`, `check_keys`). The interpreter, compiled programs, the preview, the playground and C get it from there. `mosaic_key` of the C interface is a key that goes down and up.
- **The web**: `keyup`, `focusin`, `focusout` and `blur` of the window. All of it belongs to a new part `RELEASE` of the runtime, so nothing is added to a page without `on key_up`.
- **Terminals**: with Kitty's protocol a key is let go when the terminal says so. Enter, Tab, Backspace and signs are let go right after `key`, as all keys are without the protocol.
- **Macs** don't tell a page about other keys that go up while Command is held. There all keys are let go together with Command.
- **`key_up.unused`** (warning): neither the view nor one of its gestures has `on key`. For a use of a component its outermost view counts, too.
- **Tests**: `press` does both. `hold` doesn't repeat, and `release` of a key that isn't held does nothing.

## How it was tested

Nearly not at all: this machine can't compile the crates. `mosaic_abi` and `mosaic_syntax` pass `cargo check`. `key_up.mos` was only checked with an older `mosaic`, with other names in place of the new ones. The new tests haven't run yet: `key_up.mos` in the interpreter and on the web, three tests in `mosaic_scene`, one each in `mosaic_rt` and `mosaic_play`, a page test of the runtime, and a case for the message.

## Questions

None.

## For others

- **`Hands` in `packages/game`** can use `on key_up(k)` on the view that has its `on key`, and call `let_go` there. It doesn't need `on blur` for that any more. The `on key` has to give `true` for the keys that count.
- **Windows** gives a character without a key, as from the list of symbols, as a press without a release when no text field has the focus (`crates/mosaic_shell/src/windows/keyboard.rs`). If a view uses such a character, it holds it until the focus or the window changes.
- A terminal that says it has Kitty's protocol but never tells of releases would keep keys held in the same way. None is known.
- A gesture can't handle `key_up`. The view that has the gesture can.
