# Carrying views

Status: ready
Updated: 2026-12-29 06:40 UTC
Paths: `docs/design/additions.md` (section 12), `std/core/{views,collections,test}.mos`, `std/ui/panes.mos`, `crates/mosaic_abi`, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir/src/carry.rs`, `crates/mosaic_scene/src/input/carry.rs`, `crates/mosaic_interp/src/runtime/carry.rs`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_js`, `crates/mosaic_fuzz`, and the specification

The work has four steps, and all are written: the checker, the scene and the interpreter; carrying without a button; pages, C and the terminal; `move` of `Table` and `Tree` with the board, the guide and the skill.

## Done

- **Language and checker.** `carry: value`, `grip: true`, `on drop(task: Task)`, `on drop(task: Task, before: Task?)`, `on drop(items: List<DropItem>)`, each with a condition if it needs one, `when carried`, `when targeted`. All messages of the design, each with a code, a rule in the specification, a case and a mistake.
- **`List.place`** in place of `List.move`.
- **The scene**, with mouse, pen and finger: rules 1 to 16.
- **The interpreter**: values, items, keys, conditions, and the view that takes over.
- **Tests of programs**: `found.drag(to: other)` and `found.drop(items)`.
- Files over a view make it `targeted`, no longer `hovered`.
- **Without a button** (step 2): Alt with an arrow, Enter, Space or a click on a grip, and `AssistAction::Move`. Keys go through the places and targets, a mouse moves it too, a press or a tap puts it down. `carry/kept.rs`
- **The focus** of a view with `carry`, or of its grip.
- **Scrolling at edges**, also for files. `carry/edges.rs`
- **Lazy columns** as targets and as the place where something comes from.
- **A lazy column stays where it is** when the program moves an item from one end to the other. Before, everything in between counted as replaced, and the scroll jumped to the first of them. Now it follows what most of the visible items did. This holds for every program, also without `carry`.
- **What is said** on the way: `Scene::announced`, `AccessUpdate::said`, a live element for AccessKit, and `view.announced` in tests.
- **`Grip`** in `std/ui/buttons.mos`.
- **Tests press at a place** (additions, 40): `found.click(at:)`, `found.context_menu(at:)` and `view.press_text("t", Modifiers(alt: true))`, in the interpreter, in JavaScript and in C. In a view that runs from right to left, `x: 0px` is its right edge, which is already outside of it.
- **Pages**: `runtime/src/carry.js` does there what the scene does, with the same rules. A page has it only if one of its views carries something, and one that only takes files has nothing of it either.

- **C**: `mosaic_rt/src/carry.rs` finds targets, items and the view that takes over, as the interpreter does. The generator (`mosaic_c/src/views/carry.rs`) writes a function that gives the value of `carry`, one for each `on drop`, and a table for each `for` whose items may be carried.
- **`Tree`** has `on move(id, into, before)`: between two items, or onto the name of a folder. Never into itself, nor into another tree.
- **`Table`** has `on move(row, before)`, also with many rows. Its rows can be carried while no column sorts them, and not in the list that it becomes on phones.
- **What nobody carries costs nothing.** For a release, `carry: none` and handlers for a type that no view carries are left out (`mosaic_ir/src/opt/views.rs`). So a `Tree` or a `Table` without `on move` has nothing of it.
- **The board** uses `carry` in place of its own sums, and its columns scroll. The "Undo" of its messages puts back only the card that it speaks of. Before, it lost whatever was added since. The guide (chapter 9) and the skill show it.

**Where the design doesn't fit what is built, and what was decided**

- *A condition.* The function of a handler with one has a last parameter `asks`. With `true` it only answers. So there is one function for each handler, and the answer and the work can't disagree. The condition can use what is carried. It can't use `before`, which isn't known when the target is looked for, nor files.
- *`carry` isn't part of a style.* It is a value of the program, so it can't stand in a `set`, a template or a rule of a theme. The scene gets the number of its type.
- *Items.* The scene knows no `for` and no `key`. It asks the program with `Host::drop_items` for the items of a target and with `Host::dropped` for the view that takes over.
- *Room.* The design wanted it in `mosaic_layout`, like the pads of lazy columns. A node that only the layout sees does the same with nothing new there, and it works in all four containers.
- *Targets are found by their boxes* in the resting layout. A view in front of a target that is neither a target nor a layer doesn't hide it.
- *The carried view* keeps the layout that it had, and isn't laid out again on the way, even if it changes.
- *A target that takes the value as a whole and holds the view already* counts as its old place, and nothing runs there.
- *A `for` that isn't shown*, because an empty list shows something else, has one place at the end. An item whose `carry` is `none` has no place in front of it. Both are in the specification now.
- *`drop.copies`* only warns if there can be several of the component. *`grip.alone`* for exported components is asked where they are used.
- *Alt with an arrow* picks up and goes one place on at once. The design only says that it picks up, but then Up and Down would do the same.
- *Tab* goes from the last target to the first.
- *Up and Down* go by lines, and a line ends where the next corner isn't further along. So items of different heights on one line of a `Flow` are one line.
- *Edges in tests.* A window without motion scrolls at edges too, when `clock.advance` lets time pass.
- *Lists are never carried*, until several things can be.
- *One thing at a time.* A second finger, or a key while the mouse carries something, picks nothing up. What it presses doesn't get the focus either: by rule 16 that would end carrying, which is meant for the program.
- *A lazy list* that gets something new makes its view only for the next layout, and the scene asks a second time for the view that takes over. The answer was forgotten after the first time, in the interpreter and in C, so such a view got no focus and did not glide. Both keep it now, and a test in `carrying.mos` shows it.
- While something is carried, scrolls are painted anew and don't move their pixels.
- *On pages*, a target that is turned or scaled counts with the box around it.
- *On pages*, a view on its way is a popover, so no container cuts it. It stays in its place in the document, as the same element with its state and its focus.

