# Hover, definitions and completion for the playground
Status: working
Updated: 2026-12-25 15:00 UTC
Paths: `playground`, `crates/mosaic_lsp`, `crates/mosaic_play`

Two halves: the answers (`mosaic_lsp`, `mosaic_play`), and the page (`playground/`).

## The interface

- **`mosaic_lsp`**: `pub struct Answers` with `Answers::new()` and `fn ask(&mut self, message: Json) -> Vec<Json>`, beside `serve`: one message in, those that the server sends for it out. No thread, no clock, no files of a disk, no environment. `serve` uses the same code for the answers.
- **`mosaic_play`** has one more request, in the form of all others: `{ "do": "ask", "message": <message>, "files"?: [{ "path", "text" }, …] }`, with the answer `{ "ok": true, "said": [<message>, …] }`. As in every request, `files` are set before anything else, and without them the question is about those that are there. The page always sends them: after a stop the module is a new one that knows nothing, and a question about completion comes *before* the check of the same text, because somebody waits for it. Files that are the same as before cost nothing.
- The uri of a file is `play:///<path>`, such as `play:///main.mos`. Files of the library are `mosaic-std:/…`, and `workspace/textDocumentContent` gives their text.
- **Nobody sends `initialize`, `initialized` or `textDocument/didOpen`.** `mosaic_play` makes its `Answers` with what the page can do: `snippetSupport`, `labelDetailsSupport`, `insertReplaceSupport`, Markdown for documentation, `labelOffsetSupport`, and `textDocumentContent`. Places count in UTF-16.
- The page asks `textDocument/hover`, `textDocument/definition`, `textDocument/completion` (with `context`), `completionItem/resolve`, `textDocument/signatureHelp` and `workspace/textDocumentContent`. The first two also about files of the library, with their `mosaic-std:` uri.
- What the server says that isn't an answer to the question (`publishDiagnostics`, `logMessage`) is left out of `said`, or the page skips it.
- `requests` in the answer to `version` has `ask`. Without it, the page has no hover and no completion, and the rest works.
