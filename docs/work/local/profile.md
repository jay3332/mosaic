# What a program costs, and where

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_interp/src/runtime/spent.rs, crates/mosaic_tools/src/profile, crates/mosaic_cli/src/commands/profile.rs, docs/guide/19-shipping.md

By the ninth machine: row 13 of [reach.md, section 7](../../design/reach.md#7-what-a-first-release-needs).

## Done

- `mosaic profile App 'click button "Add"'`: for the start and each action the time, the steps of the code by line, the functions with all that they call, and what ran again in views and gave the same as before. `--json` has the same, `--all` everything.
- A step is a call or one more round of a loop. The interpreter has taken a tick for each of them all along, so nothing is slower without the command. Steps of the library count for the line that called it.
- The guide named `mosaic bench`, which doesn't exist.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

- By hand on Linux, with the command of Tool 52386407382: `examples/todo.mos` with typing and Enter. It shows the start and each action.

## Questions

## For others
