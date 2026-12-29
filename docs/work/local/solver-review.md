# Review of the solver and of the ranges beside it

Status: working
Updated: 2026-12-29 03:40 UTC
Paths: this report, `crates/mosaic_solver`, `crates/mosaic_check/src/refine/term.rs`, `crates/mosaic_check/tests/cases/refine.txt`

## Done

Read completely: `rational`, `bigint`, `verify`, `model`, `proof`, `formula`, `term`, `near`, `delta`, `literal`, `index`, `vars`, `solver`, `simplex` and all of `engine`. Of the callers: `refine/answer.rs`, `question.rs` and `encode.rs` in `mosaic_check`, and the places in `mosaic_prove` that look at an `Outcome`.

**No way was found in which `mosaic_check` or `mosaic_prove` get "proven" for something that is wrong.** One was found for a caller that builds formulas by hand, which neither does.

### Repaired, each with a test that failed before

| Place | Input | Wrong result |
| --- | --- | --- |
| `formula.rs`, `address` | `Formula::And(parts)` and `Formula::Or(parts)` made from the same `Arc`, as conditions of two `ite` | Both were taken for the same condition, so the two values were "proven" equal. `Model::holds` mixed them up as well. The functions of the crate never share such a list, and no other crate builds these variants |
| `near.rs`, `each_var` | A goal or a fact with shared parts, for `prove_near`, `prove_beside`, `cases_near` and `is_made_from` | Shared parts were read once for each place: 2,097,151 variables for a formula with 21. It doubled with each level, and no limit of steps counted it |
| `solver.rs`, `near.rs` | `set_step_limit(u64::MAX)`, then a second question | The sum of steps overflowed: a panic in debug builds, and by reading, *unknown* in others |

New as well: `bigint.rs` and `rational.rs` are compared with decimal digits on paper (`testing.rs`), 6,000 and 4,000 times with a fixed seed, on numbers at ±2³¹, 2³², 2⁶³, 2⁶⁴, 2⁹⁶, 2¹²⁷ and 2¹²⁸, up to 2 more or less. 20,000 random floats come back from `from_f64` unchanged. All of this passed without a repair.

### Not repaired

- **Formulas can still double with each level**, in time and memory, before the first step is counted. Both repairs would change the clauses, and with them proofs and examples, so they need runs of the crates that use them.
  - `Formula::join` copies the parts of an inner `and` into the outer one, also if it is there twice. `mosaic check` takes 1.9 s and 153 MB for 16 lines like `let v2 = v1 + v1 - x` before a `Percent`, and 0.13 s for 16 lines like `let v2 = v1 + 1 - x`. With 31 lines it was 6 s and 322 MB, so something in the checker limits it. Leaving out a part that is there already (the same address) would do.
  - `disjuncts` in `engine/encode.rs` writes `!(!(f | a) & !(f | b))` out. Nested 18 times it took 10.6 ms, and twice as long for each level more. A shared part could get a proposition of its own. Not seen in a program.
- `to_f64` gives infinity for some fractions above 2¹⁰²³ with large denominators, such as (17·10³⁰⁷·3⁵⁰ + 1) / 3⁵⁰. Only numbers that are shown or tried go through it.
- `"1/2/3"` is read as 3/2 instead of being refused.

### Looked at and found right

- **Numbers**: `i64::MIN` and its opposite, sums and products in `i128` (they stay below 2¹²⁷), lowest terms, 0, comparison by sizes and by multiplying, Knuth's division, Lehmer's steps, shifts by whole words. A number has one form only, so equality and hash agree.
- **Whole numbers**: `<` becomes `<=` only if all variables are whole, after dividing by the greatest common divisor of the coefficients. Each cut and each branch is an ordinary step with all its reasons.
- **Search**: learned clauses only follow from logged steps, and stay right after going back. Bounds, values, the list of satisfied clauses and the temporary bounds of `hold_whole` and `move_inside` are taken back. The engine of a scope goes with it.
- **"I don't know"**: neither caller takes it for a yes or a no. `refine` reports it as not shown, and `prove` as too hard.
- **`verify`**: checks every step itself: sums with exact numbers, definitions from the declared variables, and that a step only uses earlier ones. It believes nothing that the engine wrote. The addresses above were the only thing that it could mistake.
- **Models**: `current_model` evaluates all facts, bounds, definitions and whole numbers before it returns one, and says `CheckFailed` otherwise. `cases_near` doesn't, and says so.
- **Order**: no answer depends on the order of a hash map. They are only used to look things up.
- **Growth**: the numbers in `System::find_contradiction` aren't counted as steps. In a copy in Python with up to 48 equations and 64 unknowns they stayed below 700 bits.

