# mosaic_js

Turns a program (`mosaic_ir`, after `mono` and `opt`) into JavaScript, HTML and CSS. `docs/design/web.md` says what comes out and why.
`runtime/README.md` says in detail what generated code looks like. This file says where things are in this crate.

```text
program ─ Facts ─ Gen ─────────────── Script ─ small ─ write ─ app.js, app.js.map
                   │                    │
                   ├ code/ functions    └ runtime.rs adds what is used of runtime/src
                   ├ views  (open)
                   └ css/   style sheet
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
| `runtime/` | The runtime itself, with its own tests and hand-written examples |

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
| `testing.rs` | The list of the tests, with what each has after `with` |
| `members.rs` | Cells, functions and effects of components and services, and whole services |
| `locale.rs` | Functions that need the tables of languages, and the constant with those that a program uses |
| `constants.rs`, `types.rs` | Constants of modules, questions about types |
| `views.rs` | The door to the generator of views |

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

## For the generator of views

These places are open:

- `Entry::App` in `src/output.rs`: the start of an app, its files, prerendering, the base path. `Options::prerender`, `base_path` and `fidelity` aren't
  read by anything yet.
- `src/code/views.rs`: a function for each thing in code that needs views: tokens, themes, views as values, `render`, handlers of events, and the
  functions of the library for windows and canvases, and `dark`, `theme` and the like after the `with` of a test.
- `Gen::missing`: `views.rs` uses it now. Nothing should be left of it at the end.

A component is a function `(up, …properties) => …`, and so is a service. `Gen::instance` in `members.rs` makes one without views, and shows the order:

1. `open(comp, o)` begins the body of an instance. `cells()` gives what is known about its cells.
2. `cells().bind(cell, read)` says how a cell is read, for properties and for what a block gives (`for`, `if let`, loaded parts).
   `cells().set_bits(cell, bits)` says what is told to views when it changes.
3. `declare_cell(cell)` for each cell that belongs to the block, in order. `declare_functions()` puts functions that were used so far.
4. `code(Some(comp), code, want)` for the code of a property or style. `sources(comp, cell, seen)` gives the bits that a cell depends on.
5. `declare_effects(comp)` for `mount`, `watch` and the like, then `close(outer)`, which gives the statements.

`context_name(id)` and `service_name(id)` say under which name `provide`, `setContext` and `serve` have to put a context or service, and
`default_maker(comp)` gives the function that makes an implementation with its default properties.

`Gen::of_runtime(name)` and `Gen::call(name, args, at)` use the runtime. `Gen::same(ty)` gives the function that says whether a value has changed.

## Tests

| Test | What it does |
|---|---|
| `tests/random.rs` | Random programs of `mosaic_ir`'s tests against its reference machine: values, output, places of stops |
| `tests/fuzz.rs` | Random programs of `mosaic_fuzz` as text, against what it expects and what the interpreter does |
| `tests/library.rs` | All pure functions of the library and the examples with many inputs, against the interpreter |
| `tests/tests.rs` | Test blocks that show nothing (tasks, services, `with`, the library), against the interpreter. What the services do there is `runtime/src/outside.js` |
| `tests/foreign.rs` | Functions, values, callbacks and objects of a library in JavaScript (`extern js`) |
| `tests/golden.rs` | Small programs and their JavaScript in `tests/golden`. `UPDATE=1` writes the files |
| `tests/runtime.rs` | The runtime read and written by this crate still passes its own tests |
| `tests/measure.rs` | Prints sizes and the time for a program of 50,000 lines: `cargo test --release -p mosaic_js --test measure -- --ignored --nocapture` |

`SEEDS=20000 FIRST_SEED=5000` tries more random programs. A failure says which seed it was and where the script is.
`RUN=name` lets two runs of the same test work at the same time, each in its own folder.
