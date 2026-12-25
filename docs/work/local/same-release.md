# A release does the same
Status: working
Updated: 2026-12-25 05:00 UTC
Paths: as on the board

What the text of a program decides is written down in the program before anything is optimized, and every backend reads it from there.

## Done

**Three facts are in the program**, written by `mono` (`mosaic_ir::text`):

| Where | What |
|---|---|
| `Code::needs_size` | The code names `self.width` or `self.height`, or something in the component that does. So it waits for the first layout |
| `Component::uses_size` | Which of the two sides the component names anywhere. Only these make a size new |
| `LoadText`, in `CellKind::Async` | The inputs of an `async computed`, and the cells that its call can write |

- `opt` leaves them as they are, also when nothing is left that reads the size. A constant condition that waits stays, because its views come after the first layout; a property that is given such code stays too.
- The validator refuses a program after `mono` in which one of them is missing, or doesn't cover what the code still names. It can't see that one says too much, because the text may be gone by then.
- `View::waits()` and `CompUse::waits()` say which views show nothing until the size is known. The interpreter and the prover read all of this and don't work it out again.
- Programs that don't come from `mono`, as in some tests, call `mosaic_ir::text::record`.

**Only the sides that a component uses count.** Chapters 14 and 15 say so, and that names in branches that never run count. The model knows heights now, and has two scenarios more: `a_height_that_nobody_uses` and `a_root_that_is_replaced`.
The scene had learned of the two sides on the shared branch meanwhile (`f5ebf708`). I kept that, and added what it can't know: several instances can have the same root view and use different sides, and an instance can get another root view within a frame. So `Host::resized` is told whether the node had another new size in this frame, and answers whether somebody heard (`Heard`). The interpreter counts for each instance.

**Random programs** run with `None`, `Dev` and `Release`. With `--heights` they use `self.height` in about half of the places. 20 of these are in `random_programs.txt`.

The eight numbers of the board were right already when I began: `76386739` had corrected them. It marked the places in the code, which this replaces.

## How it was tested

On an Apple M1 Max with macOS 26.3, while other tasks kept it busy (a load of 130 to 200 on ten cores).

- **Not finished:** 100,000 random programs with the newest state. Before the last two merges, 33,252 and then 37,075 programs did the same with `None`, `Dev` and `Release` and in the model, a part of them with `--heights`. The last thousand of each part may not have been compared to its end, because I stopped them. On the commit where I began, about 40 of 13,000 differed, all of them with `None` already, and so because of the height as far as I looked.
- About 2 of 100 numbers give no program, because the model takes too long for them.
- `cargo test --release -p mosaic_interp`, only `random_programs`, `model`, `incremental` and `sessions`: all pass after the last merge. `mosaic_ir`, `mosaic_scene` and the rest of `mosaic_interp` are running.
- `python3 spec/model/check_turns.py`: 36 scenarios, 0 wrong. `make check` in `spec`: everything passes but the last step, which needs the Python package of Typst. `typst compile` builds the specification.
- Not run yet after the change: the tests of `mosaic_rt`, `mosaic_tui`, `mosaic_prove`, `mosaic_check`, `mosaic_js`, `mosaic_c` and `mosaic_fuzz`. They compile.

## Questions

1. `Card(width: self.width)` with the universal attribute `width`, not a property of `Card`: does the call wait for the size, like one with a property that needs it? Chapter 14 speaks of arguments. Now it doesn't wait, as before, and `self.width` gives the width of the window until the first layout.

## For others

**`mosaic_js` and `mosaic_c`** have no views yet, so there is nothing to take back. When they get them:

- Read `Code::needs_size`, `Component::uses_size`, `LoadText::inputs` and `View::waits()`. Don't look for `CellKind::SelfWidth` or walk through functions: after `opt` the answer can be another one.
- `needs_size` can be true for code that is constant. It still waits.
- A component with a side in `uses_size` can have no cell for it. It is told its size nevertheless, because its first size lets the views go on that wait.
- Code in `ExprKind::MakeView` has a `needs_size` of its own, and the code around it has it then too, so asking the code around it is enough.
- An `async computed` starts again when one of `inputs` changes, not when something changes that the call still reads.
- C: `mos_node_watch_size` gets the two sides of `uses_size`, and isn't called if there are none. If two instances have the same root view, or one gets another root view in the same frame, `kind->resized` has to do what `Runtime::sized` in `mosaic_interp/src/runtime/frames.rs` does: leave out a side that isn't used, and take one other size in a frame. `mos_resized` can't say "later" yet; `mosaic_rt/src/host.rs` answers with `Heard::once`, one for each node.
- JavaScript: the same rule for the observer of sizes.

**Changed outside of my paths**, because they build these structures or implement `Host`: `mosaic_check` (`body/instance.rs`, `body/items.rs`, `body/view/*`, `comps/mod.rs`), `mosaic_c/src/code/function.rs`, tests of `mosaic_js` (`css/program.rs`, `css/sheet.rs`), `mosaic_prove` (`states/due.rs`, `turns.rs`, `world.rs` and two tests), `mosaic_scene`, `mosaic_rt` (`host.rs`, `front/title.rs`), `mosaic_tui` (examples and `tests/terminal/world.rs`), `docs/design/runtime.md`. Those in the first five are in the same commit as the change to `mosaic_ir` (`45b4f0fe`), not in one of their own as the board asks.

**Taken from `local/look`:** `d38280ca`, "Let what sleeps for no time in a test wait for its clock again". Without it, the shared branch differs from the model in the scenario `sleeping_for_no_time` and in 7 of the 35 programs that `random_programs.txt` has now.

**`cargo clippy -p mosaic_prove` and `-p mosaic_c` fail** in lines that I didn't touch: `mosaic_prove/src/scene/text.rs` (`most = most + …`), `scene/mod.rs` (the type of `made`), `states/walk.rs` (`to_any`), and `mosaic_c/src/driver/mod.rs` (`&unit.name`). That was before the last merge.
