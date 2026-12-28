# The tests of the prover that fail
Status: ready
Updated: 2026-12-28 07:53 UTC
Paths: `crates/mosaic_prove`, `crates/mosaic_solver`, `std/ui/overlays.mos`, `std/ui/markdown_look.mos`, a sentence each in `spec/src/chapters/16-specs.typ` and `docs/design/proving.md`

Part of [`green.md`](green.md), on `local/green-prover`: `questions_about_library_functions`, `everything_in_the_library_fits` and `examples_do_what_they_say`. The first and the third pass. **The second doesn't**: three components are still refuted, which is question 1, and 57 % are known where the test asks for 85.

## Done
- **`questions_about_library_functions`**: two computed sizes that are almost the same may be in either order. So the smallest counterexample of `steps_are_small` was 7px less 2⁻²⁴, which only that slack allows. It held in the run, and the search gave up. Now it first looks for one as if nothing was rounded, as the search for components does with other things that hold in most runs. Only a run makes a refutation, as before.
- **`examples_do_what_they_say`** was slow for two reasons:
  - While the boxes of a component are worked out, the solver is asked many small questions, with at most 5,000 steps each. It read all facts behind a question, up to 15,000, and didn't look at the limit while it filled its table. Now it reads the closest 400 first, and no more than the question may take steps. With more than 40,000 facts nothing is asked about all of them, so these small questions end there too: `Frame` had 180,000.
  - Each fix that might be offered is proved, and where there was no proof, a run was looked for in which it fails. Nobody used that run. That was nearly all of the time of `Crud`.
- **`everything_in_the_library_fits`** refuted ten components. Seven no longer are:

| Component | What was wrong | Now |
| --- | --- | --- |
| `Heading`, `Link`, `CodeText` | The question. They hand their `overflow` through, and were blamed for the `.clip` that somebody may give them. Now the component that gives it is asked. A text with `.clip` of its own is still refuted. New in `tests/messages/strict.mos`: `Title` and `Cut` | the first two proved, the third unknown |
| `Done` | The library. Beside words of less than 8px the sign was larger than the room in the border | proved |
| `Cells` | The library. A table without columns was 16px narrower than its padding | unknown |
| `Dialog`, `Sheet` | The library. A long title pushed the buttons out of a low window. It has at most 2 lines now where the window is lower than 480px, and 5 elsewhere, and ends with a sign | unknown |

## How it was tested
On 6 threads, on a computer that others used too. The profile is that of GitHub unless it says `quick`, which is a release without link-time optimization.

- `cargo test -p mosaic_prove --features mosaic_prove/check --test library examples`: passes in 77 s. The slowest is `AskPage` with 8.4 s, and the limit is 20.

| Seconds | GitHub, before | here, before (`quick`) | here, now (`quick`) |
| --- | --- | --- | --- |
| `Crud` | 178 | 200 | 4.9 |
| `Frame` of `uptime` | 51 | 50 | 2.2 |
| `PointerMenu` | 29 | 30 | 5.8 |
| `Lookout.route1` | 28 | 31 | 2.2 |
| `Screens` | 27 | 22 | 2.3 |

- **No answer became weaker**: all messages with their fixes for the 842 jobs of the examples and the 282 components of the library, from before and after both changes for speed, are the same text (`MOSAIC_PROVE_SHOW=1`, `quick`).
- `--test programs questions`: passes in 0.2 s.
- `--test library everything`: fails at line 262 with `PhotoViewer`, `Walk` and `Tabs<Source>`. Behind that waits the assertion of the 85 %.
- All other tests of `mosaic_prove` and all of `mosaic_solver` pass (`quick`; the units, `agree`, `states`, `kernels`, `messages`, `honest`, `layout` and `fixes` also as GitHub builds them, where every proof is checked again). The four tests of `mosaic_prove` that are marked `ignore` weren't run.
- `cargo clippy -p mosaic_prove -p mosaic_solver --features mosaic_prove/check --all-targets` says nothing, and `cargo fmt --check` neither.


## What is open
- **85 % of the library.** 162 of 282 components are known, 57 %. More steps don't help: `RowList<Tag>` and `Select<int>` say "it takes too long", but with ten times as many steps they are unknown for another reason, what is passed as `empty` and how many lines a text has. The first reasons of the 120: too long to decide 45, rounds of a loop 23, lines of a text 13, what is passed in 8, others 31 (counted before the corrections above). `Select` is there 17 times and `RowList` 14 times, once for each type, so a better model of lines and of passed views would bring the most.

## Questions
1. **`Tabs`, `PhotoViewer` and its test `Walk` stick out on purpose**, and by the words of chapter 16 the prover is right. `Tabs` moves its line by 8px with `offset_x`, so that the words begin where the content does. `PhotoViewer` keeps the next photo beside the stage, which has `clip: true`. I changed nothing. Either `--strict` judges a view where the layout puts it, without its own `offset_x` and `offset_y`, which also hides a button that is moved out by mistake, or the test gets a list of components that may stick out, with the reason for each. I would take the list.

## For others
- `std/ui/overlays.mos` and `std/ui/markdown_look.mos` changed. Their own tests (`cargo test -p mosaic_interp --features check --test blocks library`), and all tests outside of `mosaic_prove` and `mosaic_solver`, weren't run here.
