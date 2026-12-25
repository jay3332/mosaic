# All of Mosaic, tested again and again
Status: ready
Updated: 2026-12-25 11:50 UTC
Paths: as on the board: this report, `ci/whole.py`, small corrections everywhere, and the branch `local/join`

`ready` means what is in the join. The task itself goes on.

## Now

- The join is the shared branch `6cefacd0` of 11:25 with what is below. GitHub tests both.
- **In work here at this moment**, so that nobody does it twice: `mosaic_fuzz` (`old_mistakes_stay_away`, `every_mistake_of_the_tables_is_found`), and of `mosaic_js` the tests `a_ring_can_be_clear_in_one_theme_only`, `first_screens`, `scenarios`, `shows_the_same` and `rules_between_the_parts`.
- At 11:00 the cloud and I corrected the same four suggestions in the checker (`p?.count ?? 0`, lanes in conditions). I took the cloud's. The list above is there so that this doesn't happen again: please write into it, or into your own report, what of the table you have begun.

## What fails

On the shared branch `dcc1c2a2`, from `Whole` 51771277357 and `CI` 51771277450 on GitHub, and what is left of it at `6cefacd0`, run here a second time, alone.

| Where | What it says | Since | Whose part | State |
| --- | --- | --- | --- | --- |
| **Checker** `golden`, `certain`, `examples`, `the_guide`; **Interpreter** `examples` ×2; **Tools** `stage::*` ×2; **Prover** `checkout` ×5, `library`; **Site** | `export.private_type`: three examples, one of the previews, four chapters of the guide and tests use a type that isn't exported | `dcc1c2a2` | nobody's: the check came last | **corrected**, in `6cefacd0` |
| **Command** `gallery::choices` | An older form of the test came back in a join: `◉  Medium`, and the terminal draws `● Medium` | `dcc1c2a2` | the cloud | **corrected in the join** |
| **Command** `every_example_runs` | `fluid` has a frame that takes more than ten seconds in a very long window | `9283710f` | `mosaic_tui` | **corrected in the join** (from `hunt`, `8d16ae58`) |
| **Random programs** `old_mistakes_stay_away`, `every_mistake_of_the_tables_is_found` | a wrong value in an `app` or a `template` is `app.setting` and `template.property` now, and the tables say `type.mismatch` | `dcc1c2a2` | `mosaic_fuzz` | in work here |
| **Web** `css`: `a_ring_can_be_clear_in_one_theme_only` | the style sheet leaves out `--ring:inherit` in the dark theme | `dcc1c2a2` | `mosaic_js` | in work here |
| **Web** `first_screens`, **Native** `library` | `pages.mos` of the tests says `to:` for a link, which is `href:` | `d20460e6` | `mosaic_js`, `mosaic_c` | in work here |
| **Web** `seams`: `rules_between_the_parts` | the part `sizes` waits 30 seconds for something that doesn't come. Only seen here, in a browser | `dcc1c2a2` | `mosaic_js` | in work here |
| **Web** `scenarios`, `shows_the_same` | `a_root_that_is_replaced.mos` is `layout.cyclic`; `files`, `dashboard` and `stack` look another way than in the interpreter. Only seen here, in a browser | `9283710f` | `mosaic_js` | in work here, with what `review-2` (`65887739`) and `texts` (`85c30664`) have |
| **CI**, runtime in the browser, `springs` | "no speed was kept: 0.018", and it passes in most runs | `519cf486` | `mosaic_js`: `motion.page.js` | to be looked at |
| **CI**, `mosaic_compute`: `functions_do_the_same_as_in_the_interpreter`, `painting_goes_on` | negated comparisons with Mesa 26.2.4 | GitHub's new computers | `negations` | on the board |
| **CI**, `mosaic_rt`: `core`, `order` | a line of the order of removing comes from somewhere else | `519cf486` | `mosaic_rt` | to be looked at |
| **CI**, clippy | `names.rs` 219 and 250: the `Err` is very large | `30cc87c4` | `mosaic_check` | to be looked at |
| **Native** `a_component_can_ask_for_the_locale_of_the_system` | `NothingToShow` | `d20460e6` | `mosaic_c` | corrected on `texts` (`a395936c`) |
| **Native** `golden`: `small_programs` | `views.c`: `Font` has a field `ligatures` now | `dcc1c2a2` | `mosaic_c` | `MOSAIC_BLESS=1` |
| **Native** `blocks::*` | `a_root_that_is_replaced` as above; `needs` before the type of the result in `blocks.mos` and `storing`; a `Button` of 20px in `lazy.mos` and `seams.mos`; no module `private_members` for `private_user` | `dcc1c2a2` | `mosaic_c`, its programs | to be looked at |
| **Native** `no_compiler_warns`, `functions_of_the_library` | "`layer.at` needs a component", and gcc on `std_2` | `6cf404e4` | `mosaic_c` | `effects-3` is joined since: to be looked at |
| **Native** `apps`, `examples` | several tests wrote the runtime into the same file | `9283710f` | `mosaic_c` | corrected by the cloud with a lock |
| **Prover** `steps_are_taken_in_the_language_of_the_example` | the solver took a window of 399.984px, and its next tries differed by 4e-16px | `6cf404e4` | `mosaic_prove` | **corrected in the join** and in the shared branch |
| **Prover** `problems_are_told_in_these_words` | four texts of `tests/messages` were never in the repository | `9283710f` | `mosaic_prove` | `background-2` has them |
| **Prover** `everything_in_the_library_fits`, `examples_do_what_they_say` | Components that stick out of a narrow window. It takes 15 GB here, and `whole.yml` has a job of its own for it | `cbee0959` | `library-4`, with `fits.patch` | on the board |
| **Web** 16 cases of `library` | `other_cases` in `std/core/regex.mos`: the newer Node of GitHub knows a newer Unicode | `6cf404e4` | `mosaic_js` | to be looked at |

