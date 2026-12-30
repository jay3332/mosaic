# What can't be worked out waits until the views are updated

Status: working
Updated: 2026-12-30 02:06 UTC
Paths: `spec/src/chapters/{14,15}-*.typ`, `spec/model`, `crates/mosaic_ir/src/{text,stops}.rs`, `crates/mosaic_interp/src/runtime`, `crates/mosaic_js`, `crates/mosaic_c`, `crates/mosaic_fuzz/src/machine`, `crates/mosaic_prove/src/states/due.rs`

`items[3]` with two items left, in the same turn in which the view that shows it goes away. This is question 7 of [`for-jay.md`](../for-jay.md), and `put-off.patch` taken up again after [`after-pass.md`](after-pass.md) and [`view-names.md`](view-names.md).

## What the patch still had to give, before any code

| Part of the patch | State of `local/both-next` |
| --- | --- |
| A computed value, a default or a `let` that can't be worked out counts as changed, and stops the program where it is read | In the specification and the interpreter. On pages too. In native programs a computed value of a component stops when it is only asked whether it has changed |
| A `watch` whose value can't be worked out is put off until the views are updated | **Missing everywhere.** `after-pass` doesn't answer it: watches are still looked at before the views, so the `watch` of a line that is about to go away reads its item first |
| The same for the inputs and arguments of an `async computed` | **Missing everywhere**, for the same reason. `after-pass` moved only the first start of one, from the making of the views to the loads of the turn |
| A computed value is an input of an `async computed` itself, and not what it is made from | **Missing.** All three runtimes get their inputs from `mosaic_ir/src/text.rs` |
| What a function of a module reads of a service is an input | **Missing** |
| A lambda in view code that names the width makes the code wait for it | **Missing** |

`after-pass` doesn't make it unnecessary. Two programs of the model show it with the command of today, which has `after-pass` in it:

- `gone_in_the_same_turn` stops with `list.index` at the first press: the `watch` of the app reads `items[2]` before the second one mends the choice.
- `inputs_that_are_computed` ends with `turn.endless`: `search()` counts its own runs, and the count is an input because a computed value is made from it.

## Done

- Chapters 14 and 15, and the model with three new scenarios. Its random programs make components in lists whose `watch`, `async computed` and computed values name what can go away in the same turn.
- The interpreter, the inputs in `mosaic_ir`, and the interpreter of the random programs (`mosaic_fuzz`).
- Pages: the part `OFF` of the runtime, which only programs get that have such a value.
- Native programs: `mos_has_value` and `mos_put_off` in the runtime (`MOS_INTERFACE` 39), and the C for watches, `async computed`, computed values and contexts that could stop the program.
- Random programs with an interface have a list in a service whose lines go away with their items (`mosaic_fuzz/src/make/going.rs`).
- The prover says that it can't tell what happens after a value is put off. Before, it took for granted that the program had stopped.

## How it was tested

- `python3 spec/model/check_turns.py`: 46 scenarios, 60 random programs. In 20 of these, watches were put off 1944 times and `async computed` 4056 times.
- *Try* 52631649575 passed on 34ffae0a6: all tests of `mosaic_ir` and `mosaic_interp`, with the three new scenarios and the random programs of the model.
- *Try* 52643312924 on 2dd518b57 (`mosaic_c`, `mosaic_js`) failed, and no expected text of the generated code changed. Repaired since, not run again yet: a name in the C for watches that collided with one in the generated code, the order of the parts in `names.js`, and "division by 0" in native programs where the interpreter says "division by zero". The C compiler refused `board`, `gallery`, `gallery_layers`, `pages` and `options`, so nothing is known yet about what these do. The three new scenarios did the same in native programs as in the interpreter, but for that text, and passed on pages.
- After it, `local/four-together` came in. *Try* 52657531156 on 0e56781d4 passed with both: `mosaic_fuzz`, `mosaic_prove` and `mosaic_rt`, and no expected text changed. In it, random programs were compared only between the checker, the interpreter and what is known about them. **The comparison with pages and native programs wasn't in it**: it needs the features `js` and `c` of `mosaic_fuzz`, which `try.yml` didn't turn on. It has the input `features` for that now, and that run is still to come.

## Questions

- Question 7 of [`for-jay.md`](../for-jay.md) isn't answered. This is built as recommended there, and can still be taken back.

## For others

- `whole.yml` tests `mosaic_fuzz` without the features `js` and `c`, so no run on GitHub compares random programs with pages or native programs unless it is asked to.

- `local/four-together` is in here at b4d833199, and `MOS_INTERFACE` is 39.
- `computed_paths` of `mosaic_js` fails with `Maximum call stack size exceeded` in a function that calls itself 8226 times. It does so in the logs of other branches too.
- Pages say "division by 0" where the interpreter and native programs say "division by zero".
