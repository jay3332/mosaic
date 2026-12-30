# The selection of a TextInput

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:47 UTC
Paths: `crates/mosaic_interp/src/runtime/secrets`, `crates/mosaic_tools/src/why`, `crates/mosaic_scene/src/{edit,layer.rs,access,input}`, `crates/mosaic_abi`, `crates/mosaic_check/src/body/view`, `crates/mosaic_js/runtime/src/{field,layer}.js`, `crates/mosaic_rt/src`, `std/ui/{views,fields}.mos`

Step 6 of `docs/design/typing.md`: `selection` and `on selection_change` for `TextInput`, `TextField`, `TextArea` and `SearchField`, `enter_submits` as an argument of `TextInput`, `Layer(anchor: .caret)`, undo, redo and copy that go on, and the option that a field is on for assistive technology.

## What is there already

- `TextRange` and `EditedText` in `std/core/editing.mos`, `told` for composed text, `Input::Replace`, `over` in `Input::Compose` (steps 1 and 3).
- `command` and `commands`, a press on them that leaves the focus in the field (2b).
- The scene keeps the selection of a field in `Editor`, in characters between clusters. `ask()` in `edit/change.rs` tells `change` and reads `value` back in the same turn. `Scene::raise` tells what happens where the program can't run.
- Copy goes on if nothing is selected.
- `access/around.rs` finds the chosen option in a list that belongs to the field. A list in a `Layer` counts already.
- `TextArea(enter_submits:)`, with a handler for `key` of its own.

## What each rule needs

`selection` is taken apart like `position` of a `Scroll`: `SelectionStart`, `SelectionEnd` and `CaretFirst`. With `none` they are unset. If it is always `none`, the attributes and the handler for `selection_change` are left out before any code is made, so a program without it stays as it was.

| Rule | Scene | Pages | Rest |
| --- | --- | --- | --- |
| 1 The same as in section 3 | `InputNode.given`; `select` tells `SelectionChange`; whatever the program has afterwards is shown | `selectionchange`; `syncField` sets the range | `EventData::Range`; numbers count the dots of a secret |
| 2 One turn | `Change` with `EventData::Edited` | `onInput` runs both handlers in one `turn` | the interpreter and `mosaic_rt` run `selection_change`, then `change` |
| 3 The caret is where it says | `set_value` takes `given` and not the distance from the end | the same in `syncField` | |
| 4 A text that isn't taken | after `ask`: the old text with the new selection is told the old one | the same | |
| 5 Composing | the end of what is composed is told; `given` is shown when it ends | the same | |
| 6 Focus from code | the caret goes to the end if there is no `selection` | the same | |
| 7 Nothing to undo | `undo` says whether there was a step | `queryCommandEnabled`, and a mark since the program set the value | |
| 8 `.caret` | `layer_place` with the line of the caret; a press in such a layer leaves the focus | a copy of the field measures the caret, only in programs with this anchor | the prover sees a layer like any other |
| 9 `enter_submits` | `edit/keys.rs` | `defaultKey`, `enterkeyhint` | `TextInputState` and the shell: "Send" |

In C, a host that gets `Change` with a selection runs the handlers for `SelectionChange` with a `mos_text_range` first and then those for `Change` with a `mos_str`, in one turn. So handlers for `change` are as they were.

## Done

- *Scene.* The nine rules, in `edit` and `input`; layers at the caret in `layer.rs`; the chosen option of a list at the caret in `access/around.rs`.
- *Checker and IR.* `selection` is taken apart into three attributes. If it is always `none`, `opt/views.rs` leaves them out together with the handler, and `enter_submits: false` too.
- *Library.* `selection`, `on selection_change` and `enter_submits` in `TextInput`; the first two in `TextField`, `TextArea` and `SearchField`. `TextArea` has no `on key` of its own any more. `Anchor.caret`.
- *Tests of programs.* `view.select(from, to)`, `view.compose(text)`, `view.finish(text)`.
- *Pages.* The parts `SELECTION`, `SENDS`, `CARET`, `HISTORY` and `CHOSEN` of the runtime.
- *C.* `MOS_INTERFACE` 46 in the joint branch, `mos_text_range`, `enter_submits` in `mosaic_field` and in the shell, which has phones write "Send" on the key.
- *Prover and fuzzer.* `selection_change` can happen like `change`, with `0 <= start <= end`. `Layer(anchor: .caret)`.
- *Texts.* Specification 11, 12 (*The selection of a field*), 13 and 19, guide 9 and 14, skill, `language.md`, `additions.md`.
- `examples/mentions.mos`: the chat of section 5.

## How it was tested

With the command of Tool run 52673281990 (`local/all-together`, 91b688199):

