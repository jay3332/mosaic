# What can't be worked out waits until the views are updated

Status: working
Updated: 2026-12-30 03:47 UTC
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
- After it, `local/four-together` came in. *Try* 52657531156 on 0e56781d4 passed with both: `mosaic_fuzz`, `mosaic_prove` and `mosaic_rt`, and no expected text changed. In it, random programs were compared only between the checker, the interpreter and what is known about them. **The comparison with pages and native programs wasn't in it**: it needs the features `js` and `c` of `mosaic_fuzz`, which *Try* turns on since b9a737d72 when it is asked with `-f features='mosaic_fuzz/js mosaic_fuzz/c'`. That is still to come.
- Since then all of this is in `local/all-together`, and hasn't been compiled in that state yet. `waits_for_views.mos` (new) has the rule together with lazy columns, computed values of services, works, contexts, and handlers that read a `let`. With a command without the rule, four of its five tests stop where the rule says that the program goes on. With the rule nobody has run it yet, in none of the runtimes.
- The model of the page tests, `crates/mosaic_js/runtime/tests/order.py`, knows the rule, but its random programs have no value that stops. It didn't know computed values and sizes: 6 of the 46 scenarios of the specification failed on it, and now none does. It runs them before it writes programs, and refuses its version of 28 December. The 100 programs in `order.json` are the same as before.

## Read, with no fault found

How the rule works together with what others have added. This was only read, but for what the tests above say:

- Lazy columns take away the items that are gone in the same pass over the views, in all three runtimes.
- A run of an `async computed` that only computes may go on while it is outdated. That is asked before anything is put off, in all three.
- Functions of the library that are new count as code that could stop the program, unless `intrinsics.rs` lists them as total.
- A stop on a thread of a work never goes to the place where the window catches one.

## Questions

- Question 7 of [`for-jay.md`](../for-jay.md) isn't answered. This is built as recommended there, and can still be taken back.

## For others

- **`mosaic build --quick` leaves out what a service does by itself, without a message.** `service journal { mount { print("the journal opens") } func note(text: string) { print(text) } }`: with `mosaic run`, a program whose `run` needs `journal` prints "the journal opens" first, also when it never calls `note`. Machine code calls `note` as a plain function and makes no service, because `service_method` in `mosaic_low/src/lower/call.rs` only asks whether the function needs an instance. The same goes for a `watch`, an `async computed`, and the first value of a `state` that prints or stops. This was read, not run: no command here has `--quick`. `Line::of` could refuse a program if a service that its `run` consumes, or one that such a service consumes, has a `mount`, a `watch`, an `async computed`, or a `state` whose first value could print or stop. `cli` has some `state`, but only with first values that do nothing, so it stays possible.
- `--quick` can't come to a value that waits for the views: it refuses views, services with a state that is read, and async functions, each with a message.
- Native programs in WebAssembly can't catch a stop. There, a value that should wait stops the program, with its message, as a condition of a type that stops always did.
- `background` is still left out in `mosaic_c/tests/programs/blocks.rs`, because native programs "know no `in_background`". They do since [`works.md`](works.md), and `arrivals.mos` in the same folder uses it. Whether the program passes wasn't tried.
- `whole.yml` tests `mosaic_fuzz` without the features `js` and `c`, so no run on GitHub compares random programs with pages or native programs unless it is asked to.
- `computed_paths` of `mosaic_js` fails with `Maximum call stack size exceeded` in a function that calls itself 8226 times. It does so in the logs of other branches too.
- Pages say "division by 0" where the interpreter and native programs say "division by zero".
