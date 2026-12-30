# mosaic_js

Turns a program (`mosaic_ir`, after `mono` and `opt`) into JavaScript, HTML and CSS. `docs/design/web.md` says what comes out and why.
`runtime/README.md` says in detail what generated code looks like. This file says where things are in this crate.

```text
program ─ Facts ─ Gen ─────────────── Script ─ small ─ write ─ app.js, app.js.map
                   │                    │
                   ├ code/       functions   └ runtime.rs adds what is used of runtime/src
                   ├ code/view/  Plan ─ css/ ─ app.css
                   └ first/ ─ index.html
```

## Where things are

| Place | What it does |
|---|---|
| `src/output.rs` | `generate`, `Options`, `Entry`, the files that come out, addresses of files (`asset_address`) |
| `src/js/` | A tree for JavaScript, its reader (`read`), names (`names`) and printer (`print`, `write`). Nothing in it knows Mosaic |
| `src/runtime.rs` | Reads `runtime/src/*.js` and takes the functions that a program uses. `NEEDS` says which parts (`//? NAME` lines) come with which function |
| `src/code/` | Functions, statements, expressions, values, async code, services, foreign functions, JSON, tests |
| `src/small/` | Makes release scripts smaller, see below |
| `src/css/` | Styles and the style sheet |
| `src/first/` | Runs the script to get the first screen as HTML, see below |
| `src/site/` | The pages of an app (`pages`), what is in their heads (`head`), `404.html`, `sitemap.xml` and `robots.txt` (`files`), links that lead nowhere (`links`), what browsers open with an installed page (`launch`) |
| `src/stage.rs` | The files that a page with scenes loads besides its script |
| `src/parts.rs` | Exported components as elements for pages of others (`Entry::Parts`): their names, what can't cross, `index.d.ts`. `src/code/view/guest.rs` generates them, and has the list of what they can't have yet |
| `src/explain.rs` | `explain`: what each use of the runtime adds to a script. It leaves the parts and functions of one out and looks how much smaller the script is |
| `runtime/` | The runtime itself, with its own tests and hand-written examples |
| `runtime/dom/` | A small DOM for Node, in which test blocks run without a browser, see below |

`src/code/` in more detail:

| File | What it does |
|---|---|
| `mod.rs` | `Gen`: the state of the generator, what is generated when (`Todo`), bodies of functions |
| `expr.rs` | Expressions. `value` gives an expression, `into` puts the value somewhere, `own` makes it the property of who gets it |
| `call.rs`, `make.rs` | Calls and closures; constants, structs, enums, lists, maps and texts with parts |
| `stmt.rs`, `pattern.rs`, `place.rs` | Statements, patterns, and changes of parts of values (`a[i].b = c`) |
| `ops.rs`, `intrinsics.rs` | Operators and conversions, functions of the library that the runtime has |
| `equal.rs`, `json.rs`, `externs.rs` | Functions that are made for a type: equality, order, keys, texts for tests, JSON, foreign values |
| `tasks.rs` | Async functions, tasks, and who gets the hidden parameter `o` |
| `background.rs`, `apart.rs` | Works in the background: in the page, and in web workers, with the script `work.js` and what decides whether a work can leave |
| `testing.rs` | The list of the tests, with what each has after `with` |
| `members.rs` | Cells, functions and effects of components and services |
| `members/cells.rs`, `members/services.rs` | What the code of an instance knows about its cells; whole services, and calls of them |
| `calls.rs` | Which cells of services functions read, also through other functions |
| `locale.rs` | Functions that need the tables of languages, and the constant with those that a program uses |
| `constants.rs`, `types.rs` | Constants of modules, questions about types |
| `needs.rs` | What in a program needs a script (`Output::needs`), and who asks for a part of the runtime |
| `view/` | Views, see below |

`src/small/` goes through a finished script, only in release:

| File | What it does |
|---|---|
| `inline.rs` | A variable that is used once is replaced by its value, if nothing in between can change it |
| `known.rs` | A result that is made and taken apart in the same place is never made |
| `join.rs`, `settle.rs`, `expr.rs` | Statements become expressions, declarations join, conditions get shorter |
| `count.rs` | How often each variable is used |

`src/js/read/` has the reader's lexer and statements, `src/js/print/` the printer's literals and statements.

## Rules inside `Gen`

