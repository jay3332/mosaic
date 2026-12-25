# A program beside its source
Status: working
Updated: 2026-12-25 14:47 UTC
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

## How the module and the server were tested
On the same machine, with a load of 7 to 35. The `mosaic` was built before the last merge with the shared branch, and everything else is from after it where nothing else is said.

| Command | What came out |
|---|---|
| `cargo test -p mosaic_play --features show,web` | 36 of 36, also `requests`, which the playground asks |
| `cargo test -p mosaic_lsp` | 114 of 114, 7 of them new |
| `cargo test -p mosaic_check --test shown --test library`: in all packages of `examples/apps` and `examples/ports`, each component is the same program whether everything is checked or only its file | 7 of 7. The order of services and of what code reads can differ |
| `cargo test -p mosaic_check --test golden` | **Six cases fail**, and GitHub says the same six about `ab4539ea9`, without this work: `functions of shaders in other languages`, `tokens with other names`, ``a `let` between the members of a component``, `members that are values, called as functions`, `missing and unused`, `a wrong value that nothing else follows from`. None is about a program that is only looked at in part |
| `cargo test -p mosaic_check`, the rest | `lib` and `certain`: 88 of 88, before the merges with the shared branch. `index`, `index_components`, `index_look`, `look`, `lowered`, `precedence`, `spec`, `targets`, `themes`, `words`: 40 passed, 1 is left out, before the last merge. `large`, `random` and `random_packages` were **not run** |
| `cargo test -p mosaic_tools`, without the texts in the documentation | 204 passed and **four failed**: `prove::tests::what_is_offered_is_proved`, `stage::tests::problems_are_told_where_they_are_written`, `stage::tests::what_is_shown`, `test::tests::closed_layers_are_not_on_the_screen`. GitHub says the same four about `ab4539ea9`, the commit of the shared branch that is merged here, without this work: the library has changed, and these tests haven't |
| `cargo test -p mosaic_interp`, without the texts in the documentation | All passed |
| The examples in the documentation of `mosaic_check`, `mosaic_interp` and `mosaic_tools` | 24 of 24 |
| `cargo clippy --all-targets --no-deps -- -D warnings` and `cargo fmt --check` for the five crates, and `mosaic_play` with `show,web`, too | Clean |
| `node --test playground/test/*.test.mjs` | 117 passed, 1 was skipped, before the last merge. After it only `stage`: 16 of 16. The `--fast` module has 17,371 kB, and had 4,317 kB with brotli before that merge |
| `test/server.test.mjs` of the extension with a real `mosaic lsp` of this branch | 5 of 5 |
| The other tests of the extension after the merge with the shared branch | `feed`, `panels`, `sources`: 14 of 14. `panel` in Chromium: 15 of 15 with the newest module. `manifest` without the grammar: 11 of 12, and the one for snippets needs it |

**From a letter to the picture**, `MOSAIC_PROGRAM=<mosaic> node playground/preview-speed.mjs 30`, at 14:42: 46 files out of the examples, about 7,600 lines, the `--fast` module, 4 processors with a load of 7, the least of the day. In ms, the best and the median of 30 changes:

| Shown | `show` | `frame` | The processor, for both |
|---|---|---|---|
| The app of `player` | 79, 97 | 2.9, 4.7 | 89, 127 |
| `board.columns.Columns` | 50, 69 | 1.7, 2.7 | 58, 83 |
| `notes.main.Main` | 44, 51 | 1.5, 1.7 | 46, 54 |
| `single.counter.Counter` | 22, 23 | 0.5, 0.6 | 23, 24 |
| `sheet.main.Main` | 53, 61 | 1.8, 2.0 | 56, 66 |

| All of the way | Best | Median |
|---|---|---|
| `Columns`, from the letter through `mosaic lsp`, `show` and `frame` in Node. The server's part is 1.2 and 1.7 | 55 | **80** |
| `Columns`, in a page of Chromium from `show` until its picture is there, without the server | 61 | **84** |

