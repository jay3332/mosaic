# A program beside its source
Status: working
Updated: 2026-12-25 11:47 UTC
Paths: `editors/vscode`, `crates/mosaic_lsp`, `crates/mosaic_play`, and `playground/compiler` where the panel and the playground share it

## Done
Nothing yet. The branch begins with `local/playground` and `local/seeing`.

Wanted from the first half: a `mosaic` (a development build is enough) beside `show.wasm`, to try the panel in a real editor with the real server. The panel hides `BaseDark` and `TerminalTheme` in `choices.themes`, which are the library's, so that a program without a theme of its own has nothing to choose.

Changed: paths of other packages begin with `widgets:/`, not `widgets:`, since a module could be called like that; `show` says `error` for a theme or a stand-in that isn't there; `frame` has `stand_ins` and `unanswered` together, whenever there is a new question.

## The interface

Three parts, and what they say to each other:

1. **The language server says what to show.** The request `mosaic/preview` has `{ textDocument, position, have }`. `have` is the revision of the last answer that this panel got, or nothing. The answer is `null` if the file has nothing to show, and otherwise:

   | | |
   |---|---|
   | `revision` | A number for the next `have` |
   | `package` | The name of the package, and `null` for a file without one |
   | `packages` | What `show` has to know about the package and those that it needs, to be passed on as it is |
   | `files` | `[{ path, uri, text }]`: as they are in the editor, saved or not. All of them without `have`, or with one that the server doesn't know, and otherwise those that are new or different since then. Those of packages that this one needs are in it, too, as `widgets:/button.mos`, and translations, as `languages/de.toml` |
   | `gone` | Paths that aren't there any more. **Only there if `files` has only what is different.** Without it, `files` are all there are |
   | `component` | The path of the component that the cursor is in, such as `cards.row.Row`, or `null` for the app |

   The panel asks again after each change and each move of the cursor. The server tells it with the notification `mosaic/previewChanged` when a file has changed on the disk, without anything else in it.
2. **`show.wasm` shows it.** The request `show` takes, besides what it has always taken:

   | | |
   |---|---|
   | `files`, `gone`, `packages` | From the language server, as they are. With `gone`, also an empty one, all other files stay, and without it `files` are all of them, as ever |
   | `stage` | `true` for the panel: stand-ins, as on the stage, and `choices` and `stand_ins` in the answer. The playground doesn't say it |
   | `component` | A path or a name. `null` is the app |
   | `size` | `"390x844"`, or `"390"` for as high as what is in it, which can change with every `frame`. In place of `width` and `height`. Without any of them it is what the window of the app says, or `"390"` |
   | `dark`, `theme`, `locale`, `text_scale` | `true`, a name, a tag such as `de`, a number |
   | `props` | `{ "count": 3 }`. The others keep what they have. One that isn't there any more is no mistake |
   | `with` | `{ "http": "FakeHttp" }`: a service, and what plays it |
   | `scale`, `now`, `epoch`, `offset`, `seed`, `reduced_motion`, `rtl` | As before |

   Everything that is chosen comes with every `show`; what isn't there is as if it had never been chosen. A `theme` or something in `with` that the program doesn't have is a mistake in the question: an answer with `error`, and what was shown goes on. State stays with all of them. A theme, text of another size, or something else that plays a service starts the program again with its state.

   With `stage`, the answer has these, besides `component`, `components` and `lost`:

   | | |
   |---|---|
   | `has_app` | Whether the program has an app, also while a component is shown: it is in the list then |
   | `choices.themes` | Names, those of the program first |
   | `choices.languages` | Tags, first the one that the texts in the code are in |
   | `choices.props` | `[{ name, type, kind, options, value, is_given, is_made_up }]`. `type` as in the language: `int`, `string?`. `kind` says what to choose it with: `bool`, `number`, `text`, `case` (one of `options`), or `json`. `value` is what it has, as `props` takes it, and isn't there if JSON can't say it, as for a function |
   | `choices.services` | `[{ name, by: ["FakeHttp"] }]`: services for which the program has something to play them |
   | `stand_ins` | `[{ service, by }]`: what is played. `by` is the name of the implementation, or `null` if there is only silence: nobody answers, and the program shows how it waits |
   | `left_out` | Files with errors that the component doesn't need. It is shown without them. Of files that it doesn't need, only what others can see is looked at, so an error inside of a function there isn't found, and the file isn't in the list |
   | `wrong` | `[{ name, why }]`: properties that couldn't have the chosen value |

   `frame` has `stand_ins`, too, when the program has asked for something that nobody answers and that it hasn't asked for before, and then also `unanswered` with all such questions: `["GET https://example.com/people"]`.

   `at` with `x` and `y` gives `{ ok, file, line, column, from, to, area }` of the view that is there. `file` is a path as in `files`, `from` and `to` are UTF-16 units in its text, and `area` is `[x, y, width, height]` in px, to show what would be clicked. Without a view there, it is only `{ ok: true }`. Without `x` and `y` it is the view that has the focus, for people who use the keyboard. `version` lists `at` among its `requests` as soon as all of this is there, so that a page also works with an older module.
3. **The panel** is a page with a `Stage` out of `playground/compiler/`, in a webview, with `show.wasm` from the folder of the extension. Messages between the extension and the page: `files` (the answer of 1), `goto` (the answer of `at`), `choose` (what is chosen, which the extension keeps for the next time).

## To go on
See *The interface*. The second half of the task, a window that follows the cursor for all other editors, waits for the door of `local/live`.
