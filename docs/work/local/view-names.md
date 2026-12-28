# A `let` of a view keeps what the views were updated with last

Status: working
Updated: 2026-12-28 19:14 UTC
Paths: `spec/src/chapters/{05,14}-*.typ`, `docs/design/{language,runtime}.md`, `crates/mosaic_ir/src/{text,view}.rs`, `crates/mosaic_ir/src/opt`, `crates/mosaic_interp/src/{plan,runtime}`, `crates/mosaic_js/src/code/view`, `crates/mosaic_c/src/views`, `crates/mosaic_prove/src/{exec,states}`, `crates/mosaic_fuzz/src/{eval,machine}`

By the ninth machine, on top of [after-pass](after-pass.md). `if left < 10 { let few: Small = left; Button(on click => { left = 100; said = few }) }` gave `said` a 100, though `Small` is an `int where self < 10`: `few` was computed again when the handler read it. This was the way `view_names` of `tests/facts/open.txt`, which is empty now.

## Decided

- **The text decides which `let`s are set with the views**: those that a function of the component names (a handler, a lambda, the condition of a handler, an index behind `bind`). They are in `Component::kept`, written down once before anything is optimized. The specification calls them _steady_.
- They run at the start of their block, in their order, before its views, when the block is made and when views are updated. Functions read the value that is there. A `let` that only another `let` names isn't in it: the code of the other one computes it in the update.
- Every other `let` is only read by views and stays lazy, so `values_that_nobody_needs` keeps its meaning.
- **Needing the size**: such a `let` doesn't wait. It is set with the size of the window at first and again as soon as the size is known, like an argument of a built-in view. Functions can read it from the beginning, so it has to have a value.
- The optimizer keeps such a `let` if its code can stop the program or print, also when nothing reads it any more, and doesn't dissolve its block. Proofs don't look into its code.
- In C, a context that an instance provides and whose value depends on such a `let` is computed by the views, not when somebody asks for it.
- The prover evaluates it with the cells of the last update. Before an `await` that lies in the past, in handlers of `disappear`, and after something outside may have changed in the same turn, it can be anything.
- The checker of refinement types needed no change: what a function knows about states and `let`s ends where the function begins, except their types.
- In the reference machine of random programs, a lambda in a view captured the names of its blocks. Now it reads their cells, as chapter 5 says.

## How it was tested

With the command and `mosaic-fuzz` that were built from this branch:

- `crates/mosaic_interp/tests/library/view_lets.mos`: 7 tests pass in the interpreter. They have the program from above, a child that calls two function values, a second `let`, a function value in a `let`, an `await`, an item of a `for`, and a block that is gone. `tests/facts/views.mos` passes too. With the command from before the change, 6 of the 7 fail.
- `mosaic-fuzz run facts`: 200 programs from seed 20000 and 3000 from 40000 have no wrong value. The command from before finds 18 wrong values by `view_names` in the first 1500 of those from 40000. Two kinds of right programs are refused, and it refuses them too.
- `mosaic-fuzz run ui`: 60 programs, 150 from 15000 and 150 from 25000. `run pure`: 40. The interpreter and the reference machine agree on all.
- The other tests in `tests/library` pass in the interpreter, except `private_user.mos`, which needs another module and can't be run alone. So do those of all programs directly in `examples`, `examples/apps` and `examples/ports` that have some.
- The prover shows that `said` stays below 11 after a handler sets `left` to 20 and then reads `few`. The one from before refutes it. `checkout.mos` and `invite_row.mos` are proved as before.

**Not confirmed**:

- Nothing ran in a browser or as a native program. The JavaScript for one program was read and looks right. No C was compiled or read.
- No Rust test was compiled, also not the new ones in `crates/mosaic_ir/tests/text.rs`.
- The specification wasn't built.

## Questions

None.

## For others

- No program in `std`, `examples` or the tests was found that changes something in a handler and then reads a `let` of its view for the new value. This was searched by a script for handlers and lambdas with braces, and what it found was read. It doesn't see a change that one function value makes and another one reads.