- **The goal of 100 ms is reached for components** when the machine has little else to do. The whole app of `player` is at the limit, with a median of 102: about a third of its time is one constant, which is evaluated anew after each letter.
- **With more work beside it, it isn't reached at the median**: with a load of 14, all of the way took 65 and 207, and 70 and 167 in Chromium, and with a load of 25 it took 207 and 276, and 150 and 200. The processor needs about the same each time.
- The first picture takes one to three seconds in the page.
- The way through the editor itself isn't in any of these numbers.
- Before only the shown file and what it needs were checked, `show` took 260 to 360 ms of the processor.
- **The size for the web**: 34 kB more with brotli, 3,407 kB instead of 3,373. One was built from the commit before this work, and the other with it, which has a few corrections of others in it, too.

## How the panel was tested
Linux, 25 December. The machine did other work all the time, with a load of 20 to 45, so times are too long and spread widely.

| Command | What came out |
|---|---|
| `npm run check` in `editors/vscode` | No errors |
| `node --test test/panel.test.mjs`: the page in Chromium | 15 of 15 with the `--fast` module. One test had to change: errors inside of functions of files that the component doesn't need aren't found any more |
| `node --test test/feed.test.mjs test/panels.test.mjs test/sources.test.mjs`: what is asked when, and the panels with a stand-in for the editor | 14 of 14 |
| `test/manifest.test.mjs` | Can't run here as it is: it needs the program `tree-sitter`. With the grammar taken out, the 10 tests that don't need it passed, with the 3 new ones. The snippets weren't tested |
| `test/server.test.mjs` | 5 of 5, with the real `mosaic lsp`: see above |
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

**With such a load, the goal of 100 ms wasn't reached**, except for small components at best. The section above has newer numbers, also with less work beside it. The processor alone needs 99, 56 and 20 ms at best for the same three, with the frame, so without other work a single component may reach it, and the whole app hardly. That wasn't measured. The server and the editor come on top: with the stand-in for the server, `show` was asked 130 to 260 ms after the key, with a load of 40.

## To go on
- The panel with the real `mosaic lsp` in a real editor, with a package such as `examples/mail`. Each half fits the server by itself: `test/server.test.mjs` and `playground/preview-speed.mjs` ask the real one.
- The time from a key to the picture in Visual Studio Code itself.
- Pictures and fonts from files of the package aren't shown in the panel yet: `unanswered` names them. The server would have to send where they are, and `show` to take their bytes. A panel behind another tab goes on running its program.
- **What costs most after a letter**, in `show`: checking (40 to 55 %), of which the code of the library and of other files that the component uses is the largest part, then evaluating constants. Both do again what they did before the letter. Whoever wants more has to keep checked functions of files that didn't change, in `mosaic_check`, and values of constants, in `mosaic_ir::opt`.
- `preview` items aren't in the language yet. When they are, `what_to_show` in `crates/mosaic_lsp/src/preview.rs` is the place for them.

The second half of the task, a window that follows the cursor for all other editors, waits for the door of `local/live`.

## For others
- `docs/guide/01-first-program.md` and the root `README.md` have a sentence each about the preview.
- `editors/vscode` packs `playground/show.wasm`. Whoever makes the package runs `node playground/build.mjs --show --fast` first, otherwise `npm run package` stops and says so.
- **`mosaic_check`** has `check_shown`, and `Project` tells its packages, their dependencies and languages. One mistake is corrected that was there before: a service that plays one of the library, such as `router`, was told that it may have no effects if nobody in the program called the functions of that service.
- **`mosaic_tools`**: a `Workspace` in memory can have packages (`in_memory_with`) and change some of its files (`change_modules`), and `stage::Play::quickly` looks only at the shown file. **`mosaic_interp`**: `Session::reload_with` takes new properties.
- **`mosaic_play`**: the generator now writes a short style sheet into the page of a release, and the playground's tab for CSS would have been empty. `compile` takes it out again.
- `playground/build.mjs --fast`, `playground/many.mjs` and `playground/preview-speed.mjs` are new.
