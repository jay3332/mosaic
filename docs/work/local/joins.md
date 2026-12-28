# Everything that waited to be joined

Status: working
Updated: 2026-12-28 07:16 UTC
Paths: wherever these branches changed something

The table in [mac-stopped.md](mac-stopped.md), from the top. `local/joins` has all but the last, on top of `local/red`. `local/joins-syntax` has the last one too, and is the one to join.

## Done

| Branch | What had to be decided |
| --- | --- |
| `attack-9-10-fixes-2`, `attack-12-13-fixes-2`, `constants-4` | Nothing |
| `attack-2-3-check`, `attack-7-8-fixes-5` | One function for the closing brace, `closing` |
| `attack-fix-2` | `chunked` stops with the sentence of `constants-4`, whose test is the larger one. The braces behind a `$` are written by `finish.rs` for all fixes, so its own function for that is gone |
| `multiply-add` | `MOS_INTERFACE` 19. A `multiply_add` or `atan2` that a program adds itself isn't taken for the one of the library |
| `background-3` | Still 19. Storage is noticed before works arrive |
| `moments-2` | `MOS_INTERFACE` 20, and `loop`, `stagger` and `shared_at` come after `rows` and `direction`. A transition in CSS names each property, with the motion of its part. `animate` in a `when` can be `Motions` too |
| `attack-fix-syntax` | Commas and `lines` in the grammar for tree-sitter, whose files are made anew |

**A workflow for the grammar**, `.github/workflows/grammar.yml`: makes `src/parser.c`, runs its tests, which nothing did before, and says whether the files here are those of the grammar. Without Node, take them from the artifact `grammar`.

Not joined: `attack-2-3-check-rest`, a draft that was never compiled, and `space` and `space-3d`, which only the interpreter shows.

## How it was tested

Not finished yet.

## Questions

None.

## For others

None.
