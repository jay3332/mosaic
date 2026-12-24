# Hunting with random tests on arm64
Status: working
Updated: 2026-12-24 21:58 UTC
Paths: this report, `crates/mosaic_layout`, `crates/mosaic_syntax`

On [the Mac](machine.md), with numbers from 5,000,000 on. [The other report](hunt.md) has the ones from 1,000,000 on.

## Done
### Corrected here
| Where | What was wrong |
| --- | --- |
| Layout | An endless border or padding of a scroll made its baseline, the size of its contents and the shift of a sticky view NaN or endless (`scroll.rs`, `heights.rs`). Two tests also compared views inside of hidden ones, which have no place |
| Formatter | A line with two comments at its end counted the last one as part of its width, so a second run broke it differently (`format/print.rs`) |
| Parser | The correction for a pattern `Some(` whose parentheses don't end had two edits at the same place: `case (Some(` at the end of a file. Now it removes only the word, as in expressions (`parser/pattern.rs`) |

Each has a test that fails without the correction.

### Mistakes with a reason, for others
These are in crates that the shared branch is working on. Each correction marked *tried* was built and removes the mistake. "The model" is `spec/model/turns.py`.

| Where | What, with the smallest example | Reason and correction |
| --- | --- | --- |
| Checker | `const word: Word = if true { let x = 1; "Hel" } else { "b" }`, for `type Word = string where self.count < 6`: "index out of bounds" at `mosaic_ir/src/opt/eval.rs:425`. This is `pure` 1108122 of the other report | `mosaic_check/src/body/proof.rs:640` lets blocks with `let` count as constant, but `mosaic_ir/src/opt/evaluate.rs:75` evaluates them without places for names. Make as many as the highest `let` needs. *Tried* |
| Optimizer | Makes a program that the validator refuses: "local is read where it may not be set". `opt_random` 5070120 | `opt/simplify/branches.rs:33`: for `a && ({ s; b } && x is some(n))`, `logic` moves `s` out and leaves a block around the test, so `n` isn't known behind it. `is` with names is already left alone for the same reason (line 259); `&&` with one inside has to be too. *Tried* |
| Validator | A `for` in a view over a range of another integer type than `int`: "a `for` goes through something without items". `Column { for x in a..5 { "$x" } }` with `property a: int64 = 1`. `ui` 5000328, `changed` 5000797 | `mosaic_ir/src/validate/views.rs:434` accepts only `int`; `validate/code.rs:755` accepts every integer type, as chapter 6 says. *Tried*, for the validator only |
| Checker | `service Nook for lily { consume sage }`, where `lily` consumes `sage` too: "`sage` is consumed twice". A third of all `ui` programs | `comps/signature.rs:511`. Chapter 15: a member of the implementation takes the place of the one of the service. What came from the service has to be told apart from what the implementation says itself |
| Checker | `let y = B`, for an implementation `service B for A`: an error type without a message. `random` with `SEED=5000000`, round 15793 | `body/target.rs:138` treats it as something that comes later. It needs `not_a_value`, as for a service. *Tried* |
| Checker | `if let a = n, let b = n.map(_ => a) { "$b" }` in a view: "this cell can't be used here, in `@a`". `changed` 5001991 | `body/view/block.rs:422`: `view_if` doesn't set `inside` to the new block while it reads the condition, as `guard_of_view` does. *Tried* |
| Painter | A pointed corner at the start or end of a curve is missing or wrong, by up to 119 of 255: the curve from (26.336433, 0.49223995) over (32.232044, 27.17218) to (6.438349, 38.333946), then over (32.984154, 1.458106) and (67.000854, 35.22715) to (71.07315, -0.23978043), width 1.2762944, `Miter` with the limit 3.9375439. The point is 3.76 long, so it has to be there | `path.rs:395` makes the lines at the ends of a curve short enough for the side of the stroke, but a wrong direction shows up to `miter_limit` times more at the point. In `stroke.rs`, `half_width()` has to be that many times larger for `Join::Miter`. *Tried*: 26 wrong pixels become 1 |
| Painter | A part of a picture lacks what the whole one has: a stroke with `Miter` and a negative limit, seed 5304880 of `robust` (`parts_equal_the_whole`) | In `stroke.rs`, `join` squares the limit, so -3.85 makes points as long as 3.85 does, but `reach` takes them for short and leaves the line out. `join` has to use `miter_limit.max(0.0)`. *Tried* |
| Optimizer | Makes a program that the validator refuses: "block 1 has cells [CellId(1)] but [] are set". `ui` 5007090, and 1001314 of the other report. `if let 2 = a + a, let b = same<int?>(none) { "$b" }` in a view, with `state a = 1`, `mount { a += 1 }` and `func same<T>(a: T) -> T = a` | The condition becomes `… && false`. It stays, because `a + a` may stop, but it doesn't set `b` anymore, and the block still asks for it. In `opt/views.rs`, a block with names that its condition doesn't set can never be shown, so it has to be emptied. *Tried* |
| Optimizer | Views hear `disappear` in another order. `Column { if true { Text("a", on disappear => print("a")) } Text("b", …) if true { Text("c", …) } }` has to print c, a, b (chapter 14, "Remove"), and with `release` it is c, b, a. The model, 5013737 and 5016566 | `opt/views.rs:97` puts the contents of an `if` that always holds into the block around it. It can't if a view there hears `disappear`. *Tried* |
| Interpreter | An `async computed` doesn't run again when it should, with `release`. The model, 5012384: `async computed load = fetch(b)`, and `fetch` has `if b > 2 { print("$c") }`, where `b` is always 2 and `c` is computed from `self.width` and a state. The optimizer removes the `if`. But `c` is named in the function, so it is an input (chapter 15, "Inputs"), and a new width has to start `fetch` again | `mosaic_interp/src/plan.rs`, `note_readers`, about line 330: the inputs from the text are noted, but not what a computed value among them reads. *Tried* |
| Interpreter | Things made during an update are gone through again in the same one. Chapter 14: "Things that are made on the way are not gone through". The model, 5009329, 5012061 and 5027055 | `mosaic_interp/src/runtime/update.rs`, `update_item`. It has to know in which pass a block or component was made. *Tried* |
| Checker | `let y: Yard = if a { "green" } else { print("x"); "blue" }`, for `type Yard = string where self.count >= 1`: "nothing here shows that this is a `Yard`". Without the `print` it is accepted. `pure` 5004021 | `body/proof.rs:640`, `is_constant` looks at the whole block. Only its last value has to be constant |
| Checker | `[1.5].flat_map(_ => []) in [[1, 2], [3]]`: "nothing here says which type the items of `[]` has". `pure` 5005479 | `contained_in` in `body` finds the left side by itself when the right side could take a type from it. Chapter 5: the left side is checked against the type of the items |
| Scene | Two columns of pixels of an old picture stay, next to a view that continues from another one (`continue_from`) and is stretched a lot. `everything_ends_where_it_would_be_without_motion`, 5600273, at 1.5 pixels for each px: 3 px wide, painted 10.8 times as wide | `present.rs`, `after_effects` turns and stretches the exact box, but the painter the one that is rounded to whole pixels, 5 instead of 4.5 of them. So the box has to be a pixel larger on each side before `turn.bounds`. *Tried*, and all tests of the crate pass |

