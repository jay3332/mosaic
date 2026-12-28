# calls that are computed when the program is checked
Status: joined
Updated: 2026-12-25 11:07 UTC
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

Everything on the Apple M1 Max, beside other builds. "The base" is a copy of the shared branch at the commit that is merged here, tested in the same way.

**What passes**

- New cases: `const_funcs.txt` for the messages, `const_funcs.mos` for the values, which runs in the interpreter, in JavaScript and in C. Four new cases say how `const func` is read, repaired and formatted.
- `mosaic_syntax` and `mosaic_ir`, and of `mosaic_js` the tests `tests`, `golden`, `fuzz` and `library`. All others of `mosaic_js`, `mosaic_lsp`, `mosaic_tools` and `mosaic_interp` without its feature `check` passed before the last merge.
- `mosaic check`, `mosaic fmt --check` and the 114 tests of jless.
- `check_grammar.py`, `properties.py --check`, `diagnostics.py --check` and `skills/check.py`. The grammars for editors: 33, 38 and 1,910 tests, before the last merge.

**What is red, here and at the base alike**

- `mosaic_check`: `golden` (29 cases, the same ones), `certain`, `the_guide` and `examples`. Most came with the last merge, by `export.private_type` in examples and in the guide; at the merge before there were 13 cases and `hints_are_written_in_mosaic`.
- `mosaic_interp --features check`: `seams`, a `Button` that is 20px high.
- `mosaic_c`: `a_block_of_c`, `no_compiler_warns`, `small_programs`, the three of `later.rs`, `functions_of_the_library`, `random_tasks`, one of `locale.rs`, and in `programs` the apps, examples and libraries that the base has too. Compared with one test at a time and a warm cache, name by name, before the last merge.
- `mosaic_prove`: `problems_are_told_in_these_words`, before the last merge.
- `mosaic_cli`: 12 tests in the terminal, mostly `Input/output error`, 16 at the base. Compared at an earlier merge and not run again, so this says little about the terminal.
- Clippy: `names.rs` in `mosaic_check`, twice. It stops there, so my lines in the checker were last looked at in the merge before, without a complaint. In `mosaic_js`, `mosaic_c` and `mosaic_prove` there are more, also not in lines of mine.
- The test for neovim, for the indentation of other files. I didn't run it at the base.

**Red once, only here**: `examples_give_their_code` in `mosaic_check`, with `language.form: []`. After that it passed 4 times alone and at least 4 times with its neighbours. I think that it is the test: `loaded` in `codes/tests/mod.rs` names its folder by the process and the code, and several tests at once write, read and delete it. I read that and didn't see it happen.

**What nobody has tried**: other systems than macOS on arm64; `spec/build.py --check`, which needs the package `typst` for Python; the tests for windows, on purpose.

## Questions

1. **Is `const func` right as the name?** `@constant` would be the first attribute of the language, for one thing that a word in front of `func` says already. If you want something else, it is one place in the parser, one in the formatter, the grammars and four chapters.
2. **Shall 10 million stay the limit?** A call of a function that never ends costs 1 to 5 seconds of processor time at each check, also in an editor. With 2 million it would be a fifth, by calculation, and I haven't looked for what in the library would no longer be computed. I left it as it was.

## For others

- **A mistake of mine that may have cost somebody a run.** At about 10:26 UTC I ended my own builds by a pattern without the path of my folder: `cargo` with `mosaic_syntax`, `mosaic_check`, `mosaic_interp` or `mosaic_cli` in its arguments. It fits builds in the other folders on this machine too. By the times of their files, `build` and `moments` were compiling then. If a build or a test there ended with a signal at that time, that was me; it only needs to run again. No file was touched.
- **Changed outside of my paths**: `spec` and `docs/design/language.md`, where the task wanted the rule, one line in `skills`, one in `mosaic_tools/src/declarations.rs`, so that `const` is shown.
- **Tests that nobody sees**: `cargo test -p mosaic_interp` leaves out `library`, `blocks`, `pixels`, `words` and `components` without a word, because they need `--features check`. CI calls it without. `seams` is red there.
- **`mosaic_c/tests/programs`**: tests that run at once write into the same folders, and build the same library if the cache is empty. Then other names are red each time (`No such file or directory`, `it has the tests []`). With `--test-threads=1` and a warm cache they are always the same.
- **`export.private_type` is new, and what is there doesn't know it yet**: `examples/album.mos` and four programs in the guide, such as `from-flutter-and-compose.md:66`.
- `loaded` in `crates/mosaic_check/src/codes/tests/mod.rs`: a number for each call in the name of the folder would keep the tests apart.

## To go on

1. **A fast way for plain text in `Regex`.** A pattern without anything special can be looked for as a text. That brings back what jless lost, for everybody.
2. **`const func` in the completion of the language server.** It offers `static func` and `mutating func`, and not this one yet.
3. Other functions of the library that stop when an argument is wrong could be `const func` too. I haven't looked for which.
