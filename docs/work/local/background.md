# Work in the background, steps 1 and 2 of `cores.md`
Status: working
Updated: 2026-12-25 05:09 UTC
Paths: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_prove`, `mosaic_fuzz`, `std/core`, `editors/`, chapters 2, 6 and 15, `skills/mosaic/references`, `docs/guide`

## Done
- **Step 1**, written and not built yet: the units `b` and `gb`, and `0b` alone as zero bytes. The grammars in `editors/` take any word as a unit, so they stay as they are and only get cases.
  - `1.001kb` was refused as "not a whole number of bytes", because a `float` holds a little less. Now the digits decide. Whole numbers are exact also above 2^53, and a size that `int64` can't hold is `number.range`; until now it became a wrong number.
  - `ByteSize.text()` divides by `1b`, not by `1kb` and times 1000.

## How it was tested
Nothing was run yet.

## Questions
None of them holds up the work: without an answer I build what is written last in each.

1. **The local time in a work.** Rule 1 promises the time zone of the call, and rule 2 forbids every function of a service. But `clock.utc_offset(at)` is one, and it has another answer for each moment, so nobody can read it before for a table with ten thousand dates. Allowing functions of services that have no effects would need the implementation that the instance has at the call. *Otherwise:* refused with `background.effect`.
2. **`x.reload()` under rule 9.** The rule speaks only of changed inputs. *Otherwise:* `reload()` cancels the run at once, as today.
3. **A work of the type `void` that calls no foreign function** does nothing, and section 15 has no message for it. *Otherwise:* a warning in the words of `statement.unused`.

## For others
**Where `cores.md` doesn't fit the code.** The cloud decides about the design. This is what is built in its place, and why:

- **`ExprKind::Background(FuncId, Vec<Expr>)`** in place of `{ work, takes: Vec<(Place, LocalId)> }`: a function and the arguments that are evaluated at the call, like `Closure`. It says the same, since the position is the parameter. Every pass and every target already knows arguments, and tokens, contexts, sizes and states of services, which aren't a `Place`, can be taken too.
- **The second versions of functions** are made in a pass of their own at the end of `mono`, after `text::record`, so that the inputs of an `async computed` still come from the text. `locale.rs` does the same for one value. After it, a work reads no cell, service or token, and `validate` checks that. So `Program::background` isn't needed yet. The prover gets the right meaning for nothing: the arguments are from the turn of the call, the function runs in the turn of the arrival, and there it stops.
- **A `computed` "is taken along if it is up to date, and otherwise worked out once"** can't be said with parameters alone. It needs two small things in `mosaic_ir`: the value of a cell if it is up to date, otherwise `none`; and a function that is worked out at most once. A target may begin with `none` and with working it out each time: right, and only slower.
- **The interpreter can stop only where code jumps back.** `map`, `filter` and `sorted` are written in Mosaic, so they can be cut. Recursion without a loop can't, so calls have to count too; what that costs is measured first, because `quick-interp` works there. The function of a kernel with `over` runs inside of Rust and stays in one piece.
- **250 ms** (rule 9) needs a timer that belongs to no task. They count from the first change since *the run that is on its way* began. Counted from the last change, a slider that doesn't rest would never see the time end. Counted from the last value that arrived, one run that takes too long would leave no time at all for those after it: each further change would end them at once, and the photo would stand still, which is what the rule is there to prevent.
- **Types that can't go, through a type parameter**, have to be followed from each call of a generic function to the lambda, because the checker looks at generic functions once.

**What the targets need.** `mosaic_js` and `mosaic_c` get only an error `unsupported` for the new kind, so until they follow, a program with `in_background` runs under `mosaic run` and in tests, and can't be built. Exactly what they need comes here with step 2.

## To go on
1. **Step 1:** build; the tests of `mosaic_syntax`, `mosaic_check`, `mosaic_fuzz`, `mosaic_interp` and `editors/`; `python3 spec/check_grammar.py`; write `spec/src/generated` anew. Then `ready`. Nothing of step 2 is pushed before that.
2. **`mosaic_ir`:** `expr.rs`, `visit.rs`, `print`, `validate`, `text.rs` (`only_computes`), `effects.rs`, `uses`, `opt`, and the new `background.rs`. An arm in `mosaic_c` and `mosaic_js`.
3. **`std/core/types.mos`** and **`mosaic_check`:** `lang.rs`, `body/call.rs` and the new `body/background.rs` (lambda or name, what may go), `effects.rs` (`background.effect`), `kept.rs` (`lambda.stale`), `body/held.rs` (`async.old_value`), `body/async_.rs` and `body/instance.rs` (the second help), `codes/`, cases in `tests/cases/background.txt`.
4. **`mosaic_interp`:** works among what is known at once, with a stack of their own, in slices of 4 ms; stops and lines of `print` at the arrival; `TestClock.work` in `std/core/test.mos`; rule 9 in `runtime/tasks.rs`.
5. **`mosaic_prove`:** `exec/tasks.rs`, `states/follow.rs`, `states/waits.rs`, and loops that may not end.
6. **`mosaic_fuzz`:** the machine and the generator, first compared only with the interpreter.
7. Chapters 6 and 15, `skills/mosaic/references/state.md`, `docs/guide/11-async.md`.