- `out` has the statements up to the current point. An expression that needs statements puts them there, and gives an expression for its value.
- Who needs several values uses `values`. It keeps their order when a later one has statements or changes what an earlier one reads.
- `Want` says what happens to a value: it is only read, kept in a variable, or stored in something else. `Held` says whether somebody else has it
  too. `own` compares the two and copies or marks the value if it has to. No other place decides that.
- Each check that may stop the program is a call with the place of the source in `Call::at`. Traps are found by that place, so no pass may lose it.
- A question about ranges, last uses or changes goes to `mosaic_ir::proofs` and `mosaic_ir::uses`. They know expressions by their address, so
  the program must not be copied in between. Ranges are only looked for in release, because that takes longer than everything else together. In dev
  every operation that could stop the program has its check.
- What can't be generated goes to `Gen::missing` with its place. `generate` gives the list as an error.
- `Entry::Tests` gives a script that exports `tests`, a list of `[name, function, with]`, and `runTest(function, with)`. It has other functions for services (`in_test` in `intrinsics.rs`), and `TestClock` and `TestRandom` in place of the clock and the random
  numbers. `mono` must have run with `tests`, so that both are still there.
- A kernel always runs its reference. Functions of `Lanes` exist only inside of its other versions, so they are never reached.
- Everything is generated in the order of the program or of its first use, and never in the order of a hash map.

## Views

`runtime/README.md` says what the generated code of views looks like. It is made in two passes:

1. `view/plan.rs` looks at the whole program: every node and every call of a component that can be shown (`plan/search.rs`), what can be directly in
   what and what is never there together (`plan/items.rs`, and `plan/loose.rs` for views that are values), which element each node is
   (`element.rs`, `plan/elements.rs`), which components are measured or fill the window (`plan/sizes.rs`), and the style of each node for `css/`.
   Then the style sheet is finished, and all classes are known.
2. `view/component.rs` generates a function for each component, `(up, …properties, …events) => instance`.

| File | What it does |
|---|---|
| `view/mod.rs` | `Frame`: the statements of one block, sorted into `first`, `make`, `update` and `last` |
| `view/component.rs` | Instances, blocks and their properties |
| `view/lets.rs` | `let`s of blocks, and which of them are only computed when a view asks |
| `view/uses.rs` | Calls of components, and what a call gives to the root of the component |
| `view/attrs.rs`, `view/meaning.rs` | Nodes: classes and values of styles; attributes, ARIA, focus, links |
| `view/html.rs` | Templates, and variables for the nodes in them |
| `view/place.rs` | `if`, `match`, `for` and slots: places whose content changes |
| `view/values.rs` | Views as values, `render`, routes |
| `view/events.rs`, `view/silent.rs` | Handlers, and which of them do nothing |
| `view/special.rs` | Text fields, pictures, icons, scrolls, layers, `theme:`, `enter`, `exit` and `animate` |
| `view/space.rs` | Scenes and the things in them: their values as numbers, and what else differs from flat views |
| `view/attached.rs` | Gestures, and what fills a `layout`, a `draw` or a platform view |
| `view/surroundings.rs` | Contexts, themes, the size and states of a component, `mount` and `watch` |
| `view/facts.rs` | What is asked about the whole program, such as which properties ever change |
| `view/start.rs` | The start of an app or of tests, `index.html`, windows |

Some rules:

- A cell gets a bit only if something that can change it is there and something reads it. A piece of `update` runs when one of its bits is set, and
  with `-1` when the block is made. So there is no second code for the first time.
- What is generated for a node that a piece makes (`is_late`) goes into pieces after it, never into `make`.
- A place knows whether it is where the root of a component is (`at_root`). Only there `self.width` is measured, and only there a call can add
  arguments. A view that is a value (`let x = { … }`) is at the root if a place at the root shows it, wherever it is written.
- A component that is all of the window knows its size from the start: that of the window. Every other one shows what depends on `self.width` only after
  the browser has measured it, so this part isn't in the first screen either.
- A property that never gets another value has no bit, and is read like a constant. `facts.rs` finds out which ones do. A code that reads locals of the
  code around it, as those of views that are values do, counts as one that changes, and so does one that reads tokens that depend on the theme.