### The check of proofs in release builds

`mosaic_check/src/refine/encode.rs` left out `verify` for the proofs of refinement types in release builds. Since `a4a04d98e` all proofs are checked, as recommended here. What that costs:

Measured on GitHub in a test build, the check included in the time:

| Questions | Time | Of that, the check |
| --- | --- | --- |
| An index within its limits, proven from the same facts | 5.3 µs | 0.5 µs |
| The middle of two places | 16.9 µs | 1.6 µs |
| A pixel in a picture | 12.1 µs | 1.5 µs |
| Limits from `max`, `min` and `if` | 23.2 µs | 6.3 µs |
| 782 proofs of random problems of all shapes, with the four above | 31.4 ms | 1.3 ms (4 %) |
| One fact with 500 parts, all of them needed | 13.1 ms | 4.7 ms |

If a proof is wrong, the answer becomes *unknown*, and the value is refused. `interval::Bounds` answers many questions before the solver is asked, without a proof. So it was read next.

## The ranges (`refine/interval.rs`)

Read completely: `interval`, `constant`, `term`, `facts`, `part`, `look`, `question` and `encode` in `refine`, and `terms`, `changes`, `order` and `proof` in `body`.

**Nothing wrong was found in `interval.rs` itself, nor a fact that is out of date.** One mistake was beside it:

| Place | Input | Wrong result |
| --- | --- | --- |
| `term.rs`, `abs` | `func f() -> Up = 1px / (-0px).abs()` with `type Up = float where self > 0.0` | Accepted, and `f()` is `-Infinity`. Constants were computed with 0 for `(-0px).abs()`, which only `float` and `float32` give. `px.abs()` of the library gives -0px |

Repaired: which zero it is isn't said any more, as for `min` and `max` of two zeros. Case "the distance of -0 from zero" in `refine.txt`.

### Found, and a question for the specification

A value for which the condition *stops* isn't in the type (chapter 4), but it is accepted if the rest of the condition holds:

```mosaic
type Start = List<int> where self[0] > 0 || self.count == 0
func start(xs: List<int>) -> Start { if xs.count == 0 { return xs }; return [1] }
```

`start([])` is a `Start`, and `Start.from([])` is `none`. It is the same with `100 / self > 5 || self == 0` for 0, and with `self * self >= 0 || self < 100000` for -100000. Stops of linear arithmetic are looked at, those of other expressions aren't: they are "an unknown value", as "What follows" says. Nothing wrong about numbers follows from it.

### How it was looked for

- Random functions with `if`, `for`, `while`, `match`, `break`, early `return`, fields, lambdas and arguments that change variables, for `int`, `int8`, `uint8`, `uint32`, `int64`, `float`, `float32`, `px` and `ByteSize`. An interpreter in Python ran each value that `mosaic check` accepted, on numbers at the ends of the types, both zeros, the infinities and NaN: 5,595 accepted values from 7,680 functions, none wrong. 1,308 results of the interpreter are those of `mosaic test`.
- 432 computations with constants: no wrong value was accepted, and the few right ones that are refused have two zeros in `min`, `max` or `clamp`.
- By hand: gaps between two floats, surrogates, bytes above 2⁵³, equal zeros as arguments, and what changes after a check in fields, lists, maps, sets, optionals, states, properties, computed values and tasks.

## How it was tested

- Run 52436911827 of Try (`c1c9e38b`), with the tests and without the repairs: the three tests failed, and the comparisons with paper passed.

## Questions

- Should a condition count as proved only if it can't stop? Then `self[0] > 0 || self.count == 0` is refused for an empty list, but so are conditions with functions of which nobody knows here whether they stop, unless they were evaluated before. Or "What follows" says that only the stops of linear arithmetic count. I would say that in the specification and leave the checker as it is.

## For others

- `std/core/numbers.mos`: `px.abs()` of -0px is -0px, and `float.abs()` of -0.0 is 0.0. One of them is probably not meant.
- `mosaic_check`: the programs that double (above).