## Missing

- The hidden button "Move" for assistive technology on pages, which the design has beside a view without a `Grip`. A `Grip` does the same.
- `AssistAction::Move` isn't offered to the assistive technology of the systems: its name there would need a word in the language of the program. Pressing a grip does the same everywhere. A view with `carry` that has neither a role nor a label isn't an item for assistive technology.
- The rows of a `Table` that is shown as a list, where there is little room, can't be carried.

## How it was tested

- The whole branch compiles with both-next in it (Tool 52366143371). With its command, all programs in `mosaic_interp/tests/library` pass that need no other module, among them `carrying.mos` with 11 tests and `pressed_at.mos` with 4.
- The first run of the Rust tests (Try 52352650031: `mosaic_abi`, `mosaic_scene`, `mosaic_check`) had 8 failures in the scene. Five came from one mistake: a big movement that picked something up forgot where the pointer was. One was a repaint that was missing, where the still picture had been. Two tests were wrong themselves, one of which was only understood after the second run.
- The second run (Try 52362320109: `mosaic_scene`, `mosaic_check`, `mosaic_interp`) had 597 right tests of the scene and 2 failures: that test, which pressed beside its view, and a second finger that could pick something up while the mouse carried another thing. Both are corrected. Clippy and the format were right for these three.
- The third (Try 52367895794, the same crates): `mosaic_interp` is right as a whole, with all of its library. `mosaic_scene` had 598 right tests and 2 failures. A press of a second finger moved the focus, which ended carrying; and the picture in the old place was missing in parts of the window if it lay beside its container, because nothing counted how far it reaches. Both are corrected. What failed in `mosaic_check` came from both-next and is corrected there.
- The fourth (Try 52374063267: `mosaic_scene`, `mosaic_check`, `mosaic_ir`, `mosaic_rt`, `mosaic_tui`): the last three are right. `mosaic_scene` had 606 right tests and 1 failure: when something had arrived in its place, nobody looked whether the pointer was on it. That is corrected. The failure in `mosaic_check` is about names of anchors; both-next has the repair.
- The fifth (Try 52383615551: `mosaic_scene`, `mosaic_js` in the browser, `mosaic_c`, `mosaic_fuzz`, `mosaic_ir`, `mosaic_rt`, `mosaic_tui`): all right but `mosaic_fuzz`. So `click(at:)`, `context_menu` and `press_text` do the same in all three. Random programs still used `List.move`, and mistakes about carrying had a second one in their text; both are corrected. One of them has shown a gap in the checker: a target whose items were a `Box("text")` wasn't told that it has no places. `random_programs_have_no_wrong_value` has 2 findings about refinement types, which carrying has nothing to do with.
- The sixth (Try 52394358764: `mosaic_fuzz`, `mosaic_check`, `mosaic_scene`, `mosaic_prove`, `mosaic_tools`) had two failures: what can't be carried was also said to have no target, and `Grip` had no example in `mosaic docs`. Both are corrected.
- The seventh (Try 52402737386: `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_js`, `mosaic_c`, `mosaic_rt`, `mosaic_interp`, `mosaic_scene`) passed as a whole, with the format and Clippy. It ran with `UPDATE=1`, and one text came out differently: a note in `refine.txt` writes ``m[`b`()]`` for `m["b"]`. That comes from both-next.
- Pages (Try 52420427892: `mosaic_js` with the browser): one failure, a mistake in a test program. `carrying.mos` does the same in the browser as in the interpreter.
- C and step 4 (Try 52447828147: `mosaic_c`, `mosaic_rt`, `mosaic_ir`, `mosaic_scene`, `mosaic_interp`, `mosaic_fuzz`): two failures in the comparison of native programs with the interpreter, from one mistake. A native view that takes what is carried told the scene that it listens to `drop`, which only one that takes files should. That is corrected.
- `mosaic_tools`, `mosaic_cli` and `mosaic_mcp` passed in Try 52447922856. `mosaic_js` had one failure there, a count in `workers.rs` that depends on the time; both-next has the repair.
- The last code, 097b35061, with both-next up to a1152595c: Try 52453584543 (`mosaic_c`, `mosaic_rt`, `mosaic_ir`, `mosaic_scene`, `mosaic_interp`, `mosaic_fuzz`) and Try 52456636678 (`mosaic_js` with the browser, `mosaic_interp`) passed as a whole, with the format and Clippy, and no expected text changed.
- Not run again since both-next was taken in: `mosaic_check`, `mosaic_prove` and `mosaic_tui`.
- `spec/check_grammar.py` finds no problems.

## Questions

None.

## For others

- `MOS_INTERFACE` is 32: 28 was meant for this, but both-next has 31 already, and 29 and 30 are for the bodies of HTTP and for files.
- Everything that matches on `EventData` has a case `Carried` now. `state` of a node in the scene has 16 bits.
- `List.move` is gone: `list.place(item, before: …, by: x => x.id)`.
- A handler for `drop` always says its type. `on drop(items)` is `drop.type`, with the fix.