- A condition between tokens (`if on { color.accent } else { color.line }`) gives their names, `var(--color-accent)`, and doesn't follow the theme. What
  is calculated from a token follows it, also through a `computed`.
- What a program sets for all four sides alike (`border`, `pad`, `radius`) is one assignment (`css/print.rs`, `sides_at_once`).
- Text that this crate writes is read with `read::own_expression`, and never with `read::expression`: only then properties such as `_tag` get their short
  names in release builds.
- What only some calls add to a root (a role, `on click`, `focusable`) is set by those calls. It never decides the element for all of them (`Sure`).

## The first screen

With `Options::prerender`, which release builds have, the pages show something before the script runs. `src/first/` runs the finished script in a small
machine for JavaScript, with nodes but without a layout, and writes the nodes as HTML. The script then takes these nodes instead of making new ones.
So nothing is written down twice, and there can be no node that the script doesn't expect: this is checked by running it a second time with the HTML.

- `/` and each `route` without parameters get a file: `about/index.html`. `Output::empty` says which of them are empty, and why.
- `404.html` is for all other places. If `/*rest` shows the same at two places that nobody has, its view is in the file, and the route needs no script.
- What components say with `page(…)` is no part of the script. Where one says more than a title, a second script is made in which all facts stand where the
  titles were (`Options::tells_facts`), and `first::facts` reads them at each place.
- `Redirect` alone in a route is a page that browsers leave by themselves. Where to is what the script puts into the history.
- `Output::broken` has the addresses on the pages that lead to nothing. The build makes errors of them.
- A style sheet of up to 16 kB is inside of the pages, so that they don't wait for a second file. A larger one is `app.css`.
- A page on which nothing can ever happen after its first screen has no script. Links don't count: browsers follow them by themselves. A `Scroll` does,
  for the keys that scroll it before anything in it was pressed. If no page of an app with routes needs a script, and each link leads to one of them or
  out of the program, the browser goes from page to page, and there is no script at all. An app with places that have no page (`/books/:id`), with motion
  when views come or go, with a `watch`, or with something that asks for the places before (`router.history`) keeps its script on all pages, and so does
  one in which anything is live. `Output::needs` says why there is a script.
- What the visitor decides has a likely value, and a condition at the end of the page: nothing is stored, the language is American English, the window
  is 1280 × 800, and it isn't an Apple device. Whoever it isn't right for gets an empty page, as without a first screen. For numbers only
  comparisons become conditions. A program that has to know the exact size, the time, or something random has no first screen.
- Colors for light and dark are both known as long as they end in the style sheet. A program that decides by `theme.is_dark` gets a condition.
- What an async function does before it waits for the first time is part of the first screen, and nothing after that.
- What the machine doesn't know makes an empty page too, and never a wrong one.

| File of `src/first/` | What it does |
|---|---|
| `mod.rs` | `show`: a page for a place, with marks for the runtime |
| `value.rs`, `run.rs`, `ops.rs` | Values, statements and expressions, operators |
| `library.rs`, `text.rs`, `regex.rs` | What JavaScript has for lists, maps, numbers, texts and regular expressions |
| `dom.rs`, `html.rs`, `page.rs` | Nodes, reading and writing them, and what programs see of the browser |
| `visitor.rs` | What depends on the visitor |
| `stops.rs` | Lets the keyboard get to what scrolls sideways, on pages without a script |

Not there yet:

- Exact pictures. `Fidelity::Exact` is an error, and the library has no `Exact { … }` for a part of a page.
- Every component is an instance. One that is used once isn't written into its user, and one without state, effects and blocks isn't made without `o`: the order in which things are
  made and updated (`upTo`) goes by instances, and the gain was estimated at less than 3% of a script.

## Tests