**Examples on the web**: of 40, 33 are made for it. 32 of these build, and 31 show their page without an error, in Chromium. What is left:

| Example | What happens | Whose part |
| --- | --- | --- |
| `uptime` | "a condition that no selector can say": something about views that are there several times, of which all have something in them. `:has` can't be in itself. `mosaic` in its release form leaves the rule out and builds | `mosaic_js/src/css` |
| `puzzles` | shows nothing: "Cannot read properties of undefined (reading 'U')". With `--develop` it is fine, so what makes programs small goes too far | `mosaic_js` or `mosaic_ir/src/opt` |
| `glow` | builds in 60 to 70 seconds, all others in less than ten | `mosaic_js/src/css` |
| `checkout`, `invite_row`, `kernels` | have a component whose properties nobody gives, or none. That is right | nobody |

## `local/join`

Everything that was in it until 10:54 is in the shared branch: `phone`, `messages-4`, `build`, `build-2`, `bind`, `language-3` and `effects-2`. On top of `6cefacd0`:

- The web says more conditions about what is inside of a view: "not a view without something in it" is two selectors, and no `:has` has to be in another one. `syncups` and `drawing_board` build again with it.
- `gallery::choices` as above, and the smoke of `fluid` from `hunt`.

What I decided when I joined: in the case files of the checker the newer code says what is stored, and I read each difference. Corrections that several branches had made (the runtime library that several tests build at once: four times; Ctrl+Z: twice) are there once, in the form of the cloud if there is one. `85c30664` of `texts` needs `mosaic_js/tests/from_the_right`, which is only on its branch, and stays there.

## Answered

`look { dark = false }` is checked in its one form only: to be done here, in `themes/app.rs`. `with`, `locale` and `text_scale` go out of the description of `tree`: also here.

## For others

- Whoever has an example or a program in more than one crate: give it a name that no other crate has. Six names are there twice (`bench`, `build`, `pack`, `speed`, `web`), and a test that starts one can get the other.
- `TODO` lines for the accent color and the size of texts are left in `mosaic_shell` for Windows, macOS, iOS and Android (`system-look`).

## To go on

The list under "Now", then what is "to be looked at" from the top. A round of `ci/whole.py` starts on the newest join. After that `themes/app.rs`, the description of `tree`, and the version of `phone` in Mosaic (`site/src`).
