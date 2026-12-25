# What a program can ask the system for

Status: working
Updated: 2026-12-25 04:44 UTC
Paths: `crates/mosaic_shell`, `crates/mosaic_tui/src/app.rs` where it has an `Appearance`, and this report

The answer of the board to `local/desktops`, in its order: `accent` and `text_scale` in `Appearance`; the primary selection; `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Each on all systems, or with nothing to do where a system has none. Jay: yes, "if requested by the programmer of course".

## Done

Nothing is finished. `accent` and `text_scale` are begun, on Linux only.

## How it was tested
## Questions
## For others

## To go on

- **The condition**: Jay said yes "if requested by the programmer of course". So a program that uses none of this pays nothing (no code, connection, thread or wake-up), nobody is asked for a permission before the first notification, and accent and text size are told and change nothing by themselves.
- **Half done**, compiles on Linux (`cargo check -p mosaic_shell -p mosaic_tui --all-targets`), and no test has run: `Appearance` in `crates/mosaic_shell/src/event.rs` has `accent: Option<[u8; 3]>` and `text_scale: f32`, and `src/unix/settings.rs`, `portal.rs`, `wayland/mod.rs` and `x11/mod.rs` begin to fill them. Windows (DWM, `TextScaleFactor`), macOS (`NSColor.controlAccentColor`), iOS (Dynamic Type) and Android (Material You, `fontScale`) don't have the two fields yet, so they don't compile. `crates/mosaic_tui/src/app.rs`, `examples/probe.rs` and the tests make an `Appearance`, too.
- **To look at**: GNOME's `text-scaling-factor` and KDE's fonts must not be counted twice when the scale of the display has the same enlargement already. GNOME has names of accents from 47 on, KDE has a color.
- **Then**, in the order of the board: the primary selection; `Notice::Sleep`, `Wake` and `Ending`; the clipboard with types; notifications with a number for each. Nothing of them is begun.
- **A question that comes up**: point 7 under "What is still missing" in `docs/design/additions.md` lets `font.*` follow the user's text size by itself. That doesn't fit Jay's condition.
- **Testing elsewhere**: `gh api -X POST repos/jay3332/mosaic/actions/workflows/shell.yml/dispatches -f ref=local/desktops-2` runs the tests on Linux, macOS, Windows, iPhone, iPad and Android.
