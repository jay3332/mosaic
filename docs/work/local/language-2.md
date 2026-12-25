# the small changes of the language
Status: working
Updated: 2026-12-25 01:48 UTC
Paths: this report, `crates/mosaic_syntax`, `crates/mosaic_check`, the grammars in `editors/`, `language.md` and the chapters. Also `std/core/math.mos` with its copy `crates/mosaic_ir/src/math.rs`, and tests of the interpreter, of both generators and of the shaders

## Done
Three of the eight changes. The other five (109, 77, 76, 110, 75) aren't begun.

- **`?.` in front of a change (108)**, `91ad6395`. `page?.count += 1`, `page?.lines.push(x)` and `pages[id]?.count += 1` change what is there and do nothing without a value. It becomes a test, a copy that is changed and an assignment, without a new part of the IR.
- **Any whole number as an index (111)**, `da7a0a54`. For lists, `Bytes` and `slice`, and also for `get`, `insert(at:)` and `remove(at:)`.
- **Angles (120)**, `e02f3347`. `atan2`, `atan`, `asin` and `acos` give a `deg`, `deg.radians(x)` makes one from a number of radians, and `angle.radians()` was there already.

What was decided where the rule left something open:

- 108: positions are worked out once, and the right side or the arguments only if there is a value. If they may have changed the place, the optionals are looked at again after them, and nothing changes if the value is gone by then. An entry of a map is changed and never added. `bind page?.title` is an error. Parentheses end the chain.
- 108: a change works on a copy, so a `push` behind `?.` may copy the list, as `var next = page` does when written by hand. That follows from how it is built. It wasn't measured.
- 111: an index that no `int` holds becomes the nearest `int`. It is outside of every list, so the program stops as it should, but the message may name that `int` in place of the real number.
- 111: an `if` directly between the brackets still wants an `int` in its branches.
- 120: `asin` and `acos` of 0.5 and -0.5 are exact by a case of their own, because turning radians into degrees gave 30.000000000000004deg.
- 120: where a number is wanted and an angle found, a note names `radians()`. The likely fix still divides by `1deg`.

## How it was tested
Compared with the same tests on the commit this branch began from, `d3395840`. The shared branch had nothing new at the merge.

- **No test fails that passed there.** These fail on both: `one_file_is_like_all_files`, `views_know_their_arguments`, `every_template_is_right`, `text` of the interpreter's and of the JavaScript library tests, three `parts` of the fuzzer (`the_parser_agrees_with_the_grammar`, `both_forms_of_a_program_do_the_same`, `programs_do_what_is_known_about_them`), and three of `mosaic_c` (`commands_are_asked_what_they_are`, `kernels_of_the_examples`, `only_what_changed_is_compiled_and_linked`).
- `repeated_pieces` of `mosaic_syntax` measures time. It failed once on `d3395840` and passed here.
- **The unit tests of `mosaic_js` don't compile**, there or here, so only its other tests ran: 19 passed, 1 failed, 2 ignored.
- Each change has cases that pass and that fail in the checker's tests, and runs in the interpreter, in JavaScript with Node and in C, with random values. 108 also runs in handlers of components, in the interpreter only.
- Clippy finds nothing in `mosaic_check`, `mosaic_ir`, `mosaic_interp` and `mosaic_c`. It stops at three problems in `mosaic_js/src`, which this branch doesn't change, so the changed test file there wasn't looked at.
- The checks of the specification find no problem.
- Grammars: 84 of 84 texts parse, and 580 of 587 tests of the highlighters pass. The other 7 are about `examples/ports/orca/src/source.mos` and the test with Neovim. The three changes needed nothing in a grammar, and neither the grammars nor that program are changed here. The tests weren't run on `d3395840`.
- The five programs in `examples/ports` have no problems.

## Questions
1. 111: should the message about an index outside of the list name the real number for an `int64` or `uint64` that is too large for an `int`? That needs a change of `list.at` in every generator.

## For others
- **`messages`**: `x += 0.5` with an `int` gets the certain fix `float(x) += 0.5`, which isn't a place that can be assigned to (`body/operands.rs`).
- **`messages`**: for `angle + float.pi` the likely fix is `deg(float.pi)`, which takes radians for degrees.
- **`core-2`**: `std/core/math.mos` and `mosaic_ir/src/math.rs` changed in `asin`, `acos`, `atan` and `atan2`, with new helpers `arc` and `direction` for the radians. `sin`, `cos` and `tan` are as they were.
- **Ports**: `ray_weekend` can drop its way around radians once both branches are together.
- **Whoever has appendix C**: it was out of date because of `text.cells` in `additions.md`, and is written anew here.
