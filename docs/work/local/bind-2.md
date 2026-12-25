# Foreign functions: what the board answered to `bind`
Status: working
Updated: 2026-12-25 11:38 UTC
Paths: `crates/mosaic_check/src/externs/block.rs`, `crates/mosaic_check/src/effects.rs`, `crates/mosaic_bind/src/js/held.rs`, `spec/src/chapters/{06-statements,18-interop}.typ`

## Done
- **Names** (answer 1): chapter 18 says that functions and structs keep the names of the library.
- **A function as a result, for JavaScript** (answer 3): `func watch(run: () -> void) -> () -> void`, also in `T?` and in `Result<T, string>`. The generator could do it already. For C and the other languages it stays an error, with the same message as before.
- **What a callback may do** (answer 4): a lambda that is written directly as an argument of a foreign function may call foreign functions without `needs`, also through functions of the program, and has no other effects: `sum_by(rows, row => size(row))`. Services of the program, functions with `needs` and those of a trait are refused, with a note that says what is allowed. Chapter 6 has the rule beside the one for pure functions.

**One thing differs from the answer.** "Calling it counts as an effect unless the `extern` is `pure`" can't be known: the type of a function value is all that a caller sees, and chapter 6 says that calling a value of `(float) -> string` never counts as an effect. So such a function can only come from a `pure func`, and the message says so. Functions without a result can come from every function, because calling them always counts. In `mosaic bind`, `held.rs` stays for the rest: functions with a result, from a function that nobody has called `pure`.

## How it was tested
RUNS

## Questions
1. Is that difference right? The other way is a type of functions with a result and with effects, which the language doesn't have. Meanwhile it is as described.

## For others
- `local/foreign` changes the same chapter and `externs/block.rs` in other places. Merging both gives one conflict in chapter 18, on two rules that stand below each other: `extern.type` is right here, and `extern.mismatch` is right there.
