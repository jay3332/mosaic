# Corrections for chapters 12 and 13: carets in wrapped lines, keys in gestures, passwords, and the sentences
Status: ready
Updated: 2026-12-25 19:13 UTC
Paths: `crates/mosaic_text/src/paragraph` and `src/style.rs`, `crates/mosaic_check/src/body` (`gesture.rs`, `assigned.rs`, `async_.rs`, `view/answer.rs`, `view/handler.rs`, `view/sheet.rs`, one line in `view/call.rs`), `crates/mosaic_scene/src/edit/texts.rs`, their tests, `spec/src/chapters/12-text.typ` and `13-input.typ`, one line in `crates/mosaic_js/runtime/src/event.js`, a few in `crates/mosaic_shell/src/windows/input.rs`, sentences in `docs/design/language.md`, `std/core/style.mos` and `std/ui/views.mos`, and this report

*Taken over by the fourth machine on 25 December, 18:05 UTC.*

The findings are those of [`attack-12-13.md`](attack-12-13.md). Here are the seven that the board wants first (12-13.1, 3, 8, 59, 60, 62, 65), the rest of `mosaic_text`, and all findings of which only the specification was wrong. The shared branch `dd9724077` is taken in.

## Done

### Programs

| Finding | What was wrong | Now |
| --- | --- | --- |
| 12-13.1 | A key that a gesture answers with `go` also clicked the view, or closed the dialog around it | It is used. A `go` counts like a `return` with a value for `function.missing_return` |
| 12-13.3 | `on key(k) => k.is(.enter) && await ask()` was accepted, and the answer was lost. With an `if`, only `statement.unused` was said about the answer | `async.no_wait` for each `await` and `spawn` in what follows `=>`, if that ends with a `bool`. `await save()` without a result can still stand there |
| 12-13.8 | For `claim` as a statement, the certain fix wrote a function that nobody calls | `claim()` where the value would be lost: as a statement, after `=>`, in `defer`, and as all that a lambda does. Where a function is expected it is still `() => claim()` |
| 12-13.59, 60 | In a wrapped text, Left and Right went round in a circle or left out places, if the text has both directions or a line ends without a space | Each arrow goes to the nearest place on its side, then to the line before or after. So it comes past every place once |
| 12-13.62 | `TextInput(input: .password)` showed the password | It hides it, on every target, unless `secure` is given. See below |
| 12-13.54 | A line of a wheel was 20px in pages and 33.3px in windows, and a page 20 lines on Windows | A line is a third of 100px everywhere, and a page the height of the window |
| 12-13.65 | Control A and Control C, and dragging, also took text that is `inert` | Such text is left out. What was selected of it before is not selected any longer |
| 12-13.76 | A line break in a larger font didn't make its line higher | It does |
| 12-13.77 | If a word was cut to fit, the space at the end of the line counted for its width | It hangs, as in other lines |
| 12-13.78 | `\r` and `\n` in two strings of a `Text` were two breaks | They are one |
| 12-13.79 | An infinite `line` made a text without height | It is as large as a size can be. Only what isn't a number counts as 0 |

**12-13.62** is corrected in the checker, where all arguments, templates and rules of a view are put together (`Sheet::hide_passwords`). `input` gives `secure` a value there that is weaker than every `secure` that somebody wrote, wherever it stands. So the generators and the scene need nothing, and these are right too:

- `when shown { set input = .text }` shows the text, and `when shown { set secure = false }` does.
- `input: kind` hides it while `kind` is one of the two.
- A template with `set secure = true` still hides the text of a field with `input: kind`.

A field for something else gets no new property.

**12-13.59 and 60, one thing more:** an empty hard line is read in the direction of the text before it. Without that, an arrow went back and forth between an empty line and the one before it.

### Sentences

| Chapter | Findings |
| --- | --- |
| 13 | 12-13.1, 14, 17, 19 to 22, 24 to 27, 36 to 50, 52, 53, 54, 68 |
| 12 | 12-13.23, 59, 60, 62, 69 to 73 |
| 9 | 9-10.45, which is 11.46 |
| Documents of the library | 12-13.62, 74, 75 |

These differ from what the report proposed:

