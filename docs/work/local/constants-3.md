# the rest of what is computed ahead
Status: ready
Updated: 2026-12-25 16:43 UTC
Paths: this report, `crates/mosaic_check/src/consts.rs`, `codes/expressions.rs` and `codes/tests/mod.rs` there, `crates/mosaic_lsp/src/completion`, `crates/mosaic_ir/src/opt/intrinsic.rs`, `std/core/numbers.mos`, a rule in chapter 5 of `spec`, `crates/mosaic_fuzz/src/make/library.rs`

## Done

**The editor offers `const func`**: in a module, and in a type also `static const func`. After `const` it offers `func`, and after `static` both `func` and `const func`. `const` itself still comes first.

**Each example of a code has a folder of its own while it is tested.** `loaded` counts its calls, and the number is in the name of the folder. Until now, two tests in one process that load the same example at the same time could take each other's files away.

**A constant that is too much work gets the warning too**, once, where its value stands. One that only needs such a constant has none.

```
warning[const.too_much]: the constant `f` is too much work to compute before the program runs, so it is computed when it is first used
  = up to 2 million calls and rounds of loops are tried at every check
```

It also comes for constants that need functions of traits. The page of the code and the rule in chapter 5 say so.

**`(?i)é(` is found ahead, and so is `(?i)λ(`.** The case of a letter was only computed ahead for ASCII, because it depends on the version of Unicode. Now it is for all characters except a few.

- The tables of `mosaic_locale` that I was to use don't exist: there is nothing about upper and lower case in it, here or on the shared branch, only calls of Rust's own functions. The evaluator calls these functions too, as the interpreter and compiled C do. What was missing is which letters are the same in a browser, and that is a short list.
- Between Unicode 12.1, from 2019, and 17 the case of 196 characters has changed or is new, such as `ƛ`, which got a capital letter. These are left to the running program, as before. For them, a mistake in a pattern that ignores case is found when it runs.
- `lower` of a text with a `Σ` in it is left to the program too, because the end of a word decides between `σ` and `ς`. A pattern asks for each letter alone, so this doesn't matter there.
- `is_letter` is computed ahead for Latin up to U+017F and for Cyrillic. I had no older version to compare the rest with.

This also helps every other constant with these functions.

**Functions of the library that stop because of an argument.** I looked at everything in `std/core` that calls `panic`, whose comment says that it stops, or that calculates with `int`, and at the exported functions of `std/ui`, except for those of `markdown`, which are new: there I only made sure that none calls `panic`.

These are `const func` now, so a wrong call with constant arguments is an error where it stands:

| Function | It stops |
| --- | --- |
| `int.parse(text, base:)` | with a base that isn't from 2 to 36 |
| `int.text(base:)` | the same |
| `int.pow(exponent)` | if the result is too large: `10.pow(12)` |

These are not:

| Function | It stops | Why not |
| --- | --- | --- |
| `Regex.of` | with a wrong pattern | it is one since the first round |
| `Match.group`, `Match.named` | without such a group | a match only exists while the program runs |
| `List.insert`, `remove(at:)`, `insert_all`, `swap`, `move` | at a position that isn't there | they change a list, which a `const func` can't |
| `List.min`, `max` | for an empty list | nobody writes an empty list there. They need functions of traits, so one such call would make the checker put all type arguments into the program once more |
| `float.round`, `floor`, `ceil`, `truncate` | if the result is no `int` | they are `intrinsic`, and the number is hardly ever a constant |
| `float.fixed(digits)` | with digits outside of 0 to 100 | it is `intrinsic` |
| `float.rounded(to:)`, and `text`, `money`, `unit` with `digits:` | the same, through `fixed` | the number before the dot is hardly ever a constant. The last three also need the language of the user |
| `int.abs`, `int64.abs` | for the least number only | nobody writes that |
| `int.modulo(by:)` | with 0 | the number before the dot is hardly ever a constant |
| `List.sum` | by an overflow | it depends on what is in the list |
| `Date.from_day_number`, `plus_days`, `plus_months`, `Date.at`, `Time.at`, `Duration.whole_seconds`, `clock_text` | far outside of any calendar | nobody writes that |
| `random.int` | if the ends are too far apart | it has effects |
| `panic` | always | that is what it is for |

