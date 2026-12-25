# Work in the background, step 2 of `cores.md`
Status: ready
Updated: 2026-12-25 15:02 UTC
Paths: `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_prove`, `mosaic_fuzz`, `std/core`, `editors/`, chapters 2, 6 and 15, `skills/mosaic/references`, `docs/guide`

## Done
Step 1 is joined. Step 2:

- `mosaic_ir`: `ExprKind::Background` and `ExprKind::Known`, the pass `background.rs`, `func.once`, `LoadText::only_computes`, `OUTDATED_FOR`.
- `mosaic_check` and `std/core/types.mos`: the special form, `background.lambda`, `background.effect`, `background.type`, `lambda.stale` and `async.old_value` for works, second fixes at `async.operand` and `load.call`, and a warning for a work whose value nobody uses and that does nothing else. Where an `int?` or a type with a condition is expected, the lambda gives just that: `let first: int? = await in_background(() => points.find(…))`. Other functions with a type parameter take the type below.
- `mosaic_interp` and `std/core/test.mos`: works on a stack of their own (`runtime/works.rs`), 4 ms for each picture, one turn for each arrival, stops and lines of `print` at the arrival, `TestClock(work: …)`, and rule 9.
- `mosaic_prove`: the value of a work is followed, not only its type, and so is rule 9. A work stops the program when it arrives, not at the call, and a work whose loop may not end leaves open whether what waits for it goes on.
- `mosaic_fuzz`: random programs have works, which are compared with the interpreter, in a test and as a window. Where `js` or `c` is compared too, they are left out. Five programs with a mistake for the codes `background.*`.
- `mosaic_js`, `mosaic_c`, `mosaic_shader`: one arm each that says that it isn't there yet.
- Chapters 6, 15 and 19, `skills/mosaic/references/state.md`, `docs/guide/11-async.md`.

**A wrong proof is corrected.** Before the last version of `mosaic_prove` here, `reaches` could be proved for a component whose work can stop. No version with it was joined.

## How it was tested
On the Mac, on top of the shared branch at `ab4539ea9`. What fails is compared with `Whole` 51796421911, GitHub's run of that commit without this work.

| Tests | Here | On `ab4539ea9` without this work |
| --- | --- | --- |
| `mosaic_interp` with `check` | all pass, also `library` with the ten tests about works | passes |
| `mosaic_check` | `golden` fails in 6 cases and `certain` with one new kind, `type.unknown_member`. All cases of `background` pass | the same cases |
| `mosaic_syntax`, `mosaic_ir` | pass, but for `repeated_pieces`, which compares times: it failed at a load of 100 and passed in two of three runs after that. Nothing in `mosaic_syntax` is changed here | |
| `mosaic_fuzz` | all pass | passes |
| `mosaic_tools`, `mosaic_lsp` | four of `mosaic_tools` fail: `what_is_offered_is_proved`, `problems_are_told_where_they_are_written`, `what_is_shown`, `closed_layers_are_not_on_the_screen`. `mosaic_lsp` passes | the same four |
| `mosaic_prove` with `check` | `background`, `states`, `agree`, `spec` and the others pass. `checkout`, `messages` and `library` fail | the same three. For `library` that was tried on the Mac: the same 5 examples and the same 15 components of the library |
| `mosaic_js`; of `mosaic_c` only `--lib` and `golden` | all pass | |

- **Random programs**: 6,000 programs with interfaces, 3,000 of them with works in nearly each. The interpreter, its optimized forms and the program as a window agree about the works. Two mistakes were found that way and corrected: the expected type didn't reach the lambda, and the fuzzer's window ended before the last work arrived.
- `mosaic_cli` with `--skip without_a_terminal`, at `de9f80a08`: all pass but the tests of the terminal below.
- `docs/guide/check.py`, `skills/check.py` and `spec/check_grammar.py`: no problems. `spec/diagnostics.py` wrote its table anew.
- Clippy with `-D warnings`: nothing in lines from here. In `mosaic_c`, `mosaic_js/src/css/setting.rs`, `mosaic_prove/tests/layout.rs` and `mosaic_prove/tests/agree.rs` it finds something in lines of others.
- **Not done**: `quick-interp` wasn't measured before and after, because the Mac was at a load of 40 to 120 all day. The tests of `mosaic_c` that link whole programs didn't run here.

## Questions
None of them holds up the work: without an answer I build what is written last in each.

1. **The local time in a work.** Rule 1 promises the time zone of the call, and rule 2 forbids every function of a service. But `clock.utc_offset(at)` is one, and it has another answer for each moment, so nobody can read it before for a table with ten thousand dates. Allowing functions of services that have no effects would need the implementation that the instance has at the call. *Otherwise:* refused with `background.effect`.
2. **`x.reload()` under rule 9.** The rule speaks only of changed inputs. *Otherwise:* `reload()` cancels the run at once, as today.
3. **A work of the type `void` that calls no foreign function** does nothing, and section 15 has no message for it. *Otherwise:* a warning in the words of `statement.unused`.

## For others
**Where `cores.md` doesn't fit the code.** The cloud decides about the design. This is what is built in its place, and why:

- **`ExprKind::Background(FuncId, Vec<Expr>)`** in place of `{ work, takes: Vec<(Place, LocalId)> }`: a function and the arguments that are evaluated at the call, like `Closure`. It says the same, since the position is the parameter. Every pass and every target already knows arguments, and tokens, contexts, sizes and states of services, which aren't a `Place`, can be taken too.
- **The second versions of functions** are made in a pass of their own at the end of `mono`, after `text::record`, so that the inputs of an `async computed` still come from the text. `locale.rs` does the same for one value. After it, a work reads no cell, service or token, and `validate` checks that. So `Program::background` isn't needed yet. The prover evaluates the function with the arguments at the call, and hands the value or the stop on to the arrival.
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

**What others can correct.**

- **`mosaic run` in the terminal doesn't always show that a program has stopped.** Under load, `running::an_endless_loop_is_stopped` and `running::stops_and_starts_again` wait 60 s for the message: 7 failures in 10 rounds with this work, 6 in 10 without it, at `de9f80a08`. No other test fails. It may be `Shown::frame` in `mosaic_preview/src/shown.rs`: it looks for a stop after the picture is made and takes `is_new` back in the same step, so a stop in a frame, and not in an input, would ask for no further one. That was only read, not tried.
- `everything_in_the_library_fits` in `mosaic_prove` said nothing about the library on `ab4539ea9`, because the prover ended with a panic for a function of Rust without parameters (`exec/intrinsics.rs`). That is corrected here. Now it shows what was behind it: 15 components, among them `Divider`, `IconButton`, `Page` and `Rating`, for which it finds an example where something doesn't fit.
- Four tests of `terminal/runs.rs` look for `src/main.mos:15:`. In the temporary folder of a Mac the path is so long that it is wrapped, so they fail there. With a short `TMPDIR` they pass, but for the mistake above.

## To go on
Nothing here is half done. What comes next in `cores.md` is step 3, and the six things above for `mosaic_js` and `mosaic_c`. When they are there, take the feature `works` out of the exception in `mosaic_fuzz/src/command/mod.rs`, so that both are compared too.
