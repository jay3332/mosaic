# Hunting with random tests on arm64
Status: ready
Updated: 2026-12-24 23:00 UTC
Paths: this report, `crates/mosaic_layout`, `crates/mosaic_syntax`

On [the Mac](machine.md), with numbers from 5,000,000 on. [The other report](hunt.md) has the ones from 1,000,000 on.

## Done
### Corrected here
| Where | What was wrong |
| --- | --- |
| Layout | An endless border or padding of a scroll made its baseline, the size of its contents and the shift of a sticky view NaN or endless (`scroll.rs`, `heights.rs`). Two tests also compared views inside of hidden ones, which have no place |
| Formatter | A line with two comments at its end counted the last one as part of its width, so a second run broke it differently (`format/print.rs`) |
| Formatter | `const x = expect /* a */ /* b */` with `.a()` on the next line: the second comment moved again in a second run (`format/walk.rs`) |
| Parser | `/// b` after another comment on its line, as in `/* a */ /// b`, was taken for documentation. Chapter 2 allows only white space or a `{` before it (`parser/mod.rs`) |
| Parser | After a text in curly quotes at the end of a line, the next line was taken as part of the value and gave a second error. `mistakes` 5010163 (`lexer/strings.rs`, `parser/primary.rs`) |
| Parser | An argument that is only `||=` began after its own value, so a place in the tree was outside of its parent (`parser/args.rs`) |
| Parser | The same for a second `given` without a value, as in `given a, in 2px` (`parser/component.rs`) |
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
| Interpreter | Changes from `disappear` count in the same pass, though chapter 14 notes the pieces of an instance before the walk goes into it ("The rest runs in the next round"). The model, 5058048 and 5063090: a `for` goes, its `disappear` sets a cell to 0, and an `if` on a computed value of that cell goes in the same pass instead of the next, so `disappear` of the `if` comes before the `async computed` that is due | `mosaic_interp/src/runtime/update.rs`, `begin` only notes that code *may* be out of date and leaves the decision to the walk. `has_changed` has to decide it there. *Tried*, and all tests of the crate pass |
| Checker | `let y: Yard = if a { "green" } else { print("x"); "blue" }`, for `type Yard = string where self.count >= 1`: "nothing here shows that this is a `Yard`". Without the `print` it is accepted. `pure` 5004021 | `body/proof.rs:640`, `is_constant` looks at the whole block. Only its last value has to be constant |
| Checker | `[1.5].flat_map(_ => []) in [[1, 2], [3]]`: "nothing here says which type the items of `[]` has". `pure` 5005479, and `same<uint8>(0) in [-2, 3]` in 5014134 | `contained_in` in `body` finds the left side by itself when the right side could take a type from it. Chapter 5: the left side is checked against the type of the items |
| Scene | Two columns of pixels of an old picture stay, next to a view that continues from another one (`continue_from`) and is stretched a lot. `everything_ends_where_it_would_be_without_motion`, 5600273, at 1.5 pixels for each px: 3 px wide, painted 10.8 times as wide | `present.rs`, `after_effects` turns and stretches the exact box, but the painter the one that is rounded to whole pixels, 5 instead of 4.5 of them. So the box has to be a pixel larger on each side before `turn.bounds`. *Tried*, and all tests of the crate pass |
| Scene | A list with `lazy` moves what is seen by 97 px when items above it change, although `splice_items` promises that it stays. `items_come_and_go_above` with `FROM=6000000` | `lazy.rs`, `at_top`: if the upper edge lies in the gap after an item, that item is held in place, though nothing of it is seen. It has to be the next one. *Tried*, with 45 lists |
| Text | A damaged font with colored glyphs fills without any clip, so there is no end to what it paints. `damaged_fonts_never_panic` with `FROM=5900000` and `MOSAIC_ROUNDS=15000` stops at `tests/fonts.rs:231` | `font/color.rs`: `ColorSink::fill` says "fills the current clip", but the font reader also passes on a fill at the root of a glyph. The adapter could leave such a fill out. Not tried |

