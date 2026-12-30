# What people expect on phones

Status: working
Updated: 2026-12-30 07:55 UTC
Paths: crates/mosaic_abi/src/text_size.rs, crates/mosaic_check/src/apps/app.rs, crates/mosaic_ir/src/opt.rs, crates/mosaic_rt/src/front/swipe.rs, std/ui/pickers.mos, std/core/services.mos

Three answers to questions 1, 3 and 5 of [iphone.md](iphone.md), before the owner has answered. Each is one commit that can be taken back alone.

## Done

1. **Texts follow the size that the person has set in the system**, without a setting (282881d71). `text_scale = 1` in the `app` turns it off. `text_scale = system.text_scale` is still right and changes nothing, so it is gone from the templates and examples. A program without an `app` follows it, too. [Design](../../design/asks-the-system.md#the-color-and-the-text-size-of-the-user)
   - It counts on iOS, Android, Windows and Linux. Pages, terminals, macOS and chips have no size to tell.
   - `mosaic render`, `try`, `test` and `audit` have the size 1 unless `--text-scale` says another. The window of `mosaic run` follows the system.
   - `OptOptions::sizes` says what becomes of the themes: `Usual`, the default, for pages and tests, so that their code stays as it was, `Each` for native programs, and `Running` for the interpreter.
2. **A `Select` that a finger opens in a window under 600px is a sheet from the bottom** (68a484d45): the `Sheet` of the library with the same `.list_box` and `.option`s, 44px high or more, and "Clear" at its end. With a mouse, a pen, the keyboard or a screen reader, and in wide windows, nothing has changed. The same on pages. [Design](../../design/additions.md#23-a-select-for-a-finger-is-a-sheet)
3. **Going back in a `Router`** (75371a00d): on iPhones and iPads with a finger that comes in from the edge where lines begin, and on Android with its button or gesture. [Design](../../design/asks-the-system.md#going-back-on-a-phone)
   - **Android didn't do it.** Its button closed a dialog, and without one the program, also on the tenth page. Now it goes to the page before, and closes the program only at the first one.
   - The edge is 24px wide. Within it, the way back comes before a `SwipeRow`, a `Carousel` and a `Scroll` that goes sideways, but only if there is a page before. A press there and a `Scroll` that goes down work as before.
   - It is in `mosaic_rt`, without a recognizer of UIKit, so every computer can test it.

`MOS_INTERFACE` is 61, for `step_back` at the end of `mos_app`. 57 to 60 are used on other branches.

## What programs have to change

- Nothing has to. A program with heights in pixels can cut its texts when somebody has chosen large ones. `mosaic render --text-scale 2` shows it.
- `mosaic prove` tries all six sizes for a program with an `app`, unless its `targets` have none. A statement such as `self.height <= 50px` can be refuted then, and the size is among the values that it shows.

## Looked at

With a finished `mosaic`, at 390 x 844 and double size: the examples `album`, `chat`, `files`, `mentions`, `pomodoro`, `settings`, `sketch` and `todo`, the ports `compass`, `conduit`, `jetsnack`, `syncups` and `uptime`, and the apps `notes`, `player` and `stack`. Nothing is cut off. In `sketch`, undo and redo stay on the screen now. Words break in the middle in `compass` ("Alaska"), `conduit` ("Commonplace") and `uptime` ("ECONNREFUSED"). The sheet of `Select` in the usual and in double size: choosing, "Clear", Escape, and where the focus is afterwards.

`mosaic prove` in the usual size and in all sizes, for `calendar`, `commander`, `player`, `stack`, `compass`, `syncups` and the stars of the tutorial: it says the same about each of their components. `Main` of `stack`, `MeetingCard` and `SyncUpCard` aren't decided in either, as the list in `crates/mosaic_prove/tests/library.rs` says. The other examples and the library haven't been tried in this way.

## Not run

All Rust and C here is written and read, and not compiled. No phone or simulator has run any of it.

## Left

- **The page doesn't follow the finger** on its way back. For that the scene would have to keep a picture of the page before.
- A view of Mosaic in another program, such as one in Swift, keeps the usual size of text, and has no way back from the edge.
- A program with more than 42 themes stays in the usual size without a word, as before: its themes would be more than 255.
- A native program gets larger by its themes in five more sizes, 25 kB for `settings`.
