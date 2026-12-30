# What can't be worked out waits until the views are updated

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:28 UTC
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
- Random programs with an interface have a list in a service whose lines go away with their items (`mosaic_fuzz/src/make/going.rs`). Two of five programs with services have it, and some values in it are divisions by the number of items.
- Most random programs of the page tests (`order.py`, `order.page.js`) have such a list too, with items and divisions in watches, computed values, arguments and inputs. `order.json` is new. `order.py` now skips programs that are too long before it runs them, so a hundred take four minutes instead of fifteen.
- Native programs free the message of a stop that is caught. *Try* 52674094446, the first run with sanitizers, found that `input_that_always_stops.mos` leaked it. `panic` now gives its text away (`mos_stop_str`), after what was only needed to make the text has ended.
- The prover says that it can't tell what happens after a value is put off. Before, it took for granted that the program had stopped.

## How it was tested

- `python3 spec/model/check_turns.py`: 46 scenarios, 60 random programs. In 20 of these, watches were put off 1944 times and `async computed` 4056 times.
- *Try* 52631649575 passed on 34ffae0a6: all tests of `mosaic_ir` and `mosaic_interp`, with the three new scenarios and the random programs of the model.
- *Try* 52643312924 on 2dd518b57 (`mosaic_c`, `mosaic_js`) failed, and no expected text of the generated code changed. Repaired since, not run again yet: a name in the C for watches that collided with one in the generated code, the order of the parts in `names.js`, and "division by 0" in native programs where the interpreter says "division by zero". The C compiler refused `board`, `gallery`, `gallery_layers`, `pages` and `options`, so nothing is known yet about what these do. The three new scenarios did the same in native programs as in the interpreter, but for that text, and passed on pages.
- After it, `local/four-together` came in. *Try* 52657531156 on 0e56781d4 passed with both: `mosaic_fuzz`, `mosaic_prove` and `mosaic_rt`, and no expected text changed. In it, random programs were compared only between the checker, the interpreter and what is known about them. **The comparison with pages and native programs wasn't in it**: it needs the features `js` and `c` of `mosaic_fuzz`, which *Try* turns on since b9a737d72 when it is asked with `-f features='mosaic_fuzz/js mosaic_fuzz/c'`. That is still to come.
- With the command of Tool 52673281990 (91b688199), all five tests of `waits_for_views.mos` pass in the interpreter: lazy columns, computed values of services, works, contexts, and handlers that read a `let`. With a command without the rule, four of them stop where the rule says that the program goes on.
- With the same command, 600 random programs with an interface (seeds from the first on, before the last change to `going.rs`) do in the interpreter what the model of `mosaic_fuzz` says, as far as it knows them (407).
- Without the rule, random programs differ. Of the first 200 with an interface, 38 have a list that gets shorter, and 14 of them stop with `list.index` in the command without the rule. Of the 100 in `order.json`, 57 have a value that can stop, and 34 change when the rule is taken out of the model. If only arguments, only inputs, or the last start of what is still needed are left out, 11, 6 and 23 change. **Two wrong rules aren't found**: loads that start before watches at the end, and all that is put off starting at once instead of the first alone.
- The model of `order.py` runs the 46 scenarios before it writes programs.
- **Not run by anybody yet**: the new `order.page.js`, not even for its syntax, since there is no node here. The new lines of `going.rs` haven't been compiled. A program written by hand with such divisions does what it should in the interpreter.

- **The message that is freed is untested**: neither the C nor the Rust has been compiled. `put_off` in `runtime/tests/turns.c` has a case for it, which checks that no block is left, and the corpus has the program that leaked.

### What a caught stop leaves behind in native programs

A stop is a `longjmp` over the functions that were running. Its message is freed now. What else they held at that moment stays until the program ends: lists, texts and function values that they had made, and an owner of what they had kept. `words.map(f)[i]` leaves the new list each time it is put off, and `items[i]` leaves nothing. It can't be freed from outside: a function may have stored a computed value or a constant just before it stopped, and that is in use, and an owner that was counted leaves no trace.

