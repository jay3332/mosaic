# A `let` of a view keeps what the views were updated with last

Status: ready
Updated: 2026-12-29 00:47 UTC
Paths: `spec/src/chapters/{05,14}-*.typ`, `docs/design/{language,runtime}.md`, `crates/mosaic_ir/src/{text,view}.rs`, `crates/mosaic_ir/src/opt`, `crates/mosaic_interp/src/{plan,runtime}`, `crates/mosaic_js/src/code/view`, `crates/mosaic_c/src/views`, `crates/mosaic_prove/src/{exec,states}`, `crates/mosaic_fuzz/src/{eval,machine}`

By the ninth machine, on top of [after-pass](after-pass.md) and then of `local/both-next`. `if left < 10 { let few: Small = left; Button(on click => { left = 100; said = few }) }` gave `said` a 100, though `Small` is an `int where self < 10`: `few` was computed again when the handler read it. This was the way `view_names` of `tests/facts/open.txt`, which is empty now.

## Decided

- **The text decides which `let`s are set with the views**: those that a function of the component names (a handler, a lambda, the condition of a handler, an index behind `bind`). They are in `Component::kept`, written down once before anything is optimized. The specification calls them _steady_.
- They run at the start of their block, in their order, before its views, when the block is made and when views are updated. Functions read the value that is there. A `let` that only another `let` names isn't in it: the code of the other one computes it in the update.
- Every other `let` is only read by views and stays lazy, so `values_that_nobody_needs` keeps its meaning. The second part, below, says how pages do that.
- **Needing the size**: such a `let` doesn't wait. It is set with the size of the window at first and again as soon as the size is known, like an argument of a built-in view. Functions can read it from the beginning, so it has to have a value.
- The optimizer keeps such a `let` if its code can stop the program or print, also when nothing reads it any more, and doesn't dissolve its block. Proofs don't look into its code.
- In C, a context that an instance provides and whose value depends on such a `let` is computed by the views, not when somebody asks for it.
- The prover evaluates it with the cells of the last update. Before an `await` that lies in the past, in handlers of `disappear`, and after something outside may have changed in the same turn, it can be anything.
- The checker of refinement types needed no change: what a function knows about states and `let`s ends where the function begins, except their types.
- In the reference machine of random programs, a lambda in a view captured the names of its blocks. Now it reads their cells, as chapter 5 says.

## The second part: a `let` that nobody asks for

`let share = 10 / (n - 3)` in front of `if n != 3 { Text("$share") }` stopped a page when `n` was 3, because pages computed every `let` with every update. The interpreter computes one when a view reads it.

- **Which ones wait** is decided by `mosaic_ir::lets::lazy` from two facts. The code could stop the program (`stops::value_can_stop`, which also looks into called functions and computed cells, and takes what the proofs know in a release build). And no view of the block is certain to read it. Certain is what stands first in a condition, in the items of a `for`, in an argument, or in a text without a condition around it. All others write the same code as before.
- **On pages** such a `let` is a function: `const share = () => div(10, sub(n, 3))` if that is as cheap as remembering it, otherwise `whenAsked(() => …)`, which computes once until the update says that something behind it has changed.
- **Native programs had the same mistake in the items of a `for` and in views that a component is given**, but not in the views of the component itself. The new test found it. There, such a `let` is computed each time that it is read, without a place for it.
- **Looked at nearby, by reading what a build writes and by tests, and right already:** `computed` values of components, defaults of properties, conditions in an `if`, guards of a `match`, `when` rules, and arguments of components in an `if`. Contents that a component shows behind a condition of its own are updated after that condition.
- `watch` and `async computed` with a value that stops still aren't put off (`gone_in_the_same_turn`, `inputs_that_are_computed`).

## How it was tested

On GitHub, for Linux. `local/both-next` was taken in between the runs, so they have different commits:

- `mosaic_c mosaic_prove`: 52381922584 on `ff0862b4f`, everything passes. `view_lets.mos` runs there as a native program too, with and without the sanitizers.
- `mosaic_fuzz`: 52392466990 on `cd0afb68f`, all tests pass, with an empty `open.txt`. Clippy complains about three lines that aren't from this branch: `make/belong.rs:442`, `make/ui.rs:671` and `print/items.rs:249`.
- `mosaic_ir mosaic_interp mosaic_js`: 52407429880 on `87f92c66a`. All of `mosaic_ir` and `mosaic_interp` pass. In `mosaic_js`, `test_blocks` and `test_blocks_in_node` stopped in one test of `view_lets.mos`, where a `let` that no view looked at divided by 0. That is the open difference `values_that_nobody_needs` of `crates/mosaic_js/tests/views.rs`. The test is in `unread_lets.mos` now, which pages don't run yet.
- The newest code, `1cf7668fc`: `mosaic_ir mosaic_interp mosaic_js mosaic_c` in 52413182531, everything passes, Clippy too. `view_lets.mos` runs there in the interpreter, in Chromium, in Node and as a native program, and `unread_lets.mos` in the interpreter and natively.
- The command: 52400356610 on `87f92c66a`.

With the command and `mosaic-fuzz` of that last build:

- `mosaic-fuzz run facts --from 0 --count 600` has no wrong value, and seed 384 is right. The build of `f44d594bb`, without this branch, makes the same program for 384 and finds a wrong value in it and in 391, 398, 547 and 585.
- `run facts --from 40000 --count 3000`: no wrong value. 16 right programs are refused. The one that was read, 40145, has no views, and `f44d594bb` refuses it too.
- `run ui --from 70000 --count 150`: the interpreter and the reference machine agree.
- `crates/mosaic_interp/tests/library/view_lets.mos`: 7 tests pass. They have the program from above, a child that calls two function values, a second `let`, a function value in a `let`, an `await`, an item of a `for`, and a block that is gone. With a command from before the change, 6 of the 7 fail.

With the first build of this branch, 52363087338, before `local/both-next` came in:

- All programs in `examples`, `examples/apps` and `examples/ports` that have tests pass them.
- The prover shows that `said` stays below 11 after a handler sets `left` to 20 and then reads `few`. The one from before refutes it. `checkout.mos` and `invite_row.mos` are proved as before.

**Not confirmed**:

- The specification wasn't built.
- `mosaic_check` was tested in 52367628648 only. What failed there came with `local/both-next` and was repaired there.
- The command wasn't built again after `87f92c66a`, so the random programs didn't run with what came in later, among it carrying.

## Questions

None.

## For others

- No program in `std`, `examples` or the tests was found that changes something in a handler and then reads a `let` of its view for the new value. This was searched by a script for handlers and lambdas with braces, and what it found was read. It doesn't see a change that one function value makes and another one reads.
