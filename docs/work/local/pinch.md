# Zooming with two fingers

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 09:57 UTC
Paths: std/ui/zoom.mos, std/ui/scene3d.mos, std/ui/panes.mos, std/core/input.mos, std/core/test.mos, crates/mosaic_scene/src/input/wheel.rs, crates/mosaic_check/src/body/view/guard.rs, crates/mosaic_js/runtime/src/event.js, crates/mosaic_js/runtime/src/hands.js, docs/design/pinch.md

What a program writes and why is in [pinch.md](../../design/pinch.md).

## Done

- **`Zoomable`** in `std.ui`: a picture, a plan or a table that people enlarge in its place. Two fingers, the wheel with Control or Command, a double click, two buttons, and the keys `+`, `-`, `0` and the arrows.
- **`Pinch`**, the gesture behind it, for a canvas or a map of one's own, with `Pinched` and `Zoom` for the arithmetic. `Scene3D` and `PhotoViewer` had a gesture each, and use this one now.
- **A handler for `wheel` can have a condition**, as one for `key`. Whoever uses the wheel is the last to get it, also within one view. Before, a gesture that listened in one phase kept windows from scrolling in the others, against 12-13.5, and on pages a gesture and the view's own handler both heard it. A `Wheel` has a `position`.
- **Trackpads**: two fingers are a wheel with Control, as browsers and Windows send it. The shell for macOS makes that of `magnifyWithEvent:`, and pages of Safari's `gesturechange`. Nothing scrolls with Control any more, so a list stays when two fingers move apart over it.
- **The page stays zoomable.** Two fingers beside such a view, and the keys with Control or Command, are the browser's. `PhotoViewer` took Control and `+` from it, and doesn't now.
- **Tests**: `found.pinch(2)`, `found.scroll(by, modifiers: …)`, and `pinch "Plan" 2` in `mosaic try`, in the interpreter, natively and on pages.
- **A tap when a carried thing comes loose** after a finger has rested on it: `.impact`, from the scene, in programs for iOS and Android. A grip, a mouse, a pen and keys don't tap, and neither do pages. `control_taps` doesn't reach it, which guide and design say: a hidden property for that would have taken more than fifty lines.
- Specification, guide, skills, gallery, a preview for the site.

## How it was tested

Tool run 52709340268 has passed for `9bfe29f0e`: the command for Linux compiles, with the scene, the native library and the shell for Linux in it. With its command:

- All eight tests of `zooming.mos` pass, and the corpus file, the changed `.mos` files and the guide's chapters 9 and 14 have no problems.
- It found a mistake: a default value in `scene3d.mos` named a property, so no page could be built. `16bd0da7e` repairs that and changes only this file. The command of `4b90c9a60` builds pages again. Before that it was tried in a copy of that command with the new text of the file put in: five programs with things in space pass their tests (`reach`, `rain`, `landing`, `chart`, `tower`), `zooming.mos` too, and 29 tests of a copy of `panes.mos`. `product` and `preview` need a model file, and `model` was refused as a single file, so those weren't tried.

The warning about `focus.to("photo-0")` is older than this work: the `panes.mos` of before gives it too. A photo alone has no strip, and `PhotoViewer` asked for it all the same. `8e8523872` repairs that, and the 29 tests of a copy pass without a warning.

A test in `mosaic_interp` still called `Hands::scroll` without the held keys (Try 52713601035), which is repaired in `local/six-together`. After that, every function, field and variant that this work changed was searched for in tests, examples, benches, `mosaic_fuzz`, C, Swift and Java, in the state of `bf28dc966`. Nothing else was left. That was reading, not compiling.

Tool run 52723558208 has passed for `4b90c9a60`. With its command the eight tests of `zooming.mos` and the twelve of `carrying.mos` pass, as do the nine of `reach.mos` in space, and the sizes below are measured.