| Who catches a stop | What happens to what was held |
| --- | --- |
| `mos_has_value` (`watch`, `async computed`) | Stays, but for the message |
| Conditions of refinement types (`MOS_TRY`), styles of a view that goes away, constants that a work needs (`MOS_ATTEMPT_BEGIN`) | The same. They leaked the message too, and no longer do |
| Works on another thread | All of it is freed when nobody waits for the work any more (`mos_own`), since nobody else knows it. Otherwise the stop ends the program |
| Tests, `defer`, tasks | They catch nothing: the process ends, a test has one of its own, and no `defer` runs |

So a run with sanitizers can still find leaks below `mos_has_value` in random programs with an interface. The lines of `going.rs` leave nothing: their values are items and divisions of whole numbers, whose messages are on the stack. The programs of `order.json` only run on pages, in no native program.

### Size of pages

`app.js` in bytes, and compressed, with a command without the rule and with it:

| Program | Without | With |
| --- | --- | --- |
| `counter`, `dashboard`, and a small one with a `watch` that can't stop | 4592, 96522, 8880 | the same |
| `todo` | 50318 (21226) | 50330 (21235) |
| a small one with `watch items[i]` | 9177 (4450) | 9506 (4595) |
| a small one with `async computed size = measure(items[i])` | 11036 (5311) | 11469 (5498) |

So a program pays 330 to 430 bytes, 145 to 190 compressed, once it has such a value, and otherwise next to nothing. The commands differ in some other things too.

## Read, with no fault found

How the rule works together with what others have added. This was only read, but for what the tests above say:

- Lazy columns take away the items that are gone in the same pass over the views, in all three runtimes.
- A run of an `async computed` that only computes may go on while it is outdated. That is asked before anything is put off, in all three.
- Functions of the library that are new count as code that could stop the program, unless `intrinsics.rs` lists them as total.
- A stop on a thread of a work never goes to the place where the window catches one.

## Questions

- Question 7 of [`for-jay.md`](../for-jay.md) isn't answered. This is built as recommended there, and can still be taken back.

## For others

- Reported to the part it belongs to: **`mosaic build --quick` leaves out what a service does by itself, without a message.** `service journal { mount { print("the journal opens") } func note(text: string) { print(text) } }`: with `mosaic run`, a program whose `run` needs `journal` prints "the journal opens" first, also when it never calls `note`. Machine code calls `note` as a plain function and makes no service, because `service_method` in `mosaic_low/src/lower/call.rs` only asks whether the function needs an instance. The same goes for a `watch`, an `async computed`, and the first value of a `state` that prints or stops. This was read, not run: no command here has `--quick`. `Line::of` could refuse a program if a service that its `run` consumes, or one that such a service consumes, has a `mount`, a `watch`, an `async computed`, or a `state` whose first value could print or stop. `cli` has some `state`, but only with first values that do nothing, so it stays possible.
- `--quick` can't come to a value that waits for the views: it refuses views, services with a state that is read, and async functions, each with a message.
- Native programs in WebAssembly can't catch a stop. There, a value that should wait stops the program, with its message, as a condition of a type that stops always did.
- `mosaic-fuzz run ui --parts page` says nothing when the command was built without the feature `js`, or when no part has that name: it compares nothing with it, and passes.
- `mosaic build --quick` still leaves the message of a `panic` behind when a condition of a type catches it: `Fun::panic` in `mosaic_low/src/lower/expr.rs` calls `mos_stop`. `mos_stop_str` is there for it.
- A foreign function that fails in a value that is put off leaves its answer behind (`mos_answer_given`).
- `run.py` of the runtime compares `turns` in WebAssembly too, if `ziglang` is there. `put_off` can't pass there, since nothing catches a stop.
- `whole.yml` tests `mosaic_fuzz` without the features `js` and `c`, so no run on GitHub compares random programs with pages or native programs unless it is asked to.
- `computed_paths` of `mosaic_js` fails with `Maximum call stack size exceeded` in a function that calls itself 8226 times. It does so in the logs of other branches too.
- Pages say "division by 0" where the interpreter and native programs say "division by zero".
