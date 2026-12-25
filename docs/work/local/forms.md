# Checking gesture, layout, draw and effect
Status: ready
Updated: 2026-12-25 01:38 UTC
Paths: this report, and in `crates/mosaic_check` modules of their own for these four, `tests/cases`, and what follows in `std/` and `examples/`

## Done
- **Gestures**: phases with their handlers, `go` with its rules, `claim`, parameters, events and `bind`, `use` at a view with handlers and conditions, unused members, unreachable phases. They are lowered as `CompKind::Gesture`, and the validator accepts them. The code is in `src/comps/gesture.rs`, `src/body/gesture.rs` and `src/body/view/gesture.rs`. One inside of `when` is an error that says why.
- **Layouts and drawings**: the functions `arrange`, `paint` and `pixel` with their parameters and results, corrections that write or reorder them, a warning about functions that nothing uses, and no effects in them or in what they call. The code is in `src/primitives.rs`.
- **Shaders and effects**: `pixel`, and `behind` with the intrinsic `layer.at`, which nothing else can have or keep. What a shader may use is decided by `mosaic_shader`; its reasons become `gpu.unsupported` at the right place. The code is in `src/shaders.rs`.
- **Painting is pure** (86): a function with a `Canvas` paints without `needs`. `(Canvas) -> void` isn't a type of actions anymore, so what becomes such a value must have no effects, and `paint`, constants and helpers may use it. The code is in `src/painters.rs`, the rule in `language.md` and in chapters 4, 6 and 11.
- **`layout.cyclic`** also sees a component that fills a `Row` or `Flow` while `self.width` decides how wide its content is. The code is in `src/comps/rules/floors.rs`. The calendar in `examples/apps` was wrong in this way and is corrected: its seven columns are equally wide now.
- The covers in `examples/apps/player` painted over the title below them, and are cut at their edge.

Not done: see the first question. An `effect` is checked completely, but no engine shows it yet.

## How it was tested
- `mosaic_check`: 102 tests pass, 1 fails: `one_file_is_like_all_files`. The cases are in `tests/cases/gestures.txt`, `drawing.txt`, `painters.txt` and `floors.txt`, some that pass and some that fail for each rule. Each correction is applied and checked again by the test. `clippy` is clean for `mosaic_check`, `mosaic_interp` and `mosaic_tools`.
- All 15 drawings and gestures in `std/` and `examples/`: no problem in their files, and each ran in the interpreter and was looked at in a picture. For the gestures, `Swipe` and `Trace` were moved with a pointer. No example has a `layout`, a shader or an `effect`, so these were tried with programs of my own. Of `player` and `sonner`, only the components could be shown, not the whole programs: `player` has the error that `Router` is unknown, and `sonner` uses themes as values. Both are other tasks.
- `mosaic_interp --features check`: 211 pass, 1 fails: `text` in `library`. Two are new: lines are drawn in `sketch.mos` and taken back, and a shader goes from its source to its picture.
- Before the very last change, which only adds an error in the checker: `mosaic_js` (without `random`, `runtime` and `measure`): 11 pass, `text` in `library` fails. `mosaic_c` (without `driver`, `externs` and `random`): 24 pass, `commands_are_asked_what_they_are` and `kernels_of_the_examples` fail. `mosaic_shader` (without graphics cards and browsers): all 16 pass. `mosaic_lsp`: 80 pass, `views_know_their_arguments` fails. `mosaic_tools`: 98 pass, `every_template_is_right` fails. `mosaic_fuzz` (without `programs`): 7 pass, three in `parts` fail. `mosaic_prove` (`library`, `programs`, `messages`, `layout`, `spec`): 6 pass, `there_is_an_answer_for_most_components` and `problems_are_told_in_these_words` fail.
- Every test named here as failing also fails on the shared branch without these changes, where I ran each of them.
- The specification compiles, and `check_grammar.py` and `diagnostics.py --check` find nothing.

## Questions
1. The program for the engines has no place for a shader. Now `CompKind::Draw` holds a `paint` made by the checker that calls `pixel` for each square of 1px, so that a `draw` with `pixel` runs everywhere, slowly. For an effect, this `paint` does nothing. I propose a kind of its own in `mosaic_ir` with the function `pixel` and whether it sees what is behind, which `mono` keeps. The generators can give that function to `mosaic_shader::Pixel`.
2. May functions that help an effect take `behind`, too? `mosaic_shader` could do it. Now only the parameter of `pixel` has the type.
3. The specification doesn't know `pixel`: chapter 11 and `layout.function` name only `paint`, and `gpu.unsupported` has no rule. `language.md` says "a `draw` needs `paint`". May I write that?
4. For chapter 11, *Container size*, I propose: "If a view that fills shares a line of a `Row` or `Flow`, it is at least as wide as its content. So `self.width` may not decide the least width of the content there, unless the root view has a `min_width`."

## For others
- `src/comps/primitive.rs`, which the board says to delete, is on no branch that I can fetch. `src/primitives.rs` has both things that were to be kept from it, so it can take its place.
- `mosaic_check` depends on `mosaic_shader` now, and the tests of `mosaic_shader` on `mosaic_check`.
- `mosaic_interp`: its test that every intrinsic is there names `layer.at` as an exception, because nothing can call it before question 1 is answered. `KNOWN` in its tests of components has a new entry: a drawing that is made by hand can't be reached with the keyboard.
- `mosaic_tools`: the index of the library leaves out what `export extend` adds to a type that isn't exported. Otherwise `mosaic docs Layer` showed the wrong one.
- `spec/src/generated/codes.typ` is made again.
