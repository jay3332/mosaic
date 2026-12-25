# Themes that lie on each other, the first steps
Status: working
Updated: 2026-12-25 12:20 UTC
Paths: this report; for step 0 `std/ui/theme.mos` and `std/core/style.mos`; for steps 1, 2a and 2d a new file `crates/mosaic_ir/src/stacks.rs`, and where `mosaic_interp`, `mosaic_check` and `mosaic_prove` ask what a token is in a theme

On [the third machine](machine-3.md), because nobody had begun it. Steps 0, 1, 2a and 2d of [`themes.md`](../../design/themes.md#16-in-which-order).

## Done

**Step 0, the library alone:**

- **`Color.readable_on(behind, least: 4.5)`** in `std/core/style.mos`, in Mosaic, as part 7 of the design has it.
- **The family of the accent follows `color.accent`**: `text_accent`, `accent_soft`, `on_accent_soft`, `focus` and `data_1`. A theme that says only `accent = #0a5f7a` has links and rings in that color.
- **`accent_strong` and `danger_strong` go away from the words on them**, so the words keep their color under the pointer.
- **`focus` on each surface is a pair** with 3 to 1, as `line_strong` is. Chapter 10 and `language.md` say so.
- **The numbers in `look` have ranges**: `Hue`, `Strength` and `Density`, see question 1.
- **What has moved**, measured for 360 hues, light and dark, with a `vividness` of 0 to 1.4: links, soft grounds and `data_1` by at most 5 of 255 for each channel, the ring by 3. With a `vividness` of 0.1, where all of it is nearly gray, by 7. `accent_strong` is lighter and not darker in the dark below a `vividness` of 0.4, as the design says. At the hue 146 in the dark, the words on a button changed from black to white under the pointer; now they don't. `data_2` to `data_6` are the same.

**Step 1, the pass** `mosaic_ir::stacks`, with the meaning of today: a pile is one whole theme, light or dark.

- **`Stacks`** says what the design has: `window`, `on`, `layer`, `value`, `table` and `name`, and `top` and `form` for backends that still have numbers of themes. `template` is missing, because the checker writes templates into the program, so the IR has none.
- **`Places`** says which piles can be around each component and each view. It follows calls, slots, routes, functions and lambdas that give views, and components that contain themselves. A theme that isn't known counts as every theme that the program names.
- **What the comparison with running programs found**: the pages of routes had only the themes of the window. They have those that are around `Router()`.

**Step 2a, the interpreter asks the pass.** `runtime/theme.rs` has piles in place of a theme and a word about dark.

- **All examples and the site run beside `Places`**, light and dark, with 24 keys each. No component ever has a theme around it that the pass doesn't know. `mosaic_interp/tests/themes.rs`, 31 seconds.
- **One thing has changed**: a program without an `app` has `BaseDark` in a dark window, as the checker, JavaScript and C have it, and no longer `Base` with `look.dark = true`. The values are the same.

**Step 2d, the checker and the prover ask the pass**, for the tables of themes, for the comparison of colors, and for what a token can be in a window and in a part.

- **The editor server** works out colors by itself, to show them beside the tokens. It knows `readable_on` now, and a test compares all its colors in four themes with those of the checker.
- **The prover knows one case more**: if an app has the same theme for light and dark, a dark window has its dark form. It only looked at the light one.

## How it was tested

Linux with x86-64, 4 cores, while other tests ran.

- `cargo test -p mosaic_check --test themes`: 4 pass. `every_accent_can_be_read` is new: 4,096 accents from all over the cube, light and dark. All pairs have enough contrast, and the words on `accent` and `accent_strong` are always the same color. It takes 9 seconds.
- `cargo test -p mosaic_check --test stacks`: 9 pass. All are new.
- `cargo test -p mosaic_interp --features check --test themes`: 4 pass. All are new. One of them compares an app with one theme for light and dark before and after the optimizer.

From 11:28 to 12:22 on a common state of the shared branch of 11:25 (`6cefacd06`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except `every_name_is_there_once`, `certain_fixes_are_what_was_meant` and seven cases of `golden` |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_prove` | All pass except `problems_are_told_in_these_words`, whose 298 lines are the same as on the shared branch |
| `cargo test -p mosaic_ir -p mosaic_syntax` | All pass |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself`, `one_check_is_enough_for_many` and `what_nobody_gives_is_made_up` |
| `cargo test -p mosaic_lsp` | All pass except `a_refused_name_says_where_it_is_taken` |
| `cargo test -p mosaic_cli` | All pass except `the_table_is_complete`, `thousands_of_fixes`, `commands_that_are_not_there_say_what_is` and `gallery::choices`. `every_example_runs` passes |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | For `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli`: only the closure in `mosaic_tools/src/bind.rs:121`, which another branch has corrected |

The same tests fail on the shared branch alone, in its own `Whole` of 11:25. `local/join` has corrected the first two of `mosaic_check` and `gallery::choices`.

`cargo test -p mosaic_js`, with a browser, on this branch: `library` passes. Seven tests fail: `results_are_taken_apart`, `a_ring_can_be_clear_in_one_theme_only`, the two of `seams` and `first_screens`, `scenarios` and `shows_the_same`. The first two and `first_screens` fail in `Whole` too. The others skip themselves there, because it has no browser, so I ran them here with the library, the checker and the interpreter of the shared branch: they fail in the same way.

## Questions

1. **Is `Strength` from 0 to 4, also for `vividness`?** The design has 0 to 1 for `vividness`, as the type `Share`, and 0 to 3 for the others. But four programs in `examples/apps` have a `vividness` of 1.1 to 1.4, `skills/mosaic-design` recommends 1.2 and 1.3, and the site has a `tint` of 4. They would no longer compile. All pairs can be read up to 4 as well, so I took that, and left out `Share`, which nothing uses then.

## For others

- **Outside of the paths of this task**: `std/ui/theme.mos` and `std/core/style.mos`, one commit. `mosaic_interp/src/tools/session.rs` has `Session::piles`, for the test. `mosaic_interp/tests/library/numbers.mos` has a test of `readable_on`.
- **`Theme.dark` and `Theme.light` can't be used in programs.** `extend Theme` in `std/core/style.mos` has no `export`, so `.dark` works for a theme that is a constant, where the checker makes the form, and gives `type.unknown_member` for all others. Only the interpreter has the two intrinsics; JavaScript and C don't. I left it so, because step 3 gives them another meaning.
- **`use_theme` in `mosaic_tools/src/stage/script.rs`** gives a program without an app one, because only then the dark form counted. In the interpreter it counts without one now, so this may be shorter. I haven't tried it.
- **2b and 2c** can begin: `mosaic_js` has its own rule for which theme a window has, in `code/view/facts.rs` and `css/theme.rs`, and `mosaic_c` in `views/app.rs` (`used_themes`) and `whole/mod.rs`.

## To go on

Steps 0, 1, 2a and 2d are finished, and nothing is half done. 2b and 2c belong to those who write `mosaic_js`, `mosaic_scene`, `mosaic_rt` and `mosaic_c`. Step 3 begins when the cloud says so.
