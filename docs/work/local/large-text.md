# Room for large text in piano_roll, fluid and the previews, links far from the start of a text, and two things with one name in the docs

Status: ready
Updated: 2026-12-30 18:32 UTC
Paths: crates/mosaic_scene/src/scene.rs, crates/mosaic_scene/src/input/hit.rs, crates/mosaic_tools/src/docs, crates/mosaic_check/src/project.rs, crates/mosaic_lsp/src/completion, crates/mosaic_cli/src/complete.rs, examples/ports/piano_roll, examples/ports/fluid, site/previews, site/pages/reference.md

## Done

1. **What the sweep of `audit-overlap` left open has room at 320px and 200%.** In the usual size the pictures are the same to the last pixel.
   - `piano_roll`: the toolbar breaks into lines, the roll and the lane below it keep the height that their words need and scroll together, and the icon of a track goes away where its name and "CH 1" need the room.
   - `fluid`: the panel grows with the text, so "Transparent" stays in one piece.
   - Previews `avatar`, `box`, `command_palette`, `grid`, `number_field` and `rating`: what stood in a row goes to the next line when it has to.
   - `selection_bar`: its checkbox had 2.9 to 1 in the dark. The branches in `all-next` have repaired this in the theme for every row, so nothing of it is here.
2. **A link far from the start of its line had a box twice as far to the right.** `Scene::own_rect` gave the right and the lower edge of a `Span` as its width and height. With the start at 500px and a width of 50px, the box went from 500px to 1050px.
   - `mosaic audit` said for such links that nothing can be seen of them while they have the focus (2.4.11), which wasn't true.
   - Tab scrolled further than needed to show such a link, or to its start if the box was wider than what can be seen.
   - `click` in tests and in `mosaic try` looked for the link at the wrong place first.
   - Pages with elements never had this: the browser says where a link is, scrolls to it, and `click` in tests looks at each of its lines. Only pages that paint themselves use the same scene, and are repaired with it.
   - A link on two lines was looked for in the box around both, which can have nothing of it where the 25 points are. Now they are looked for in each line.
3. **`mosaic docs` tells two things with one name apart.** `File` is a type of `files` and one of `markdown`.
   - `mosaic docs File` shows both and says how to ask for one: `mosaic docs files.File` and `mosaic docs markdown.File`. That works for everything that a module or a package has, such as `time.Date`, also with `std.` in front.
   - In the JSON, each of them has `ask` with that question. Agents get the same answer, because they ask the same command.
   - The list of everything and the shell's completion have `markdown.File`, too.
   - The editor offers both, the second one with its import.
   - Of the names that were thought to be double, `Stop`, `Place`, `Command` and `Shape` have only one that a program can get. The others are in `core/cli_options.mos`, which only the library uses. So the site gets no more pairs than `File` and `float3`, and no address changes its meaning but `reference/File`, whose page says so.

## How it was tested

- The command of run 52775331437, on 5470d6b66: `mosaic docs` with the names above, `mosaic audit` on programs with links far from the start of their line, on the previews and on `piano_roll`, where nothing fails, and the site without the specification, for which `check.mjs` has no problems.
- With a command from before, which had all of `fluid` and `piano_roll` that is new: their tests, 57 and 298, and the audit of `fluid`, where nothing fails.
- `mosaic_cli` and `mosaic_tools`: run 52789086603, on 6831eb886. One test failed, `a_package_comes_before_the_library`, because it expected too much of its own page. It has been corrected since and hasn't run again.
- `mosaic_scene`, `mosaic_check` and `mosaic_lsp`: run 52788846033, on a39080473. All passed but `colors_are_those_of_the_checker` in `mosaic_lsp`, which is about `color.mark` and not from this branch.
- No expected text has changed in either run.
- In `local/all-next`, with this branch in it, all passed and no expected text changed: run 52804656702 for `mosaic_c`, `mosaic_rt` and `mosaic_lsp`, on 17b856c1d, and run 52807022924 for `mosaic_cli`, `mosaic_tools` and `mosaic_check`, on 996bf0406. So the corrected test and `File` in the editor are confirmed. `mosaic_scene` has passed only in the run of this branch above; its joint run wasn't over when this was written.

## For others

- `site/previews/src/view.mos`: "Not today" is 46px too wide for its card at 320px and 200%. `zoomable.mos`: 5px of "A1" are cut off there. Both are only advice.
