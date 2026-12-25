# patterns for texts
Status: ready
Updated: 2026-12-25 02:29 UTC
Paths: this report, `std/core/regex.mos`, `crates/mosaic_interp/tests/library/regex.mos` and the two tests that run it (`library.rs` in `mosaic_interp` and `mosaic_js`)

## Done

`Regex`, written in Mosaic. The time is linear in the length of the text for every pattern, also for `find_all`, `replace` and `split`.

```mosaic
const day: Regex = Regex.of("(?<year>\\d{4})-(?<month>\\d\\d)")

day.matches("2026-12")                        // true: the whole text fits
day.find("from 2026-12 on")?.named("year")    // "2026"
day.find_all(text).map(m => m.start)
day.replace(text, "…")                        // nothing in the second text has a meaning
day.replace_each(text, m => "${m.group(2)}/${m.group(1)}")
Regex.of("\\s*,\\s*").split("a , b,c")        // ["a", "b", "c"]

match Regex.parse(typed, ignore_case: true) {
  case ok(regex) => …
  case error(e) => …                          // e.message for people, e.start and e.end for the place
}
```

- `Regex.of` is for patterns in the program and stops at a mistake. `Regex.parse` is for what somebody types. Both take `ignore_case`, `by_line` and `dot_all`, which can also be written as `(?i)`, `(?m)` and `(?s)`. `Regex.escape(text)` gives the pattern that fits only this text.
- A match has `text`, `start`, `end`, `group(1)`, `named("year")` and `groups`. A group that wasn't needed gives `""`, and `groups[1] == none` tells the difference.
- `$1` has no meaning in `replace`, so that a text of somebody else can be put in. What needs a group is a function, in `replace_each`.
- **A pattern in a constant is checked when the program is**, without a change in the checker: `const bad: Regex = Regex.of("a(b")` is `const.stops`, with the message and the place in the pattern. The code is written so that the evaluator can compute it. In a function, `Regex.of("a(b")` still stops only when it runs: question 1.
- How it works is written at `RegexPlan`. A table that grows while the text is read says which set of steps follows which. The text is read backward once, and then each match is one way forward that never turns back.
- Refused with a message: more than 20,000 steps, such as `(a{1000}){1000}`, more than 200 brackets inside of each other, looking ahead or back, and `\1`. The last two messages say that the time wouldn't be linear.

Patterns are written with doubled backslashes until `#"\d+"#` of `local/language-2` is merged. The members `plan` and `all` and the exported types `RegexPlan`, `RegexStep`, `RegexPlace` and `RegexScan` are only for the module and can be `private` then.

### Where it differs from the crate `regex` on purpose

- `\d` is 0 to 9, like `char.is_digit`, so that `int.parse` can read what was found.
- `\w` follows `is_letter`, which knows Unicode 17. The crate knows 16: 4,662 letters more, and no other difference.
- `matches` is about the whole text. The crate's `is_match` is `find(text) != none`.
- `split` gives no empty pieces at the ends for matches without characters: `Regex.of("").split("abc")` is `["a", "b", "c"]`.
- Refused, because they are mostly mistakes: `a**`, `a++` and `a{2}{3}` without brackets, and `^*`.
- `[--_]` is the range from `-` to `_`, as in JavaScript. In the crate it is these two characters.
- In `[…]`, a `[` is a character, except in `[:`. `&&` is refused. The crate combines sets with them.
- Not there: `\p{…}`, `\<`, `\>`, `\b{start}`, `\a`, and the settings `x`, `U`, `u` and `R`. Names of groups are made of letters, digits and `_`.
- A group in `{0}` keeps its number.

## How it was tested

- **Against the crate `regex` 1.13**, with a program outside of the repository, because the workspace has no dependencies. It makes random patterns with all that is supported and 8 texts for each, and compares `matches`, the places of all groups, `find_all`, `replace`, `replace_each`, `split` and `find` from a position.

