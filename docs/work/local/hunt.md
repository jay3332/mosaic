# Hunting with random tests

Status: working
Updated: 2026-12-25 01:30 UTC
Paths: this report, `crates/mosaic_syntax`, `examples/apps` (only the order in `render`), `crates/mosaic_fuzz`

On [the third machine](machine-3.md). It uses numbers from 1,000,000 on.

## Done

Rounds 1 to 4 took the numbers from 1,000,000 to 1,399,999, each on the shared branch of its hour. Round 5, from 1,400,000 on, is this branch together with `local/corrections` (`06643c5`), so what the Mac has corrected no longer hides anything. It is running.

### Corrected here

Each has a test that fails without the correction, or a program in `crates/mosaic_fuzz/corpus`.

- **`render App() at (…) with { … }` was accepted**, in any order and more than once, but the grammar has `with` before `at`. The parser reports it now and can put the parts in order, and five programs in `examples/apps` are corrected.
- **`if var x = …` and `while var x = …`** gave a message about a missing expression. Now: "a condition gives names with `let`", with the correction.
- **The checker's stack overflowed** when it asked whether a type holds a view or an action and the type grew without end (`has_view_or_action` in `consts.rs`).
- **A `defer` in a function that a `mount` calls ran only when the component went away.** `mount { load() }` is written as the call alone, so after inlining the `defer` of `load` stood directly in the `mount`. `busy = false` at the end of a loading function then never came. In `mosaic_ir`.
- **A stop was lost.** `let text = "${sizes.far}"` was left out as unused, although the `computed` behind it stops with `int.shift`. The optimizer knew that for cells of the component itself, but not for its copies of a service's cells, nor for the default of a context. In `mosaic_ir`.
- **The interpreter panicked** with "an integer instead of int" at a view that goes through a range of `uint64`. The validator accepts such a view only with `local/corrections`, so the program waits in `corpus/open`. In `mosaic_interp`.
- **Mistakes of the random programs themselves**, which hid others or cost time:
  - The last digit of a `float` halfway between two numbers is the even one, and a heading says its level.
  - An implementation of a service assigned to a state where the function of the service has no effects (126 findings of `effect.not_pure` in 5,000 programs with components).
  - The changed forms renamed `children`, gave a task a type, printed in functions that constants use, and took the warning about their own dead code for a mistake.
  - `watch.stops_itself` is a warning that the maker of programs can't foresee.
  - 32 programs are checked at once, but `extend int: Trait` in one changes names in another (see *Questions*). Those with an `extend` are asked about alone now if something is wrong.
  - The productions allow `self.X { }`, which the parser rejects by a rule in words.

### Found, for others

| Where | What | How to see it |
| --- | --- | --- |
| Optimizer, on `local/corrections` | "cell `first` isn't listed by its block". `never_shown` in `opt/views.rs` empties a block, but where unused functions are kept, a lambda of that block still names what the pattern would have bound. The remedy, tried and tested here on top of that branch: give the view a new empty block, so that the old one goes away with its functions. I commit it as soon as the corrections are on the shared branch | `ui` 1400435 |
| Checker | "`x` is consumed twice" (`corpus/open/consumed_by_both.mos`) refuses a third of all programs with components, so it hides more than any other | `ui` 1400019 |
| Checker | Two more examples for `contained_in` of [the other report](hunt-arm64.md): `same<int8>(0) in same<int>(2)..3` gives `type.no_join`, although `x` is checked against the type of the items, and in `items.compact_map(_ => -1) in [[1, 2]]` the lambda "doesn't fit", although the right side says what the result is | `pure` 1418557 and 1401368 |
| Interpreter | "none can't be written as JSON" (`corpus/open/json_map_optional.mos`) | `pure` 1400341 |
| Specification | Chapter 5 says that the text of a `float` has as few digits as possible, but not which digit is taken if two are equally near. JavaScript, the interpreter and both generators take the even one. Proposal: say so | 2^-25 is exactly 2.98023223876953125e-8, so 2.9802322387695312e-8 and 2.9802322387695313e-8 are equally near, and both read back as the same number |
| Specification | The text of `syntax.children` should name `self.X { }` too: the productions accept it, because `self` is a name there | `grammar` 1018498 |
| Fuzzer | `import render .{ on, on }`: the formatter leaves the second one out, and the comparison calls that a difference | `grammar` 1000674 |
| Painter | With `MOSAIC_RANDOM=20000`, 8 of the 14 tests in `exact` find a pixel that is off by more than they allow: a dashed border by 94 (one pixel), dashes along curves by 15 (237 pixels above 5), a conic gradient at its center by 20, strokes of curves by 13, paths by 5.2, turned shadows by 4.2, shadows by 3.1, rectangles by 2.6 | `MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact` |
| Optimizer | After four starts, the `Scale` of a `Column` is -1.0 instead of 0.0, with every level of `release` | `SEEDS=1 FIRST_SEED=1012762 cargo test --release -p mosaic_ir --test opt_random` |

