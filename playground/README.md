# The playground

A page where anybody tries Mosaic without installing it. Everything is computed in the browser: the compiler is a WebAssembly module, and no program is ever sent anywhere.

```sh
rustup target add wasm32-unknown-unknown
node playground/build.mjs                    # makes playground/mosaic.wasm and playground/made, in about a minute
node playground/build.mjs --show             # makes playground/show.wasm, in which programs run, in some minutes
node playground/serve.mjs                    # http://127.0.0.1:8080
node --test playground/test/*.test.mjs       # tests all of it
node playground/page.mjs --out site          # puts what a server needs into the folder site
```

| Place | What it is |
|---|---|
| `build.mjs` | Builds the module from [`crates/mosaic_play`](../crates/mosaic_play) and says how large it is. `--dev` builds faster, `--show` makes the module in which programs run and which has the generator for the web, `--web` adds only the generator, `--fast` makes it for speed instead of size, for the preview in an editor, `--parts` says where the bytes are |
| `page.mjs` | Makes `made/`, which the page takes from other folders: the colors from `editors/prism`, the icons from `std/icons` (a few for the page, and all of them for whoever looks at one), the programs from `programs/` and `examples/`, the logo from `branding/`. `build.mjs` calls it. After a change in one of these, `node page.mjs` is enough |
| `preview-speed.mjs` | Says how long a changed letter takes until its picture is there, in the package of about 50 files that `many.mjs` makes out of the examples |
| `serve.mjs` | A small server for trying it |
| `index.html`, `style.css`, `page/` | [The page](#the-page) |
| `programs/` | The small programs to begin with, one idea each. The number in the name is their place in the list, and the first line says what they show |
| `parts.mjs` | Says where the bytes are, for any module with names |
| `mosaic.wasm` | The module. It isn't in the repository |
| `show.wasm` | The same with the interpreter, the engine and two fonts, for [programs that run](#programs-that-run). It isn't in the repository either |
| `compiler/index.js` | **What the page uses**: a class whose functions give promises. All types are in it, as JSDoc |
| `compiler/worker.js` | The thread that the compiler runs on |
| `compiler/stage.js` | **What the page uses to show a program**: a class with a canvas |
| `compiler/player.js` | The thread on which a program runs |
| `compiler/module.js` | The module without a thread: `open(module).ask({ do: 'check', … })`. For tests, and for Node |
| `speed.mjs` | Says how long checking 200 lines takes, in Node and in Chromium |
| `typing.mjs` | Says how long a key takes until it is painted, in Chromium |
| `asking.mjs` | Says how long hover, completion and signatures take in the module after a letter, in programs with 50, 500 and 5,000 lines |
| `test/` | Tests of the module, of `compiler/` and of the page, in Node and in Chromium |

Everything here is served as it is, from any folder: there are no packages. The server should send `mosaic.wasm` as `application/wasm`, because Chromium keeps the optimized code for the next visit only then, which makes the first check take 50 ms instead of 250. And it should compress it with brotli. It works without both.

The tests in Chromium, `typing.mjs` and the second half of `speed.mjs` need [Playwright](https://playwright.dev) with a Chromium, wherever it is: `NODE_PATH=<folder> node --test …`. Without it they are skipped, and the output says so.

## The page

| File in `page/` | What it does |
|---|---|
| `main.js` | Puts everything together, and has what doesn't fit anywhere else |
| `editor.js` | The editor: a text field with invisible letters over a colored copy. The copy only has the lines that can be seen, and some around them |
| `text.js` | What keys do to a text: indentation, comments, brackets, moving lines. Functions without a page |
| `history.js` | Undo. That of the browser forgets everything when a fix changes the text |
| `colors.js` | Colors with the grammar for Prism. After a change it only looks at the lines that can be different |
| `problems.js`, `fixes.js` | The list of problems, and what a fix changes, in one line |
| `complete.js`, `match.js` | [The list of what can stand here](#what-the-page-knows-about-a-place), on a phone the row above the keyboard, and which names the typed letters fit |
| `snippet.js`, `places.js` | Texts with places to fill in, and going from one to the next |
| `signature.js` | The arguments of the call that the caret is in |
| `hover.js`, `links.js` | The card about a name, and names as links while Ctrl or Command is held |
| `library.js` | Files of the library, for reading |
| `words.js`, `drawings.js`, `near.js` | Documentation as elements of the page, the pictures of icons, and where a card has room |
| `preview.js` | [The program that runs](#programs-in-the-page), with its console |
| `result.js` | Outline, formatted text, and what the generator makes |
| `programs.js`, `keep.js` | The menu of programs, and what stays in this browser |
| `address.js` | Programs in the address |
| `split.js`, `dom.js`, `theme.js` | Borders that can be moved, small helpers, light and dark |

**Without `show.wasm`** the page has no *Preview* and no *Output*, and the rest works. `made/about.js` says how large it is, or 0, so run `node page.mjs` after building it.

**Typing** never waits for the compiler. The program is checked with every key, and the list and the lines under mistakes change 0.4 s after the last one, because half a word is always a mistake. Until then the marks move with the text. After a fix they change at once.

### What the page knows about a place

Hover, definitions, completion and signatures are answers of the language server, which is in `mosaic.wasm`: [`ask`](#the-compiler-in-the-page) puts its messages into the same queue as the checks, before those that wait. Without `ask` in the module, the page has none of this, and the rest works.

- **A key never waits for an answer.** Of the questions of a kind only the last one is asked. The list that is there gets shorter with each letter without asking.
- **Nobody gets a word that they didn't choose.** *Enter* only takes an entry that was chosen with the arrows or that came with Ctrl+Space, and is a line break otherwise. *Tab* takes the first one, which has a quiet mark. The documentation is only there beside an entry that was chosen.
- *Escape* closes the list, and then it stays away for this word. One undo takes back an entry together with its import.
- **While an input method writes**, for example Japanese or an accent, there is no list on a computer. Keyboards on a phone write every word in this way, so there it counts as typing.
- **On a phone** the entries are a row at the lower edge, above the keyboard, in place of the head of the problems. A list at the caret would cover most of what is left of the text. There is no card about a name: a long press selects a word there, and the menu of the system would lie over it.
- **The card** is above or below the word and never over it. It comes after a rest of the pointer and stays while the pointer is in it. Ctrl+K Ctrl+I opens it at the caret, and once more goes into it. The words are also read aloud.
- **Definitions in the library** open the file over the program, for reading only. *Back*, the way back of the browser and its gestures go through the places one by one, and *Escape* goes to the program at once.
- **Documentation is Markdown, and none of it ever becomes HTML.** Pictures in it are SVG in a `data:` address, which the page isn't allowed to load. `words.js` makes elements out of the few parts of SVG that it knows.
- **Icons** have no drawings in `mosaic.wasm`, so it stays small. The page loads `made/drawings.js` when somebody looks at the first one.

**What stays in this browser** are the programs that somebody has changed, each with a name of its own in `localStorage`, at most 50, and the theme and the sizes of the panes. If one is changed in two tabs, both are kept. Opening an example or an address never replaces something that somebody wrote. Where the browser forbids `localStorage`, the page says so.

**Rules for the page** are in its `Content-Security-Policy`: only files of the site that it is on, no scripts in the HTML, no addresses anywhere else. A `<meta>` says this for the page and not for its threads. A server that can send headers should send the same ones with every file, those in `compiler/` too. Programs don't need this rule: the module gets no function of the browser, so there is nothing that a program could call.

**Browsers**: Safari from 17.5, Firefox from 125, Chrome and Edge from 123 on. Older ones get a sentence that says so.

### Programs in the address

`#1.` and then the program, packed with zlib and written in the letters of base64url. `#0.` is the same without packing, for browsers that can't. `#todo` opens the example with this name. The number is the version, and a page that doesn't know it says so. Addresses are only made when somebody presses *Copy link*, or with `mosaic share a.mos`, which has the same form and the same limits (`crates/mosaic_tools/src/share.rs`). Browsers don't send what is after `#`, so no server ever sees a program.

Packed programs can have 64,000 characters, and unpacked ones 300,000. Unpacking stops there, so a small address can't fill the memory. zlib has a checksum, so an address that lost its end is noticed.

**A program from an address is shown and checked, but it only runs after a press on *Run*.** It can reach nothing, but it could look like something that it isn't, on a page that people trust. The visitor's own programs and the examples run by themselves.

### Programs in the page

`preview.js` gives a program to a [`Stage`](#programs-that-run), which paints it into a canvas. The program is data for an interpreter on a thread of its own: it has no way to the page, to the network or to what this browser keeps. What it says is only ever shown as text, at most 2000 characters of it at once. An address that it wants to open is a button in the console, with the whole address and the name of the site by itself. It can copy a text when somebody has just pressed something in it.

- **With each change it goes on where it was.** What it remembers stays, and the page names the states that had to begin again. While there are errors, the program from before stays. *Run again* begins anew, and so does another program from the menu. The square beside it ends the program.
- **One component in place of the app**: the list beside *Run again* has all that can be shown alone. If the chosen one is gone, the app is there again.
- **Loops that never end** don't stop the page, in no browser. After 4 questions in 4 seconds without an answer the program is ended, and the page says so. A page that was asleep has asked nothing meanwhile, so that ends nobody.
- **Memory**: a program that needs more than 512 MB is ended after its next picture, and the module can't have more than 1 GB.
- **`show.wasm` is loaded when the preview is seen for the first time.** Everything else works meanwhile, and the page says how much is there.
- ***Output*** shows what the generator for the web makes, with names and lines for people. The size at the top is that of the small form, which is what browsers get.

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
| `compile(files, { dev, run, component })` | The page that the program becomes: see [below](#compile) |
| `ask(files, method, params, { isLast })` | The answer of the language server to one question, such as `textDocument/hover`, as its protocol has it. A file is `play:///<path>`. `undefined` if there is none, or if there is a newer question with the same method, unless `isLast` is `false` |
| `explain(code)` | What a code such as `type.mismatch` means: `{ title, text, wrong, right }` |
| `interrupt()` | Ends whatever the thread does, and starts another one |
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

`check`, `outline` and `compile` are asked again with every key. Only the last question of each kind counts: the promises of those before it give `undefined`, at once, and the compiler skips those that it hasn't begun yet. So a page can ask whenever something changes, without a timer, and only has to look whether there is an answer. `fix`, `apply` and `format` are always done, in the order in which they were asked. One that takes much longer than others did, and at least 2 seconds, is given up for the newer one: its program may be in a loop that the newer one corrects.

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

The generator is in `show.wasm`: ask the `Stage`, which has a thread for it. `mosaic.wasm` gives the last of these answers for every program that is right:

```js
{ ok: true, html, css, js, page, packages: [], sizes: { html, css, js } }        // it is there
{ ok: false, errors, warnings, fixable, diagnostics }                            // the program has errors, as from `check`
{ ok: false, reason: '…', missing: [{ what, file, line, column, from, to }] }    // this can't be made yet
```

- `missing` can be empty, and what is about the whole program has no place, only `what`.
- `html`, `css` and `js` are the files `index.html`, `app.css` and `app.js` as `mosaic build` writes them. They are for showing.
- `page` is all of it in one document, for the `srcdoc` of a frame with `sandbox="allow-scripts"`. Such a document has no address, so a program with routes begins at `/`, and going from place to place works without one.
- `packages` are the names and addresses that the script imports, which a page would have to get from somewhere.
- `sizes` are bytes, without compression.

**What gets a page:** the `app`, or `component`, one of them by its name or path. Without an `app` and without saying anything it is the function `main`, if there is one, or else the component that `show` takes: the last one that is exported, or else the last one. Unlike `show`, it needs a default for each of its properties, and the answer says which one has none.

**Functions run too**: `run` is the name of one that has no parameters and gives nothing. The answer then has `run`, `html` is empty, and `page` calls the function. What it prints goes to `console.log`.

## Programs that run

```js
import { Stage } from './compiler/stage.js';

const stage = new Stage(element, { heard: ({ printed, stopped, stuck }) => { /* … */ } });
const answer = await stage.show(files, { dark: true });
```

`show` runs the `app` of the program, or one of its components, inside of `element`, painted into a canvas that is always as large as it. The interpreter runs it and the engine paints it, the same as in tests and in windows of a desktop, so every view and every component of the library works today, without the generator for the web. `show.wasm` is only loaded when somebody makes a `Stage`.

| `show(files, { component, dark })` gives | When |
|---|---|
| `{ ok: true, component, components, lost }` | It runs. `component` is the one that is shown, or `null` for the app, and `components` are all that can be, by their paths, such as `cards.row.Row`. `lost` are states that had to begin again: `[{ name, why }]` |
| what `check` gives | It has errors. What was shown before goes on |
| `{ ok: false, reason, missing: [] }` | There is nothing to see, because it has no `app` and no component, or not the one that was asked for. What was shown before goes on |
| `undefined` | `show` was called again meanwhile, as with [`check`](#what-is-out-of-date) |

- **Without `component`** it is the `app`, with its themes, its services and its first window. A program without an `app` shows the component from before, or else the last one that is exported, or else the last one. Properties that need a value get one that fits their type.
- **A changed program goes on** where it was: call `show` again with the new texts after every change, and everything that a component remembers stays, as long as the state has the same name and type. What it loads is loaded again, and each `mount` runs again. With another `dark` it begins anew.
- **`heard`** gets what the program says, whenever there is something: `printed`, a list of lines; `stopped`, the reason why it doesn't go on, `{ message, file, line, column, from, to }`; `stuck`, if it was ended because it didn't answer for 4 seconds; `open`, an address that it wants to open, which the page can show or leave; `title`, the name of its window. After `stopped` and `stuck` the last picture stays or is gone, and the next `show` begins anew.
- **It can reach nothing.** The program is data for the interpreter and not code of the page: no network, no files, no storage, no cookies, no DOM, whatever it tries. So it needs no frame, and a program out of an address can do no more than paint and print. A copy to the clipboard only happens within a second after a key or a click in it.
- **A loop that never ends** doesn't stop the page in any browser, because it is on a thread of its own.
- **Keys** go to the program while it has the focus, also Tab. After Escape, the next Tab leaves it, as in the editor.
- **`compile(files, { dev, run, component })`** makes HTML, CSS and JavaScript of a program: see [above](#compile). `show.wasm` has the generator, and `mosaic.wasm` doesn't, so ask a `Stage` and not a `Compiler`. It has a thread of its own, which begins with the first question, so the program that runs doesn't wait. If the generator stops or takes longer than 10 s, which a few large programs still cause, the answer has a `reason`, and the program goes on.
- **For editors**: [the panel in Visual Studio Code](../editors/vscode/README.md#preview) uses the same `Stage`. With `stage: true`, `show` has stand-ins for what isn't there, takes what somebody can choose, such as `theme` and `props`, and says what there is to choose: `Showing` and `Choices` in `compiler/index.js`. `at(x, y)` gives the view at a place, with its line and its area. `zoom` is for a page that shows the program smaller than it is. And a page that can't load files as threads gives `thread` and `module` to `new Stage`.
- `stop()` ends the program. What is loaded stays, and the next `show` begins anew.
- `close()` takes everything away.

What it can't do: assistive technology sees only one field with a name in it, and not the program. The pictures of addresses aren't loaded. And a browser without `OffscreenCanvas` (Safari before 16.4) can't show anything: then `new Stage` throws.

## The module by itself

`crates/mosaic_play` has the documentation of its requests, which are the functions above in JSON, and of its exports. `mosaic.wasm` imports nothing, and `show.wasm` three functions with which the browser paints emoji, as its fonts have none. Both have no thread, no clock and no files, and work in every browser with WebAssembly of 2022 or later.

`mosaic.wasm` can be started anywhere. `show.wasm` has more than 8 MB, and Chromium starts such a module on the thread of the page only with `WebAssembly.instantiate`, which `open` in `compiler/module.js` doesn't use. `Stage` has a thread for it.

New requests and new fields can come at any time, and `ready` lists the requests that there are. `interface` only grows when something that is there changes, and then `compiler/index.js` says that page and module don't fit.