- **12-13.54** follows the board: "A wheel that counts lines moves by 100px for three of them, and one that counts pages by the height of the window." Pages and Windows do this now too.
- **12-13.20:** "The last call in a turn wins. If it finds no view, it is as if the turn had no call."
- **12-13.19:** a finger gives the focus when a long press does something, or else when it is lifted. If something claims the press before, the focus stays where it is.
- **12-13.24:** how far keys scroll stands in the table of keys.
- **12-13.48** stands in the column "When" of the table of events, and **12-13.70** in the second step of breaking lines.
- **9-10.45** has the words of `local/attack-fix-layout`, so that both join.

## How it was tested

**Tests that fail without the corrections.** For `mosaic_text`, the new tests alone were pushed to a trial branch first ([`Try` 51802889464](https://github.com/jay3332/mosaic/actions/runs/51802889464)): eight failed, `any_text_keeps_the_rules`, `arrow_keys_go_on_over_an_empty_line`, `arrow_keys_do_not_skip_the_start_of_a_line`, `arrow_keys_in_wrapped_lines_with_both_directions`, `line_breaks_between_parts`, `line_breaks_in_a_higher_font`, `sizes_that_make_no_sense` and `spaces_at_the_end_of_a_cut_word`. For the others, the `mosaic` of the shared branch `dd9724077` was asked first:

| Finding | Said by `dd9724077` | What tests it now |
| --- | --- | --- |
| 12-13.1 | Enter also clicks the view: "1" where "0" is right. Escape also closes the dialog: "dismiss" where "" is right. The handler gets `function.missing_return` | `keys_that_a_gesture_uses` in `mosaic_interp/tests/library.rs`, "keys" in `cases/gestures.txt` |
| 12-13.3 | "no problems", and the view around hears the key: "around " where "" is right. The seven handlers of the new case get six warnings `statement.unused` and no error | "a key handler that waits" and "key handlers whose answer waits" in `cases/events.txt` |
| 12-13.8 | `mosaic fix` writes `() => claim()` in all seven places of the new case, and the result still has four functions that nobody calls | "claim that nobody calls" in `cases/gestures.txt`, `gesture.claim: call it` in `certain.txt` |
| 12-13.62 | `mosaic tree` shows `TextInput "Password" value "secret"`, and all fields of a test with rules and templates show what is typed | `fields_for_passwords` in `mosaic_interp/tests/library.rs`, "fields for passwords hide them, and `secure` is stronger" in `lowered.txt` |
| 12-13.65 | Control A and Control C copy "first" and "second", where "second" is `inert` | `inert_texts` and `texts_that_get_inert` in `mosaic_scene/src/edit/tests/texts.rs` |

**With the shared branch of 18:20 UTC, on the fourth machine** (4 cores, Linux, other builds beside it): `cargo test -p mosaic_text -p mosaic_scene -p mosaic_interp --features mosaic_interp/check` and `cargo test -p mosaic_check` are green, `cargo clippy --all-targets -- -D warnings` for these four and `cargo fmt --check` too. `mosaic_shell` is checked for Windows with `cargo check --target x86_64-pc-windows-msvc`. The wheel was not tried by hand: no machine here has one.

**On Windows** (`Try` 51831575311, `mosaic_text mosaic_check mosaic_shell`): `mosaic_text` and `mosaic_shell` are green, with the tests of its windows. In `mosaic_check`, 11 tests in `package::tests` are red and all others green. This branch changes nothing in `src/package`. The tests make the path of their folder with `fs::canonicalize`, which begins with `\\?\` on Windows, and `git` can't read its settings from there. `CI` doesn't notice, because it doesn't test `mosaic_check` on Windows.

**On GitHub's Linux** (`Try` 51831572950, `mosaic_js mosaic_c`): all green but `rules_between_the_parts` in `mosaic_js/tests/seams.rs`, whose page with pictures isn't ready after 30 s. It is red on the shared branch too, in `Whole` 51827584302, job *Web*.

## Questions

None.

## For others

- **Not begun, all from [`chapter-12-13.md`](../findings/chapter-12-13.md):** the serious ones 12-13.2, 4, 32, 57 and 63, then 12-13.5 to 7, 9 to 13, 15, 16, 18, 28 to 31, 33 to 35, 51, 56, 58, 61, 66 and 67. That is a second branch, in this order, for the machine that takes this over.
- **For whoever has `mosaic_check`:** the 11 tests in `src/package/tests.rs` that are red on Windows, see above. `Folder::new` is the place.
- **Passwords:** a field with `input: .password` needs no `secure` any longer. The library, the examples and the guide have none that is too much.