### Mistakes of tests
| Where | What |
| --- | --- |
| `opt_random` | 5033315, 5052596, and 1012762 of the other report, aren't mistakes of the optimizer. A start function took too long or stopped, and only before or only after optimizing. What it leaves behind can't be compared then. The loop over the starts has to end there. *Tried* |
| `mosaic_paint`, `exact.rs:429` | The exact picture of a stroke is made from 100 lines for each curve. 9 of 15 pictures that differ do so only because of that. With 1000 they are right |
| `mosaic_fuzz` | Implements functions of services with effects that the service doesn't name, writes maps with keys like `float` as JSON, puts "dead" code behind code that always leaves and into constants. The checker is right each time |
| `mosaic_scene`, `interruptions` | 5000000, 5100058, 5200006, 5300020: the width reaches 0 and stays there while its spring goes on, and the test takes that for a jump in speed |
| `mosaic_paint`, `float_masks_match_the_reference` | With 5300000: 0.97843134 times 255 is 249.49999, which is 249.5 as a `float32`, so 250 is right too |
| `mosaic_fuzz`, `compare/syntax.rs:34` | Sorts the names of an import only if they are on the same line as `(import `, so a longer one is called another tree. `grammar` 5002318 |

### Without a reason so far
- The painter's `robust`: a pixel differs between a part and the whole for 5113636 (a clip with endless coordinates, and layers) and 5707064 (lines from and to a point that is NaN).
- The formatter: a comment on its own line before an operator (`/* 7 */ << items`) moves again in a second run, and `; /// 4` becomes documentation when the `;` goes. `format` with `FROM=5200000` and `5300000`.
- The model, 5021409: a program without an end stops with `turn.endless` in both, but after another number of rounds with `release`.

### Known, seen again
`ui` programs don't run at all: the checker leaves their tests out. `T??` with `none`, the minus of unsigned numbers and `T.dark` are in `corpus/open`. `default_nested_optional` also gives a wrong result without a message (`pure` 5000222). Program 5000256 of the model is the size that counts for each direction by itself.

### arm64 and x86-64
RESULTS

## Questions
- What is `self.width` of a component inside of a hidden child of a `layout`? Now it depends on what happened before: it is 200 if the child was shown once, and 0 otherwise (tree 5000007 of the layout's tests).
- `x in a..<b` needs "a common type" (chapter 5). For an `int8` and an `int16` the checker says that there is none, although an `int8` fits where an `int16` is expected. `pure` 5002093 expects that it works. Which one is meant?

## For others
- The tests `states` of `mosaic_prove` fail on the shared branch at `36a6325` with their usual numbers: "The graph doesn't have step …".
- The tests of `mosaic_js` and `speed.rs` of `mosaic_ir` don't compile there.
