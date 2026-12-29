# The selection of a TextInput

Status: working
Updated: 2026-12-29
Paths: `crates/mosaic_scene/src/{edit,layer.rs,access,input}`, `crates/mosaic_abi`, `crates/mosaic_check/src/body/view`, `crates/mosaic_js/runtime/src/{field,layer}.js`, `crates/mosaic_rt/src`, `std/ui/{views,fields}.mos`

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

In C, `change` always gets a `mos_edited`, whose first field is the text: a function that takes a `mos_str` can read it too. `start` is -1 for a field without `selection`.

## Done

## How it was tested

## Questions

## For others
