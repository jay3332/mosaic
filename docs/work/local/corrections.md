# Corrections
Status: ready
Updated: 2026-12-25 00:17 UTC
Paths: `mosaic_ir`, `mosaic_paint`, `mosaic_scene`, `mosaic_interp`, `mosaic_layout`, `mosaic_text`, `mosaic_fuzz`, and in `mosaic_check` only the places that [`hunt-arm64.md`](hunt-arm64.md) names

What the hunt on arm64 found, corrected: one commit for each mistake, with a test that fails without it.

## Done
The first ten. The rest of the list follows on a new branch once the board has answered.

| Commit | What was wrong | Where | Test |
| --- | --- | --- | --- |
| `e628054` | An `async computed` didn't run again when a cell changed that a computed value named in its text reads. Seen only with `release`, where the optimizer had removed the use itself | `mosaic_interp`: `plan.rs` | `programs.rs`, `a_load_has_the_inputs_that_its_text_names` |
| `28c2e76` | What was made during an update of the views was gone through again in the same one | `mosaic_interp`: `instance.rs`, `runtime.rs`, `runtime/make.rs`, `runtime/update.rs` | `programs.rs`, `what_is_made_on_the_way_is_not_gone_through` |
| `c546a31` | What a `disappear` changed counted in the same round and not only in the next one | `mosaic_interp`: `runtime/update.rs` | `programs.rs`, `what_disappearing_changes_is_for_the_next_round` |
| `b00bc1d` | With `release`, views in a branch that is always there heard `disappear` too late | `mosaic_ir`: `opt/views.rs` | `programs.rs` of `mosaic_interp`, `a_branch_that_is_always_there_disappears_first` |
| `83c977a` | The optimizer left a block of views whose condition doesn't set its names anymore, and the validator refused the program | `mosaic_ir`: `opt/views.rs` | `opt.rs`, `a_block_whose_names_nothing_sets_is_empty` |
| `88b577d` | The optimizer moved steps out of `a && ({ s; b } && x is some(n))`, so `n` wasn't known behind it | `mosaic_ir`: `opt/simplify/branches.rs` | `opt.rs`, `steps_before_a_test_with_names_stay_there` |
| `7aa1e72` | The validator refused a `for` in a view over a range of another integer type than `int` | `mosaic_ir`: `validate/views.rs` | `validate.rs`, `views_go_through_ranges_of_every_integer_type` |
| `c26a84a` | "index out of bounds" when the checker asks about a constant with a `let` inside | `mosaic_ir`: `opt/evaluate.rs` | `evaluate.rs`, `a_condition_can_be_asked_about_a_value_with_names_inside` |
| `88ec1fb` | A lazy list moved what is seen when its upper edge was in a gap and something came above | `mosaic_scene`: `lazy.rs` | `lists.rs`, `something_comes_right_above_what_is_seen` |
| `e9ff2f3` | Pixels of an old picture stayed next to a view that is stretched a lot | `mosaic_scene`: `present.rs` | `seams.rs`, `a_stretched_box_goes_away_completely` |

Each test failed before its correction and passes with it.

**The model and the interpreter still differ in one thing, which I forgot to put into the report of the hunt.** A component that uses only `self.width` also hears when its height changes. Chapter 14 (`14-execution.typ`, line 290) counts a size as new only in a direction that the component uses. So its code runs again too early, or once more than it should. In the copy that the hunt ran in this was changed too, so the hunt didn't show it anymore. Of 4,871 programs, 25 differ on this branch because of that, and none with the change. 5009329, which the report of the hunt names for the second commit, is one of them. See question 1.

Your answers to my four questions come with what follows: the boxes of hidden children, the grammar, and the horizontal `Scroll`.

### arm64 and x86-64

The same numbers give the same results on both. No difference was found.

Both programs were built from the same source on the Mac, one for each processor, and the one for x86-64 ran through Rosetta:

| What | Numbers | Result |
| --- | --- | --- |
| Layout: place and size of every view, by their bits | 100,000 random trees from 5000000 | 200 of 200 hashes are the same |
| Painter: all pixels, 80 × 64 | 20,000 random pictures from 5000000 | 200 of 200 hashes are the same |
| Text: size of each paragraph, number and place of every glyph, by their bits | 6,000 random paragraphs, each at two widths, with the bundled fonts | 200 of 200 hashes are the same |
| Optimizer, `opt_random` with `release` | 3,000 programs from 5000000 | All pass on both. What the programs give wasn't compared between the two |
| The model against the interpreter | 4,883 programs from 1000000 | All do what the model does except 1003095, with the same message on both: a program without an end, which stops with `turn.endless` after another number of rounds with `release`, as 5021409 does |
| `mosaic_fuzz`, `pure` and `mistakes` | 1,000 each from 5000000 | The whole output is the same, without the times |

Each hash of the first three is made of 500 trees, 100 pictures or 30 paragraphs. The tests that print them were only in a copy outside of the repository, with some of the corrections marked *tried*.

These numbers also ran here on arm64, and on the other machine or through Rosetta:

