# Hover, definitions and completion for the playground
Status: handed over
Updated: 2026-12-25 19:04 UTC
Paths: `playground`, `crates/mosaic_lsp`, `crates/mosaic_play`

Two halves: the answers (`mosaic_lsp`, `mosaic_play`), and the page (`playground/`). Both work. It goes on from `local/editor-preview`.

It isn't `ready`, because 34 tests of the page have not run at all, which need `show.wasm`, and because of the last look below: see *What ran, and what didn't*. **The Rust tests have run since**, at 19:03 UTC on the last commit with code, with the shared branch of 18:10 in it: `cargo test -p mosaic_lsp` 128 pass and none fails, `cargo test -p mosaic_play --features ask`: 21 pass, 0 fail, 0 ignored. Where the table below says that these two were not run, this is newer.

**The last look by somebody who hasn't written it has not happened.** Nobody has written small programs with completion only, typed as fast as they can, used it with the keyboard and a screen reader alone, or tried a real phone, Safari and Firefox. Nor has anybody measured on an idle machine.

## What doesn't work

- **The first letter of a completion takes longer than a frame**: 16.7 ms with 568 lines, and the goal was 16. With 5,000 lines everything but one more letter does.
- **`Button(on click => ` begun right above a `property`, and `func f(` above a view, hide what comes after them** until the line is finished, because the parser takes the rest as arguments. In `counter`, 54 of 92 hovers are gone at that one line, and 5 and 8 % over all lines. An extra `}` and `match a {` cost 11 to 12 %.
- `for` isn't offered in front of `(i, t) in`. Every snippet has one place, `$0`, though the page can do several.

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

## Done: the server

- **`Answers`** in `mosaic_lsp` answers hover, definitions, completion and signatures without a thread, a clock or a disk, and `serve` uses the same code. `mosaic_play` has it with the feature `ask`, which `mosaic.wasm` is built with, and `show.wasm` isn't.
- **After a letter, only the declaration around the cursor is checked**, and of all others what can be seen from outside: `Look::code` in `mosaic_check`. In a page, hover, definitions and signatures take what the last `check` has found out if the text is still the same. Completion keeps its check while more letters of the same word are typed. `mosaic lsp` does all of this, too.
- **Code that isn't finished**: names are offered in texts without an end (`"${it`, `"$c` before more text). They are also known in handlers and children of components that don't exist yet, in handlers of events that nothing has, and in assignments among views, where the checker didn't look before. Its messages are the same as before. `state a = ` doesn't offer `a`.
- **The library in `mosaic.wasm` has the documentation of what a program can use**, so hover and completion show it: `MOSAIC_STD_TEXT=docs` in place of `names`. Without it for private things, and without the words by which icons are found, which would be 22 kB.

**Size** of `mosaic.wasm` with brotli: **1,677 kB, and 1,554 kB** when the same sources are built without `ask` and without documentation. That is 123 kB more: 59 of code, 64 of texts. With the shared branch of 18:10 it is 1,702 kB, and the limit is 2 MB.

## How the server was tested

On a machine with 4 cores, with a load of 20 to 40 from other builds.

- `crates/mosaic_lsp/tests/session/ask.rs` asks without a thread. A table has 47 beginnings of statements, each with three endings of the file, and a name that has to be among the first ten offers. Others type the examples word by word, begin a line at every place of an example, and compare a page with an editor after random edits, and one checked declaration with the whole check.
- `playground/test/questions.test.mjs` asks the module in Node, also while a program is typed from its first letter to its last. The table went through the module once, too: 141 cases, none wrong.

### What ran, and what didn't

At `e881288ac`, which has the newest code of this branch:

- `cargo clippy` with `-D warnings` for `mosaic_check`, `mosaic_lsp`, `mosaic_play` and `mosaic_tools`, all targets, `ask`: clean.
- `look` (17) and `random` of `mosaic_check` pass. **`golden` is red in 6 cases, none of them from here**: `gestures, keys`, `habits` (percentages as text, borders, fonts, tokens as texts), and `services, an implementation that does more than its service says`. With the expected texts of the newest shared branch, the first five pass with this very program. The sixth is decided in `effects.rs` and `comps/rules/purity.rs`, which are the same here as on the shared branch of 18:10, and `6c77b838d` corrects it there. That was read and not run.
- **All tests of the page, with `mosaic.wasm` of 18:21 and without `show.wasm`**: of 151, 112 passed, 35 were skipped (34 need `show.wasm`, one needs Prism), and 4 failed. Three of them, "one pane at a time on a phone", "no network is needed once it is there" and "names, roles and contrast", want the tab of the preview, which the page hides without `show.wasm`: they should be skipped then, as others are. The fourth, "a pointer that rests gets a card", passed when it ran again alone.

At `166ce110c`, before the last merge: `mosaic_lsp` (25, 102 and 1), `mosaic_play` with `ask` (4, 1, 14 and 2) and `certain` pass.

**Not run**: these three after the last merge; `mosaic_tools` since 17:09, when `what_is_offered_is_proved` was red, which `fee0a5072` on the shared branch has changed since; `mosaic_play` with `show,web`; and the page with `show.wasm`.

