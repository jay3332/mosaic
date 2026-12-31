# Themes for more contrast only where something reads them

Status: working, for 0.2.0. The runs named below haven't ended yet
Updated: 2026-12-31 00:22 UTC
Paths: `crates/mosaic_ir/src/{lib,opt/constants}.rs`, `crates/mosaic_ir/tests/opt_around.rs`, one use in `crates/mosaic_c/src/views/app.rs`

By the ninth machine, from `local/batch-2` 73d03188d.

- **What was wrong:** a native program got all its themes twice as soon as it had the token `look.high_contrast`, and every program has it. With `Plain` alone, both sets were the same.
- **Now** the second set is made only if something reads the token: the code of the program, or the value of a token that is read, in a theme that can be in force. A theme also has values for tokens that only other themes declare, so what nobody reads doesn't count.
- **A program without an `app` keeps both sets**, since whoever shows its parts can ask for every theme.
- **`mosaic_ir::READ_BY_ITSELF`** is the one list of the seven tokens that runtimes read by themselves. `mosaic_c` uses it too. A runtime that reads another one by its name needs it in there, or that token keeps its usual value where people want more contrast.

## Measured

The C of `Text` and a `Box` that can be pressed, for Linux, both files together. No compiler ran: a script kept what `mosaic build` gave it.

| | Before (`batch-2` 8c3cb88ef) | After |
| --- | --- | --- |
| Without `theme`, so `Plain` | 24,235 bytes, 72 themes | not measured yet |
| `theme = Base` | 23,563 bytes, 48 themes | not measured yet |

## Runs

- *Try* `mosaic_ir mosaic_c`: waits
