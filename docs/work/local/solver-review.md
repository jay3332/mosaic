# Review of the solver and of the ranges beside it

Status: ready
Updated: 2026-12-29 19:18 UTC
Paths: this report, `crates/mosaic_solver`, `std/core/numbers.mos`, `spec/src/chapters/04-types.typ`, `crates/mosaic_check/tests/cases/refine.txt`, `crates/mosaic_interp/tests/library/numbers.mos`, `crates/mosaic_fuzz/corpus/abs_of_minus_zero.mos`

## Done

Read completely: `rational`, `bigint`, `verify`, `model`, `proof`, `formula`, `term`, `near`, `delta`, `literal`, `index`, `vars`, `solver`, `simplex` and all of `engine`. Of the callers: `refine/answer.rs`, `question.rs` and `encode.rs` in `mosaic_check`, and the places in `mosaic_prove` that look at an `Outcome`.

**No way was found in which the solver tells `mosaic_check` or `mosaic_prove` "proven" for something that doesn't follow from what they give it.** One was found for a caller that builds formulas by hand, which neither does. Two places where `mosaic_check` gives it a fact that no longer holds are under *Facts that are out of date*.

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

**Nothing wrong was found in `interval.rs` itself.** One mistake was beside it, and two in the facts, which this review missed at first (below):

| Place | Input | Wrong result |
| --- | --- | --- |
| `std/core/numbers.mos`, `px.abs` | `func f() -> Up = 1px / (-0px).abs()` with `type Up = float where self > 0.0` | Accepted, and `f()` is `-Infinity`. The checker computes with 0px, as `float.abs()` gives it, and the library gave -0px |

Repaired in the library, with the same form as in `float.abs()`. `px` is the only unit with an `abs` of its own. The rules of the optimizer keep the sign of zero (`x - 0.0` becomes `x`, `x + 0.0` doesn't), and equal branches are compared by their bits. Tests: "the distance from zero has no sign" in the library, "the distance of -0 from zero" in `refine.txt`, and `abs_of_minus_zero.mos` for the three runtimes.

### Facts that are out of date

Found later, while `local/list-counts` was read. Both are older than that branch: the program from before it accepts them, and gives the wrong values. They are repaired on `local/list-counts`, which hasn't been compiled yet, and not here.

| Place | Input | Wrong result |
| --- | --- | --- |
| `body/order.rs`, `prove_again` | `last_of(if n == 1 { same(n) } else { return 0 }, if b { less(&n); 1 } else { 2 }, is_one(n))` | The second argument is checked last and changes `n`. The third was compared with what was known before all arguments, so `n == 1` from the first one stayed, and `is_one` gets 7 as a `type One = int where self == 1` |
| `body/proof.rs`, `going_through` | `for (i, _) in List.filled(n, less(&n)).enumerated()` | The limit for `i` was read from the `n` after the call. With 3 items and `n == 1` afterwards, 2 is accepted as a `type Zero = int where self == 0` |

### Stops in conditions

A value for which the condition *stops* isn't in the type (chapter 4), but it is accepted if the rest of the condition holds:

```mosaic
type Start = List<int> where self[0] > 0 || self.count == 0
func start(xs: List<int>) -> Start { if xs.count == 0 { return xs }; return [1] }
```

`start([])` is a `Start`, and `Start.from([])` is `none`. It is the same with `100 / self > 5 || self == 0` for 0, and with `self * self >= 0 || self < 100000` for -100000. Stops of linear arithmetic are looked at, those of other expressions aren't. Nothing wrong about numbers follows from it. Decided: the checker stays as it is, and "What follows" in chapter 4 says so now, with this example.

### How it was looked for

- Random functions with `if`, `for`, `while`, `match`, `break`, early `return`, fields, lambdas and arguments that change variables, for `int`, `int8`, `uint8`, `uint32`, `int64`, `float`, `float32`, `px` and `ByteSize`. An interpreter in Python ran each value that `mosaic check` accepted, on numbers at the ends of the types, both zeros, the infinities and NaN: 5,595 accepted values from 7,680 functions, none wrong. 1,308 results of the interpreter are those of `mosaic test`.
- 432 computations with constants: no wrong value was accepted, and the few right ones that are refused have two zeros in `min`, `max` or `clamp`.
- By hand: gaps between two floats, surrogates, bytes above 2⁵³, equal zeros as arguments, and what changes after a check in fields, lists, maps, sets, optionals, states, properties, computed values and tasks.

## How it was tested

- Run 52436911827 of Try (`c1c9e38b`), with the tests and without the repairs: the three tests failed, and the comparisons with paper passed.
- Run 52440325890 (`129109f1`), with the repairs: all tests of `mosaic_solver` passed but `steps_can_be_without_a_limit`. That one asked `prove_near` for a proof from a fact about a newer variable, which it doesn't look at on purpose, whatever the limit is. The test declares them in the other order now, and compares with an ordinary limit. `clippy` stopped at another crate.
- The new test of the library fails with the program from before the repair. With the new form of `abs` in a program of its own, the interpreter gives what the file in the corpus says, and the JavaScript that is built for it has the branch for 0.
- Run 52445323191 on `local/newcomer` (`3f9a4f95`), with all of this and with the check of proofs: all tests of `mosaic_solver`, `mosaic_check` and `mosaic_fuzz`, format and `clippy`.
- Not yet: `mosaic_interp`, `mosaic_c` and `mosaic_js` with the new `px.abs()`. Two runs are in the queue.
- *Whole* 52589357239 on b0ad8b5a3 passes in 14 of 15 parts. The failure in the last one, `case20` of `workers.rs`, was there before.

## Questions

None.

## For others

- `local/list-counts` has the repairs of the two facts that are out of date, with a case for each. Until it is joined, `local/newcomer` accepts both programs.
- `mosaic_check`: the programs that double (above).
