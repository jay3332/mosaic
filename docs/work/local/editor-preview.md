# A program beside its source
Status: working
Updated: 2026-12-25 11:30 UTC
Paths: `editors/vscode`, `crates/mosaic_lsp`, `crates/mosaic_play`, and `playground/compiler` where the panel and the playground share it

## Done
Nothing yet. The branch begins with `local/playground` and `local/seeing`.

## The interface

Three parts, and what they say to each other:

1. **The language server says what to show.** The request `mosaic/preview` has `{ textDocument, position, have }`. `have` is the revision of the last answer that this panel got, or nothing. The answer is `null` if the file has nothing to show, and otherwise:

   | | |
   |---|---|
   | `revision` | A number for the next `have` |
   | `package` | The name of the package, and `null` for a file without one |
   | `files` | `[{ path, uri, text }]`: those that are new or different since `have`, as they are in the editor, saved or not. All of them without `have`, or with one that the server doesn't know. Packages that this one needs are in it, too |
   | `gone` | Paths that aren't there any more |
   | `component` | The path of the component that the cursor is in, such as `cards.row.Row`, or `null` for the app |

   The panel asks again after each change and each move of the cursor. The server tells it with the notification `mosaic/previewChanged` when a file has changed on the disk, without anything else in it.
2. **`show.wasm` shows it.** `show` takes only the files that changed, and what is chosen above the panel in the words of the stage: `component`, `size`, `dark`, `theme`, `locale`, `text_scale`, `props`, `with`. Its answer also has `choices` (themes, languages, properties with their types and values) and `stand_ins` (services of the system that are played). `at` with `x` and `y` gives `{ file, line, column, from, to }` of the view that is there.
3. **The panel** is a page with a `Stage` out of `playground/compiler/`, in a webview, with `show.wasm` from the folder of the extension. Messages between the extension and the page: `files` (the answer of 1), `goto` (the answer of `at`), `choose` (what is chosen, which the extension keeps for the next time).

## To go on
See *The interface*. The second half of the task, a window that follows the cursor for all other editors, waits for the door of `local/live`.
