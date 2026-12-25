# Hunting with random tests

Status: working
Updated: 2026-12-25 02:40 UTC
Paths: this report, `crates/mosaic_fuzz`, `crates/mosaic_syntax`, `examples/apps` and `examples/ports` (only the order in `render`), and single corrections in `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_scene`, `mosaic_c` and `std/core/numbers.mos`

On [the third machine](machine-3.md). It uses numbers from 1,000,000 on.

## Done

Ten rounds took the numbers from 1,000,000 to 2,039,999. Each used the shared branch of its hour with the corrections that were there. What the last ones found shows how far this is:

| | Round 6 or 7 | Round 9 or 10 | Of these, now corrected or explained |
| --- | --- | --- | --- |
| `pure`, 20,000 and 40,000 programs | 11 kinds | 7 kinds | 2. The other 5 are about optionals of optionals |
| `ui`, 6,000 and 8,000 | not counted | 5 kinds | all |
| `mistakes`, 5,000 | 430 kinds | 46 kinds | 31 of the 46 are `-x` of an unsigned number (question 2) |
| `grammar`, 40,000 | not counted | 3 kinds | all |
| `changed`, 4,000 | not counted | 9 kinds | all but `-x` and one about optionals of optionals |

The tables of mistakes hold 470 rules. 461 of them are found as the chapters say, and 9 are marked `open` (question 3).

Everything up to *Read an entry of a map that is null in JSON as none* and the first part of the list below is in the shared branch already. New since then are the 21 commits under *New*.

### New

- **An invalid program**: `if let a = …, let b = none` as a condition of a view. The first pattern still sets its name, but the empty block that the optimizer makes didn't list it. In `mosaic_ir`.
- **In tests, what waits for no time went on before the first frame**, and so before each `mount`. The shared branch brought this with *let what waits for no time go on in tests*. It goes on after the frame now, as in a window. See also question 4. In `mosaic_interp`.
- **C read a variable without a value**: `(void)x;`, which marks it as unread, is a read for the sanitizer. It is `(void)&x;` now. One of 4,000 programs showed it.
- **`p? .0`**: behind a `?` that touches its value, `.0` is a step also after a space or a new line, as the grammar has it. The formatter writes such lines, and the lexer refused them.
- **`provide` in an `app`** expects what it sets on its own line.
- **A function whose body calls something with braces was taken for a component** and got that message.
- **One message instead of two**: an `if` without `else` that has to have a value; `go`, `claim` and `break` where they can't stand.
- **"`Point` isn't `Point`"** isn't said any more when two types of a module have the same name, which is reported already.
- **`statement.lost_change`** also in code after a `defer`.
- **The fuzzer**: it knows that `watch.never_starts` can be right, writes `float32` with the even digit, looks only for numbers of the right type in a list, skips constants that print, and compares no click while a view is on its way to its place.

### Corrected before, and in the shared branch

Each has a test that fails without the correction, or a program in `crates/mosaic_fuzz/corpus`.

- **`render App() at (…) with { … }` was accepted**, in any order and more than once, but the grammar has `with` before `at`. The parser reports it now and can put the parts in order, and five programs in `examples/apps` are corrected.
- **`if var x = …` and `while var x = …`** gave a message about a missing expression. Now: "a condition gives names with `let`", with the correction.
- **The checker's stack overflowed** when it asked whether a type holds a view or an action and the type grew without end (`has_view_or_action` in `consts.rs`).
- **A `defer` in a function that a `mount` calls ran only when the component went away.** `mount { load() }` is written as the call alone, so after inlining the `defer` of `load` stood directly in the `mount`. `busy = false` at the end of a loading function then never came. In `mosaic_ir`.
- **A stop was lost.** `let text = "${sizes.far}"` was left out as unused, although the `computed` behind it stops with `int.shift`. The optimizer knew that for cells of the component itself, but not for its copies of a service's cells, nor for the default of a context. In `mosaic_ir`.
- **The interpreter panicked** with "an integer instead of int" at a view that goes through a range of `uint64`. In `mosaic_interp`.
- **"cell `first` isn't listed by its block"**: where nothing sets the names of a pattern, the optimizer empties the block of a view, but where unused functions are kept, a lambda of that block still names them. The view has a new empty block now, and the old one goes away with its functions. In `mosaic_ir`.
- **"none can't be written as JSON"** for a map of optionals that was read from JSON. `corrections-2` has the same line. In `mosaic_interp`.
- In `mosaic_check`, by the rules of the chapters:
  - **`service Test for store` can consume what `store` consumes, too.** Before, "`x` is consumed twice" refused a third of all random programs with components.
  - **A certain fix destroyed programs.** If `Test` doesn't use what `store` consumes, `needs.unused` pointed to the line in `store` and removed it there, although `store` uses it.
  - **The value of a block is proved where it stands.** `let small: Small = if … { print("x"); 5 } else { … }` was `refine.unproved` as soon as anything but `let x = …` stood before the value, also after `if n < 0 { return 0 }`. The message points to the value now and no longer to the block.
  - **`a ?? b` where `b` is an `if` or `match`**: if a branch is an optional, the result is one too (T-Or-Maybe). It was a mismatch.
  - **The left side of `a ?? b`** is found without what is expected (T-Or-Else). In `let x: int? = first().map(_ => optional) ?? 5` the expected type had given it a wrong one.
  - **`m[key] = none`** is allowed where the values of the map are optionals.
  - **A function that gives `T` where a `U??` is expected** loses one `?` and not both.