| Library | `hypot(-4.391571188679882e225, -5.759866458028495e223)` is 2.3 units in the last place away from the exact value. The test `math` with `FROM=6900000` allows 2 | `std/core/math.mos` and `mosaic_ir/src/math.rs:221` multiply by 1e-160 and 1e160 for large and small sides, which rounds twice more. With powers of two, such as 2^-600 and 2^600, the greatest error in 200,000 tries with large sides goes from 2.41 to 1.13. Computed outside of the crate, not tried in it |
| Layout as CSS | An empty `Grid` with `.fit` and `min_width` or `max_width`, in a line that is aligned by baselines, is off by its lower padding and border. Trees 5141258 and 5152127 | `docs/design/css-mapping.md`, line 275: such a grid is two elements, and a browser takes the lower edge of the inner one. Without children it needs only the outer one, with neither `limit` nor any class or value of a grid. *Tried* in `css_pages.rs`: 60,000 trees, both right and none new. `mosaic_js/src/css` has to follow |

### Mistakes of tests
| Where | What |
| --- | --- |
| `opt_random` | 5033315, 5052596, 5151600, 5193528, and 1012762 of the other report, aren't mistakes of the optimizer. A start function took too long or stopped, and only before or only after optimizing. What it leaves behind can't be compared then. The loop over the starts has to end there. *Tried* |
| `mosaic_paint`, `exact.rs:429` | The exact picture of a stroke is made from 100 lines for each curve. 9 of 15 pictures that differ do so only because of that. With 1000 they are right |
| `mosaic_fuzz` | Implements functions of services with effects that the service doesn't name, writes maps with keys like `float` as JSON, puts "dead" code behind code that always leaves and into constants. The checker is right each time |
| `mosaic_scene`, `interruptions` | 5000000, 5100058, 5200006, 5300020 and in most later runs: the width reaches 0 and stays there while its spring goes on, and the test takes that for a jump in speed |
| `mosaic_scene`, `sizes_are_whole_cells` | With `FROM=6000000`: a column that shrinks is 59.6 px wide. Chapter 11 allows that: "shares can still end between cells" |
| `mosaic_paint`, `float_masks_match_the_reference` | With 5300000: 0.97843134 times 255 is 249.49999, which is 249.5 as a `float32`, so 250 is right too |
| `mosaic_fuzz`, `compare/syntax.rs:34` | Sorts the names of an import only if they are on the same line as `(import `, so a longer one is called another tree. `grammar` 5002318 |

### Without a reason so far
- The painter's `robust`: a pixel differs between a part and the whole for 5113636 (a clip with endless coordinates, and layers) and 5707064 (lines from and to a point that is NaN).
- The formatter, in 4 of 285,000 texts: a comment on its own line before an operator or a value, with more of the value behind it, changes in a second run where a long line breaks (4300186373, 4301179094, 4301668370), and `; /// 4` on a line of its own becomes documentation when the `;` goes (4300186986).
- The model, 5021409: a program without an end stops with `turn.endless` in both, but after another number of rounds with `release`.

- Layout and Chrome differ in 6 more of 200,000 trees, about as often as `safari.md` found it in Chromium. Trees 5086056, 5116042, 5121734, 5134584, 5192686 and 5195508. I haven't looked for the reasons.

### Known, seen again
`ui` programs don't run at all: the checker leaves their tests out. `T??` with `none`, the minus of unsigned numbers and `T.dark` are in `corpus/open`. `default_nested_optional` also gives a wrong result without a message (`pure` 5000222). Program 5000256 of the model is the size that counts for each direction by itself.

### arm64 and x86-64
The same numbers give the same results on both, as far as they were compared:

| What | arm64 here, x86-64 on the other machine or through Rosetta |
| --- | --- |
| Painter, `exact` with `MOSAIC_RANDOM=20000` | The same 8 of 14 tests, the same greatest differences (94, 15.13, 19.92, 12.83, 5.23, 4.15, 3.09, 2.64) and the same number of pixels above 5 |
| Painter, `exact` with 3000 rounds | The same 44 pixels with the same values |
| The model, 1000000 to 1004882 | The same 18 programs differ |
| `opt_random` 1012762, `pure` 1108122, `ui` 1001314 | The same result |

