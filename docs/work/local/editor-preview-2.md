# Hover, definitions and completion for the page
Status: working
Updated: 2026-12-25 15:01 UTC
Paths: `crates/mosaic_lsp`, `crates/mosaic_play`, `playground`

The page is the playground. Its compiler, `mosaic.wasm`, answers what editors ask the language server.

## Done
Nothing yet.

## The interface

**In the module.** A request with `ask` in place of `do`, and `files`, `gone` and `packages` as in all others:

```js
compiler.ask({ files, ask: { jsonrpc: '2.0', id: 7, method: 'textDocument/hover', params: { textDocument: { uri: 'play:///main.mos' }, position: { line: 3, character: 8 } } } })
// { ok: true, said: [{ jsonrpc: '2.0', id: 7, result: { contents: { kind: 'markdown', value: '…' }, range: { start, end } } }] }
```

- **Nothing has to be opened first**, and there is no `initialize`: every file that the module has is there as `play:///<path>`, and every question can be the first one of a new module. What isn't a letter, a digit or one of `/-._~` is written as `%20` in a path, which is what `encodeURIComponent` does for each part of it.
- A message with an `id` gets one answer with it, `result` or `error` (`{ code, message }`), as in the protocol. `null` means that there is nothing. Messages without an `id` get nothing.
- **Positions** are `line` and `character`, both from 0, in UTF-16 units, so `character` is a place in the string of the line.
- **What the module takes for granted** about the page, as `initialize` would say it: `snippetSupport`, `workspace.textDocumentContent`, and nothing else. So:
  - An entry of `completion` has `label`, `kind`, `sortText`, `textEdit` (`{ range, newText }`), and maybe `filterText`, `detail`, `documentation`, `additionalTextEdits` (an import), `data`, `insertTextFormat`.
  - With `insertTextFormat: 2`, the text has `$0` once, where the cursor comes. There are no other placeholders. Lines after the first are indented like the line where it is inserted.
  - `documentation` is markdown, or a color such as `#3366ff` alone.
- **`completion`** gives `{ isIncomplete, items }`, in the order in which they are shown. The page asks when a word begins, or after one of `.`, space, `(`, `,`, `:`, `{`, `$`, with `context: { triggerKind: 2, triggerCharacter }`. Without `isIncomplete`, more letters of the same word only make the list shorter, which the page can do by itself; asking again gives the same and is cheap.
- **`completionItem/resolve`** takes an entry as it came, and gives it back with `documentation`. It knows the entries of the last list only. An entry with `documentation` already has nothing to be asked for.
- **`signatureHelp`**: `{ signatures: [{ label, documentation, parameters: [{ label: [from, to], documentation }] }], activeSignature, activeParameter }`, or `null`.
- **`definition`**: `{ uri, range }`, or a list of them, or `null`. In the library, it is `mosaic-std:/ui/button.mos`. Its text comes from `workspace/textDocumentContent` with `{ uri }`, which gives `{ text }`. Hover and definition also work with such a `uri`, for a page that shows the file.
- All other requests of the protocol that `mosaic lsp` answers work in the same way, if they are about a document: `references`, `documentHighlight`, `rename`, …

**In Rust.** `mosaic_lsp::Answers`, beside `serve`, which uses it for its own answers:

```rust
let mut answers = Answers::new();
answers.set_program(project);           // all files of the program, shared and not copied
let said: Vec<Json> = answers.ask(message);
```

No thread, no clock, no disk, no environment.

## To go on
- `mosaic.wasm` with this isn't there yet.