| Where | Pairs | Different |
| --- | --- | --- |
| Compiled C, `-O2` | 4,048,000 | 0 |
| Compiled C with the sanitizers for memory and undefined behavior | 124,000 | 0 |
| Compiled C, with tables that are full after 60 entries, so that scans start again all the time | 1,148,000 | 0 |
| JavaScript in Node | 840,000 | 0 |
| Interpreter | 88,000 | 0 |

  Of these, 1,456,000 were run with the last change of the engine. The comparison found two mistakes on the way, which are corrected: `(?:\B)?` was refused, and for a while the kinds of characters were mixed up. Two thirds of the pairs have a match.
- 290,000 texts of random signs as patterns, in the interpreter: nothing stops the program, and what both accept finds the same, with the differences above.
- `\w`, `\W`, `\s`, `\S`, `.` and some sets for all 1,112,064 characters, and `(?i)` for each of the 2,938 characters with several cases and for 1,000 ranges of them: 0 different, but for the letters of Unicode 17.
- The tests of the library pass in the interpreter, and in JavaScript without optimization. With it, the test in `mosaic_js` stops before it runs anything, as for all other files (see *For others*). With the seven functions of `style.mos` left out that it stops at, it passes: 583 functions of the library give the same as in the interpreter, 18,913 values and 2,043 stops.
- With the shared branch at `9372352b`, all tests of `mosaic_check` and `mosaic_interp`, `std` of `mosaic_c`, and `library` and `tests` of `mosaic_js` were run with and without this branch. The same 20 fail in both, for example `one_file_is_like_all_files`, `golden`, `functions_of_the_library` in C because of `Base.tone` and `palette`, and seven in `library` of `mosaic_js`. The only other one that fails here is the new `regex` in the same file, for the same reason as those seven.
- Clippy finds nothing in the changed lines. CI fails on the shared branch at `9372352b` too. What failed only here were the editors, because of the mistake in the highlighting for Prism below. After the change that avoids it, the tests for Prism, highlight.js and TextMate pass here.

### Times

On an M1 Max with 10 cores on which other work was running (a load of 60 to 100), so they are rather too high. 1 MB of words, in milliseconds, for `find_all`. The first two rows never find anything, so `find` reads all of the text too.

| Pattern | Matches | C | JavaScript | Interpreter |
| --- | --- | --- | --- | --- |
| `Q`, `find` | 0 | 5.5 | 64 | 222 |
| `Q` | 0 | 8.3 | 287 | 333 |
| `Sherlock` | 9,002 | 10 | 158 | 403 |
| `\d+` | 45,273 | 15 | 354 | 821 |
| `(\d{4})-(\d{2})-(\d{2})` | 9,040 | 11 | 173 | 691 |
| an address for e-mail | 9,135 | 13 | 180 | 797 |
| `\w+` | 208,349 | 54 | 933 | 2,052 |
| `(?i)sherlock\|holmes\|watson` | 18,086 | 12 | 227 | 853 |
| `(?m)^.*error.*$` | 5,512 | 26 | 365 | 1,303 |

Hostile patterns in C, in milliseconds. The time doubles with the text:

| Pattern and text | 1 MB | 2 MB | 4 MB | 8 MB |
| --- | --- | --- | --- | --- |
| `(a*)*b` on `aaa…`, `find` | 3.9 | 8.2 | 16 | 37 |
| the same, `find_all` | 8.4 | 18 | 39 | 73 |
| `(x+x+)+y` on `xxx…`, `find_all` | 8.3 | 18 | 50 | 72 |
| `.*b\|a` on `aaa…`, `find_all`, a match for each character | 124 | 246 | 562 | 1,426 |

`(a|b)*a(a|b){20}c` on random letters needs a new set of steps at almost every character, which is the worst for this way: 0.25 to 0.42 s, 0.7 to 1.1 s, 1.1 to 1.6 s and 2.1 to 3.7 s for 0.25, 0.5, 1 and 2 MB. 2,000 words as alternatives: 3.5 ms to read the pattern, and 0.29, 0.39, 1.1 and 2.3 s for `find_all` in the same texts. In the interpreter, `(a*)*b` needs 16, 82, 113 and 244 ms for 50, 100, 200 and 400 kB.

