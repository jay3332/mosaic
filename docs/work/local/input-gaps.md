# Gaps in what programs hear

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:33 UTC
Paths: crates/mosaic_js/runtime/src/{event,hands}.js, crates/mosaic_js/src/code/view/attached.rs, crates/mosaic_rt/src/front/{key_names,embed}.rs, crates/mosaic_play/src/show/input.rs, crates/mosaic_interp/src/tools/{action,codec}.rs, crates/mosaic_live/src/words, crates/mosaic_tools/src/{live,stage/trying}, crates/mosaic_fuzz/src/make/scenery.rs, `until` in tests (crates/mosaic_js/runtime/src/{task,test,outside}.js, crates/mosaic_c/runtime/src/task.c, crates/mosaic_rt/src/testing/mod.rs, crates/mosaic_interp/src/runtime/{tasks,tests}.rs)

What [Pictures on the clipboard](paste-pictures.md) had left for others.

## Done

- **Pages: a gesture with `on wheel`.** It hears the wheel before the handler of its view, and only in a phase that has a handler. Otherwise the views around get it.
- **Keys by name in embedded views**: 28 names, with `insert`, `menu` and `f1` to `f12`, also in `MosaicView` on Android and iOS. For an unknown name `mosaic_key` gives false, types nothing, and writes `platform.key` with all names on stderr.
- **The playground** knows the same keys. F5, F11 and F12 stay with the browser.
- **`mosaic try` and `mosaic live`: `paste`, `drop` and `select`.** The forms are in [Trying](../../design/tools.md#trying-try). What is pasted into a field for a password is `•••` in the answer, in the log and in what wasn't tried. `WORDS`, the number of what tools and programs say to each other, is 3.
- **Random programs** have five new scenes: `held` (`on key_up`, keys that stay down while the focus goes, the view is disabled or goes away), `commanded`, `dropped`, `wheeled` (views, gestures and lists), and `carried` (two lists, by the mouse and by keys). `carried`, and lists under the wheel, need places, so pages in Node don't get them.
- Found while writing them: in the test of a page, `drop` left the mouse where it was, so views heard another `hover` than elsewhere. It comes with the mouse now.

- **A test that waits for a view**: `await until(() => view.by_id("a").text == "b")` went round forever unless it held at once, and not only in pages: the interpreter does so too, and by its code a native test as well. A look at a view first lets the program follow, and that asked the condition again. Now the conditions of the code of a test are asked outside of turns, each time when the program has nothing left to do, and `test.waits` ends one that never holds. Conditions of the program itself are asked as before. The specification says so in "Until something holds".

## How it was tested

Only with the command of `91b688199`, which has none of the changes in Rust and JavaScript:

- The templates of the five scenes, taken from the source and filled in 750 times: the checker finds nothing, and the interpreter runs all of them to the end. Only the interpreter ran them, so nothing is compared yet.
- `wheel_in_gestures.mos` and `drop_with_the_mouse.mos` in the corpus are right in the interpreter, with and without the optimizer.

- `until_in_a_test.mos` and `until_never.mos` in the corpus are new, for all runtimes. That command only checked them: it is what goes round forever there.

Not compiled and not run yet: everything in Rust, JavaScript, C, Java and Swift. The tests for it are `keys_and_what_is_none`, `keys_that_type_nothing`, `use.c`, "wheel: a gesture hears of it before the view, and only in some phases", `what_other_programs_give`, `what_other_programs_cannot_give`, `a_password_that_is_pasted`, `paths_are_whole`, and more lines in the tests of actions and of what is sent.

## Questions

None.

## For others

- In windows, a gesture with `on wheel` still takes the wheel in the phases without a handler ([12-13.5](attack-12-13-fixes-2.md)). The specification and pages let it go on. `wheeled` gives every phase a handler, so it doesn't report this again and again.
- The playground pastes only text, and nothing can be dropped there.
- What a test starts without waiting for it can't look at a view in its `until`: natively and in the interpreter that stops with `program.unsupported`, as anywhere in a turn, while a page allows it.
- `explore.rs` doesn't paste, drop or select by itself.
- `mosaic_prove` makes no `paste`, and says so.