- **A dimension that is no number** (`0px / 0`) came first, not last, when a list was sorted. In `std/core/numbers.mos`.
- **Tests waited for a scroll bar to go away**, and some without end. It goes away at once now where motion takes no time. In `mosaic_scene`.
- **`x in list`**: `x` is checked against the type of the items.
- **`provide` and `let`** counted wrongly among the parts of a component, `syntax.set` came for right code, a function value lost its parentheses in the formatter, and a tree in an `import` wasn't read as one.
- **Mistakes of the random programs themselves**, which hid others or cost time:
  - The last digit of a `float` halfway between two numbers is the even one, and a heading says its level.
  - An implementation of a service assigned to a state where the function of the service has no effects (126 findings of `effect.not_pure` in 5,000 programs with components).
  - The changed forms renamed `children`, gave a task a type, printed in functions that constants use, and took the warning about their own dead code for a mistake.
  - `watch.stops_itself` is a warning that the maker of programs can't foresee.
  - 32 programs are checked at once, but `extend int: Trait` in one changes names in another (see *Questions*). Those with an `extend` are asked about alone now if something is wrong.
  - The productions allow `self.X { }`, which the parser rejects by a rule in words.
  - A program that doubles a text again and again took 13 GB, and Linux ended the whole round. `x += x` costs steps now, like `x + x`.
  - `name.unused` was judged by all words of the program, so a text with "ß" in it made a right warning about the name `ß` look wrong. `needs.unused` wasn't judged at all.

### Found, for others

| Where | What | How to see it |
| --- | --- | --- |
| Specification | Chapter 5 says that the text of a `float` has as few digits as possible, but not which digit is taken if two are equally near. JavaScript, the interpreter and both generators take the even one. Proposal: say so | 2^-25 is exactly 2.98023223876953125e-8, so 2.9802322387695312e-8 and 2.9802322387695313e-8 are equally near, and both read back as the same number |
| Specification | The text of `syntax.children` should name `self.X { }` too: the productions accept it, because `self` is a name there | `grammar` 1018498 |
| Specification | "Infer a call" takes away one `?` of the expected type. So `let x: Answer<int>?? = Answer.wrong("a")` for an enum with `right(T)` and `wrong(string)` is `type.unknown`, and right with one `?`. Proposal: take away all of them if the result isn't an optional | `pure` 2003403 |
| Checker | `a ?? (if … { none } else { b.map(_ => 0.5) })` where `a` is a `float??`: the branches are checked against `float??` first, and `map` makes one of its own. By T-Or-Else the result is a `float?`. It would have to try both types | `corpus/open/or_else_double.mos`, 5 of 40,000 programs |
| Painter | With `MOSAIC_RANDOM=20000`, 8 of the 14 tests in `exact` find a pixel that is off by more than they allow: a dashed border by 94 (one pixel), dashes along curves by 15 (237 pixels above 5), a conic gradient at its center by 20, strokes of curves by 13, paths by 5.2, turned shadows by 4.2, shadows by 3.1, rectangles by 2.6 | `MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact` |
| Optimizer | After four starts, the `Scale` of a `Column` is -1.0 instead of 0.0, with every level of `release` | `SEEDS=1 FIRST_SEED=1012762 cargo test --release -p mosaic_ir --test opt_random` |

What is in `crates/mosaic_fuzz/corpus/open/`: two change what a program does (`mutating_entry`, `load_default_input`), two refuse right programs (`or_else_double`, `unsigned_minus`), one is accepted (`intrinsic_type`). In the others only the message differs from the chapter (question 3).

`local/corrections` has already corrected what rounds 1 to 4 found in these: invalid programs for a `for` over a range of another integer type (`ui` 1000048 and 1300357, `changed` 1000117), the panic at `opt/eval.rs:425` (`pure` 1108122 and 1213833), a block whose names nothing sets (`ui` 1304191 and 1202508), and programs that differ from the model because of sizes that are counted for each direction.

## How it was tested

Linux with x86-64, 4 cores, other work running at the same time.

- Round 1: 20,000 each of `pure`, `ui`, `mistakes`, `changed` and `grammar`, but the first panic ended `pure`, `ui`, `mistakes` and `changed` early (see *For others*); 100,000 programs for the optimizer; 5,000 for the model; the painter as above.
- Round 5: 20,000 `pure` in 299 s, 5,000 `ui` in 354 s, and `changed` in 672 s, with other work beside them. Round 7: 20,000 `pure` in 413 s, 6,000 `ui` in 669 s.
- `cargo test` of `mosaic_ir`: all pass. Of `mosaic_check`, seven tests fail, on the shared branch `9372352` in the same way: 45 cases of `golden` (kernels, apps, …) have no expected lines yet, `examples_give_their_code`, `right_examples_have_nothing_wrong`, `examples`, `blocks_of_the_language`, `generic_functions_with_several_types` and `one_file_is_like_all_files`. The whole output of both is the same. The other crates follow before `ready`.