I found no argument that stops one of these, apart from results that are too large for memory. They move it to the nearest end or give `none`: `int.clamp`, `Date.of`, `Date.month_name`, `List.filled`, `slice`, `string.repeated`, `pad_start`, `pad_end`, `rgb`, `oklch`, `palette`, `gradient`, the curves and springs, `Path.parse`, `Color.parse`, `Locale.of`, the functions of `math`, `vectors` and `simd`, and `nice_step`, `match_score` and `search` of `std/ui`.

The comments of `fixed` and `rounded` didn't say that they stop. They do now.

## How it was tested

On the Apple M1 Max, beside other builds, with the shared branch at `f71a7a58` merged in. "The shared branch" is a copy of its commit, tested in the same way.

**What passes**

- `const_funcs.txt` has four new cases: constants that are too much work, each with one warning and none for those that need them; the same with functions of traits; patterns that ignore case, with Latin, Cyrillic, Greek and Georgian letters; and the three functions of numbers.
- The completion has seven new places. `evaluate.rs` computes `"straße éÿ жё λς ა".upper()`, and leaves `ƛ`, and `ΑΣ` in lower case, to the program.
- I compared the upper and lower case of every character once: Rust and Node, both with Unicode 17, agree on all of them, and Python 3.8 with Unicode 12.1 on all but the 196. There is no test that does this. `is_letter` is the same in Rust and Node for all 480 characters that are computed ahead.
- `mosaic_ir`, `mosaic_lsp`, and `mosaic_fuzz` except for one test; `library` and `blocks` of `mosaic_interp --features check`; `golden`, `tests` and `library` of `mosaic_js`.
- `mosaic check` for the 42 programs and packages in `examples` and `site`: no error, and none has the new warning.
- Clippy for `mosaic_ir`, `mosaic_check`, `mosaic_lsp` and `mosaic_fuzz`. `spec/check_grammar.py`, `spec/diagnostics.py --check`, `spec/properties.py --check`. `mosaic fmt --check` for `numbers.mos`.

**What is red, here and on the shared branch alike**

- `mosaic_check`: `certain` (`name.not_a_value` is new), `components_with_two_ways_to_the_next` of `large`, and 7 cases of `golden`, the same ones: a number that is wanted for an angle, arguments in the order of another language, errors that nobody looks at, keys of gestures, statements that do nothing, services for a component, and a value in a struct of its own.
- `mosaic_tools`: `what_is_offered_is_proved`.
- `mosaic_fuzz`: `codes_are_covered`, because `type.too_large` has no program there yet.
- `mosaic_cli` without the two tests that open windows: `gallery::rows` in the terminal.
- `mosaic_c`: `blocks_of_the_library`, only because of the block `background`: `in_background` isn't supported in compiled programs yet.

The last test passed before I took in the newest shared branch. I didn't run `mosaic_prove`, the other programs of `mosaic_c` and the tests with windows.

## Questions

1. `n.text(base: 40)` and `price.fixed(-1)` are always wrong, but only the running program says so, because the number before the dot isn't known. A type for the parameter, such as `int where self >= 2 && self <= 36`, would say it at once. It would also be an error for each caller whose base is a variable, until it is tested with `if` or `from`. I left it, because it changes what the library asks for. Should it be so for the base, for the digits, or for neither?

## For others

- `List.index_of_min` says that it stops for an empty list. It gives 0.
- `List.chunked(0)` never ends, and takes memory all the time.
- `int.pow` says that the exponent must not be negative. It gives 1 then: `2.pow(-1)`. I changed none of these three, because programs could see it.
- In `mosaic_fuzz` I changed how random programs use `pow`: the number before the dot is at most 215 now. A power of constants that is too large is a mistake since today, and the test for random interfaces came upon one. So these programs no longer try a power that stops while they run.

## To go on
Nothing is left from the list, except for the answer to the question.
