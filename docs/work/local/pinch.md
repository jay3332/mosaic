# Zooming with two fingers

Status: working
Updated: 2026-12-30 07:57 UTC
Paths: std/ui/zoom.mos, std/ui/scene3d.mos, std/ui/panes.mos, std/core/input.mos, std/core/test.mos, crates/mosaic_scene/src/input/wheel.rs, crates/mosaic_check/src/body/view/guard.rs, crates/mosaic_js/runtime/src/event.js, crates/mosaic_js/runtime/src/hands.js, docs/design/pinch.md

What a program writes and why is in [pinch.md](../../design/pinch.md).

## Done

- **`Zoomable`** in `std.ui`: a picture, a plan or a table that people enlarge in its place. Two fingers, the wheel with Control or Command, a double click, two buttons, and the keys `+`, `-`, `0` and the arrows.
- **`Pinch`**, the gesture behind it, for a canvas or a map of one's own, with `Pinched` and `Zoom` for the arithmetic. `Scene3D` and `PhotoViewer` had a gesture each, and use this one now.
- **A handler for `wheel` can have a condition**, as one for `key`. Whoever uses the wheel is the last to get it, also within one view. Before, a gesture that listened in one phase kept windows from scrolling in the others, against 12-13.5, and on pages a gesture and the view's own handler both heard it. A `Wheel` has a `position`.
- **Trackpads**: two fingers are a wheel with Control, as browsers and Windows send it. The shell for macOS makes that of `magnifyWithEvent:`, and pages of Safari's `gesturechange`. Nothing scrolls with Control any more, so a list stays when two fingers move apart over it.
- **The page stays zoomable.** Two fingers beside such a view, and the keys with Control or Command, are the browser's. `PhotoViewer` took Control and `+` from it, and doesn't now.
- **Tests**: `found.pinch(2)`, `found.scroll(by, modifiers: …)`, and `pinch "Plan" 2` in `mosaic try`, in the interpreter, natively and on pages.
- **A tap when a carried thing comes loose** after a finger has rested on it: `.impact`, from the scene, in programs for iOS and Android. A grip, a mouse, a pen and keys don't tap, and neither do pages.
- Specification, guide, skills, gallery, a preview for the site.

## How it was tested

Nothing here was compiled yet. With the finished command of `local/six` and a copy of `zoom.mos` in a program (its wheel handler without the condition, which that command doesn't know):

- The two tests in `zoom.mos` and three of `zooming.mos` pass. A fourth fails only at the line that needs the condition, and the other tests need `pinch` or a wheel with Control, which that command can't do.
- The programs of the guide and the preview have no problems, and `mosaic fmt` changes nothing in the new files.

## Not confirmed

- Everything on a real screen or trackpad: two fingers on phones, `magnifyWithEvent:`, Safari, Windows.
- In Safari on an iPhone, two taps may also enlarge the page. `touch-action: manipulation` on the view would keep it from that, and isn't set.
- That the tap when something comes loose is felt, and is strong enough.

## Questions

- **`control_taps` doesn't reach the tap of a carried thing**, because the scene knows no contexts. I propose that the checker gives a view with `carry` a property `carry_taps` with the value of `control_taps` at that place, only in programs that `provide` it. It is written down in [haptics.md](../../design/haptics.md#controls-that-tap-by-themselves).

## For others

- `MOS_INTERFACE` is 57. `SceneView` has lost `wheel_zooms` and `wheel_zoom`.
- X11, Wayland and an iPad with a trackpad tell of two fingers in ways of their own (XInput 2.4, `zwp_pointer_gestures_v1`, `UIPinchGestureRecognizer`). The shells don't ask for them.
