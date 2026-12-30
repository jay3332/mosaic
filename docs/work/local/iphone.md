# What a test on iPhone and iPad found

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: crates/mosaic_shell/src/apple, crates/mosaic_scene/src/access, the setting `text_scale` of an `app` in all crates that know settings, std/ui/fields.mos, std/ui/pickers.mos, examples

## Where it stopped, 2026-12-30 06:48 UTC

Everything here is in `local/menus`. The simulator of the iPhone passed in run 52692974779. That of the iPad was still running. Two tests of `mosaic_scene` for it fail now, see the handover.

Whoever goes on: read [the handover](https://github.com/jay3332/mosaic/blob/local/menus/docs/work/local/handover.md) first.

The report of the test is [ios-simulator-2026-12-29.md](../findings/ios-simulator-2026-12-29.md). Each finding was looked up in the code before anything was changed. There was no Mac for this work: what is said about UIKit comes from the source of `accesskit_ios` 0.3.0 and our shell, which compiles for `aarch64-apple-ios` with and without `accessibility`. Nothing of it has run on an iPhone or in a simulator yet.

## 1. The size of text

It was ignored because nothing in the language asked for it. Our shell had the size all along, also when it changes. Now an app says `text_scale = system.text_scale`, as [asks-the-system.md](../../design/asks-the-system.md) has it, and `mosaic new` writes that line.

- Six steps, 1, 1.15, 1.3, 1.5, 1.75 and 2. A program takes the nearest one. The design left open how the values get into a native program: the compiler works out the themes once for each step, so nothing is calculated while it runs, and tokens made from others follow. `mosaic prove` tries all steps.
- `system.text_scale` can't be read anywhere else yet, and not be calculated with. That is the smaller solution, and enough for this.
- `MOS_INTERFACE` is 48, for `size_themes` at the end of `mos_app`.
- On pages, in terminals, on macOS and on chips the setting is accepted and changes nothing: browsers make their texts larger by themselves, and the others have no such size.
- **Size.** `settings` as a program for Linux: 3,227,800 bytes without the setting and 3,252,376 with it, so 24.6 kB more (25.8 kB with `--optimize size`). Packed as an AppImage it is 4 kB. Not measured for iOS, where the tables are the same. For the web, all files are the same byte for byte.
- An optimized program that is interpreted had only the fonts themselves larger, and not what is made from them. That was a mistake of the new code, found by its test.
- **The library had heights in pixels** that stayed small beside larger widths: the box of a `Checkbox`, the circle in a `RadioGroup`, the thumb of a `Slider`, and icons in small and large buttons. They follow the theme now. With the usual theme and size nothing looks different.
- The setting is in `todo`, `settings`, `pomodoro` and `chat`, and in the templates `app`, `phone`, `dashboard` and `game`. Pictures of all of them were looked at in the usual and in double size, 390 px wide, and `dashboard` 1100 px wide. It isn't in `sketch`, where undo and redo leave the screen at double size, nor in `album`, which has no `app`. The larger examples weren't looked at.

## 2. What VoiceOver gets

UIKit has no roles, only a few traits. `accesskit_ios` makes traits from few of our roles. `mosaic_scene/src/access/uikit.rs` now changes the tree for iOS alone:

| Found | Cause | Now |
|---|---|---|
| Radios, segments and swatches are a `Switch` | the library makes a switch of everything that is on or off | a button that is selected or not, as the segments of the system are |
| `Select` is `Other` | no trait for a combo box | a button with what is chosen as its value |
| `role: .status` is `Other` | no trait for it | a static text that changes often |
| The frame of a text field is that of the line in it | our tree gave the place of the inner view | the box around it that takes presses for it |
| What is scrolled out of sight has no height | our tree cuts places at the edge of the window, which is right for other systems | its real place |

**Where the report is wrong.** Headings have the trait `Header`, and sliders the trait `Adjustable` with one step up and down for a swipe. The library sets both, and our tree gives it what it needs. XCUITest has no type for either and calls them `Other`. VoiceOver reads traits and not these types. That is read in the source and not heard.

The report also says that a `Slider` needs `float`. It takes an `int`, a `px` and a `Duration`, too, and the guide could show that.

**What the library can't do.** It has one kind of text field, so a `TextArea` is a `TextField` there. Our side can't change this without a fork.

**Names.** `input` and `choice` are ids inside our library that are passed on as identifiers. Tests of apps find fields by their label. An own identifier for a field is an open point, see below.

## 3. A text field that UIKit knows to be edited

`accesskit_ios` shows a field as having the keyboard only after the shell has named the view that gets the text, with `set_text_input_view`. Our shell never did. Now it does when that view gets or loses the keys. The view is one point large, because assistive technology passes over views without a size, uses the text positions of the library, and says dots for a password.

That wasn't enough: in the simulators of the iPhone and the iPad, `typeText` refused with "Neither element nor any descendant has keyboard focus". So the test asks for the right thing, and the program was wrong. The library takes the first tree by itself when the system asks for it, and our window learned which item has the focus only from later changes. A program that changed nothing after that never named the view. Now the first tree tells it, too.

That the keyboard was outside of the screen isn't a mistake of ours, as far as can be said without a Mac: the simulator with a window takes the keyboard of the Mac for one that is connected, and iOS shows none then. Without a window, and on two other devices, it was there.

## 4. The blank first picture of `sketch`

**The cause isn't known, and this isn't a repair of it.** It was seen once, 2 s after the first start after an installation, and may have been a slow start. The way from the start to the first frame was read:

- A window without a size at the start draws when it gets one.
- A frame that is asked for while the window is hidden stays wanted.
- When Metal has no place to draw into, another frame is asked for, and also when the graphics are ready.
- One hole: without memory for the picture, the frame was forgotten, and the window stayed as it was until the program had something new. Now it stays wanted. Nothing says that this happened on the iPad.

To find out more, `phone.py` could take one picture each second after a first start on an iPad.

## 5. `pomodoro` on its side

With little height, the buttons are beside the ring. A window that is too small for both scrolls. A test has the size of a phone on its side.

## 6. Touch targets: designed, not built

The report is right: controls are 24 to 36 px high, and there is nothing that takes a press beside one. This needs `mosaic_scene/src/input/hit.rs`, which is being worked on elsewhere, and `focus.js` for pages. The design:

1. Only for a `pointer_down` of a finger. Mouse and pen stay exact, and the look and the layout stay as they are.
2. First the view is found as today. If it, or something around it up to the layer, hears `click` or a gesture or takes the focus, call the innermost one *hit*.
3. Candidates are views in the same layer that hear `click` or take the focus, aren't disabled or inert, and are narrower or lower than 44 px. The area of each is its box, grown evenly at both sides to 44 px, and cut where a `Scroll` cuts it.
4. A candidate whose area has the point wins if there is no *hit*, or if the candidate is inside of *hit*, as a button in a row that can be pressed. A *hit* that isn't around it always wins, so nothing takes a press from what is under the finger.
5. Among several, the one whose box is nearest to the point wins, and the one in front if two are equally near. Between two buttons that are 8 px apart, each gets the nearer 4 px.
6. The press then goes on as if it had begun at the nearest point of the box: `pressed` and `click` go to that view. It is let go outside when the finger leaves the grown area, and not the box.
7. The layers behind the frontmost one at the point never have candidates.

Tests: two buttons of 28 px with a gap of 8 px, pressed at 3 px and 5 px in the gap; a button in a row with `on click`; a button at the edge of a `Scroll`; the same with a mouse, where the gap stays empty.

## 7. A drag that begins on a field

The scene was right: a finger gives the focus when it is lifted. The library gave it itself, with `on pointer_down => focus.to("input")`. Now it does that only for mouse and pen, and for a finger with `pointer_up`, which doesn't come when a scroll has taken the finger. `input` wasn't changed. A page with a text field gets the code that says what kind of pointer pressed it, which is less than 1 kB.

## 8. The highlight in an open `Select`

A finger never hovers. The highlight was the mark of the arrow keys, which stands on the chosen or the first entry when the list opens. After a finger has opened the list, it appears with the first key now. `input` wasn't changed.

## 9. `NSPOSIXErrorDomain` 3 after an installation

This comes from the simulator. `phone.py` tries three times, only for this error, and says so. It also takes a second picture with a large size of text.

## How it was tested

On Linux:

- Size of text: what the checker says (`tests/cases/apps.txt`), programs in the interpreter as they are and optimized (`mosaic_interp/tests/people.rs`), a native program beside the interpreter with the same pictures, while the size changes, together with a dark window and themes of parts (`mosaic_c/tests/programs/larger.mos`), and the prover (`mosaic_prove/tests/direction.rs`).
- Fields and lists with a finger and with a mouse: `mosaic_interp/tests/people.rs`.
- The tree for UIKit: `mosaic_scene/src/tests/kit.rs`, which looks at it as the library reads it. What UIKit makes of it isn't tested there.
- `pomodoro`: a test in the example, and pictures of both directions.

The iOS shell only compiles here. `testTyping` in `mosaic_shell/tests/phones/ios/Tests.swift` is new and hasn't run: it writes with `typeText` into a field of the probe.

After the merge with the shared branch, `cargo check --workspace --tests` has no errors, and these pass: `mosaic_ir`, `mosaic_check`, `mosaic_rt`, `mosaic_tools`, `mosaic_lsp` (with one thread), `mosaic_tui`, `views` of `mosaic_js`, `programs` of `mosaic_c`, and the changed parts of `mosaic_interp`, `mosaic_prove` and `mosaic_scene`. Not run after the merge: the other tests of `mosaic_js` except for `the_library_2`, the other tests of `mosaic_c`, `mosaic_preview`, `mosaic_cli` and `mosaic_fuzz`.

## Open

- `testTyping` has to pass on the simulators with the repair of section 3. It compiles for iOS and hasn't run there. If the field still doesn't have the keyboard, the next question is what `accesskit_ios` says for a field whose view is known.
- The blank first picture of `sketch`: the job that starts examples on iOS passed, and its log says nothing about it.


- Everything on iOS has to be seen on a Mac: `typeText`, traits, frames, a change of the text size, the two pictures of `phone.py`.
- Touch targets, as designed above.
- Scrolling with three fingers of VoiceOver. The library asks for `ScrollUp`, `ScrollDown` and so on, and our tree doesn't offer them. Design: items in a `Scroll` offer those directions that can go on, and one of them scrolls by 80% of the visible part, as a wheel does. On iOS the directions mean the opposite of those on Android.

## Questions

Matters of taste. Nothing of this is built.

1. **Should phones follow the size of text without the setting?** Recommended: yes for iOS and Android, with a value of `text_scale` that turns it off, once the large sizes were looked at in more programs. Whoever needs large texts can't add a line to a program. It changes how existing programs look, and heights in pixels then cut texts.
2. **Should buttons and fields look like those of the system?** Recommended: no. One look on all systems is what the library is for. A theme for phones with `control.height` of 44 px gives most of what was missed.
3. **Dialogs and lists that open from the bottom on phones?** Recommended: yes for `Select` in narrow windows without a mouse, as a sheet with the same entries. Dialogs stay.
4. **A navigation bar of the system?** Recommended: no, a component of the library with a title and a way back.
5. **Swipe from the edge to go back?** Recommended: yes, for programs with routes on iOS, because people expect it and a program can't make it well by itself.
6. **An own identifier for fields in tests of apps?** Recommended: yes, the id that the program gives to the `TextField` in place of `input`.
