# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 08:11 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- **Round 5** runs on `359c9714` of `local/join`, which is the shared branch `d20460e6` with what is below. GitHub runs `Whole` on the same commit.
- `CI` is green on `d20460e6` and on the join, on all three systems.

## What fails

On the shared branch `d20460e6`, from `Whole` 51750425669 on GitHub and from round 4 here, where each failure ran a second time alone.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Native** `blocks::*`, `apps` | `mosaic_rt/src/testing/views.rs` doesn't compile with the feature `test`: `find`, `find_all` and `drag` take one argument more, and `pass` is missing | `d20460e6` | the interpreter's tests and `mosaic_rt` | in work here |
| **Native** `small_programs`, `random_tasks`, `a_block_of_c`, `functions_in_{c,rust,javascript}_…` | "this function needs a component" for a function outside of one (`tasks.mos` 30:274) | `d20460e6` | `mosaic_c`: the views in work |  |
| **Native** `functions_of_the_library`, `no_compiler_warns` | "`image.values` needs a component" at 11:15326, "`layer.at` needs a component" in `glass` | `6cf404e4` | `mosaic_c`: the views in work |  |
| **Native** `no_compiler_warns`, beside it | gcc on `std_2`: strict aliasing in `mosaic/list.h:42`, missing braces, an index of -2147483648 | `6cf404e4` | `mosaic_c` |  |
| **Native** `a_component_can_ask_for_the_locale_of_the_system` | `NothingToShow` | `d20460e6` | `mosaic_c` |  |
| **Native** `examples` | `checkout`: `cents` needs a value; the pictures of `glass` differ in 48,346 pixels; and more | `d20460e6` | `mosaic_c` |  |
| **Native** `library` | `pages.mos` of the tests says `to:` for a link, which is `href:` now | `d20460e6` | `mosaic_c` | in work here |
| **Web** 16 cases of `library` | `other_cases` in `std/core/regex.mos` finds other letters than the interpreter: the newer Node of GitHub knows a newer Unicode. Passes with Node 22.24 here | `6cf404e4` | `mosaic_js` | in work here |
| **Web** `survives_reading_and_writing` | there is no `target/mosaic_abi/addresses.txt`, which only the tests of `mosaic_abi` write | `6cf404e4` | `mosaic_js` | in work here |
| **Web** `foreign`: `a_library` | `draw` has effects now and is called in functions with `=` | `6cf404e4` | `mosaic_js` | **corrected in the join** |
| **Checker** `golden`, `certain_fixes_are_what_was_meant` | `min` and `max` with three values are taken by their new form with a list, `href` and colors changed, and the stored texts are older | `d20460e6` | `mosaic_check` | in work here |
| **Checker** `every_name_is_there_once` | `LinearGradient` is there twice among the suggested values | `d20460e6` | `mosaic_check` | in work here |
| **Tools** `certain_fixes_do_no_harm_together` | `Link(href: "/x")` misses its text after the fixes | `d20460e6` | `mosaic_tools` | in work here |
| **Tools** `docs::tests::*` (3) | `docs` and the comments of `std` say other things than the tests | `6cf404e4` | `agents-2` | **corrected in the join** |
| **Editor server** `lines_go_on_with_the_right_word` | after `struct A { b: int` it offers `computed` before `const` | `d20460e6` | `mosaic_lsp` | in work here |
| **Editor server** `http::*` (6), `tools::*` (2) | one test opens 100 connections at the server of the others, which takes 64, so they get 503 | `6cf404e4` | `agents-2` | **corrected in the join** |
| **Random programs** `codes_are_covered` | no programs for ten codes of `language.*` | `6cf404e4` | `words` | **corrected in the join** |
| **Previews** `types_of_the_library`, `files`, `packages`, `accepted` | new names in the library; `func maker() -> () -> void`; a field `with` | `6cf404e4` | `bind` | its branch has corrections, and is taken when it is ready |
| **Prover** `everything_in_the_library_fits` | takes more than 7 GB here, and is stopped on GitHub | `cbee0959` | `mosaic_prove` | to be looked at |
| **Prover** `what_is_proved_holds_in_random_runs` | the test doesn't know `int.padded` | `d20460e6` | `core-2` and `mosaic_prove` | in work here |
| **Prover** `steps_are_taken_in_the_language_of_the_example` | no way to the state in which `Unwiderruflich?` is too wide is found | `6cf404e4` | `mosaic_prove` | to be looked at |
| **Interpreter** `moments` | `moments.mos:69`: `is .let_go(speed)` binds nothing, by a newer rule | `6cf404e4` | `moments` | in work here |
| **Interpreter** `looks::rings` | `Link(…, to:)` is `href:` now | `d20460e6` | `mosaic_interp` | in work here |
| **Command** `gallery::sizes`, `everything::every_example_runs` | a line of the gallery in other sizes, and examples that don't give the terminal back as it was | `6cf404e4` | `mosaic_tui` | to be looked at |
| **Command** `gallery::choices` | the ring of a slider's thumb is drawn over the label above it | `6cf404e4` | `mosaic_tui`: `draw/focus.rs` | to be looked at |
| **Terminal** `looks::other_colors` | colors of a light terminal with 256 colors | `6cf404e4`, passes on `d20460e6` | `mosaic_tui` |  |
| **Shell** all 53 tests with a window | `mosaic_syntax` had an example with the name `probe` as well, so Cargo wrote both to one file. GitHub builds the shell alone and doesn't see it | `d47f4e7a` | "Save unfinished work" | **corrected in the join** |
| **Windows and input**, macOS: `animation_follows_the_display` | too few frames | `6cf404e4` | `mosaic_shell`, or a busy machine | to be looked at |

