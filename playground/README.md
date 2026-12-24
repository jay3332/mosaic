# The playground

A page where anybody tries Mosaic without installing it. Everything is computed in the browser: the compiler is a WebAssembly module, and no program is ever sent anywhere.

```sh
rustup target add wasm32-unknown-unknown
node playground/build.mjs                    # makes playground/mosaic.wasm, in about a minute
node --test playground/test/*.test.mjs       # tests it
```

| Place | What it is |
|---|---|
| `build.mjs` | Builds the module from [`crates/mosaic_play`](../crates/mosaic_play) and says how large it is. `--dev` builds faster, `--web` takes in the generator for the web, `--parts` says where the bytes are |
| `parts.mjs` | Does the latter, for any module with names |
| `mosaic.wasm` | The module. It isn't in the repository |
| `compiler/index.js` | **What the page uses**: a class whose functions give promises. All types are in it, as JSDoc |
| `compiler/worker.js` | The thread that the compiler runs on |
| `compiler/module.js` | The module without a thread: `open(module).ask({ do: 'check', … })`. For tests, and for Node |
| `speed.mjs` | Says how long checking 200 lines takes, in Node and in Chromium |
| `test/` | Tests of the module and of `compiler/`, in Node and in Chromium |

Everything here is served as it is: there are no packages, and nothing has to be put together. The server should send `mosaic.wasm` as `application/wasm`, because Chromium keeps the optimized code for the next visit only then, which makes the first check take 50 ms instead of 250. And it should compress it with brotli. It works without both.

The tests in Chromium and the second half of `speed.mjs` need [Playwright](https://playwright.dev) with a Chromium, wherever it is: `NODE_PATH=<folder> node --test …`. Without it they are skipped, and the output says so.

## The compiler in the page

```js
import { start } from './compiler/index.js';

const mosaic = start();                               // loads the module on a thread of its own
const files = { 'main.mos': 'const a: int = b\n' };   // a program: paths and texts

const found = await mosaic.check(files);
if (found) for (const { message, line, from, to, fixes } of found.diagnostics) { /* … */ }
```

`start` returns at once, and questions can be asked at once: they wait until the module is there. Each question has the whole program with it. The compiler parses only the files that are different from the last time.

| Function | Gives |
|---|---|
| `ready` | A promise for what the module is: `{ version, interface, web, requests }`. `web` says whether `compile` can make pages. Rejects if there is no module |
| `check(files, { limit, first })` | `{ ok, errors, warnings, fixable, diagnostics, omitted }`, at most `limit` problems, or 50 |
| `fix(files, { likely })` | Makes every fix that is certain, or with `likely` also guesses: `{ fixed, changed }`, and what `check` gives for the new texts |
| `apply(files, fix)` | Makes one fix out of `diagnostics[…].fixes`: `{ ok, changed }` |
| `format(files, { file })` | `{ ok, changed }`, and what `check` gives if there are syntax errors. Files that have some stay as they are |
| `outline(files, { file })` | What the program declares: `{ name, files: [{ file, declarations: [{ kind, name, signature, line, from, to, parts }] }] }` |
| `compile(files, { dev })` | The page that the program becomes: see [below](#compile) |
| `explain(code)` | What a code such as `type.mismatch` means: `{ title, text, wrong, right }` |
| `close()` | Ends the thread |
| `stop()` | Lets the compiler stop as if it had a mistake, to try what the page does then |

`start({ progress: bytes => … })` hears how much of the module is there while it is loading, counted without compression.

### Problems

```js
{ file: 'main.mos', line: 1, column: 16, end_line: 1, end_column: 17,   // for people: from 1, in characters
  from: 15, to: 16,                                                     // for JavaScript: text.slice(from, to)
  code: 'name.unknown', severity: 'error',                              // or 'warning', 'info'
  message: 'there is no name `b` here',                                 // code is between ` and `
  notes: ['…'],                                                         // more to know, if there is any
  related: [{ file, line, column, end_line, end_column, from, to, message }],   // other places, if there are any
  fixes: [{ title: '…', certain: true, edits: [{ file, from, to, text }] }] }   // the best one first, if there are any
```

- This is the form of [`mosaic check --json`](../docs/design/tools.md#diagnostics-as-data) with `from` and `to` added to every place. Edits also have `start` and `end`, which count bytes and are of no use here.
- The most basic problems come first, so they are not in the order of their places.
- An empty place (`from === to`) is possible, also at the end of the text.
- A `related` place can be in the library, `std/…`, which the page doesn't have.
- Some problems have more fields, such as the values with which a proof fails.

### `changed`

`fix`, `apply` and `format` give the files that are different now:

```js
{ file: 'main.mos', text: 'the whole new text', changes: [{ from: 6, to: 7, text: '' }] }
```

`changes` are the small pieces that make the new text out of the old one, in order, with places in the old one. A page that puts them into its editor from the last to the first keeps the cursor, the selection and the history of what can be undone.

If somebody has typed while the answer was on its way, it is about a text that isn't there any more: compare, and leave it.

### What is out of date

`check`, `outline` and `compile` are asked again with every key. Only the last question of each kind counts: the promises of those before it give `undefined`, at once, and the compiler skips those that it hasn't begun yet. So a page can ask whenever something changes, without a timer, and only has to look whether there is an answer. `fix`, `apply` and `format` are always done, in the order in which they were asked.

### When there is no answer

Then the promise rejects with a `CompilerError`, whose `kind` says why:

| `kind` | Why | After that |
|---|---|---|
| `start` | The module can't be loaded, or doesn't fit to the page | Nothing works, and `start()` has to be called again |
| `question` | The question makes no sense, such as a file that is called `main.txt`. `hints` has what to do about it | Goes on |
| `stopped` | The compiler has a mistake, and `message` says where, or the program is nested too deeply for the browser | Goes on, with a new module |
| `time` | It took longer than 10 seconds, or than `start({ longest })` says | Goes on, with a new thread |
| `closed` | `close()` was called | |

What is wrong with a program never rejects: that is what the answer is about.

The module is stopped by WebAssembly itself when something goes wrong in it, and what is in it then is of no use. Nothing is lost with it, because each question has everything that is needed. The compiled module is kept, so a new start takes about as long as the first check.

### `compile`

The generator for the web isn't finished, and until it is, every program without errors gets the last of these answers. Their form stays:

```js
{ ok: true, html, css, js, page, packages: [], sizes: { html, css, js } }        // it is there
{ ok: false, errors, warnings, fixable, diagnostics }                            // the program has errors, as from `check`
{ ok: false, reason: '…', missing: [{ what, file, line, column, from, to }] }    // this can't be made yet
```

- `missing` can be empty, and what is about the whole program has no place, only `what`.
- `html` is what is in the `<body>` before the script runs, `css` the style sheet, and `js` an ES module. They are for showing.
- `page` is all of it in one document, for the `srcdoc` of a frame with `sandbox="allow-scripts"`.
- `packages` are the names and addresses that the script imports, which a page would have to get from somewhere.
- `sizes` are bytes, without compression.

## The module by itself

`crates/mosaic_play` has the documentation of its requests, which are the functions above in JSON, and of its exports. It imports nothing, has no thread, no clock and no files, and works in every browser with WebAssembly of 2022 or later.

New requests and new fields can come at any time, and `ready` lists the requests that there are. `interface` only grows when something that is there changes, and then `compiler/index.js` says that page and module don't fit.
