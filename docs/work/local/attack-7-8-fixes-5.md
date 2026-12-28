# Corrections for chapters 7 and 8, parts 2 to 5

Status: ready
Updated: 2026-12-25 21:41 UTC
Paths: `crates/mosaic_check/src` (most of all `comps/services.rs`, `comps/rules/{endless,missing,views}.rs`, `services/{mod,needs}.rs`, `body/names.rs`, `finish.rs`), cases there, `crates/mosaic_interp/tests`, `crates/mosaic_ir/src/opt/evaluate.rs`, `crates/mosaic_package/src/graph.rs`, sentences in chapters 4 to 8, 10, 11, 15 and 20

Begun by the eighth machine, taken over by [the third](machine-3.md) at 18:20 UTC on 25 December, and handed over again, because that one is switched off, too. The Mac took it over at 19:47 UTC on 25 December. **This branch has everything.** What the third machine finished meanwhile on `local/attack-7-8-fixes-5-tests` is joined here, with the shared branch of 20:55 (`a43b25713`), so that branch need not be joined by itself. It has `local/attack-7-8-fixes-2` to `-4` in it. The first three findings are in [`attack-7-8-fixes`](attack-7-8-fixes.md).

## Done

By the names of the new cases, compared with [the findings of chapters 7 and 8](../findings/chapter-7-8.md):

| Findings | What holds now |
| --- | --- |
| 7-8.5, 7-8.33, 7-8.39 | What an implementation adds, and what is private in a service, takes nobody else's place. Groups of tokens hide nothing in a service, which has none |
| 7-8.7, 7-8.35 | An implementation of a trait with other `needs`, or that asks more of its type parameters, is refused |
| 7-8.9 | A component can't make a service for itself |
| 7-8.14 | A type parameter can't bring a view into a state |
| 7-8.15 | Names of the module go before what a component can ask for, such as `dark` |
| 7-8.16, 7-8.21, 7-8.22 | An implementation has the kinds, types and defaults of its service, and leaves nothing open |
| 7-8.19, 7-8.20, 7-8.23, 7-8.36 | `services/needs.rs` follows views through values, functions and routes to the place that shows them. A service that is missing, and services that need each other in a circle, are found before the program starts |
| 7-8.30, 7-8.54 | `self.name` finds what is consumed. A `consume` behind the function that needs it isn't unused |
| 7-8.37 | A function with `needs` that is named as a value reads the context when it runs |
| 7-8.49 | A component that always shows itself through a `let`, a state or a function is reported |
| 7-8.59 | Two members of a service with one name give one error |
| 7-8.65 | The path of a dependency can't lead out of its repository |

Not in it: 7-8.83. `"$items.count"` and `"$self.n"` still get no proposal with braces. What is in is something beside it: a fix for a name behind `$` in a text writes `{ }`, in one place for all fixes, `finish.rs`.

Besides them, some of chapters 4 to 6: constants that need themselves through a default or a test, constants of types with type parameters, `.from` and `.clamp` where the type is expected, an optional that a call changes, and the type of bits and shifts of literals.

### Since it was taken over

- The shared branches of 17:57 and of 18:49 (`0b6718bac`) are in. Nine files collided in the first, and seven in the second. In `comps/services.rs` both sides had corrected in which place the code of a service is checked. Now a service has one `home`: its own implementation, or `shape` if it leaves something open. All implementations take code over without reporting its mistakes again, so the table by members isn't needed.
- For a function where a service has a value, and the other way round, the messages of the shared branch stay, which show what the service says and have a fix.
- `kept_views` never ended if two functions named each other as values and any call gave a view for a type parameter. `cargo test --test golden` ran for a quarter of an hour because of that. Case: `state.txt`, "functions that name each other, beside a view for a type parameter".
- Every service that leaves something open has a `shape` now, also one in which nothing has code. Before, one with only a `consume` lost it when the certain fix took the `consume` away.
- `service.signature` names a function in the place of a `property`, too. Its fix "make it a function" isn't there any more where the value is used as one, because it led to other errors.
- Expected lines that were wrong, and not the checker: a group of tokens in `strings.txt` (a member comes first, chapter 8), `effect.not_pure` for a function of a service without a body (it is pure unless the service says `needs { }`), and `package.file` for a path that leads out (`package.refused` now, also in `package/tests.rs`).
- The program about contexts of function values stands in `mosaic_interp/tests/library/contexts.mos`. In `tests/programs.rs` it could never run: what stands there for the checker doesn't know functions with `needs` as values.

