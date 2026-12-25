# Line breaks in fixes, and drawings in comments
Status: ready
Updated: 2026-12-25 20:31 UTC
Paths: `crates/mosaic_lsp/src` (`protocol.rs`, `completion/entry.rs`, `formatting.rs`), `crates/mosaic_syntax/src/format` (`doc.rs`, `print.rs`, and calls in `walk.rs` and `imports.rs`)

What the board left for the Mac from [`look-syntax-2`](look-syntax-2.md). The two values that double in `mosaic_ir` are left for `look-ir`.

## Done

- **Fixes, other changes and completion write the line breaks of the file.** `text_edit` in `protocol.rs` does it for all of them. The formatter has `exact_edit`, because its texts have the right breaks already and can begin in the middle of one.
- **Stars in different columns stay a drawing or a list.** If the stars after the first line of a comment stand below each other, all of them come below the first one, as before. If not, all lines move by as much as the first one, and never beyond the edge.

## How it was tested

- `mosaic_lsp`: all pass, with a session for a file with the breaks of Windows for changes, and one for an import that completion adds.
- `mosaic_syntax`: all pass but `repeated_pieces`, which measures time and fails here while others compile. New cases in `golden/format_comments.txt`: a triangle, a list in a list, and one at the edge. Its cases are formatted twice, so the second time changes nothing.
- Clippy for both crates. Only on macOS.

## Questions

None.
