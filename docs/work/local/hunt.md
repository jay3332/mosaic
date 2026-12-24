# Hunting with random tests
Status: working
Updated: 2026-12-24 20:38 UTC
Paths: this report, `crates/mosaic_syntax`, `examples/apps` (only the order in `render`), `crates/mosaic_fuzz`

On [the third machine](machine-3.md). It uses numbers from 1,000,000 on.

## Done
Round 1, numbers from 1,000,000, on the shared branch of 24 December, 19:40 UTC. Round 2, from 1,100,000 and on the one of 20:30, is running.

Corrected here:

- **`render App() at (…) with { … }` was accepted**, in any order and more than once, but the grammar has `with` before `at`. Five programs in `examples/apps` were written that way, so the checks *Editors* and *Specification* fail on the shared branch. The parser reports it now and can put the parts in order, and the programs are corrected. The skill that showed the wrong order is corrected on `local/first-steps`.
- **`if var x = …` and `while var x = …`** gave a message about a missing expression. Now: "a condition gives names with `let`", with the correction.

Found, and not corrected here:

| Where | What | How to see it |
| --- | --- | --- |
| Optimizer | Stops with "index out of bounds" at `crates/mosaic_ir/src/opt/eval.rs:425` | `mosaic-fuzz run pure --from 1108122 --count 1`; round 2, so it is still there |
| Optimizer | After four starts, the `Scale` of a `Column` is -1.0 instead of 0.0, with every level of `release` | `SEEDS=1 FIRST_SEED=1012762 cargo test --release -p mosaic_ir --test opt_random` |
| Optimizer | Makes a program that the validator refuses | `mosaic-fuzz run ui --from 1001314 --count 1` |
| Checker | Makes a program that the validator refuses | `ui` 1000048, `changed` 1000117 |
| Interpreter | 18 of 4,883 random programs differ from the model: 1000481, 1000632, 1001070, 1001639, 1001667, 1001739, 1001973, 1002051, 1002871, 1003309, 1003758, 1003790, 1003936, 1003959, 1004303, 1004457, 1004628, 1004701 | `random_programs.py 1000000 5000`. Probably the cause that is known for 30117 and 30320 |
| Painter | With `MOSAIC_RANDOM=20000`, 8 of the 14 tests in `exact` find a pixel that is off by more than they allow: a dashed border by 94 (one pixel), dashes along curves by 15 (237 pixels above 5), a conic gradient at its center by 20, strokes of curves by 13, paths by 5.2, turned shadows by 4.2, shadows by 3.1, rectangles by 2.6 | `MOSAIC_RANDOM=20000 cargo test --release -p mosaic_paint --test exact` |
| Fuzzer | `import render .{ on, on }`: the formatter leaves the second one out, and the comparison calls that a difference | `grammar` 1000674 |
| Specification | The text of `syntax.children` should name `self.X { }` too | `grammar` 1018498 |

The seven programs without views that differed in round 1 all have causes that are in `crates/mosaic_fuzz/corpus/open/` already: `refined_string`, `json_map_optional`, `default_nested_optional`, `infer_nested_optional`, `default_branches`.

## How it was tested
Linux with x86-64, 4 cores, other work running at the same time.

- Round 1: 20,000 each of `pure`, `ui`, `mistakes`, `changed` and `grammar`, but the first panic ended `pure`, `ui`, `mistakes` and `changed` early (see *For others*); 100,000 programs for the optimizer; 5,000 for the model; the painter as above.
- `cargo test -p mosaic_syntax`: all pass. `spec/check_grammar.py`: no problems, 76 of 76 files.

## Questions
None.

## For others
- **The command for the fuzzer on the board ends at the first panic**, because programs for release are built with `panic = "abort"`. Build it with `CARGO_PROFILE_RELEASE_PANIC=unwind`, then a panic is a finding like the others and the round goes on.
