# Hunting with random tests on arm64
Status: working
Updated: 2026-12-24 21:16 UTC
Paths: this report

On [the Mac](machine.md), with numbers from 5,000,000 on. [The other report](hunt.md) has the ones from 1,000,000 on.

## Done
No source has changed so far: every reason found is in a crate that the shared branch is working on. Each correction below marked *tried* was built and removes the mistake. "The model" is `spec/model/turns.py`.

### Mistakes with a reason
| Where | What, with the smallest example | Reason and correction |
| --- | --- | --- |
| Checker | `const word: Word = if true { let x = 1; "Hel" } else { "b" }`, for `type Word = string where self.count < 6`: "index out of bounds" at `mosaic_ir/src/opt/eval.rs:425`. This is `pure` 1108122 of the other report | `mosaic_check/src/body/proof.rs:640` lets blocks with `let` count as constant, but `mosaic_ir/src/opt/evaluate.rs:75` evaluates them without places for names. Make as many as the highest `let` needs. *Tried* |
| Optimizer | Makes a program that the validator refuses: "local is read where it may not be set". `opt_random` 5070120 | `opt/simplify/branches.rs:33`: for `a && ({ s; b } && x is some(n))`, `logic` moves `s` out and leaves a block around the test, so `n` isn't known behind it. `is` with names is already left alone for the same reason (line 259); `&&` with one inside has to be too. *Tried* |
| Validator | A `for` in a view over a range of another integer type than `int`: "a `for` goes through something without items". `Column { for x in a..5 { "$x" } }` with `property a: int64 = 1`. `ui` 5000328, `changed` 5000797 | `mosaic_ir/src/validate/views.rs:434` accepts only `int`; `validate/code.rs:755` accepts every integer type, as chapter 6 says. *Tried*, for the validator only |
| Checker | `service Nook for lily { consume sage }`, where `lily` consumes `sage` too: "`sage` is consumed twice". A third of all `ui` programs | `comps/signature.rs:511`. Chapter 15: a member of the implementation takes the place of the one of the service. What came from the service has to be told apart from what the implementation says itself |
| Checker | `let y = B`, for an implementation `service B for A`: an error type without a message. `random` with `SEED=5000000`, round 15793 | `body/target.rs:138` treats it as something that comes later. It needs `not_a_value`, as for a service. *Tried* |
| Checker | `if let a = n, let b = n.map(_ => a) { "$b" }` in a view: "this cell can't be used here, in `@a`". `changed` 5001991 | `body/view/block.rs:422`: `view_if` doesn't set `inside` to the new block while it reads the condition, as `guard_of_view` does. *Tried* |
| Painter | A pointed corner at the start or end of a curve is missing or wrong, by up to 119 of 255: the curve from (26.336433, 0.49223995) over (32.232044, 27.17218) to (6.438349, 38.333946), then over (32.984154, 1.458106) and (67.000854, 35.22715) to (71.07315, -0.23978043), width 1.2762944, `Miter` with the limit 3.9375439. The point is 3.76 long, so it has to be there | `path.rs:395` makes the lines at the ends of a curve short enough for the side of the stroke, but a wrong direction shows up to `miter_limit` times more at the point. In `stroke.rs`, `half_width()` has to be that many times larger for `Join::Miter`. *Tried*: 26 wrong pixels become 1 |

### Mistakes of tests
| Where | What |
| --- | --- |
| `opt_random` | 5033315, 5052596, and 1012762 of the other report, aren't mistakes of the optimizer. A start function took too long or stopped, and only before or only after optimizing. What it leaves behind can't be compared then. The loop over the starts has to end there. *Tried* |
| `mosaic_paint`, `exact.rs:429` | The exact picture of a stroke is made from 100 lines for each curve. 9 of 15 pictures that differ do so only because of that. With 1000 they are right |
| `mosaic_fuzz` | Implements functions of services with effects that the service doesn't name, writes maps with keys like `float` as JSON, puts "dead" code behind code that always leaves and into constants. The checker is right each time |

### Known, seen again
`ui` programs don't run at all: the checker leaves their tests out. `T??` with `none`, the minus of unsigned numbers and `T.dark` are in `corpus/open`. `default_nested_optional` also gives a wrong result without a message (`pure` 5000222). Program 5000256 of the model is the size that counts for each direction by itself.

### arm64 and x86-64
The painter's `exact` with 3000 rounds gives the same 44 pixels with the same values on both.

## How it was tested
Release builds with `panic=unwind`, in pieces, at most five cores.

| What | Numbers | Took |
| --- | --- | --- |
| `opt_random` | 5000000 to 5113315 | 20 min |
| The model against the interpreter | 5000000 to 5016499 | 3 min |
| `random` of the checker | 5000000, 20,000 rounds | 3 min |
| `mosaic-fuzz` `pure`, `ui` | 5000000 to 5002999 | 5 min |
| `mosaic-fuzz` `changed`, `mistakes`, `grammar` | 5000000 to 5001999 | 5 min |
| Painter, `exact` | 3000 rounds, twice | 6 min |

## Questions
None.

## For others
- The tests `states` of `mosaic_prove` fail on the shared branch at `36a6325` with their usual numbers: "The graph doesn't have step …".
- The tests of `mosaic_js` and `speed.rs` of `mosaic_ir` don't compile there.
