# The first steps of web sites made of files

Status: ready
Updated: 2026-12-25 14:56 UTC
Paths: `std/core/services.mos` for the router; `std/ui/{markdown*,code}.mos`; `page(…)` in `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_interp`, `editors/`

On [the sixth machine](machine-6.md). These are steps 3, 4 and 7 of [the design](../../design/websites.md#21-in-which-order). Steps 1 and 6 come on a branch of their own.

## Done

- **Step 4, wishes of the router**: `push`, `replace` and `back` put their wish into a list, and the service carries it out after the handler, in the same turn. A test sees the new place once it asks a view for something or uses it. Two tests in `crates/mosaic_interp/tests/library/services.mos`.
- **Step 3, `page(…)`**: a component says what is true of the page that it is shown on: `page(title: book?.title ?? "Library")`, with `description`, `picture`, `listed`, `about` and `also`. In the grammar, the checker, the interpreter, the formatter, the language server, all editors, chapter 8, the guide and the skill. The interpreter gives the title to the window: of several components that say one, the last in the order of the tree counts, so an inner one goes before the one around it. When none is left, the window gets its own title back. The rest is only kept, for the step *Pages*.
- **Step 7, `markdown`**: `import markdown.{Markdown}`. CommonMark with GitHub's tables, boxes, notes and addresses, `::name{…}` for components in a text, `parse`, `parts`, `summary`, `with_links`, and a reader for the head of a file.
- **Step 7, `code`**: `Code(text, block: true, language: "swift")` has colors in 17 languages, out of a group `code` in the theme. `import code` gives the parts of a program, for whoever shows them in another way.
- **The contrast of code**: the colors of the group `code` are checked like those that begin with `text`, on every surface. `Base` moves its own with `readable_on` until they can be read, so a theme with an unusual ground, such as the indigo one of the site, has nothing to say about them. Their hue follows `color.accent`.
- **Members named like groups of tokens**: `code.word` is the token, and `code.count` a member of the property `code`. For `color.accnt`, the checker suggests `color.accent`, also where there is a member `color`.
- **Modules of the library that need an import** are in one table now, `crates/mosaic_check/src/library.rs`: `code` and `markdown`. A module whose name begins like theirs, such as `ui.markdown_blocks`, can't be imported at all.

**The parser of `glow` is fast enough**, which step 1 wanted to know: 3 MB of Markdown in 19 files take 1.6 s, and as one file 3.1 s. The new module needs 2.1 s and 1.7 s. The limit was 10 s, so the parser stays in Mosaic.

## To go on

| Step | What | How far |
| --- | --- | --- |
| 1 | `asset.bytes`, `asset.value<T>` out of JSON and TOML, pictures in such files, `[assets]` | Built and being tested on `local/pages-contents`, which stands on this branch and on `local/library-2-asset` |
| 1 | Computed paths, `for` around them, constants without a limit | Built and being tested on `local/pages-paths`, which stands on this branch |
| 3 | `window.set_title` goes | After the generators know `page` |
| 6 | The library without `layout` | Waits for `min_width: .hug` ([`language-3`](../board.md#language-3)) and for `pad` below 0 |
| 7 | `markdown.files<T>` | After step 1. `url` comes with [`library-4`](library-4.md). `feed` and `facts` wait, because only steps 2 and 8 use them |

## How it was tested

| What | Result |
| --- | --- |
| Tests of the module `markdown` and of the library's part of it | 33 and 4 pass |
| CommonMark, all 652 examples, with `tools/commonmark.py` | 573 the same, 79 differ on purpose, 0 wrong. The tool lists each with its reason |
| GitHub's additions | 16 of 23 the same, 7 differ on purpose |
| 95 nasty texts of up to several 100,000 characters | None stops the program, none is slow |
| Random texts against pandoc, 48,500 | 91 differ. Those that were looked at are pandoc's mistakes or decided on purpose |
| Tests of `Code` and the module `code` | 26 |
| 5,400 random or damaged programs in all 17 languages | The parts always give the text back |
| Contrast of all colors of `code` on three grounds, 288 looks | At least 5.04 to 1 |
| Tree-sitter's own tests, and all files of the library | 33 of 33, 661 sources |
| All tests on GitHub, as `Whole` runs them, before the last joins ([51777918204](https://github.com/jay3332/mosaic/actions/runs/51777918204)) | One new failure against the shared branch that this stood on ([51771277357](https://github.com/jay3332/mosaic/actions/runs/51771277357)): `questions_get_the_expected_answers` of the prover. The test looked for a function `typed` in the whole program, and the module `markdown` has one with that name. It looks only in its own file now |
| The same with the shared branch of 11:50 ([51781585317](https://github.com/jay3332/mosaic/actions/runs/51781585317)), against its own run ([51777532051](https://github.com/jay3332/mosaic/actions/runs/51777532051)) | Three new failures. `no_compiler_warns`: a mistake of the generator for C that a function of the module `markdown` brought to light, see *For others*. `every_example_runs`: `ports/fluid`, which fails by chance on all branches. *Programs, guide and skills*: two files weren't formatted. The first and the last are corrected |
| The same with the shared branch of 12:40 ([51790332876](https://github.com/jay3332/mosaic/actions/runs/51790332876)), against its own run ([51789000707](https://github.com/jay3332/mosaic/actions/runs/51789000707)) | Two new failures, both corrected. `certain_fixes_are_what_was_meant`: its list had an advice that no longer exists, because a member may now be called like a group of tokens. *Programs, guide and skills*: the site has a ground of indigo, on which the colors of code couldn't be read. `Base` moves them now until they can |
| The same with the shared branch of 14:00 ([51797977919](https://github.com/jay3332/mosaic/actions/runs/51797977919)), against its own run ([51796421911](https://github.com/jay3332/mosaic/actions/runs/51796421911)) | Two new failures, both corrected. `library`: two new tests of `Code` were too strict or had no ground to be read on. `blocks_of_the_library`: a mistake of the native runtime that a test of the router brought to light, see *For others*. What else fails there fails on the shared branch with the same messages. After the corrections, `mosaic_c` and `mosaic_rt` ran again ([51800769277](https://github.com/jay3332/mosaic/actions/runs/51800769277)): only `blocks_of_the_model` fails, as on the shared branch |

Each module had a second look by somebody who hadn't built it: 18 and 5 corrections, each with a test where one is possible.

## Questions

None that are open. These were answered on the board:

1. `Markdown(pictures: .own)` loads only the pictures that come with the program, and `.off` loads none. `.all` is the default. A picture that isn't loaded is a link with its label. The answer said `.none`, but `none` is a word of the language and can't be the name of a case, and the library already says `.off` elsewhere. Once there is a `site`, its pictures are the program's own, too: `is_own` in `std/ui/markdown_inline.mos` has to learn that with step 2.
2. The titles of notes stay English until the library is translated, 32 levels are enough, and the tables of 17 languages are all right.
3. A member can be called like a group of tokens. `code.keyword` is the token if the group has one with that name, and otherwise the member is meant, also for `code` alone.
4. The colors of the group `code` are checked like the `text` colors: 4.5 on every surface. It goes for those that `Base` has. What a theme adds to the group can be anything, such as a ground.
5. `Code` runs from left to right everywhere, with `text_direction: .left_to_right` of `texts`. On a page that runs from the right, its lines begin on the left of the block, and a long one is first seen from its beginning.

## For others

- **The cloud, for JavaScript and C**: `Component.page` in the intermediate form is a list of `(PageFact, Code)`. A generator needs only `PageFact::Title`: `setTitle` or `mos_window_set_title`, once for each turn in which the title changed, by the rule above. `crates/mosaic_interp/src/runtime/page.rs` has 131 lines and shows it. Until then both leave `page(…)` out, and the examples keep `window.set_title`. In `crates/mosaic_c/src/testing.rs` one line is mine, `page: Vec::new()`, so that it compiles.
- **`mosaic_scene`**: a link in a `Text` shows no ring when it has the focus, in native programs (`ring` in `crates/mosaic_scene/src/paint.rs`). In a browser it has an outline.
- **`mosaic_interp`**: a test with many `render`s gets slow: 500 small views take 9 s, 1,000 take 81 s.
- **`mosaic_interp`**: a `while` that goes on with `continue` forever couldn't be stopped, neither by the limit of steps nor by whoever runs the program: the way back counted no step. It does now, in `crates/mosaic_interp/src/compile.rs`, in a commit of its own, with a case in `endless_loops_can_be_stopped`. A loop that ends pays one tick for each `continue`.
- **`mosaic_interp`, its tests**: `tests/library.rs` ran all tests of a file in one runtime, though `run_test` needs a new one for each. Now each has its own, as in `mosaic test`.
- **`mosaic_check`, its tests**: files with translations were never found by `apply` in `tests/common/mod.rs`, so no fix in one could be tried. That made `nothing_makes_it_fail` stop at its round 469. It finds them now.
- **`mosaic_check`**: `Format and lint` fails on the shared branch, at two functions in `crates/mosaic_check/src/names.rs` that give `Result<Diagnostic, Diagnostic>` (`with_import` and `with_import_of_used`): the lint `result_large_err` finds the error too large. I left it.
- **`mosaic_prove`, its tests**: `tests/locale.rs` finds the functions that it asks about only in its own program, in a commit of its own.
- **`mosaic_c`**: a function that hands itself on, such as `all.map(shown)` inside of `shown`, gave C that no compiler takes, if somebody used it as a value before it was called: `use of undeclared identifier 'f_shown_value'`. The value was named in a body that stood before it. The function comes first now, in `crates/mosaic_c/src/file.rs`, in a commit of its own, with functions in `tests/std.mos` that do it alone and in a circle.
- **`mosaic_rt`**: when a test changed a service itself and then looked at a view, a native program still showed what was before. The interpreter follows such a change since 136c61c5f, and now native programs do it too, for the events of a view as well: `follow_test` in `crates/mosaic_rt/src/testing/mod.rs`, in a commit of its own. The last test in `crates/mosaic_interp/tests/library/services.mos` shows it everywhere.
- **`mosaic_syntax`**: when a list or map at the top level had lost its `[`, each of its lines got a message of its own, 109 in `examples/ports/glow/src/escapes.mos`. Only its first entry gets one now, in a commit of its own, with two cases in `tests/golden/mistakes.txt`. The test `one_sign_less` had found it in the long tables of `code` and `markdown`.
- **`mosaic_js`**: `stick_to_end` only knew the way down in browsers, while the scene goes to the end along each axis. A `Scroll` that goes sideways follows its end now, also from right to left: `stickToEnd` in `crates/mosaic_js/runtime/src/scroll.js`, in a commit of its own. The page `tests/from_the_right` shows it with two blocks of code.
- **Whoever adds a word to the language** adds it to `std/ui/code.mos`, too.

## Findings

- `docs/design/additions.md` says at the entry about `Code` that `Code("ls")` can stand in a `Text`. It can't, because its outermost view is a `Text`.
- `Span` has no `background`, so code in a sentence has no ground, as it has on GitHub.
- A component can't read the font around it.
