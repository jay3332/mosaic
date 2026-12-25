# calls that are computed when the program is checked
Status: working
Updated: 2026-12-25 09:45 UTC
Paths: this report, `crates/mosaic_check/src/ahead.rs` and what it needs beside it, `evaluate.rs` in `crates/mosaic_ir/src/opt`, `const` in front of `func` in `crates/mosaic_syntax`, `editors` and `spec`, `Regex.of` in `std/core/regex.mos`, `examples/ports/jless`

## Done

**The name: `const func`, and not `@constant`.** The language has no attributes, and `@State` is an error that says so. It has words in front of `func`, such as `static` and `mutating`, and `const` is a keyword already that means the same: computed while compiling. Rust writes `const fn` for this. The formatter puts it behind `static`: `static const func of(…)`. `const def = 1` is still a constant; `const` belongs to a function only if `func` and a name follow.

**The rule**, in chapter 5 as a section of its own (`expressions-const-calls`), with a line each in chapters 3, 6 and 7:

- A call of a `const func` is computed when the program is checked if everything in its arguments, also `self`, is made of literals, constants, operators, lambdas and calls without effects. Nothing in it may come from around the call: no variable, parameter, state, property, token, service, `?`, `await`. A `let` isn't constant, also when its value is.
- If it would stop, that is `const.stops` at the call, in every function, component, handler, default and test, also in code that never runs. A note says why it was called at all. Within the value of a constant only the constant is reported, as before.
- Its value is computed once. Equal calls share it.
- It stays a call if an argument isn't constant, if a type depends on a type parameter of the code around it, if it takes more than 10 million calls and rounds, or if its value has more than 50,000 parts.
- The function itself has no effects, `needs`, tokens or `print` (`const.not_pure`), gives no `View` and no action (`const.type`), and is a function of a module, theme or type that is neither `async` nor `mutating` (`function.modifier`).

**How it works.** `ahead.rs` goes over the finished program, computes such calls with the evaluator that constants have, and makes each with a value a constant without a name. So `mono`, the optimizer, the interpreter, JavaScript, C and the prover needed no change. It finds the functions by the word in front of them and knows no type of the library. A call stays where it is when the function around it is needed for its own value; otherwise a constant would need itself. Calls that need a function of a trait are computed after `mono`, as constants are.

**`Regex.of` is the first one.** `Regex.of("a(b")` in a function or component is now the same error as in a constant.

**One limit.** The shared branch had it already: `MOST_WORK`, 10 million calls and rounds, for the checker and for a build. I checked it: a long pattern for URLs, which was read at the start of the program before, is data in a build now, 4,200 parts. Maps and sets whose keys are lists, tuples and maps are right too.

What the limit costs, for a function that never ends within it. `mosaic check` of one small file, processor time (`user`), Apple M1 Max, the `dev` profile (which is optimized), beside other builds with a load of 60 to 120, so that the clock shows two to three times as much:

| What it does 10 million times | Time |
| --- | --- |
| A round that adds two numbers | 1.0 s |
| A round that appends to a list | 1.2 s |
| A round that writes a number as a text | 2.0 s |
| A call of itself | 2.5 s |
| A round that puts something into a map | 4.8 s |
| The same file without this call | 0.02 s |

This is for each different call that is too much work, at every check. What is usual costs far less: checking a file with one pattern for a date takes 12 ms instead of 7, and with the long one for URLs 18 ms (least of 7, in `release`). Looking for such calls takes less than 1 ms for 47,000 expressions.

**jless** uses `Regex`. `pattern.mos` and `regex.mos` are gone, 472 lines of code and 79 of tests; 17 lines count bytes, because its rows have places in bytes. It understands `(?i)` and groups with names now, and its messages about a broken pattern are those of the library.

It searches more slowly for a plain word, which its own engine did without looking at each character: 0.4 to 0.7 s instead of 5 ms in 0.9 MB, in the interpreter. `"id": \d+` takes 0.4 to 0.7 s instead of 0.14 to 0.3 s. The README says it. See *To go on*.

## How it was tested
