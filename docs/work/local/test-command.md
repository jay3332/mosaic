# `mosaic test`
Status: ready
Updated: 2026-12-25 08:57 UTC
Paths: crates/mosaic_cli, crates/mosaic_tools/src/test, docs/design/tools.md

## Done
`mosaic test [path] [filter]` with `--watch` and `--json`, described in `tools.md` under *Testing*, in chapters 14 and 19 of the guide, and in the skill.

Small corrections of the shared state, because `CI` was red without them:
- The rule for rings in the three examples of the web's runtime, and one remark of clippy in `mosaic_solver/src/near.rs`.
- Gestures of components count as used (`mosaic_check/src/body/view/gesture.rs`), and `WORDS` in `mosaic_tools/src/docs/words.rs` is sorted. Both are taken from `local/library-3`, word for word.

## How it was tested
- `CI` 51757387057 passed for `5e9abc68`, which contains the shared branch of `8d041192`.
- By hand with the build of `c2f6281c`: all 40 programs in `examples`. 35 have tests, 1,948 in all, and every one passes. The slowest, `fluid`, takes about 6 s here.
- `CI` doesn't test `mosaic_cli` and `mosaic_tools`, so `Try` 51757385173 did, for the same commit. The tests of `mosaic test` pass. Five others fail:

| Test | Why |
|---|---|
| `every_example_runs`, `gallery::sizes` | red on the shared branch since `6cf404e4`, see `whole.md`: `mosaic_tui` |
| `examples_of_the_language_are_right`, `the_gallery_is_right` | the warning in `std/ui/overlays.mos:97`. `messages-4` and `library-3` correct it in different ways, so I left it |
| `certain_fixes_do_no_harm_together` | red on the shared branch since `d20460e6`, and in work, says `whole.md` |

## For others
`prove-command` contains this branch, so take this one first.