Layout, the places of glyphs, and pictures as hashes couldn't be compared: since 16:30 local time Rosetta doesn't start new programs on this Mac, not even one line that prints something. It worked before. Nothing in Mosaic causes that.

## How it was tested
About two and a half hours. Where a test had no variable for its first number, I added one in a copy outside of the repository. The corrections marked *tried* were in that copy too, so later numbers ran with them.

| What | Numbers | Time |
| --- | --- | --- |
| `opt_random` | 5000000 to 5640000 | 2 h |
| The model against the interpreter | 5000000 to 5092000, without those that take the model too long | 16 min |
| `mosaic_fuzz`: `pure`, `ui`, `changed`, `mistakes`, `grammar` | 5000000 to 5027000 each | 6, 39, 48, 14 and 1 min |
| Checker, `random` | 20,000 rounds from 5000000 | 3 min |
| Painter, `exact` | 20,000 rounds, and 3,000 | 4 min |
| Layout against Chrome 159, `tests/css/compare.js` | 200,000 trees from 5003000, and 3,000 from 5000000 | 7 min |
| Parser, `mutations` | 5 times 100,000 at every 100,000 from 5000000 to 6800000, so they overlap; 800,000 from 7000000 | 11 min |
| Syntax: `format` and `nesting` | Five times the usual count at each of 19 places from 5000000 to 6800000 | 11 min |
| Painter `robust`, scene, text, image, solver, layout, and `math`, `style`, `proofs_random`, `uses_random` of `mosaic_ir` | The same, at 19 or 20 places | 75 min |
| Prover, without `states` | 400 random programs from 5000000 and from 5100000 | 24 min |

The times of runs that went on next to each other are added up. Several other agents used the machine too.

For what is corrected here: all tests of `mosaic_syntax` and `mosaic_layout`, clippy and the format of both, after taking in the shared branch.

Not run or not tried:
- The prover from 5200000: stopped after 9 minutes, because it took more than five cores. `pure` from 5027000.
- `fonts` with damaged colored glyphs has no correction that was tried.
- arm64 against x86-64 for layout, glyphs and pictures as hashes, see above.
- Nothing ran on Linux or Windows.

## Questions
- What is `self.width` of a component inside of a hidden child of a `layout`? Now it depends on what happened before: it is 200 if the child was shown once, and 0 otherwise (tree 5000007 of the layout's tests).
- `x in a..<b` needs "a common type" (chapter 5). For an `int8` and an `int16` the checker says that there is none, although an `int8` fits where an `int16` is expected. `pure` 5002093 expects that it works. Which one is meant?
- `const a = b.for.Row(d) { }`: the parser accepts it, and the grammar of the specification doesn't, because of the keyword in the path. Without the `{ }` both accept it. `grammar` 5016974. Which one is right?

- Which baseline does a `Scroll` have that scrolls sideways? Chapter 11 takes the first child that is placed by its baseline only for `Row`, `Flow` and `Grid`, so here it is that of the first child. The engine and `spec/model/layout.py` do that. But the chapter also calls such a scroll "a row in which nothing shrinks", and browsers treat it like one: trees 5019964 and 5027692 differ. I propose to name the horizontal `Scroll` in that rule too. *Tried* in the engine (`first_of_baseline` in `heights.rs`): both trees are right, 60,000 others and all tests of the crate too. The model needs the same.

## For others
On the shared branch at `2f2b684`:
- Two tests `states::tests` of `mosaic_prove` fail with their usual numbers: `everything_that_programs_do_is_in_the_graph` ("The graph doesn't have step 12 of …") and `certain_steps_can_be_made`.
- The tests of `mosaic_js` don't compile: `css/motion.rs`, lines 405 and 412, call functions with an argument too few.
- `cargo fmt --check` fails in `mosaic_prove`, `mosaic_check`, `mosaic_fuzz`, `mosaic_js` and `mosaic_lsp`.
