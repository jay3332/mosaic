# Hover, definitions and completion for the playground
Status: working
Updated: 2026-12-25 16:14 UTC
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

## Done: the page

`playground/README.md`, *What the page knows about a place*, says how it works and why. In short:

- **Hover**: a card with the declaration, documentation, colors and icons, and what is wrong there. Ctrl+K Ctrl+I opens it at the caret, once more goes into it.
- **Definitions**: Ctrl or Command and a click, F12, and an entry in the card. Files of the library open over the program for reading, and *Back*, the browser's own way back and Escape return.
- **Completion**: a list, on a phone a row above the keyboard. Enter only takes what somebody chose. Snippets go from place to place with Tab.
- **Signatures**, with the argument at the caret.
- **No hover on a phone**: a long press selects a word there, and the system's own menu would lie over the card.
- `mosaic.wasm` has no drawings of icons. The page loads them, 76 kB with brotli, when somebody looks at the first icon.
- Two mistakes of the editor that this brought up: with equal letters side by side it didn't know which one was new, and the lower half of each line counted as the next line for the pointer.

Without the modules the page has 101 kB with brotli, 77 before.

## How the page was tested

On a machine with 4 cores, with a load of 20 to 30 from other builds, in the Chromium of Playwright. The tests ran with the module of 15:58, which has 1,611,561 bytes with brotli, and the times were measured with the one of 15:30.

- `node --test playground/test/*.test.mjs`: of 146 tests, 143 passed, 1 was skipped, because there is no Prism here, and 2 failed: a file that was renamed during the run, and the list of files that the page loads at once. Both pass since then, run alone. The 21 tests in `ask.test.mjs` are about this task. 14 of them use the real module, and 7 made up answers, slow ones too.
- **Key to letter with 5,000 lines**, `node typing.mjs 5000`, the page before and after in turns, twice each, both with the preview running: work per letter 13.0 and 16.6 ms before, 13.0 and 14.9 after. Median until the letter is there 83 and 124 ms before, 72 and 97 after. That is noise of the machine, and says only that it didn't get slower. Nobody has measured on a machine that is idle.
- An open list costs about 4 ms more work per letter with 5,000 lines (median of 8: 27 against 23 ms).
- From the first letter until the list is there: 70 to 180 ms with 200 lines, 180 to 330 ms with 5,000, and 510 and 880 ms the first time.
- Pictures looked at: wide, 390 px, light and dark, long documentation, names longer than a line, forced colors, a phone with 460 px left above the keyboard.

**Nobody has tried** Safari and Firefox, a real phone with its keyboard, a real input method (only Chromium's own way to imitate one, with Japanese and an accent), a screen reader, and a Mac.

## For others

- **The server**: files of the library that are opened for reading have `path: ""` in `icons/lucide.mos`, which looks like a mistake to whoever reads it.
- **The server**: every snippet has one place, `$0`. The page can do more, such as `if ${1:condition} {` and then the lines in it.

## To go on

**The server**: `mosaic.wasm` with everything that is in *The interface* is in the scratchpad of this machine, in `editor-preview-2/`. The newest one is of 15:59: names are offered in texts without an end (`"${it`), in handlers and children of components that don't exist yet, and nothing offers itself for its own value. It is made with `node playground/build.mjs`, as always.

**The page**: measure `node typing.mjs 5000` once while nothing else compiles.
