# Carrying views

Status: working
Updated: 2026-12-28 21:30 UTC
Paths: `docs/design/additions.md` (section 12), `std/core/{views,collections,test}.mos`, `std/ui/panes.mos`, `crates/mosaic_abi`, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir/src/carry.rs`, `crates/mosaic_scene/src/input/carry.rs`, `crates/mosaic_interp/src/runtime/carry.rs`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_js`, `crates/mosaic_fuzz`, and the specification

The work has four steps. This is the first.

## Done

- **Language and checker.** `carry: value`, `grip: true`, `on drop(task: Task)`, `on drop(task: Task, before: Task?)`, `on drop(items: List<DropItem>)`, each with a condition if it needs one, `when carried`, `when targeted`. All messages of the design, each with a code, a rule in the specification, a case and a mistake.
- **`List.place`** in place of `List.move`.
- **The scene**, with mouse, pen and finger: rules 1 to 16 without the keys of rule 3 and the scrolling at edges of rule 12.
- **The interpreter**: values, items, keys, conditions, and the view that takes over.
- **Tests of programs**: `found.drag(to: other)` and `found.drop(items)`. JavaScript has `to`, and not `drop` yet.
- Files over a view make it `targeted`, no longer `hovered`.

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
- *Lists are never carried*, until several things can be.
- While something is carried, scrolls are painted anew and don't move their pixels.

## Missing

- Step 2: keys and assistive technology, clicks on a grip, `Grip`, lazy columns, scrolling at edges. A lazy column as a target says for now that it can't.
- Step 3: JavaScript, C, terminal. Until then, their programs compile, and nothing is picked up.
- Step 4: `move` of `Table` and `Tree`, the board, guide and skill. The skill still shows `on drop(items)` without a type.
- `editors/tree-sitter-mosaic/grammar.js` has the typed parameters. Its `parser.c` has to be generated.

## How it was tested

- **None of the Rust of the checker, the scene and the interpreter was compiled**, and none of the new tests has run. Compiled here: `mosaic_abi` and `mosaic_syntax` with their tests.
- `spec/check_grammar.py` accepts all 654 files and found no problems. That was before the last two sentences in chapter 13.
- `List.place` passed a test as a function of a program, with a finished command.
- The new library test `carrying.mos` can't be read by a finished command. A copy without the new words was checked, and only complained about what was taken out of it.

To run: `mosaic_syntax`, `mosaic_check` (cases `carrying` and `events`: the order of the messages was written by hand, so look at them after `UPDATE=1`), `mosaic_ir`, `mosaic_scene`, `mosaic_interp` (library), `mosaic_js` (states in CSS, `event.page.js`), `mosaic_c` (`std`), `mosaic_rt`, `mosaic_fuzz`, `mosaic_tui`, the examples in the specification, and `mosaic fmt --check` on `std` and `carrying.mos`.

## Questions

None.

## For others

- Everything that matches on `EventData` has a case `Carried` now. `state` of a node in the scene has 16 bits.
- `List.move` is gone: `list.place(item, before: …, by: x => x.id)`.
- A handler for `drop` always says its type. `on drop(items)` is `drop.type`, with the fix.
