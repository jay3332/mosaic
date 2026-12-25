# Hover, definitions and completion for the playground
Status: working
Updated: 2026-12-25 16:03 UTC
Paths: `playground`, `crates/mosaic_lsp`, `crates/mosaic_play`

Two halves: the answers (`mosaic_lsp`, `mosaic_play`), and the page (`playground/`).

## The interface

- **`mosaic_lsp`**: `pub struct Answers` with `Answers::new()` and `fn ask(&mut self, message: Json) -> Vec<Json>`, beside `serve`: one message in, those that the server sends for it out. No thread, no clock, no files of a disk, no environment. `serve` uses the same code for the answers. `mosaic_play` gives it its files as they are, parsed and maybe checked, and doesn't copy them.
- **`mosaic_play`** has one more request, in the form of all others: `{ "do": "ask", "message": <message>, "files"?: [{ "path", "text" }, …] }`, with the answer `{ "ok": true, "said": [<message>, …] }`. As in every request, `files` are set before anything else, and without them the question is about those that are there. The page always sends them: after a stop the module is a new one that knows nothing, and a question about completion comes *before* the check of the same text, because somebody waits for it. Files that are the same as before cost nothing.
- The uri of a file is `play:///<path>`, such as `play:///main.mos`. Files of the library are `mosaic-std:/…`, and `workspace/textDocumentContent` with `{ uri }` gives their text as `{ text }`. In both, everything but letters, digits and `/-._~` is written as `%20`.
- **Nobody sends `initialize`, `initialized` or `textDocument/didOpen`.** `mosaic_play` makes its `Answers` with what the page can do: `snippetSupport`, `labelDetailsSupport`, `insertReplaceSupport`, Markdown for documentation, `labelOffsetSupport`, and `textDocumentContent`. Places count in UTF-16.
- The page asks `textDocument/hover`, `textDocument/definition`, `textDocument/completion` (with `context`), `completionItem/resolve`, `textDocument/signatureHelp` and `workspace/textDocumentContent`. The first two also about files of the library, with their `mosaic-std:` uri. `ask` knows `textDocument/typeDefinition` too, and nothing else: the rest of `mosaic lsp` would cost more bytes.
- `said` has only the answer: `result` or `error` with the `id`. A `result` that is `null` means that there is nothing.
- `requests` in the answer to `version` has `ask`. Without it, the page has no hover and no completion, and the rest works.

More about the answers:

- An entry of `completion` has `label`, `kind`, `sortText`, `textEdit` (`{ newText, insert, replace }`), and maybe `filterText`, `labelDetails.description`, `detail`, `documentation`, `additionalTextEdits` (an import), `data`, `insertTextFormat`. They come in the order in which they are shown. With `insertTextFormat: 2`, the text has `$0` once, where the cursor comes, and no other placeholders. Its later lines have to be indented like the line in which it is inserted. `documentation` is `{ kind: "markdown", value }`, or a color such as `"#3366ff"` alone.
- The page asks when a word begins, or after one of `.`, space, `(`, `,`, `:`, `{`, `$`, with `context: { triggerKind: 2, triggerCharacter }`. Without `isIncomplete`, more letters of the same word only make the list shorter, which the page can do by itself. Asking again is right, too, and cheap.
- `completionItem/resolve` takes an entry of the last list as it came, and gives it back with `documentation`. Entries without `data` have nothing more to tell.
- `signatureHelp` gives `{ signatures: [{ label, documentation, parameters: [{ label: [from, to], documentation }], activeParameter }], … }`, or `null`.

## To go on

**The server**: `mosaic.wasm` with everything that is in *The interface* is in the scratchpad of this machine, in `editor-preview-2/`. The newest one is of 15:59: names are offered in texts without an end (`"${it`), in handlers and children of components that don't exist yet, and nothing offers itself for its own value. It is made with `node playground/build.mjs`, as always.