| Test | What it does |
|---|---|
| `tests/random.rs` | Random programs of `mosaic_ir`'s tests against its reference machine: values, output, places of stops |
| `tests/fuzz.rs` | Random programs of `mosaic_fuzz` as text, against what it expects and what the interpreter does |
| `tests/library.rs` | All pure functions of the library and the examples with many inputs, against the interpreter |
| `tests/workers.rs` | Works in web workers do the same as in the page: in Node with threads that stand in for workers (`tests/workers/`), also cancelled, without workers and with random values of all types, and as a whole page in a browser |
| `tests/tests.rs` | Test blocks that show nothing (tasks, services, `with`, the library), against the interpreter. What the services do there is `runtime/src/outside.js` |
| `tests/foreign.rs` | Functions, values, callbacks and objects of a library in JavaScript (`extern js`) |
| `tests/golden.rs` | Small programs and their JavaScript in `tests/golden`: functions, and `list.mos` with views. `UPDATE=1` writes the files. Also that no rule looks for views that are never there together |
| `tests/views.rs` | Programs with views in Chromium against the interpreter: the scenarios of the specification, test blocks, the accessibility tree with all boxes before and after real input, and whether all examples start. `tests/programs/views.mos` has what was wrong once. `values.mos` shows views that are values, whose width decides that of what is around them, and `functions.mos` functions that are values of components. `states.mos` is about `self.hovered` and its like, `stop.mos` about `on stop` of an app. `windows.mos` has several windows in one test. `pages.mos` is there for the first screen: which nodes stay when the script takes them, for four visitors. `MOSAIC_ALL=1` takes all programs. That needs Playwright. The scenarios and test blocks also run in Node with the small DOM, for which nothing has to be installed |
| `tests/leaving.rs` | A view that leaves knows why, in the browser |
| `tests/scenes.rs` | Programs with things in space: the test blocks of the interpreter's own ones pass in Chromium, and pictures of others are equal before and after real input, with the processor and with WebGL. |
| `tests/parts.rs` | Components as elements: what stands in the package (`UPDATE=1` writes it), what is refused and where, and `tests/parts/parts.js` with pages of somebody else, also with hostile styles. `ENGINES='firefox webkit' node parts.js` in the folder of the test tries other browsers |
| `tests/seams.rs` | Rules between the parts, from the program to Chromium, in both builds: themes of parts and what they open, sizes of components that share a view, the first focus, keys that nobody uses, links from strangers, pictures |
| `tests/css` | The style sheets alone. Random trees have their boxes where the layout engine puts them (`MOSAIC_TREES`, 3,000 usually), and random pages look in every state as if the values of that state were written down (`MOSAIC_PAGES`, 60 usually). `MOSAIC_SEED=700000` tries others, and a failure says which seed it was |
| `tests/runtime.rs` | The runtime read and written by this crate still passes its own tests |
| `tests/measure.rs` | Prints sizes and the time for a program of 50,000 lines: `cargo test --release -p mosaic_js --test measure -- --ignored --nocapture` |

`SEEDS=20000 FIRST_SEED=5000` tries more random programs. A failure says which seed it was and where the script is.
`RUN=name` lets two runs of the same test work at the same time, each in its own folder.

`tests/browser/` runs what was built, also by hand: `node run.mjs tests <folder> [part of a name]` runs test blocks, `node run.mjs open <folder>`
says what the console says, and `node shows.mjs <folder> 900x700 'click button "Save"; press enter'` prints what assistive technology gets.
`node first.mjs <folder> / /about` says for each place and visitor whether the page looks the same before and after the script, and how many elements stay.
`cargo run -p mosaic_js --example build -- <file> <folder> --dev --tests` makes such a folder.

### Without a browser

`node runtime/dom/run.mjs <folder>...` runs the same test blocks in Node, each with an empty page and a copy of the program of its own, and prints JSON: a line for each folder.
Nothing has to be installed. `PART=<part of a name>` chooses tests.

| File | What it does |
|---|---|
| `nodes.js` | Nodes, attributes, `style`, events with their way down and up, the focus, text fields, and HTML that a program has written |
| `select.js` | Selectors |
| `styles.js` | What the style sheet says about an element: order of the rules, `var()`, what is inherited, media queries |
| `boxes.js` | About where things are |
| `window.js` | `install()`: everything else that programs expect, and an empty page |

What differs from a browser:

- There are no fonts. A letter is 8 px wide, a line as high as the style says. Rows, columns, boxes and grids are laid out with their gaps, padding, alignment and shares, but without
  the finer rules of CSS. A test that asks for an exact place needs Chromium or the interpreter.
- Nothing moves, pictures aren't loaded, drawings go nowhere, and scenes don't get the module that says what is where in them. Observers of sizes never call, because the test functions of the runtime ask for sizes themselves.
- `document.elementFromPoint` isn't there, so a click goes to the view that is meant, also when another one lies in front of it. Only modal layers are known to be in front.
