# `mosaic test`
Status: working
Updated: 2026-12-25 08:01 UTC
Paths: crates/mosaic_cli, crates/mosaic_tools/src/test, docs/design/tools.md

## Done
`mosaic test [path] [filter]` with `--watch` and `--json`, described in `tools.md` under *Testing*. Finished, but no run is green yet, because the shared state `d20460e6` isn't.

Beside it, in `mosaic_tools`: `Calendar`, `DetailLayout` and `ListBox` in `gallery.mos`, and two tests of `mosaic docs` that expected older words. These three failed on the shared branch.

## How it was tested
- By hand with the build of `c2f6281c`: all 40 programs in `examples`. 35 have tests, 1,948 in all, and every one passes. The slowest, `fluid`, takes about 6 s here.
- Run 51750557491 (`Try`, `mosaic_cli` and `mosaic_tools`, commit `e00d41b5`): 244 tests pass and 3 fail, `everything::every_example_runs`, `gallery::sizes` and `fix::tests::certain_fixes_do_no_harm_together`. The same three fail on the shared branch without this work, in run 51750425669.

## For others
What else is red in `CI` since `d20460e6` (run 51750557490), and isn't touched here:
- `mosaic_ir`: `json_is_read` and `deep_json_is_read` ("decoding gives a `Result`"), and clippy at `opt/eval.rs:315` (`from_json` takes `self`).
- The C runtime: `circles` gives another sum than expected with every compiler.
- The browser runtime: 3 of 8 in `moments.page.js`.