## Questions

1. What `extend int: Orchard { func half(…) }` adds is known in the whole program (chapter 7, *Members from an extend*), and in an `extend int` of another file, members come before the names of the module (*Name lookup*). So this file changes its meaning, or stops being right, when some other file that it doesn't import implements a trait for `int` that has a function `half`:

   ```mosaic
   func half(n: int) -> int = n / 2
   extend int { func quarter() -> int = half(half(self)) }
   ```

   Proposal: without `self.`, an `extend` finds only the members of the type itself and those that its own module can see without the trait rule. Everything else takes `self.`, which says where it comes from. The error then names both, as `name.unknown` already does for `self.`.
2. Chapter 5 (T-Neg) allows `-x` for every type of number, and the checker says "a `uint8` has no negative", which a test of it expects. By the rule, `-x` would stop with `int.overflow` for every `x` other than 0. Proposal: keep the checker and change the rule, because this mistake is better found while writing. `corpus/open/unsigned_minus.mos` waits for the answer.

3. For nine mistakes, the checker says something else than the chapter that names the code. They are marked `open` in the fuzzer's tables, so nothing complains about them. Which side should change? Proposal in the last column:

   | Code of the chapter | Program | The checker says | Proposal |
   | --- | --- | --- | --- |
   | `assign.target` | `text[0] = "x"` for a text | `type.operator`: `[ ]` gives an item of a list or map | the chapter |
   | `assign.mutating` | `m[1].push(3)` for a map of lists | `assign.map_entry`, with how to do it | the chapter: this one says more |
   | `function.modifier` | `mutating func a()` in a module | `syntax.modifier` | the chapter |
   | `syntax.misplaced` | `let a = 1` in a module | `syntax.keyword`: `let` is written `const` | the chapter: it can be corrected at once |
   | `async.forgotten` | `let x = load()` in an `async` function, without `await` | `async.task_value`: "a task can only be named, awaited or left alone, not used as a value", at the call | the checker: nothing uses `x` as a value, and `spawn` is missing among the corrections |
   | `token.no_theme` | a constant calls a function that uses `space.md` | `const.not_pure` | the checker: it should name the token |
   | `template.property` | `template A for Row { set width = "a" }` | `type.mismatch` | the chapter |
   | `app.setting` | `title = 2` | `type.mismatch` | the chapter |
   | `syntax.reserved` | `intrinsic type A` in a program | nothing | the checker |
4. What waits for no time goes on in tests now without `advance` (*let what waits for no time go on in tests*). Chapter 19 says that only `advance` lets a timer of the test's clock go on, and the scenario `spec/model/scenarios/sleeping_for_no_time.mos` expects it. That is why `sleeping_for_no_time` and `random_programs_do_what_the_model_does` of `mosaic_interp` fail on the shared branch. Proposal: "Run until idle" also goes through the timers that are due at the time of the clock, when no frame is needed. Then the model of the specification, the scenario and `random_programs.txt` follow. The interpreter and the fuzzer's model do this already.

## For others

- **Tests that fail on the shared branch `c4bad279` in the same way**, and what I know about them:
  - `mosaic_scene`: `keys_without_a_focus`. Two branches changed where a key goes when nothing has the focus. The merge took `keys.rs` from one and the test from the other.
  - `mosaic_interp`: the two of question 4, and `a_shader_is_painted_without_a_graphics_card` ("no entry found for key").
  - `mosaic_syntax`: `standard_library`, only because `std/core/drawing.mos` isn't formatted.
@FAILS@
- `cargo fmt --check` finds `mosaic_interp/src/runtime/items.rs`, and clippy a needless `&` in `mosaic_c/src/driver/mod.rs:186`. Both came with the shared branch.

- **Commits outside of my paths**, one correction each, with tests:
  - `crates/mosaic_ir/src/opt`: *End a function that a mount calls where it ends*, *Keep what could stop the program also when a service or the default of a context computes it*, *Give a view a new empty block where nothing sets the names of the old one*.
  - `crates/mosaic_interp`: *Go through a range of uint64 in a view*, *Read an entry of a map that is null in JSON as none*.
  - `crates/mosaic_check`: *Give optionals of optionals their types* (`infer.rs`, `place.rs`), *Give a ?? b the type of a and b themselves* (`optional.rs`), *Prove the value of a block where it stands* (`control.rs`), *Let an implementation consume what its service consumes* (`comps/signature.rs`, `comps/rules/mod.rs`).
- **For `corrections`: what [the other report](hunt-arm64.md) says about `mosaic_fuzz` is done here**, that is the functions of services with effects and the "dead" code in constants and behind code that always leaves. Maps with keys like `float` and the names of a long import are not.
- **The command for the fuzzer on the board ends at the first panic**, because programs for release are built with `panic = "abort"`. Build it with `CARGO_PROFILE_RELEASE_PANIC=unwind`, then a panic is a finding like the others and the round goes on.
