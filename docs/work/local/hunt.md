# Hunting with random tests

Status: working
Updated: 2026-12-25 02:40 UTC
Paths: this report, `crates/mosaic_syntax`, `examples/apps` (only the order in `render`), `crates/mosaic_fuzz`; in `mosaic_check` the seven corrections below and nothing else

On [the third machine](machine-3.md). It uses numbers from 1,000,000 on.

## Done

Rounds 1 to 4 took the numbers from 1,000,000 to 1,399,999, each on the shared branch of its hour. Rounds 5 to 7 took some of those up to 1,620,000. Round 8, from 1,700,000 on, is this branch as it is now, with the shared branch `9372352` in it. It is running.

How many kinds of findings a round has shows how far it is: 20,000 programs without components gave 33 kinds in round 6 and 11 in round 7. Of these, 8 are corrected here now, and the others are in `crates/mosaic_fuzz/corpus/open`.

### Corrected here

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
| Checker | Two more examples for `contained_in` of [the other report](hunt-arm64.md): `same<int8>(0) in same<int>(2)..3` gives `type.no_join`, although `x` is checked against the type of the items, and in `items.compact_map(_ => -1) in [[1, 2]]` the lambda "doesn't fit", although the right side says what the result is | `pure` 1418557 and 1401368 |
| Specification | Chapter 5 says that the text of a `float` has as few digits as possible, but not which digit is taken if two are equally near. JavaScript, the interpreter and both generators take the even one. Proposal: say so | 2^-25 is exactly 2.98023223876953125e-8, so 2.9802322387695312e-8 and 2.9802322387695313e-8 are equally near, and both read back as the same number |
| Specification | The text of `syntax.children` should name `self.X { }` too: the productions accept it, because `self` is a name there | `grammar` 1018498 |
| Fuzzer | `import render .{ on, on }`: the formatter leaves the second one out, and the comparison calls that a difference | `grammar` 1000674 |
| Painter | With `MOSAIC_RANDOM=20000`, 8 of the 14 tests in `exact` find a pixel that is off by more than they allow: a dashed border by 94 (one pixel), dashes along curves by 15 (237 pixels above 5), a conic gradient at its center by 20, strokes of curves by 13, paths by 5.2, turned shadows by 4.2, shadows by 3.1, rectangles by 2.6 | `MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact` |
| Optimizer | After four starts, the `Scale` of a `Column` is -1.0 instead of 0.0, with every level of `release` | `SEEDS=1 FIRST_SEED=1012762 cargo test --release -p mosaic_ir --test opt_random` |

What is in `crates/mosaic_fuzz/corpus/open/` and changes what a program does: `min_nan`, `mutating_entry`, `load_default_input`. What refuses right programs: `infer_in`, `unsigned_minus` (question 2). In the others only the message differs from the chapter.

`local/corrections` has already corrected what rounds 1 to 4 found in these: invalid programs for a `for` over a range of another integer type (`ui` 1000048 and 1300357, `changed` 1000117), the panic at `opt/eval.rs:425` (`pure` 1108122 and 1213833), a block whose names nothing sets (`ui` 1304191 and 1202508), and programs that differ from the model because of sizes that are counted for each direction.

Not a mistake: a program that stops with `list.index`, `int.divide_by_zero` or `int.overflow` in the interpreter, or prints other lines, when its script waits with `sleep(0ms)`. The checker doesn't put tests into programs yet, so the fuzzer shows `App` in a window with the platform's clock, and there the wait may end before the first step.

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

## For others

- **Commits outside of my paths**, one correction each, with tests:
  - `crates/mosaic_ir/src/opt`: *End a function that a mount calls where it ends*, *Keep what could stop the program also when a service or the default of a context computes it*, *Give a view a new empty block where nothing sets the names of the old one*.
  - `crates/mosaic_interp`: *Go through a range of uint64 in a view*, *Read an entry of a map that is null in JSON as none*.
  - `crates/mosaic_check`: *Give optionals of optionals their types* (`infer.rs`, `place.rs`), *Give a ?? b the type of a and b themselves* (`optional.rs`), *Prove the value of a block where it stands* (`control.rs`), *Let an implementation consume what its service consumes* (`comps/signature.rs`, `comps/rules/mod.rs`).
- **For `corrections`: what [the other report](hunt-arm64.md) says about `mosaic_fuzz` is done here**, that is the functions of services with effects and the "dead" code in constants and behind code that always leaves. Maps with keys like `float` and the names of a long import are not.
- **The command for the fuzzer on the board ends at the first panic**, because programs for release are built with `panic = "abort"`. Build it with `CARGO_PROFILE_RELEASE_PANIC=unwind`, then a panic is a finding like the others and the round goes on.
