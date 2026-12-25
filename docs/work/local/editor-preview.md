# A program beside its source
Status: working
Updated: 2026-12-25 12:26 UTC
Paths: `editors/vscode`, `crates/mosaic_lsp`, `crates/mosaic_play`, and `playground/compiler` where the panel and the playground share it

## Done
The branch begins with `local/playground` and `local/seeing`.

**The panel** (`editors/vscode`):

- *Open Preview* shows the component at the cursor and follows it. *Open Another Preview for This Component* opens one that stays with its component. Both come back after the window was closed. Nothing is loaded before somebody opens one.
- With errors the last picture stays, and one line at the lower edge says what is wrong. It leads to the place. A program that stops or never ends says so in the same line, and begins again with the next change.
- Size, colors, theme, language, properties and what plays a service can be chosen above, with the keyboard too, and in 300 px. They stay chosen for the next time.
- With Alt, the view under the pointer is marked, and a click leads to its line. Alt+Enter does the same for the view with the focus.
- The panel says who plays the services, which questions nobody answers, and which files are left out.
- An older `mosaic` without `mosaic/preview` gives one sentence.
- The `Stage` is the one in `playground/compiler/`. New there: `module`, `thread`, `zoom`, `at`, and more that `show` takes.
- The content policy allows only the files of the extension, scripts with a nonce, and a thread from the page's own text.
- The package is 5.94 MB with `show.wasm` made with `--fast` (17.2 MB unpacked), and was 4.46 MB with the smaller one.

**The module** (`crates/mosaic_play`, `mosaic_tools::stage`):

- `show` takes only the files that changed, with `gone`, and everything that can be chosen: size, dark, theme, language, size of text, properties, and what plays a service. State stays with all of them.
- With `stage`, the answer says what can be chosen, who plays the services, which questions nobody answers, and which files are left out. Without it, `show` does what it has always done, for the playground.
- `at` says where the view under a point is written, or the one with the focus.
- Of all files but the shown one, only the code that it needs is checked (`mosaic_check::check_shown`). Without that, a letter in a package of 46 files cost 260 to 360 ms of the processor instead of 20 to 100.
- `node playground/build.mjs --show --fast` makes the module for speed instead of size, for an extension that has it on the disk.

**The language server** (`crates/mosaic_lsp`):

- `mosaic/preview` sends the files of the package and of those that it needs, as they are in the editor. After the first answer only what is different.
- The component is the one that the cursor is in. In a function, a constant or a `style`, the one from before stays. Without one, it is a component that uses what the cursor is in: in the same file, then in a file that imports it. Otherwise it is the last one of the file, or the app.
- It works for a file without a package, too, and with files that have errors.
- An answer doesn't wait for a check. The request goes before all others that wait, but never before a change of a file.
- `mosaic/previewChanged` comes when a file has changed on the disk.

Changed: paths of other packages begin with `widgets:/`, not `widgets:`, since a module could be called like that; `show` says `error` for a theme or a stand-in that isn't there; `frame` has `stand_ins` and `unanswered` together, whenever there is a new question.

Changed by the second half: `has_app` in the answer of `show`; `at` without a place is the view with the focus; `version` lists `at`. The panel hides `BaseDark` and `TerminalTheme`, which are the library's, so a program without a theme of its own has no theme to choose.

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

## How the panel was tested
Linux, 25 December. The machine did other work all the time, with a load of 20 to 45, so times are too long and spread widely.

| Command | What came out |
|---|---|
| `npm run check` in `editors/vscode` | No errors |
| `node --test test/panel.test.mjs`: the page in Chromium | 15 of 15 with the `--fast` module. One test had to change: errors inside of functions of files that the component doesn't need aren't found any more |
| `node --test test/feed.test.mjs test/panels.test.mjs test/sources.test.mjs`: what is asked when, and the panels with a stand-in for the editor | 14 of 14 |
| `test/manifest.test.mjs` | Can't run here as it is: it needs the program `tree-sitter`. With the grammar taken out, the 10 tests that don't need it passed, with the 3 new ones. The snippets weren't tested |
| `test/server.test.mjs` | **Not run.** It has a new test for `mosaic/preview` and needs a `mosaic` from this branch |
| `node --test` for all of `playground/test`, with the changed `Stage` and the smaller `show.wasm` | 117 passed, none failed, and 1 was skipped in `colors`. With the `--fast` module only `stage` and `module` were repeated: 24 of 24 |

**In a real editor**, OpenVSCode Server 1.109.5 in Chromium, **with a small stand-in for the language server**, not with the real one: the picture beside the source, following the cursor, Alt+click to line 63 of `todo.mos`, the line with errors, the second panel, coming back after loading the window again, high contrast, and the sentence for an older `mosaic`, which was a real one. Nobody has tried it in Visual Studio Code itself, on Windows or macOS, or with a screen reader.

**From a change to the answer of `show`**, in the page of the panel in Chromium: a package of 46 files with 230,000 characters, the `--fast` module, 20 changes with 250 ms between them, 4 processors with a load of 28. Painting comes after it and isn't in these numbers:

| | Best | Median |
|---|---|---|
| The app | 199 ms | 233 ms |
| `sheet.main.Main` | 153 ms | 247 ms |
| `single.counter.Counter` | 75 ms | 140 ms |

An earlier measurement said up to 436 ms for the app. It waited in a loop that took time from the thread it measured, so its numbers don't count, except that the page itself added less than 1 ms to what the module took.

`node playground/preview-speed.mjs 15`, with a load of 18: `show` in Node 137 and 150 ms for the app (best and median), 89 and 105 for the sheet, 32 and 40 for the counter. In Chromium 149 and 245 ms until the picture of a small component is there.

**The goal of 100 ms isn't reached on this machine**, except for small components at best. The processor alone needs 99, 56 and 20 ms at best for the same three, with the frame, so without other work a single component may reach it, and the whole app hardly. That wasn't measured. The server and the editor come on top: with the stand-in for the server, `show` was asked 130 to 260 ms after the key, with a load of 40.

## To go on
- The panel with the real `mosaic lsp`: `MOSAIC_PROGRAM=<mosaic> node --test test/server.test.mjs`, then a package such as `examples/mail` in a real editor.
- The time from a change to its picture, on a machine without other work.
- Pictures and fonts from files of the package aren't shown in the panel yet, and a panel behind another tab goes on running its program.

The second half of the task, a window that follows the cursor for all other editors, waits for the door of `local/live`.

## For others
- `docs/guide/01-first-program.md` and the root `README.md` have a sentence each about the preview.
- `editors/vscode` packs `playground/show.wasm`. Whoever makes the package runs `node playground/build.mjs --show --fast` first, otherwise `npm run package` stops and says so.
