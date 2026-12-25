# Agents see and use a program that is running
Status: working
Updated: 2026-12-25 07:17 UTC
Paths: `crates/mosaic_live` (new), and for what connects to it `crates/mosaic_tools/src/stage`, `crates/mosaic_preview`, `crates/mosaic_cli`. `crates/mosaic_rt`, `mosaic_c` and `mosaic_js` only after asking

## Done
- Took in `local/seeing` (`4bb015a3`), because `try`, `render` and the newer `run` are there. Three conflicts: `mosaic_interp/src/value.rs` keeps both sides, `mosaic_preview/src/source.rs` and `world.rs` are those of `seeing`, whose stage has what the shared branch had added there.
- The tests of `mosaic_tui` find their examples again with Cargo 1.101, which puts tests into another folder.

## How it was tested
After taking both in, before anything of `mosaic_live` was written: `cargo test` of `mosaic_tools`, `mosaic_cli`, `mosaic_preview`, `mosaic_tui`, `mosaic_mcp`.

| What fails | Why |
| --- | --- |
| `mosaic_cli`, `--test terminal`: all of `running`, `gallery`, and `everything::every_example_runs` | They are the shared branch's tests for its own `mosaic run --target terminal`. `seeing` has replaced that by the one of `mosaic_preview`, whose tests are in `runs.rs`. What they check has to be true for the new one too, as far as it is meant to be |
| `mosaic_cli`, `find::documentation_with_and_without_a_package`; `mosaic_tools`, three of `docs::tests`; `mosaic_mcp`, `tools::problems_are_short`, `tools::fixes_and_checks_again` | Texts of the documentation. The three failed on the shared branch as well |
| `mosaic_mcp`, five of `http`: the answer is 503 instead of 403 or 400 | Not known. Perhaps too many connections at once, because the tests share one server |
| `mosaic_tui`, `looks::other_colors` | Failed on the shared branch as well |

## Questions
None yet.

## For others
- With Cargo 1.101, test programs are in `target/debug/build/<crate>/<hash>/out` and no longer in `target/debug/deps`. `mosaic_shell` and `mosaic_rt` know that already, `mosaic_tui` does now.
