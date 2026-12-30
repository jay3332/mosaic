# Controls that a finger feels

Status: working
Updated: 2026-12-30 07:03 UTC
Paths: std/ui/fields.mos, std/ui/lists.mos, docs/design/haptics.md, crates/mosaic_interp/tests/library/control_taps.mos

`Switch`, `Slider` at its ends, `PullToRefresh` and `SwipeRow` give the finger a short tap on phones. What the systems do, with sources, and why each control does or doesn't is in [haptics.md](../../design/haptics.md#controls-that-tap-by-themselves).

## Done

- A `Switch` that a finger turns: `.selection`. A `Slider` that a finger brings to an end, a `PullToRefresh` that would refresh if the finger let go, and a `SwipeRow` that would do its last action: `.impact`, once each time it gets there.
- Nothing for a mouse, a pen, keys, assistive technology, or a value that the program changes.
- Nothing on pages, where there is only `navigator.vibrate`. Google advises to have no taps rather than that. `haptics.tap` of a program itself still does it there.
- `provide control_taps = false`, in the `app` or around some views, leaves them out. It is a context in `std.ui`.
- The person's own setting holds without our doing. Google writes that `performHapticFeedback` honors `HAPTIC_FEEDBACK_ENABLED`, and Apple that feedback only plays when the setting of the system is on. Our shells use just these functions, without a flag to ignore the setting.
- A finger that hardly moves in a test on a page (`pull`) now clicks as a finger, as in browsers and in the interpreter. Before, that click came from a mouse.
- The documentation of the four controls, a paragraph in the guide, a sentence for agents.

## How it was tested

With copies of the old and new controls in small programs and a finished command that is a little older than this branch, because nothing here is compiled yet:

- The four tests of `control_taps.mos` pass.
- Bytes of a page with one control, all files, plain and packed with gzip:

| | before | after | more |
| --- | --- | --- | --- |
| `Switch` | 11025, 5364 | 11025, 5364 | 0, 0 |
| `PullToRefresh` | 13623, 6363 | 13623, 6363 | 0, 0 |
| `Slider` | 19838, 9333 | 19848, 9340 | 10, 7 |
| `SwipeRow` | 53989, 22648 | 53998, 22652 | 9, 4 |

- `mosaic audit` counts only what the program itself says, so `on pointer_down` in the library's `Slider` asks nobody a new question.

## Not confirmed

- That anything is felt on a phone, and whether it is too much or too little there.
- The test in Rust that pushes a row with a finger (`a_finger_feels_how_far_it_has_pushed_a_row`), and all tests with the library itself instead of copies.
- What it adds to a native program. A program with one of the four now has the call to the shell's tap.

## Questions

- **Carrying things, and a finger that rests** until `on long_press` or `on context_menu` begins: iPhones and lists on Android tap there, and Android does it for every long press. No control of the library hears when that happens. It would be one call where the scene and the runtime of pages notice it, for all views alike, but `control_taps` would have to be known there. I propose it as a task of its own.

## For others

- A component inside of another program now sends `"tap"` to `mosaic_on_ask` when it has one of these controls. The views for iOS and Android do it by themselves, and anybody else can leave it.
- The command of `eba3f9c84` can't build pages: "ruler.js, line 65 … expected names in `{ … }`". `32e4eac60` has repaired that.
