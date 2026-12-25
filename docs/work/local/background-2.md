# Work in the background, step 2 of `cores.md`
Status: working
Updated: 2026-12-25 06:55 UTC
Paths: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_prove`, `mosaic_fuzz`, `std/core`, `editors/`, chapters 2, 6 and 15, `skills/mosaic/references`, `docs/guide`

## Done
Step 1 is on the branch `local/background`, which is in here.

- **Step 2**. It compiles, and its own tests in the interpreter and the checker pass. The rest is under *How it was tested*:
  - `mosaic_ir`: `ExprKind::Background` and `ExprKind::Known`, the pass `background.rs`, `func.once`, `LoadText::only_computes`, `OUTDATED_FOR`.
  - `mosaic_check` and `std/core/types.mos`: the special form, `background.lambda`, `background.effect`, `background.type`, `lambda.stale` and `async.old_value` for works, second fixes at `async.operand` and `load.call`.
  - `mosaic_interp` and `std/core/test.mos`: works on a stack of their own (`runtime/works.rs`), 4 ms for each picture, one turn for each arrival, stops and lines of `print` at the arrival, `TestClock(work: …)`, and rule 9.
  - `mosaic_prove`: the value of a work is followed, not only its type. Rule 9 isn't followed yet: if somebody reads `x.value` of a value that only computes, what comes after a change of its inputs counts as unknown.
  - `mosaic_js`, `mosaic_c`, `mosaic_shader`: one arm each that says that it isn't there yet.
  - Chapters 6, 15 and 19, `skills/mosaic/references/state.md`, `docs/guide/11-async.md`.
  - Tests: `mosaic_interp/tests/library/background.mos` and two in `library.rs`; `mosaic_check/tests/cases/background.txt`.

## How it was tested
On the Mac, on top of the shared branch at `abdc710d`. That commit was tested alone too, and the failures were compared.

- `cargo check` of `mosaic_ir`, `mosaic_check`, `mosaic_interp`, `mosaic_prove`, `mosaic_c`, `mosaic_shader`: compiles. `mosaic_js` had one match that didn't know the new kinds (`view/parts.rs`). It is corrected and **wasn't compiled again**.
- `cargo test -p mosaic_interp --features check --test library`: 27 pass, among them the three about works, optimized and not: values, order, cancelling, `print`, stops, rule 9 with works of 40 ms and 400 ms, and pictures during a long work. `seams` fails because of a warning `link.nowhere`, which has nothing to do with works.
- `cargo test -p mosaic_check`: the cases of `golden` that fail are the 20 of `abdc710d`. All messages in `background.txt` were read before they were kept. In `state.txt` one line is new: the second fix of `load.call`.

What fails and doesn't fail on `abdc710d`:

1. `fixes_help`: the second fix of `async.operand`, "run it beside the window", leads to `effect.not_pure` in the example of that code.
2. `examples_are_right`: the example in chapter 6 had two root views. Corrected, and **not run again**.
3. `deep_json` in `mosaic_ir/tests/evaluate.rs` stops with `TooDeep` at 1000. **It isn't known** whether that is from here: the tests of `mosaic_ir` weren't run on `abdc710d`.

Nobody has run yet: the other tests of the interpreter with step 2, and all tests of `mosaic_prove`, `mosaic_js`, `mosaic_c`, `mosaic_fuzz`, `mosaic_play` and `mosaic_tools` with it; the playground, where a slice is a number of steps; clippy.

For step 1 the tests of the interpreter ran without the feature `check`, so without `library.rs`. With it they ran only here, together with step 2, with the result above.

## Questions
None of them holds up the work: without an answer I build what is written last in each.

1. **The local time in a work.** Rule 1 promises the time zone of the call, and rule 2 forbids every function of a service. But `clock.utc_offset(at)` is one, and it has another answer for each moment, so nobody can read it before for a table with ten thousand dates. Allowing functions of services that have no effects would need the implementation that the instance has at the call. *Otherwise:* refused with `background.effect`.
2. **`x.reload()` under rule 9.** The rule speaks only of changed inputs. *Otherwise:* `reload()` cancels the run at once, as today.
3. **A work of the type `void` that calls no foreign function** does nothing, and section 15 has no message for it. *Otherwise:* a warning in the words of `statement.unused`.

## For others
**Where `cores.md` doesn't fit the code.** The cloud decides about the design. This is what is built in its place, and why:

- **`ExprKind::Background(FuncId, Vec<Expr>)`** in place of `{ work, takes: Vec<(Place, LocalId)> }`: a function and the arguments that are evaluated at the call, like `Closure`. It says the same, since the position is the parameter. Every pass and every target already knows arguments, and tokens, contexts, sizes and states of services, which aren't a `Place`, can be taken too.
- **The second versions of functions** are made in a pass of their own at the end of `mono`, after `text::record`, so that the inputs of an `async computed` still come from the text. `locale.rs` does the same for one value. After it, a work reads no cell, service or token, and `validate` checks that. So `Program::background` isn't needed yet. The prover evaluates the function with the arguments at the call, and hands the value on to the arrival. So it reports a stop at the call, also for a work that would be cancelled before it arrives: more than can happen, never less.
- **A `computed` "is taken along if it is up to date, and otherwise worked out once"** can't be said with parameters alone. It needs two small things in `mosaic_ir`: the value of a cell if it is up to date, otherwise `none`; and a function that is worked out at most once. A target may begin with `none` and with working it out each time: right, and only slower.
- **The interpreter can stop only where code jumps back or calls a function by its name**, which it counted already, so the loop does nothing new. `map`, `filter` and `sorted` are written in Mosaic, so they can be cut. The function of a kernel with `over` runs inside of Rust and stays in one piece. In the playground the interpreter has no clock, so a slice is a number of steps there.
- **One work runs after the other** in the interpreter, in the order of the calls. In a test without `work:`, whatever else is known at once comes first, then the works.
- **250 ms** (rule 9) needs a timer that belongs to no task. They count from the change since which *the run that is on its way* has been out of date without a break. Counted from the last change, a slider that doesn't rest would never see the time end. Counted from the first change since the last value that arrived, which was the first idea, one run that takes too long would leave no time at all for those after it: each further change would end them at once. For runs of less than 250 ms both are the same.
- **The test in section 17** says that an input that changes every 8 ms for 2 s, with works of 40 ms, gives about 25 values. By rule 9 the next run begins when the one before arrives, so it is one every 40 ms, about 50. The test here expects 51 with the last one.
- **Types that can't go, through a type parameter**, have to be followed from each call of a generic function to the lambda, because the checker looks at generic functions once.

**What the targets need.** `mosaic_js` and `mosaic_c` get only an error `unsupported` for the new kind, so until they follow, a program with `in_background` runs under `mosaic run` and in tests, and can't be built. What they need:

1. `ExprKind::Background(func, captures)`, of the type `Task(T)`: evaluate the captures at the call, and call `func` with them later, in no instance. It has no parameters. It is awaited, spawned and put into tuples like a call of an async function, so `is_async_call` in `mosaic_js/src/code/tasks.rs` and `await_` and `spawn` in `mosaic_c` have to know it. It is an operation: `finish` in a turn of its own, in place at first.
2. `ExprKind::Known(cell)`, of the type `T?`: the value of a computed cell if it is up to date. `none` is always right.
3. The intrinsic `func.once(work: () -> T) -> () -> T`: a function that works out its value at the first call. Giving back `work` is right, and only slower.
4. A stop and the lines of `print` of a work wait for the turn of its arrival, and are dropped with it.
5. `LoadText::only_computes` of an `async computed` and `mosaic_ir::OUTDATED_FOR`: rule 9, as in `load_may_go_on` and `load_ended` in `mosaic_interp/src/runtime/tasks.rs`.
6. `TestClock` has the property `work` behind `at`. `mosaic_js/runtime/src/test.js` knows only `at`.

**A gap in the checker.** A work that calls a function of a trait through a type parameter, whose implementation calls a `pure` function of JavaScript, isn't refused.

## To go on
1. The three failures above. For `deep_json`, first run it on `abdc710d`.
2. Take in the shared branch (`28728d8d` or newer), and compile again.
3. The tests of all crates that are named above as not run, compared with the shared branch. Clippy.
4. `await load()` and `spawn load()` in a work are reported twice, for the word and for the call. Once is enough.
5. A work that gives a value which nobody uses, as in `func later() { in_background(() => 1) }`, has no warning.
6. Tests for `mosaic_ir/src/background.rs` in `mosaic_ir/tests/background.rs`: what is captured, a computed value that is known and one that isn't, functions that call each other.
7. `mosaic_prove`: rule 9 with a run that can still arrive, and works whose loops may not end. Tests for both.
8. `mosaic_fuzz`: `in_background` around random pure calls, first compared only with the interpreter.
9. Measure `quick-interp` before and after.
