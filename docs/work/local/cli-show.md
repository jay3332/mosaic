# Views below the prompt: `cli.show`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/cli.mos, crates/mosaic_preview/src/{line,prompt}.rs, crates/mosaic_rt/src/front/{line,prompt,terminal}.rs, crates/mosaic_tui, crates/mosaic_c/src/whole/library.rs, tools/libraries.py

## Done

- `await cli.show<T>(answer => View(…))` shows a view between two lines of a program for the command line, as `reach.md` section 2 describes. Specification, guide and `examples/command_line/pick.mos` (picks a line, as `fzf`) are there.
- An app with `run` that uses it has a second window, `CliView`. Tests render it.
- Compiled programs that use it are linked with a library of their own, `libmosaic_rt_asks.a`. Others stay as small as they were.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

## Questions

- The type of the answer has to be `Codable`. Is that fine?
- With the output in a pipe, the view is drawn where complaints go. What the program writes meanwhile comes after the view. Ctrl+C ends the program with 130.

## For others

- An installation needs `libmosaic_rt_asks.a`, which `tools/libraries.py` makes.
- A program that reads its input from the terminal in another task while it shows something shares the keys with that task.