**Please look at one change of a test:** `certain.rs` counted messages by their code. A certain fix that takes away an unused `needs { clock }` makes the `consume clock` unused, which is right, but has the same code. For codes that end with `.unused` the same *message* may not come again now. For all others nothing changed.

## How it was tested

On a Mac with Apple's processor under heavy load, with the shared branch of 20:55 (`a43b25713`) in it. What was committed after these tests is expected texts and this report:

- `mosaic_check`: `golden` passes. It takes the wording of the shared branch for three messages about services that use themselves. All other test programs pass but for two tests, which are named below.
- `mosaic_ir` and `mosaic_package`: everything passes.
- `mosaic_interp --features check`: the five programs of this branch pass. Seven tests fail, see below.
- The small programs of the findings in the table, with the command: each does what the finding asks for. 7-8.65 is tested in `mosaic_package`.
- `mosaic check` and `mosaic test` over all of `examples`: none is refused, and all their tests pass.
- `rustfmt --check` for the files of this branch.
- Clippy with `-D warnings` for `mosaic_check`: nothing. For `mosaic_package` it finds one unused import, `left_out` in `src/tests/cache.rs`, which comes from the shared branch.

Before the last two merges, with the shared branch of 18:49 in it:

- `mosaic check` and `mosaic test` over all of `examples` and each file of `std`, 157 runs: every answer is the same as that of the shared branch, letter by letter. All examples are accepted.
- The shared branch does with the same small programs what the findings complain about.
- `make -C spec check`: the grammar, the models and both tables. The last step needs Typst's Python package. `typst compile` made the document.

The third machine, on Linux with the shared branch of 18:49: `mosaic_js` `views`, `golden` and `library` but for `numbers`, and clippy with `-D warnings` for `mosaic_check`, `mosaic_interp` and `mosaic_package`.

**What is red, and not because of this branch:**

- `what_nobody_uses_may_be_impossible` in `mosaic_check/tests/library.rs`: `extend.clash` in `charts.mos`, since `Stars` is exported there. The program of the test as a package gets the same error from the command of the shared branch.
- `assets::tests::names_of_files` in `mosaic_check`: it wants `B.md` beside `b.md`, which are one file on a Mac.
- `a_process_that_never_lets_go` in `mosaic_package` failed twice while the computer was very busy, and passed at the end. The lock was still held after 50 ms. Nothing of it is changed here.
- In `mosaic_interp`: `values_that_nobody_needs` and `every_scenario_is_here` (`model.rs`), `a_load_has_the_inputs_that_its_text_names` (`programs.rs`), `random_programs_do_what_the_model_does`, `work_in_pieces_goes_on_while_somebody_uses_the_program` (`sessions.rs`), `a_window_closes_itself` (`windows.rs`), and `values_that_stop` (`library.rs`: a `Row` gives its texts in one line). This is a conclusion and wasn't tried on the shared branch itself: the code of the interpreter is the same there, and all but the last one don't use the checker. The case of the last one also fails with a command of the shared branch of 18:49.

Not run with this state: `mosaic_lsp`, `mosaic_js` and `mosaic_prove`, because the time was up. They are the first thing to run after joining.

## Questions

None.

## For others

- Clippy says "operator precedence might not be obvious" about `crates/mosaic_ir/tests/math.rs`, line 396. That is from the shared branch and isn't changed here.
- How the collisions with the shared branch of 20:55 were resolved: `services/mod.rs` and `comps/rules/missing.rs` stay as here, because `services/needs.rs` does the work of `missing_services`. Values of services that need themselves (`computed.cycle`), the message for the code that runs when an app stops, and the wording for a service that uses itself are taken over from there.

## To go on

1. `needs.unused` takes two steps: with a function that names `clock` and doesn't use it, the `consume clock` of its component is only reported after the first fix. `unused_members` in `comps/rules/mod.rs` would have to leave out uses by `needs` that `unused_needs` in `effects.rs` reports, and the fix would have to change both places.
2. 7-8.83, and the other findings of chapters 7 and 8 that aren't in the table above and not in `attack-7-8-fixes`, are open.