## `local/join`

The shared branch `d20460e6`, and on top of it:

| Branch | What it changes | What I had to decide |
| --- | --- | --- |
| `agents-2`, `f6789bb` | Better answers of `mosaic docs`, the tools `tree` and `render` for agents, an address with a secret word for `mcp --http`, corrections in nine chapters of the guide, shorter skills, and a comment for every value of an enum and every property in `std` | [Its report](agents-2.md) has the mistakes that it found elsewhere |

Corrections of its own, each a commit:

- The example `probe` in `mosaic_syntax` is gone. It said itself that it isn't for the repository.
- An icon that has the focus gets no ring after a click in browsers that draw one on their own.
- Programs for ten codes of `language.*` in the fuzzer, and a test for JavaScript that says `needs { }`.

The cloud and I corrected the same thing in `mosaic_js/src/css` within half an hour: a view in an `if` is there once at most. I took the cloud's, which is more complete.

## Questions

1. Should a theme with `look { dark = false }` be checked for contrast in a dark form? `themes/app.rs` in the checker always adds one, so a program that is always light gets `theme.contrast` for colors that nobody sees.
2. `clock.sleep(0ms)` in a test: `hunt` lets it go on after the next frame, `same-release` waits until the clock is advanced. The join does the second, because chapter 19 says so.

## For others

- `messages-4`: `assert x` in a test gets no hint to `expect`. `[for i in xs { … }]` doesn't mention `map`. `assert; twice(2.0) == 4` is `syntax.same_line`.
- Whoever has an example or a program in more than one crate: give it a name that no other crate has. Six names are there twice (`bench`, `build`, `pack`, `speed`, `web`), and a test that starts one can get the other.
- `TODO` lines for the accent color and the size of texts are left in `mosaic_shell` for Windows, macOS, iOS and Android (`system-look`).

## To go on

Correct what is marked with "in work here", then look at the four of `mosaic_prove` and `mosaic_tui`. Take in `bind`, `messages-4`, `library-2`, `playground` and `hunt` when they are ready. Then `stacks`.