- Reading a pattern takes 0.01 to 0.1 ms in C and about 0.3 ms in the interpreter for usual ones. Long patterns are slow, because each new set of steps takes time in proportion to the pattern: with a word of 2,000 characters looked for in itself, all kinds of searches together took 8 s in the interpreter.
- `find_all` in 1 MB needs about 35 to 320 MB in C, the most when every character is a match.

### Size

| Program | JavaScript | compressed | C source |
| --- | --- | --- | --- |
| without a pattern | 29 bytes | 33 | 129 bytes |
| a constant, `matches` | 6.6 kB | 2.6 kB | 24 kB |
| a constant, `find_all` | 9.0 kB | 3.5 kB | 36 kB |
| `Regex.of` in a function, or a long constant | 23 to 26 kB | 8.0 to 9.1 kB | 100 to 113 kB |
| everything | 27 kB | 9.2 kB | 118 kB |

So a program that doesn't use patterns has nothing of them. The compiler itself reads one file more: `mosaic check` of a file with one line took 29.5 ms at best instead of 25.6 ms, and 37 instead of 34 ms in the middle of 40 runs.

## Questions

1. Should `Regex.of("…")` in a function be checked too, as [additions 18](../../design/additions.md#18-what-eight-more-programs-asked-for) says? It isn't small, so it wasn't done. Three ways:
   - *The checker computes a call of `Regex.of` with constant arguments, as if it were a constant, and puts it where constants are.* It would then be read only once, with the same message as for constants, and it needs no second parser in Rust. It takes a mark for such functions, because the checker shouldn't know a type of the library by name. This is what I would do.
   - A type `Pattern = string where …` with `Regex.parse` as its condition. The checker does compute this: `"a(b"` is refused. But `"a(b)"` is refused too, as `refine.unproved`, the message says nothing about the pattern, and it is still read at every call.
   - A lint that says that a pattern belongs into a constant.

   Meanwhile the doc comment recommends constants.
2. Are the names right? `of` and `parse` for the two ways to make one, and `replace_each` for the one with a function. Meanwhile they stay.

## For others

Changed outside of the paths, each in a commit of its own:

- `crates/mosaic_check/src/suggest/types.rs`: whoever wrote `RegExp` or `Regex` was told that there are no regular expressions. `RegExp` leads to `Regex` now.
- `crates/mosaic_c/tests/std.rs`: `Reader.this` and `other_cases` aren't compared, because the stand-in for the library in C knows the cases of few letters.

Seen on the way:

- **`mosaic_ir`, `opt.rs:75`**: when a program is built, a constant that takes more than 100,000 steps to compute isn't written as a value, while the checker computes up to 5,000,000. A longer pattern, such as one for addresses of websites (215,000), is therefore computed when the program starts, and the program has the whole parser: 9.1 instead of about 3 kB compressed. The same limit for both would help.
- **`mosaic_ir`, `value.rs:130`**: maps whose keys contain lists can't be computed for constants, and nothing says so: `[[1, 2]: 3][[1, 2]]` in a constant is given up silently. A constant that panics behind that is reported as "no problems". Regex uses texts as keys because of it.
- **`mosaic_js`, `tests/library.rs`**: all eight tests stop on the shared branch with `Missing { what: "the value of the token `look.tint`" }` and others, in the release mode.
- **`mosaic_js`, `tests/tests.rs`**: every function of the library whose name begins with `as_` is taken for one of the test's own, and the test stops with "a function of a service". That name isn't used here now.
- **`mosaic_c`, `tests/std.rs`**: the message of a panic is cut at a line break, so functions whose message contains an argument can't be compared.
- **`editors/prism/mosaic.js:65`**: in `"\\$name"`, a backslash and then a name, the name isn't highlighted, because one backslash in front of the `$` is enough for it. `regex.mos` avoids this.
- **`mosaic docs`**: a code block in the comment of a function is run together into the text around it.
- `examples/ports/jless` has its own engine in `pattern.mos` and `regex.mos`, 472 lines, which `Regex` could replace. That wasn't tried.
- The task names `crates/mosaic_check/tests/library`, but the tests of the library are in `crates/mosaic_interp/tests/library`.
