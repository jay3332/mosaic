# `mosaic build`: every example on three systems

Status: working
Updated: 2026-12-25 10:22 UTC
Paths: `.github/workflows/build.yml`, `crates/mosaic_cli/tests/examples/`, `crates/mosaic_c/src/whole/mod.rs`, and those of [`build-3`](build-3.md), which is in it with the newest shared branch

## Done
- **A job on GitHub** builds every example for the web, for the system and for terminals, on Linux, macOS and Windows, and starts what came out. A page may make no mistake, a program with windows has to stay alive for four seconds, and one for terminals has to show something and end with Ctrl+C.
- The same here: `python3 crates/mosaic_cli/tests/examples/run.py`. It opens no windows without `--windows`.
- `known.txt` has what the generators can't do yet. When something in it works, the test says so and stays green.
- `system.platform()` is a constant in native programs, `terminal` in those for terminals, and what only others need isn't in them.

## How it was tested
On a Mac without windows: 59 fine, 33 built and not started, 13 known, 0 wrong, and 15 that aren't meant for their target.

## Questions
None.

## To go on
- What the job finds on the three systems. `mosaic run --target web`, `[publish]`, `.deb` and AppImage.

## For others
