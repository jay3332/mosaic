# two million steps, and plain text in patterns
Status: working
Updated: 2026-12-25 14:35 UTC
Paths: this report, `crates/mosaic_check/src/ahead.rs`, `evaluate.rs` and `eval.rs` in `crates/mosaic_ir/src/opt`, `std/core/regex.mos`, `examples/ports/jless/README.md`, chapter 5 of `spec`

## Done

**The limit is two million** calls and rounds of loops, `MOST_WORK`, for the checker and for a build. Chapter 5 and `websites.md` say so too.

**Nothing is lost by that.** I counted all constants, those of the library that nothing uses too, in the checker, in a build and in an optimized one, each with and without the tests. The programs are all in `examples`, `site` and `crates/mosaic_interp/tests/library`:

| | 10 million | 2 million |
| --- | --- | --- |
| Constants with a value | 163,540 | the same ones |
| Without a value any more | | 0 |

The most work that a constant in the library or the examples needs is 351,343 steps, in `examples/ports/fluid`. The next ones need 186,643, 69,444 (`examples/apps/player`) and 22,828 (`examples/ports/compass`). So there is room for five times as much.

**Whoever goes over it hears of it**: the warning `const.too_much` at the call, once for each function.

```
warning[const.too_much]: this is too much work to compute before the program runs, so it is called when the program gets here
  = `rounds` is a `const` function: with constant arguments, up to 2 million calls and rounds of loops are tried at every check. If it is only for the running program, leave out `const`
```

The last sentence isn't there for a function of the library. `Regex.of` hardly gets there: a pattern with 16,000 steps stays below the limit. What is evaluated for another reason than a call of a `const func`, such as a constant itself, gives no warning (question 1).

What such a call costs at each check, in processor time with the `dev` profile on an Apple M1 Max, the least of 5, with a load of 100:

| What it does all the time | 10 million | 2 million |
| --- | --- | --- |
| A round that adds two numbers | 1.0 s | 0.21 s |
| A round that appends to a list | 1.2 s | 0.24 s |
| A round that writes a number as a text | 2.0 s | 0.42 s |
| A call of itself | 2.5 s | 0.51 s |
| A round that puts something into a map | 4.8 s | 0.86 s |
| The same file without this call | 0.02 s | 0.02 s |

**`Regex` finds plain text quickly.** A pattern of 1 to 100 characters without anything that has a meaning is looked for with `==`, `index_of` and `split`, which each generator has. This holds for `matches`, `find`, `find_all`, `replace`, `replace_each` and `split`.

- With `ignore_case` too, if the pattern and the text are only ASCII, and not for `find` and `matches`: they can stop early, and would have to make a copy of all of the text in lower case first.
- Everything else goes on as before, also a text with other letters if the case doesn't matter. There, `ſ` is an `s`, and the sign for kelvin a `k`.
- Why 100: these functions compare at each place where the first character fits. So a longer pattern would no longer take a time in proportion to the text, if somebody makes both for that.

In the interpreter, 0.9 MB, 10,000 matches, in `release`, with a load of about 100:

| | Before | Now |
| --- | --- | --- |
| jless, a word | 360 to 650 ms | 25 ms |
| jless, a word that isn't there | 320 to 450 ms | 8 ms |
| jless, `"id": \d+` | 360 to 650 ms | 375 ms, the same way as before |

## How it was tested
