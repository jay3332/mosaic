# What a program can ask the system for

Status: working
Updated: 2026-12-25 11:03 UTC
Paths: `crates/mosaic_shell`, `crates/mosaic_tui/src/app.rs` where it has an `Appearance`, and this report

The answer of the board to `local/desktops`, in its order: `accent` and `text_scale` in `Appearance`; the primary selection; `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Each on all systems, or with nothing to do where a system has none. Jay: yes, "if requested by the programmer of course".

## Done

`accent` and `text_scale` in `Appearance` are on all systems: Linux from here, the others from `system-look`. On Linux only tests inside of the library look at them so far.

## How it was tested
## Questions
## For others

## To go on

- **The condition**: Jay said yes "if requested by the programmer of course". So a program that uses none of this pays nothing (no code, connection, thread or wake-up), nobody is asked for a permission before the first notification, and accent and text size are told and change nothing by themselves.
- **In work**: tests of the accent and the text size against real desktops, and the primary selection on Wayland and X11.
- **Then**, in the order of the board: `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Nothing of them is begun.
- **A question that comes up**: point 7 under "What is still missing" in `docs/design/additions.md` lets `font.*` follow the user's text size by itself. That doesn't fit Jay's condition.
- **Testing elsewhere**: `gh api -X POST repos/jay3332/mosaic/actions/workflows/shell.yml/dispatches -f ref=local/desktops-2` runs the tests on Linux, macOS, Windows, iPhone, iPad and Android.