The programs without views that differ all have causes that are in `crates/mosaic_fuzz/corpus/open/` already: `refined_string`, `json_map_optional`, `default_nested_optional`, `infer_nested_optional`, `default_branches`, `unsigned_minus`, `min_nan`, `theme_dark`.

`local/corrections` has already corrected what rounds 1 to 4 found in these: invalid programs for a `for` over a range of another integer type (`ui` 1000048 and 1300357, `changed` 1000117), the panic at `opt/eval.rs:425` (`pure` 1108122 and 1213833), a block whose names nothing sets (`ui` 1304191 and 1202508), and programs that differ from the model because of sizes that are counted for each direction.

Not a mistake: a program that stops with `list.index`, `int.divide_by_zero` or `int.overflow` in the interpreter, or prints other lines, when its script waits with `sleep(0ms)`. The checker doesn't put tests into programs yet, so the fuzzer shows `App` in a window with the platform's clock, and there the wait may end before the first step.

## How it was tested

Linux with x86-64, 4 cores, other work running at the same time.

- Round 1: 20,000 each of `pure`, `ui`, `mistakes`, `changed` and `grammar`, but the first panic ended `pure`, `ui`, `mistakes` and `changed` early (see *For others*); 100,000 programs for the optimizer; 5,000 for the model; the painter as above.
- Round 5 so far: 20,000 `pure` in 299 s, 5,000 `ui` in 354 s, and `changed` in 672 s, with other work beside them.
- `cargo test` of `mosaic_ir` and `mosaic_syntax`: all pass. Of `mosaic_fuzz`, one of 28 fails, `programs_do_what_is_known_about_them`, at program 63: that is `corpus/open/infer_nested_optional.mos`, which the checker still gets wrong. Before, three failed. `spec/check_grammar.py`: no problems, 76 of 76 files.

## Questions

1. What `extend int: Orchard { func half(…) }` adds is known in the whole program (chapter 7, *Members from an extend*), and in an `extend int` of another file, members come before the names of the module (*Name lookup*). So this file changes its meaning, or stops being right, when some other file that it doesn't import implements a trait for `int` that has a function `half`:

   ```mosaic
   func half(n: int) -> int = n / 2
   extend int { func quarter() -> int = half(half(self)) }
   ```

   Proposal: without `self.`, an `extend` finds only the members of the type itself and those that its own module can see without the trait rule. Everything else takes `self.`, which says where it comes from. The error then names both, as `name.unknown` already does for `self.`.

## For others

- **Three commits are outside of my paths**, one correction each, with tests: *End a function that a mount calls where it ends*, *Keep what could stop the program also when a service or the default of a context computes it* (both `crates/mosaic_ir/src/opt`), and *Go through a range of uint64 in a view* (`crates/mosaic_interp/src/runtime/items.rs`). They touch nothing that `local/corrections` changes, and both were tried together.
- **For `corrections`: what [the other report](hunt-arm64.md) says about `mosaic_fuzz` is done here**, that is the functions of services with effects and the "dead" code in constants and behind code that always leaves. Maps with keys like `float` and the names of a long import are not.
- **For `corrections`: `consumed_by_both`** is right with a small change of `consume` in `comps/signature.rs`, tried here for the next round: if the first `consume` stands in the service and not in the implementation, the second one takes its place without a message. `consumed` keeps one entry, with the name of the implementation, so that `needs.unused` points to the right line.
- **The command for the fuzzer on the board ends at the first panic**, because programs for release are built with `panic = "abort"`. Build it with `CARGO_PROFILE_RELEASE_PANIC=unwind`, then a panic is a finding like the others and the round goes on.
