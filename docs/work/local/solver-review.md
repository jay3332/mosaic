# Review of the solver

Status: working
Updated: 2026-12-29 03:00 UTC
Paths: this report, `crates/mosaic_solver`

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

`mosaic_check/src/refine/encode.rs:94` calls `set_checks_proofs(false)`. That leaves out `verify` for the proofs of refinement types. Builds with `debug_assertions` check them nevertheless, so all tests do. Models are always checked, and `mosaic_prove` always checks its proofs.

Measured on GitHub in a test build, the check included in the time:

| Questions | Time | Of that, the check |
| --- | --- | --- |
| An index within its limits, proven from the same facts | 5.3 µs | 0.5 µs |
| The middle of two places | 16.9 µs | 1.6 µs |
| A pixel in a picture | 12.1 µs | 1.5 µs |
| Limits from `max`, `min` and `if` | 23.2 µs | 6.3 µs |
| 782 proofs of random problems of all shapes, with the four above | 31.4 ms | 1.3 ms (4 %) |
| One fact with 500 parts, all of them needed | 13.1 ms | 4.7 ms |

**Recommendation: switch it on, for all proofs**, by removing that line and its comment. It costs microseconds for each proven question, and nothing for others. If a proof is wrong, the answer becomes *unknown*, so the check at run time stays. A limit on size isn't needed: the search grows as fast as the check. What it doesn't cover: `interval::Bounds` answers many questions before the solver is asked, without a proof.

## How it was tested

- Run 52436911827 of Try (`c1c9e38b`), with the tests and without the repairs: the three tests failed, and the comparisons with paper passed.

## Questions

- Should the check of proofs be on in release builds (above)? I would.

## For others

- `mosaic_check`: line 94 of `refine/encode.rs`, and the programs that double.
- `refine/interval.rs` decides without a proof and wasn't part of this review.
