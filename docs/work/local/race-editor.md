# The server for editors, faster and smaller than Slint's
Status: working
Updated: 2026-12-25 13:25 UTC
Paths: this report; `crates/mosaic_check`, `crates/mosaic_lsp`, `Look` and the index; small places in `mosaic_base`, `mosaic_syntax`, `mosaic_ir`, `mosaic_preview`

Branch: `local/race-editor`. The section `race` of [`graphics-card.md`](../graphics-card.md), for editors: problems after a key, completion, renaming and memory with 100 and 1,000 components.

## What I chose

Nothing about the program is kept from one check to the next. The names and types of `std/` are the same for every program, so they are made once for the process, and each check begins with a copy of them. Then a look at one file takes about as long as the file is large, not as the library is. The server shows what is wrong in the file that somebody changes from such a look, and everything else from a check of the whole package behind it.

Why not results by file or by component, kept until something changes: the numbers of functions, types and definitions in them change with almost every key (one more lambda moves those of 847 of 1,194 components), and everybody who writes a rule would have to say what it depends on. Whoever forgets it gets old messages, and no compiler says so. The other way has nothing that can be old.

## For whoever works in the checker

Follows with the steps that need it.

## Done

| | |
| --- | --- |
| `Rc` is `Arc` in the checker | Handed in alone as `local/race-editor-arc` |

## How it was tested

## Questions

## For others