| What | Result |
| --- | --- |
| Painter, `exact` with `MOSAIC_RANDOM=20000` | The same 8 of 14 tests, the same greatest differences (94, 15.13, 19.92, 12.83, 5.23, 4.15, 3.09, 2.64) and the same number of pixels above 5 |
| The model, 1000000 to 1004882, with the interpreter as it is on the shared branch | The same 18 programs differ |
| Painter, `exact` with 3000 rounds | The same 44 pixels with the same values |
| `opt_random` 1012762, `pure` 1108122, `ui` 1001314 | The same result |

What this doesn't show:
- Rosetta may not offer every instruction that a real x86-64 processor has, so kernels of the painter for newer ones may not have run.
- Both were programs for macOS. Layout, text and pictures as hashes weren't compared with Linux or Windows.
- `ui`, `changed` and `grammar` of `mosaic_fuzz`, the scene and the prover weren't compared.

For about an hour and a half Rosetta started no new programs on this Mac, not even one line that prints something. Later it worked again by itself. Nothing in Mosaic caused that, as far as I can tell.

In the first table above, that copy also had the change of the scene that question 1 is about.

## How it was tested
On the Mac with arm64, at the shared branch `50199bd` with these ten commits. Afterwards I took in `d8222c1`, and `mosaic_ir`, `mosaic_interp` and `mosaic_scene` passed again; the others and the random programs of the model weren't repeated.

`cargo fmt --check` and `cargo clippy --all-targets --no-deps -- -D warnings` for `mosaic_ir`, `mosaic_interp` and `mosaic_scene`: nothing to say.

`cargo test --no-fail-fast -p …` for these three and everything that depends on them. `mosaic_shell` doesn't, so it wasn't run:

| Crate | Passed | Failed |
| --- | --- | --- |
| `mosaic_ir`, `mosaic_interp`, `mosaic_scene` | 137, 195, 452 | 0 |
| `mosaic_shader`, `mosaic_rt` | 22, 40 | 0 |
| `mosaic_check` | 102 | 1: `one_file_is_like_all_files` |
| `mosaic_fuzz` | 32 | 3: `programs_do_what_is_known_about_them`, `the_parser_agrees_with_the_grammar`, `both_forms_of_a_program_do_the_same` |
| `mosaic_tools` | 99 | 1: `every_template_is_right` |
| `mosaic_tui` | 61 | 10, all in `ends` |
| `mosaic_c` | 30 | 3: `commands_are_asked_what_they_are`, `only_what_changed_is_compiled_and_linked`, `kernels_of_the_examples` |
| `mosaic_prove` | 70 | 3: `everything_that_programs_do_is_in_the_graph`, `certain_steps_can_be_made`, `problems_are_told_in_these_words` |
| `mosaic_lsp` | 80 | 1: `views_know_their_arguments` |
| `mosaic_cli` | 44 | 1: `new_packages_have_no_problems` |
| `mosaic_js` | | Doesn't compile |

The same tests fail on `50199bd` without these commits, run on the same Mac.

Random programs with this branch:

| What | Result |
| --- | --- |
| The model against the interpreter, 1000 numbers each from 1000000, 5000000, 5009000, 5012000 and 5058000: 4,871 programs | 25 differ. With the change of question 1 none does |
| Of the eight numbers that the report of the hunt names for the interpreter and the order of `disappear` | 7 agree now. 5009329 needs question 1 |
| `opt_random`, 1500 each from 5070000 and 7000000 | All pass, 5070120 among them. 1012762 still fails: that is a mistake of the test and comes next |
| `mosaic_fuzz`: `pure` 1108122, `ui` 5000328, 5007090 and 1001314 | No difference anymore |
| `mosaic_fuzz`: `changed` 5000797 | The validator accepts it now, and that shows another difference: after renaming, line 12 says "Open, switch, checked" and not "not checked". It is the same with the correction of the validator alone, so none of the other commits causes it. I don't know the reason yet |

Not tried again: 5600273 and `FROM=6000000` of the scene, and x86-64 with these commits. The correction for ranges of other integer types has a test in the validator only: nothing checks by itself that the interpreter and the generators show the right items for such a view.

## Questions
1. The scene has to know in which direction a component uses its size. I would give `Scene::watch_size` the two directions. Then `mos_node_watch_size` in `mosaic_rt/src/scene_api.rs` needs them too, and so does the C that calls it, and these paths aren't mine. May I change them for this? Meanwhile I leave it and go on with the painter.

## For others
- `mosaic_js/src/css`: an empty `Grid` with `.fit` and `min_width` or `max_width`, when `css_pages.rs` and `docs/design/css-mapping.md` are corrected in the next branch.
- `mosaic_js/src/css/motion.rs`, lines 405 and 412: calls with an argument too few, so the tests of the crate don't compile.
- `mosaic_c/tests/kernels.rs`, `kernels_of_the_examples`: the C compiler refuses `program.c`, because a `List_Weight` is given to a parameter of type `List_int` in `f_kernel_fade_2_over_6`.
- `mosaic_tools` and `mosaic_cli`: the template `site` uses `Router`, and there is no such name.
- `mosaic_tui/tests/terminal/ends.rs:47`: `tcgetattr` gives -1 for all ten tests in `ends`, here without a window. I haven't looked for the reason.
- `mosaic_check/tests/look.rs:204`: in `std/core/services.mos`, one file alone gives other uses than all files together.
