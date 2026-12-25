# mosaic_c

Turns a program into C and builds it. The input is the IR of `mosaic_ir` after `mono`, `opt` and `style`. The design is in
[native.md](../../docs/design/native.md). What the C has to look like, with every rule about owners, is in
[the README of the core](runtime/README.md).

```rust
let output = mosaic_c::generate(&program, project.sources(), &options);  // C files, or problems
Build { options: &options, output: &output, extra: &[], link: &[], include: &[], folders: &[], cache, program }.run()?;
```

`cargo run -p mosaic_c --example c -- file.mos [release] [name]…` prints the C of a file, and `--example ir` its IR. `--example speed` measures how
long each step takes for a large random program.

## How it is divided

| Files | What they do |
|---|---|
| `lib.rs` | `generate` and `generate_with`, which also takes a `Host` |
| `context.rs` | `Cx`: the program and everything that is known about it. `Options` |
| `analysis.rs` | Who calls whom, which functions can stop or call themselves, and which parameters take the owner over |
| `known.rs` | Which checks can't fail. A build for development doesn't ask, because finding that out takes most of the time |
| `names.rs`, `items.rs` | Names in C. `Item` is one piece of a C file: a type, a function, an operation of a type |
| `file.rs` | Puts pieces into files. A piece is written right before the first one that needs it, so nothing is written that isn't used |
| `parallel.rs`, `maps.rs` | Work on several processors. Quick maps |
| `types/` | `layout`: how each type looks in C. `define`: its declaration. `owners`: keep, drop, copy and set. `ops`: `==`, order, hash. `json`. `pack`: for Rust and JavaScript. `show`: for tests |
| `code/` | Function bodies; see below |
| `services.rs` | Which functions a call of a service runs, where the library's own answer is only a function |
| `host.rs` | The trait `Host`: everything that needs an instance of a component |
| `driver/` | Finds a compiler, compiles in parallel with a cache, links, and says what is missing. `rust` lets cargo build what is written in Rust |
| `target.rs` | Systems and processors |
| `runtime/` | The core in C, with its own README and tests |

Functions are translated each on its own, many at the same time. The result is text and a list of `Item`s that it needs. `Pieces::need` in
`file.rs` then writes these.

### `code/`

`Fun` in `mod.rs` is the body that is being translated. It writes statements to `out` and gives a `Val` for each expression: a text in C, how
strong it binds (`prec`), who owns the value (`Own`), and what evaluating it does (`Fx`).

- **`Own`** says what has to happen with a value: `Plain` has no owner, `Static` is never counted, `Lent` belongs to someone else,
  `Given` belongs to us and must be stored, given away or dropped, and `Slot` is in a variable that is dropped at the end of its scope.
  `owned` makes a value that can be given away, `hold` puts one into a variable that is dropped later.
- **`Fx`** says what a text does when it runs: what it reads, what it changes, whether it can stop. C evaluates arguments in any order, so
  `operands` in `args.rs` puts values into variables when the order would show. Never put two texts together without asking there.
- **Rounds.** Some choices are only known at the end of a function: whether a variable is used after an `await` and has to be in the frame, or
  whether a `goto` label is used. Then `again()` is true, and the function is translated once more. So nothing may be sent out of a
  `Fun` before it is finished.
- **`#line`.** `mark` writes a line that starts with U+0001. `file::finish` turns it into `#line`.

| File | |
|---|---|
| `value.rs`, `args.rs`, `flow.rs` | `Val`, evaluating several things in order, and where an `await` or a jump is |
| `function.rs`, `call.rs`, `closure.rs` | First lines, parameters, thunks and defaults. Calls. Function values |
| `expr.rs`, `binary.rs`, `text.rs`, `constant.rs` | Expressions, operators, putting texts together, static data |
| `branch.rs`, `looping.rs`, `pattern.rs` | `if`, `match`, `?`, loops, patterns |
| `opened.rs` | Lists whose items a loop reads or changes: the pointer and the count are taken out of the loop |
| `assign.rs`, `place.rs` | Changing something in its place |
| `task.rs`, `platform.rs` | Async functions as state machines. Services that the platform has |
| `intrinsic.rs`, `lanes.rs`, `kernel.rs` | The library, and kernels |
| `locale.rs` | Functions that write texts in the language of somebody, and the text with the tables that they get |
| `externs/` | Foreign libraries: `c`, `packed` for Rust and JavaScript, and `rust` with the Rust side. `later` is for async functions of all of them, `callback` for function values that they get |
| `tidy.rs` | Finds variables that nothing reads, once a function is finished, so that no compiler warns |

## Views: where to go on

Everything about instances is behind `Host`, and `NoHost` reports it as a problem. The part for views is a type that implements `Host` and
a function that calls `generate_with`:

- `Host::expr` gets every expression about cells, tokens, services, events and views. It has a `&mut Fun`, so it can evaluate parts with
  `fun.expr`, write statements with `fun.stmt`, and ask for pieces with `fun.need`.
- `Host::cell` gives the place of a cell, and `Host::changed` writes what follows a change, such as setting dirty bits. `Host::bind` stores
  what a pattern gives to a cell.
- `Host::instance_param` and `Host::instance` are the `self` of functions that belong to a component. `Host::closure` makes function values that
  hold an instance.
- `Host::task_owner` is the instance that a task belongs to, for `spawn`, and `Host::start_service` starts async functions of services that
  the program implements.
- `Host::intrinsic` gets functions of the library that nobody else knows: `Canvas`, `Child`, `claim`, `router.view`.

`generate_with` takes the functions and `Item`s to start from. Structs of instances, tables of styles and the `mos_app` need kinds of `Item`
that aren't there yet: add them in `items.rs`, and in `Pieces::need`. A body that isn't a function, such as the value of an attribute, can be
translated like a default value; see `define_default` in `function.rs`.

## Tests

| | |
|---|---|
| `tests/golden.rs` | The C of small programs. `MOSAIC_BLESS=1` writes it again |
| `tests/std.rs` | Every pure function of `std`, of the examples and of `std.mos`, with random arguments, against the interpreter |
| `tests/random.rs` | Random programs of `mosaic_fuzz` and `mosaic_ir`, against the interpreter |
| `tests/tasks.rs` | Random async functions: waiting for several at once, `defer`, cancelling in every moment, stops |
| `tests/kernels.rs` | Random kernels with every operation on lanes, on lists of every length around the number of lanes |
| `tests/externs.rs`, `tests/rust_js.rs` | Foreign functions in C and Rust, and in JavaScript with a small engine that isn't one |
| `tests/blocks.rs` | `extern` blocks of C and Rust as programs write them, from source to results |
| `tests/later.rs`, `tests/callbacks.rs` | Async foreign functions, and function values that a library keeps and calls later or from other threads |
| `tests/compilers.rs` | No warning from clang, GCC, MinGW, and clang in the place of Visual C++ |
| `tests/driver.rs` | The cache, several builds at once, messages |
| `runtime/tests/run.py` | The core by itself, on many targets |

`MOSAIC_WAYS="clang checked,gcc -O2"` chooses compilers, `MOSAIC_CASES`, `MOSAIC_PROGRAMS` and `MOSAIC_SEED` make runs longer, and
`MOSAIC_ONLY=name` looks at one function. The files of a failure are kept, and the message says where; `MOSAIC_KEEP=1` keeps all.
