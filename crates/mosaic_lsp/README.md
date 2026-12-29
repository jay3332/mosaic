# mosaic_lsp

The language server of Mosaic, which editors start with `mosaic lsp`. What it can do is described in
[`docs/design/tools.md`](../../docs/design/tools.md), and how to set up an editor in [`editors/README.md`](../../editors/README.md).

```rust
// Serves the editor that has started this program, over standard input and output.
let ended_well = mosaic_lsp::run()?;
```

`serve(input, output)` does the same with any other pair of streams, which is what the tests use. The program calls it on a thread with a
large stack, because syntax trees can be deep.

A page has no process and no threads, so it asks [`Answers`](src/answers.rs), which has the files of a program in memory. `mosaic_play` does that for
the playground, and `serve` uses the same code for its answers:

```rust
let mut answers = Answers::new();
answers.give(project.into());
let said: Vec<Json> = answers.ask(message);
```

## Parts

| Module | Has |
|---|---|
| `server`, `transport`, `protocol` | Messages, requests that are canceled or out of date, when a package is checked |
| `answers` | What answers need, without a thread, a clock or a disk |
| `requests` | Which function answers which request |
| `question` | What such a function gets: the document, the package as it is now, the parameters |
| `packages`, `documents`, `library`, `uri` | Open packages and documents, files of the standard library, addresses |
| `analysis` | What checking has found out, and the thread that checks whole packages |
| `diagnostics` | Problems, and only those that the editor doesn't know yet |
| `completion` | `place`: what can stand at the cursor, from the tokens around it. `next`: what a line that has begun goes on with. `values`: names that the checker knows. `words`: words of the language. `imports`: other modules. `entry`: one line of the list |
| `hover`, `signature`, `hints`, `tokens` | What helps with reading. Words of the language are explained with the entries of `mosaic_tools::docs` |
| `declared`, `facts`, `pictures`, `theme` | Signatures and documentation, what `spec` can ask about, squares of colors and pictures of icons, the colors of tokens |
| `definition`, `references`, `highlight`, `rename`, `symbols`, `fuzzy` | From names to places |
| `actions` | Fixes, imports, types, containers around one or several views |
| `folding`, `selection`, `formatting`, `closed`, `colors` | What only needs the syntax |
| `preview` | What a panel beside the source shows |
| `walk` | Every node of a syntax tree |

## How it works

**What is checked when.** Checking a package takes longer the larger it is, and somebody who types waits for the next answer only. So there
are four kinds of checks, all made by `mosaic_check::look`:

- Hover, definitions, completion and signatures check the code of one declaration: that around the cursor. Of all others they need what can be seen from
  outside, and the checker finds that out only for names that are used. Completion keeps the result while more letters of the same word are typed, and
  the others keep it until something changes.
- Other requests about a document, such as colors and hints, check all code of that document.
- After each change, the whole package is checked on another thread, with the code of the library that it uses. This gives the diagnostics of all
  files. A check that is out of date is stopped, unless the last complete one is older than 1.5 s. When it is there, requests use it as well.
- Before that, another thread looks at the document that has changed: `mosaic_check::first_look`. What is wrong with its code by itself is told at
  once, without a version. The version comes with the complete answer, which has all of it too. What only the last complete one knew stays until then.

What programs see of the library from outside is found once. Every check begins with a copy of it (`Look::is_kept`), unless somebody has changed
the library. The copies for the next key press are made after each check.

References and renaming need every file with the name in it, and check just those if the whole package isn't checked yet.

**Broken code.** Parser and checker go on after mistakes, so nearly everything works in code that is half written. Completion puts a name that
nobody else has in the place of the cursor, checks the document with it, and the checker tells what else could stand there: `Here`, with the
expected type, all names, and the call around it.

**Order of completion.** Every entry has a rank: members, then variables, the component or type around, the module, the library, other
modules. What has the expected type comes much earlier. Arguments that a call needs come before those that it can do without. What has a name in the place but is
hardly ever wanted there, such as a type where a view begins, comes last. Entries that
start with the typed letters come first, then those that start with them in the other case (`t` for `Text`), then those that only contain
them. `rank` in `completion/values.rs` has the numbers, and the tests in `tests/session/completion.rs` say what has to be first.

**What only one kind of declaration has** comes from the checker as well: the phases of a gesture and the events that they hear of, the facts
that a `spec` can ask about, the cases that its states can have, what an `explore` can change. Facts are declared nowhere, so `facts` has
their documentation; a test asks for it for every fact that the checker knows.

**The standard library** is a part of the program. Editors that can ask the server for texts (`workspace/textDocumentContent`) get it under
`mosaic-std:`. For the others it is written into the cache folder, as files that can only be read.

**One thread answers** all requests in the order in which they came. Another one reads, so that a request can be canceled while it is worked
on. Positions count UTF-16, as every client knows them. What isn't a message gets an error with the `id` that it had, or `null`. When messages can't
be told apart any more, `run` ends with an error that says why, and `mosaic lsp` prints it.

## A program beside its source

Two messages aren't in the protocol. They are for a panel that runs `show.wasm` of `mosaic_play`, as the extension for Visual Studio Code has one.

- `mosaic/preview`, a request with `textDocument`, `position` and `have`, says what to show: the files of the package and of those that it needs, as they are
  in the editor, and the component that the cursor is in. Its answer has a `revision`. Whoever sends that as `have` the next time only gets the files that are different
  since then, and in `gone` those that aren't there any more. With a `have` that the server doesn't know, it is everything again, without `gone`.
  A file has `path`, `uri` and `text`. `component` is a path such as `cards.row.Row`, or `null` for the app, `package` the name of the package, or `null` for a
  file without one, and `packages` is for `show`, as it is. Without anything to show, the whole answer is `null`.
- `mosaic/previewChanged`, a notification without anything in it, says that files have changed on the disk. It is only sent after somebody has asked for a preview.

`preview.rs` has both. Nothing is checked for them, and they pass by other requests that wait, so a check that runs is no reason to wait. Cursors that aren't in a
component leave what was shown. Without anything from before, it is the next component that uses what the cursor is in, then the main component of the file,
then that of a file that imports it, and at last the app.

## Tests

`cargo test -p mosaic_lsp` runs the tests in the modules and whole sessions of an editor in `tests/session`. `src/closed/tests.rs`
types `}` in random programs and all over the library. `random.rs` makes random edits and
compares the answers with those of a server that has just started; `MOSAIC_ROUNDS=2000` makes more of them. `ask.rs` asks without a server, mostly
about programs that somebody is still writing: it types the examples again and looks whether the next word is offered. `speed.rs` measures answers in a
package with 1,000 files: `cargo test --release -p mosaic_lsp --test session speed -- --nocapture`. The real process is tested in
`mosaic_cli/tests/program/lsp.rs`, and together with the parts of the extension in `editors/vscode/test/server.test.mjs`.
