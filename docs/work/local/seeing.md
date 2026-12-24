# Seeing: `render`, `tree`, `try`, `run`
Status: working
Updated: 2026-12-24 23:29 UTC
Paths: as on the board: new folder `crates/mosaic_tools/src/stage/`, new commands in `crates/mosaic_cli/src/commands/`, and small commits where they are registered

## Done

Begun. The stage and its interface come first, with `tree` as its first user, because `agents` and the editors build on it. Then `render` and `try`, and `run` in a window and in the terminal. Speed is measured from the start: `tree` below 50 ms and `render` below 100 ms, from the start of the command.

## How it was tested
## Questions
## For others