- `mosaic test`: `selections.mos` (10 tests), `editing.mos` (38), `shortcuts.mos` (24), `mentions.mos` (3), `chat.mos` (2), and `circles.mos` (3) of `chip-focus`.
- The guide: 118 programs in 30 chapters, no problems.
- Sizes, `app.js` and `index.html` in bytes. `s2`, `s3` and `size1` are as before this part: 3436 and 2189, 14098 and 3853, 14428 and 4664. `s4`, a button with a command, has 9860 and 2391. Before that, `three-together` (5958b8571) had 9845: the 15 bytes are the check for Control alone in `onCommandKey`, and none are from here.

The tests on pages of Try 52674094446 (bbfd92015) found three mistakes, which are repaired and not run again yet:

- `tree.js` called `sayChosen` without importing it. That broke `extern.node.mjs`, `locale.node.mjs` and `css.page.js`: every turn stopped there. Programs weren't affected, because the compiler puts all modules into one scope. A script that compares what each module of the runtime uses with what it imports finds no other such name.
- `view.finish(…)` made a `CompositionEvent`, which the stand-in for a browser in node (`runtime/dom/nodes.js`) didn't have: "Kind is not a constructor". `Kind` is an argument of `dispatch` there, and has nothing to do with the part `KIND`. Browsers have the event, in both kinds of builds. All other events that `hands.js` makes are in the stand-in.
- `LIMIT` stood in another place in `runtime/names.js` than in `src/runtime.rs`.

*Whole* 52676956809 (8d851a7b6) found one more: `a_password_with_a_selection` in `mosaic_preview`. A hidden selection was the same text before and after, so a state that had changed was told as unchanged. `mosaic log` has a line for `selection_change` only if something comes of it, so that line was missing, and `mosaic try` said that Shift with an arrow had changed nothing. What is hidden can be compared now (`Value::hidden`), and is told as `••• -> •••`, like the text of a password. Not run again yet.

The other Rust tests and those of C haven't been read yet.

Read again after that merge: what is typed into a password field with a `selection` came to tools as it was, because such a field tells its text in another way than the one that hides it (`EventData::Edited`). It is hidden now, and so is where its caret is. `shown/tests/live/secrets.rs` has a test.

*What decides whether a state is hidden.* A text: what it says. Whatever was in a password field is taken out of every answer, wherever it stands. A selection: where it is, because numbers can't be found like that. A cell is `•••` if the program hands it to the `selection` of a field for passwords, followed through properties, computed values, parts of structs and services (`runtime/secrets/bound.rs`). If a property decides whether a field is one (`input: input`), its value in that instance counts. A `TextRange` in an event is hidden if the component has such a field in it.

*Ways out of the interpreter*, read one by one:

| Way | Text | Selection |
| --- | --- | --- |
| `try`, `state`, `log`, `mosaic live`, MCP | was hidden, except for `Edited` | hidden now |
| `why --after` | was hidden | hidden now, also in the `TextInput` itself. `mosaic why '#input' selection` knew no such property, now it does |
| `why --updates`, `profile` | states were hidden, **the message of a stop wasn't**: `not done: no user has hunter2`, with fields of any kind. Hidden now | hidden now |
| `tree`, `render` and `why` with `--after` that can't be done | **the hint with what is on the screen wasn't**. Hidden now | not in it |
| Recordings (`Session::recording`) | have what was typed, because they play it again. No command writes one | the same |
| `explore` | types nothing that a person typed, and only an example and tests use it | the same |
| `mosaic test` | a failed test tells the texts of its own source | the same |

Trying it showed that numbers told the length, too. `try` had two lines for each key, `selection_change(…)` and `change(•••)`. They are one of each now. `why --updates` had `8 views` and named the handler eight times for eight letters, also without a `selection`. It has each once now, for actions that type a password. `mosaic profile` still counts the runs of code: that is what it is for, and `docs/design/tools.md` says so.

The two in bold were seen with a command from before this part. The tests for all of this are `a_selection_in_a_password` and `a_stop_that_tells_a_password` in `stage/trying/tests/secrets.rs`. Neither they nor the change has been compiled yet.

## Questions

- Rule 6 of the design has a field that gets the focus from code put its caret at the end. Chapter 12 already said: where it was last, and at the end if it never had one. I kept chapter 12. With a `selection`, that counts.
- Enter with Control submits a `TextInput` with `multiline` on Apple systems too, as `TextArea` did it. Before, only Command did for the bare `TextInput`.
- `Found.selection`, `Found.composed`, and `cancel`, `paste`, `copy`, `cut` and `correct` on `TestView` of section 14 aren't built. `finish("")` is `cancel`.
- Programs with fields and commands grow on pages for rule 7, and those with fields and a list with `selected` for `aria-activedescendant`, also without a `selection`.

*Limits on pages.* While something is composed, the caret of the input method within it isn't known. A caret that the program moves far away isn't scrolled into sight by every browser. A test on pages can't undo, and Shift with arrows selects nothing there: use `view.select`.

## For others

- `crates/mosaic_interp/tests/library/pasting.mos` (from `paste-pictures`) is run by no test: `tests/library.rs` doesn't name it. `mosaic test` finds five errors in it, such as a `Button` without `on click`, `none` in a text, and values given to `clipboard.picture` and `clipboard.allowed`.
