# Seeing, second part
Status: working
Updated: 2026-12-25 14:58 UTC
Paths: `docs/design/tools.md` (options), `crates/mosaic_preview`, `crates/mosaic_tools/src/{stage,run}`, and for icons `crates/mosaic_check/{build.rs,src/{icons,project,used}.rs}`

## Done
- `tools.md` has every option of `tree`, `render` and `try` as they are built. Each example in it was tried with the command.

- **Icons that a program can't mean aren't parsed** by `check`, `fix`, `test`, `tree`, `render`, `try` and `run`, nor by the same tools for agents. `crates/mosaic_check/src/icons.rs` says how: an icon stays if its name stands anywhere in the program or in the rest of the library, and a comment takes the place of the others, so every place stays as it is. If a message needs the names of all icons, as a suggestion for a wrong one does, the check starts again with all of them.
- `Project::parsed` still gives whole files. So editors, `mosaic icons`, `mosaic docs` and `mosaic build` have all icons as before, and nothing changed in `mosaic_tools`, `mosaic_lsp`, `mosaic_mcp` and `mosaic_play`.
- The plan had a table of places in the build script. Now that only lists the 156 icons whose names the library has itself, and the places are found line by line, which takes 3 million instructions.

### What it costs
Release builds, with others compiling at the same time (load 15 to 25 on 4 cores): the best of 30 runs, and instructions from `valgrind --tool=callgrind`. The build before is `85a613d03`, and the one after has the shared branch of 14:03 in it too.

| | Instructions, millions | Processor, ms | Memory, MB |
|---|---|---|---|
| Parsing `lucide.mos` alone | 31 | 4 | 7 |
| `tree examples/counter.mos` | 181 → 146 | 39 → 33 | 48 → 43 |
| `check examples/counter.mos` | 158 → 123 | 33 → 27 | 37 → 32 |
| `render examples/counter.mos` | 220 → 186 | 42 → 42 | 48 → 44 |
| `tree examples/mail` | 339 → 307 | 76 → 74 | 65 → 61 |
| `check` of a wrong icon | 165 → 206 | 34 → 39 | 36 → 38 |

A wrong icon costs more now, because its check starts again. The clock says nothing here: it differs by more than that from run to run. `mosaic.wasm` wasn't built again, so nobody has measured the playground.

### How it was tested
With the shared branch at `ab4539ea9`, on Linux only.

- New tests in `icons.rs`: every icon that is left has the same tree, with the same places, as in the whole file; the library and five examples give the same messages and the same code with some of the icons as with all; eight kinds of wrong names get the same help; two programs in one process have their own icons, also after a change.
- `golden` compares `check`, which has all icons, with `diagnose`, which has some, for every case. They agree everywhere.
- The command from before and the one after gave the same answers to 173 of 176 questions: `check`, `check --json` and `tree` for 40 examples and 17 programs with mistakes, most of them about icons, and `icons` and `docs`. The other three are `tree` of `apps/calendar`, `ports/drawing_board` and `ports/glow`. Only the places of problems differ there, because of `9bf6143c8` on the shared branch.
- With `MOSAIC_STD_TEXT=names`, as in the playground, the new tests pass too, except for the help that comes from the words for icons, which aren't in that library.
- `cargo test`, with the examples in the documentation: `mosaic_lsp` 107 passed, `mosaic_mcp` 64 passed, `mosaic_tools` 215 passed and 4 failed. Of `mosaic_check`, the 93 tests inside, those 10 examples and `examples`, `library`, `described`, `look` and `random_packages` pass, `golden` and `certain` fail. The other test files of `mosaic_check` weren't run.

**What fails is so on the shared branch too**:

| Test | Seen there |
|---|---|
| `golden`: one case each in `drawing`, `languages` and `types`, three in `habits` | run there, with the same output |
| `mosaic_tools`: `what_is_offered_is_proved`, `problems_are_told_where_they_are_written`, `what_is_shown`, `closed_layers_are_not_on_the_screen` | run there, the same four |
| `certain`: the fix "use `…` alone" is new | not run there; its cases have this fix, and its `certain.txt` doesn't |

## Questions
1. The board's answer to `seeing` speaks of previews and samples of tests, "which the checker knows since this morning". I don't find them: `mosaic_syntax` has no item for them on the shared branch at `6fc7bc77`, nor on `local/language-3` and `local/language-4`, and `language.md` and chapter 19 only say that properties without a value get a sample. Which form is meant, and on which branch is it? Until there is an answer I do the rest.

## To go on
In this order:
1. More than the first window of an app in `mosaic run`.
2. Previews and samples, when question 1 has an answer.

The tools of `mosaic mcp` are in `local/live`, so they are not done here.

## For others
**Whoever joins `local/race-editor-2`**: it makes the names and types of the library once for the process, with all icons, and changes the same lines of `project.rs`, `used.rs`, `collect.rs` and `finish.rs`. Both fit together if what is kept has every file of the library but the icons, and `declare` gets these with the files of the program: from `used_icons` where only the used code of the library is checked, and whole otherwise. A command that checks once then wins from this branch, and a server that checks again and again from that one. Nobody has tried it.
