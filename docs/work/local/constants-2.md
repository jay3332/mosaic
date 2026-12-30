# two million steps, and plain text in patterns
Status: ready
Updated: 2026-12-25 15:03 UTC
Paths: this report, `crates/mosaic_check/src/ahead.rs`, `evaluate.rs` and `eval.rs` in `crates/mosaic_ir/src/opt`, `std/core/regex.mos`, `examples/ports/jless/README.md`, a program for the new code in `crates/mosaic_fuzz`, chapter 5 of `spec`, a number in `docs/design/websites.md`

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

A text and a pattern that make the search compare as much as it can, 99 times `a` and a `b` in nothing but `a`: 5 ms for each MB in Node, 10 ms with the search of the runtime in C, and twice as much for twice the text.

## How it was tested

On the Apple M1 Max, beside other builds, with the shared branch at `ab4539ea` merged in. "The shared branch" is a copy of that commit, tested in the same way.

**What passes**

- `regex.mos` has three new tests: 30 patterns in 17 texts, with and without `ignore_case`, find the same as `(?:p)|(?:p)`, which goes step by step; which patterns are plain; and what a match of one has. They run in the interpreter, optimized and not, in JavaScript and in compiled C.
- `const_funcs.txt` has three cases for the warning: once for each function, with type parameters and functions of traits, and 1,999,999 rounds without it and 2,000,000 with it. The wording for a function of the library I only looked at once, with a pattern of 2,304 different sets.
- `mosaic_ir`, `mosaic_fuzz`, `mosaic_lsp`; `library`, `blocks` of `mosaic_interp --features check`; `golden`, `tests` and `library` of `mosaic_js`; `blocks_of_the_library` of `mosaic_c`, with one thread.
- The 114 tests of jless. Clippy for `mosaic_ir`, `mosaic_check` and `mosaic_interp`. `spec/check_grammar.py`, `spec/diagnostics.py --check`.

**What is red, here and on the shared branch alike**

- `mosaic_check`: `certain` (`type.unknown_member: use … alone` is new) and 6 cases of `golden`, the same ones.
- `mosaic_tools`: `what_is_offered_is_proved`, `problems_are_told_where_they_are_written`, `what_is_shown`, `closed_layers_are_not_on_the_screen`.
- `mosaic_cli` without the two tests that open windows: `gallery::choices` in the terminal.

**Red once, only here**: `gallery::layers` in the terminal, with all of `mosaic_cli` at once. It passed alone, two times out of two. On the shared branch it was `running::an_endless_loop_is_stopped` that failed instead, so I take both for a matter of time on a busy machine.

**What I haven't run**: the two tests of `mosaic_cli` that open windows, the other programs of `mosaic_c`, `mosaic_prove`, other systems than macOS on arm64.

## Questions

1. **Shall a constant that is too much work get the warning too?** You wrote of calls, so `const a: int = rounds(100_000_000)` says nothing and costs the same at each check. I would warn there too, once for each constant. Meanwhile it stays as it is.

## For others

Nothing.

## To go on

As you wrote in your last message, I added nothing else. From the order before that, these are left:

1. `const func` in the completion of the editor server.
2. Other functions of the library that stop because of an argument. I have looked at none yet.
3. A number in the name of the folder of `loaded` in `codes/tests/mod.rs`.

And one that I found: a pattern with `ignore_case` and letters outside of ASCII isn't computed when the program is checked, because the evaluator doesn't know their other case. It works, but it is read at each call, and a mistake in it is only found when the program runs.