In Try 52717257979 the tests of this work in `mosaic_interp`, `mosaic_js` and `mosaic_tools` passed, except `a_finger_feels_that_something_comes_loose`. The mistake was in the helper of those tests, `tests/common/lower.rs`: it gave each `on drop` a `Pointer`, whatever type the program says. `a0dc5f91c` repairs the helper, and no run has compiled that yet. The language itself does it right: a program with `carry: "a"` and `on drop(name: string)` passes its test with the command above. That is the interpreter; the same drop on a page and in a native program wasn't tried.

## Sizes

Scripts of a page in bytes, packed with gzip. The last column is measured with the command that Tool 52723558208 built from `4b90c9a60`. The two before it are from copies of an older command with the library of that time in it.

| Page | Before this work | First version | Before `6b3e1d954` | Now |
| --- | --- | --- | --- | --- |
| A button that counts | 1706 | 1706 | 1706 | 1706 |
| One `on wheel` | 1410 | 1595 | 1595 | 1595 |
| One `IconButton` | | | 7092 | 7092 |
| One `Zoomable` | | 12486 | 12052 | 10626 |
| The same with `buttons: false` | | | 7182 | 5683 |

What the runtime does for one `Zoomable`, as `mosaic build --explain-size` packs and names it:

| Part | First version | Now |
| --- | --- | --- |
| Layers, for the tooltips of the two buttons | 1.3 kB | 1.3 kB |
| Tooltips | 1.0 kB | 1.0 kB |
| Coming and going, for the tooltips | 858 B | 838 B |
| Presses and gestures | 863 B | 720 B |
| Focus and keys | 884 B | 629 B |
| Motions | 819 B | none |
| Wheels | 345 B | 343 B |
| Sizes of views | 233 B | 217 B |
| Clicks, the time, numbers, lists, colors, views as values | 312 B | 238 B |

`zoom.mos` itself went from 4.0 kB to 3.2 kB before packing, and `math.mos` from 667 bytes to none. About 3.2 kB of the packed script are the tooltips. A page with a single `IconButton` has them too, and they stay: they say in words what the buttons do.

What was left out, in `6b3e1d954`:

- **The speed of a finger that lets go.** Nobody needs it here. It is an event of its own now, `on let_go(velocity)`, and only a program that listens to it has the code. `Pinched` has lost `let_go` and `velocity`.
- **The exponential function** for the wheel, 664 bytes before packing. A fraction does nearly the same.
- **The code for springs**, when an `animate` that changes is never one, as in `if follows { .instant } else { motion.quick }`. This helps every such page.
- **Fields of events that a program never reads**: the letter by the layout of the keyboard (`Key.base`), counted clicks, and four more. This helps every page with `on key` or a `Pointer`.

The first version also kept the first screen out of the HTML, because each gesture with a wheel asked at once whether there is a touchscreen. It asks later now. The screen is there without the script, for which the script needs some bytes more.

## Not confirmed

- `a_finger_feels_that_something_comes_loose` with the repaired helper.
- The tests in browsers (`event.page.js`), and those in Rust outside of `mosaic_interp`, `mosaic_js` and `mosaic_tools`: no result of them is known here.
- The shell for macOS, the part of `mosaic_fuzz` that makes programs with a wheel, and the native library as a file of its own: no run of this branch has compiled those.
- Everything on a real screen or trackpad: two fingers on phones, `magnifyWithEvent:`, Safari, Windows.
- In Safari on an iPhone, two taps may also enlarge the page. `touch-action: manipulation` on the view would keep it from that, and isn't set.
- That the tap when something comes loose is felt, and is strong enough.

## Questions

None.

## For others

- `6b3e1d954` changes the generator for pages (`runtime.rs`, `motions.rs`, `css/motion.rs`). It needs a Tool, and `left_out.rs` and the unit tests of `mosaic_js` belong to it.
- `Pinched` has no `let_go` and no `velocity` any more: `on let_go(velocity)` of `Pinch` has taken their place.
- `MOS_INTERFACE` is 63. `SceneView` has lost `wheel_zooms` and `wheel_zoom`.
- X11, Wayland and an iPad with a trackpad tell of two fingers in ways of their own (XInput 2.4, `zwp_pointer_gestures_v1`, `UIPinchGestureRecognizer`). The shells don't ask for them.
