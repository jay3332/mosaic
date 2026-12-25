# functions of the library that do what they say
Status: handed over
Updated: 2026-12-25 21:37 UTC
Paths: this report, `int.parse`, `int.text` and `int.pow` in `std/core/numbers.mos`, `List.chunked` and `List.index_of_min` in `std/core/collections.mos`, their tests, `crates/mosaic_fuzz/src/eval`, chapter 4 of `spec`

## Done

**The base of `int.text` and `int.parse` is a `NumberBase`**, which is `int where self >= 2 && self <= 36`. A type with a condition needs a name, so this one is new in the library. `n.text(base: 40)` is an error where it stands, also if `n` isn't known. A base that is a variable needs an `if`, a loop from 2 to 36, or `NumberBase.from(base)`, and the message says so. `fixed` stays as it is.

**These stop now**, each with a sentence that says why:

| Function | It stops | Before |
| --- | --- | --- |
| `List.index_of_min` | for an empty list, as `min` does | it gave 0 |
| `int.pow` | for an exponent below 0 | it gave 1 |
| `List.chunked` | for a `size` below 1, also if the list is empty | it never ended |

```
chunked(size) needs a `size` of 1 or more, and it is 0
```

**What is like `chunked`.** There is no `windows` and no `step` in the library, and no `index_of_max`. I looked for other functions with a loop or a division that depends on an argument:

- `map_async(at_once:)` takes 0 and less as 1, in the interpreter, in pages and in C.
- `take`, `drop`, `repeated`, `filled`, `initials` and `pad_start` take less than 0 as 0.
- `TimeField(step:)` takes less than a minute as a minute. `Slider(step:)` allows any value for 0, as it says, and for less than 0 too.

None of them goes on without end, so I left them as they are.

**Callers.** `chunked` is used in `piano_roll`, `fluid`, `puzzles`, `uptime`, `orca` and the site, `index_of_min` in `glow`, `pow` of an `int` in `piano_roll`. None of them relied on the old behavior: the sizes are fixed numbers, at least 1 by `max`, or the columns of a table, the lists aren't empty, and the exponent is a byte. A table of the site without columns stopped before too, one line later. In the library only the new `std/core/url.mos` uses them, with a base that is 16, 8 or 10. It needed the type at its `let`, see below.

## How it was tested
On a Mac with Apple silicon, at a load between 60 and 190. Everything ran with `0b6718bac` of the shared branch in it, and some of it again with `a43b25713`, the newest, as the last table says.

- **The interpreter**, unoptimized and optimized: `arguments_that_stop` in `crates/mosaic_interp/tests/library.rs` gives 0, negative and right numbers, and compares the sentences. The tests of the base use the new type.
- **Pages and native programs**: `library.mos` in `mosaic_js` and `std.mos` in `mosaic_c` have functions for each of the four, also with arguments that always stop. They are called with many random arguments, and results, stops and their places are compared with the interpreter. The sentence isn't compared there.
- **The evaluator of constants**: two cases in `const_funcs.txt` say what is an error for constants and for bases, and what is right.

| What | Result |
| --- | --- |
| `mosaic_interp` (`library`, `blocks`), `mosaic_js` (`golden`, `tests`, `library`), `mosaic_c` (`std`, `programs`) | green |
| `mosaic_fuzz`, `mosaic_tools`, `mosaic_lsp`, clippy for `mosaic_interp` and `mosaic_fuzz` | green |
| `mosaic check` for 42 programs of `examples` and `site` | no errors |
| `mosaic test` for `piano_roll`, `fluid`, `puzzles`, `glow`, `uptime`, `orca`, `ray_weekend`, `sheet` and the site | green |
| `mosaic_check` | red: `golden` (habits, percentages as text) and `what_nobody_uses_may_be_impossible` (`export.private_type` in `charts.mos`), both the same on `0b6718bac` |
| `mosaic_cli` without `without_a_terminal` | red: `gallery::marked_things`, the same on `0b6718bac`. `every_example_runs` was red once for `ports/fluid`, whose frame took more than ten seconds at that load; alone it passes |

With `a43b25713`, the newest shared state, in it:

| What | Result |
| --- | --- |
| `mosaic_js` (`library`), the comparison with the interpreter | green |
| `mosaic_check` (`golden`, `library`) | red: `what_nobody_uses_may_be_impossible`, now with `extend.clash` in `charts.mos` |
| `mosaic_interp` (`library`) | red: `values_that_stop`, a new test, about where the text of a view breaks into lines. The tests of the four functions and `url` are green |
| `mosaic check` for 42 programs | no errors |
| `mosaic test` for the same programs as above | green |
| `mosaic_fuzz`, ended before it was through | red: `known_mistakes_are_written_down`, because `corpus/open` has no files on `a43b25713` and so isn't there, and `what_is_open_still_goes_wrong` in `facts.rs`, whose reason I haven't seen |
| `mosaic_c`, `mosaic_tools`, `mosaic_lsp`, `mosaic_cli`, clippy | not run again |

I didn't run the red ones on `a43b25713` itself. I think that those of `mosaic_check` and `mosaic_interp` are red there too: neither has to do with numbers or lists, and the first was red before with another code.

`rustfmt`, `mosaic fmt --check` and the three checks of `spec` find nothing.

## Questions
None.

## For others

- `std/core/url.mos`: the base in `ip4_number` has its type written down, `NumberBase`. Without it the library would have an error.
- `crates/mosaic_fuzz/src/eval`: the fuzzer's own `chunked` and `pow` stop where the library does.
- `crates/mosaic_interp/tests/library/numbers.mos`: some `expect`s went over two lines, which the harness for the interpreter and for Node can't read. They are on one line each now.
- A shader that calls `pow` of an `int` gets a second error, about text, because of the new sentence. It was an error before too, because of `while`.
- `blocks_of_the_examples` in `mosaic_c` fails now and then with "No such file or directory" for `chat`. There are two examples with this name, and both use the folder `target/tmp/programs/…/chat`, which the first one that is ready removes. One after the other they pass.
- `palette(around, count: 3)` gives four colors, and the last is the first one again. `(0..count)` has one more than `count`. For 0 it gives a single other color.
- `nice_step` of `std/ui/charts.mos` never ends for a `span` that is infinite, as I read it. I didn't run it.

I changed neither `palette` nor `nice_step`.

## To go on
The four corrections are whole. What is left is to be sure of the last merge:

1. `cargo test -p mosaic_check --test library what_nobody_uses` and `cargo test -p mosaic_interp --features check --test library values_that_stop` and `cargo test -p mosaic_fuzz --test facts` on the shared branch without this one. If they are red there, they don't belong to this task.
2. `cargo test -p mosaic_c --test std`, `cargo test -p mosaic_fuzz` and clippy on this branch.