**Time in the module in Node**, right after a letter, with a text that it hasn't seen (`node playground/asking.mjs 20`, Node 22, load 22). It is the time of the processor in ms, median and 95 %. The clock said two to three times as much, because so many programs waited for the same cores.

| | 70 lines | 568 lines | 5,104 lines |
| --- | --- | --- | --- |
| Completion, first letter of a word | 15.8, 17.4 | 16.7, 19.6 | 35.6, 38.0 |
| One more letter | 1.7, 3.3 | 3.5, 4.5 | 12.0, 14.1 |
| Hover | 11.3, 12.7 | 11.8, 14.4 | 24.0, 27.0 |
| Signature | 13.6, 15.8 | 15.8, 18.9 | 28.0, 31.2 |

- **The goal of 16 ms with 500 lines holds for hover and, as the median, for signatures. It doesn't hold for the first letter of a completion**: 16.7 here, and 19.1 at a load of 29. With 5,000 lines nothing but one more letter stays below it. Nobody has measured on an idle machine.
- In the run at a load of 29, a hover after a check of the same text took 0.0, 4.0 and 11.9, and a `check` itself 21.5, 38.8 and 83.5.
- Two thirds of an answer (66 to 70 % in a profile with 568 lines) are the names and types of the library and the program, which every check makes again. `local/race-editor-2` makes those of the library once: see *For others*.
- All of this happens in the thread of the compiler, so the page's own thread doesn't wait for it.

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

- **`mosaic_check`** (not a path of this task): `Look::code`, `Project::is_same_but_for`, and `quietly` in `body/call.rs` also goes through handlers and children, without a message. `build.rs` has `MOSAIC_STD_TEXT=docs` in place of `names`.
- **`mosaic_tools`** (not a path of this task): `Workspace::known` gives what `diagnostics` has found out.
- **Whoever joins `local/race-editor-2`**: it changes the same places of `mosaic_lsp` (`analysis`, `packages`, `server`) and `Look`. What has to stay from here: no `Instant`, thread or folder below `Answers`, and `Look::code`. When the library is made once for the process, `ask` should have it, too. That could save up to two thirds of an answer. This is an estimate from a profile, and nobody has tried it.
- **Whoever joins `local/seeing-2`**: its tests of the smaller icons name `MOSAIC_STD_TEXT=names`, which is `docs` here, and it changes the same function in `build.rs`.
- **The jobs of GitHub** run the tests of `mosaic_play` without features. The test of `ask` needs `cargo test -p mosaic_play --features ask`.
- **The page**: "a name with very many equal letters takes no time" in `words.test.mjs` fails on a busy machine. It allows 200 ms by the clock, and the function takes 25 ms of the processor.
- **Taking in the shared branch**: do it through `local/editor-preview`, which has all of it. `c882fb67e` from there goes in without a conflict, and `cargo clippy` for all targets of `mosaic_lsp` and `mosaic_play` with `ask` compiles with it. No test has run on the two together. The shared branch alone collides in `crates/mosaic_play/src/show.rs`, where `local/editor-preview` is right.

## To go on

1. **Take in `local/editor-preview`**, and see that `Answers` stays without `Instant`, a thread or a folder (`crates/mosaic_lsp/src/answers.rs`, `requests.rs`), and that `playground/build.mjs` builds `mosaic.wasm` with `ask` and `MOSAIC_STD_TEXT=docs`. Then build both modules and run all tests of the page once, with `show.wasm`.
2. **The last look**, as at the top. Mistakes in what is offered belong as a line into the table `UNFINISHED` in `crates/mosaic_lsp/tests/session/ask.rs`, those of the page into `playground/test/ask.test.mjs`. For Safari and Firefox begin with `editor.js`, `complete.js` and `hover.js` in `playground/page/`.
3. **Make the names and types of the library once.** They are most of an answer: `signatures` in `crates/mosaic_check/src/signatures.rs` takes 55 to 59 % of it. `local/race-editor-2` does it for `mosaic lsp` (`get_ready`, `LibraryCode`). `Answers::ask` and `Look::code` have to use the same.

After that: let the parser end arguments at a line that begins a member of a component (`crates/mosaic_syntax`, a proposal, not a path of this task), and several places in snippets (`crates/mosaic_lsp/src/completion/words.rs`).

**How to test it**

```
cargo test -p mosaic_lsp                          # 4 to 10 minutes; ask:: alone is most of it
cargo test -p mosaic_play --features ask
cargo test -p mosaic_check --test look --test random --test golden --test certain
cd playground && node build.mjs && node build.mjs --show && node page.mjs
node --test --test-concurrency=1 test/*.test.mjs
node asking.mjs 20                                # times of the module
```

`docs/work/local/editor-preview-2/` has four scripts: `table.mjs` sends the table of unfinished code through the module, `every.mjs` begins a line at every line of a program and counts the hovers that change, and `profile.mjs` with `phases.mjs` says where the time goes.

**Tried, and not worth it**: the words by which icons are found, in the module (22 kB), and the documentation of private things (5 kB). Checking the whole file at each letter: 36 ms with 568 lines.
