# mosaic_c

Turns a program into C and builds it. The input is the IR of `mosaic_ir` after `mono`, `opt` and `style`. The design is in
[native.md](../../docs/design/native.md). What the C has to look like, with every rule about owners, is in
[the README of the core](runtime/README.md).

```rust
// A checked program, to an executable. `mosaic_check::start` has given it an `app` if it had none.
let whole = Whole { options: &options, component: None, fronts: &[Front::Window], library, extra: &[], link: &[], links: &links, cache, program: path };
let built = whole::build(checked.program, project.sources(), &whole)?;

// What a package exports, to `libmusic.so` and `music.h`. `options.library` is `Some(Linked::Shared)`.
let built = whole::build_library(checked.program, project.sources(), &whole, &exports)?;

// Only the C: of a whole program, or of single functions.
let output = whole::translate(checked.program, project.sources(), &options, None)?;
let output = mosaic_c::generate(&program, project.sources(), &options);
```

`cargo run -p mosaic_c --example build -- FILE|FOLDER [PROGRAM] …` does all of this from the command line: `--target`, `--front`, `--optimize`,
`--component`, `--sanitize`, `--tests` for a program that runs the `test` blocks, `--lib static|shared`. Without `PROGRAM` it prints the C.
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
| `types/` | `layout`: how each type looks in C. `define`: its declaration. `owners`: keep, drop, copy and set. `ops`: `==`, order, hash. `json`. `pack`: for Rust, Swift and JavaScript. `show`: for tests |
| `code/` | Function bodies; see below |
| `services.rs` | Which functions a call of a service runs, where the library's own answer is only a function |
| `host.rs` | The trait `Host`: everything that needs an instance of a component |
| `circles.rs` | Which types can have values that refer to themselves, so that the core has to look for circles among them |
| `views/` | Components and everything that is made of them; see below |
| `testing.rs` | Changes `test` blocks to components and functions that the rest of the generator knows |
| `exports.rs` | Names of what a library offers |
| `whole/` | From a checked program to one that runs, or to a library: `mono`, `opt`, the C, `libmosaic_rt.a`, the linker |
| `driver/` | Finds a compiler, compiles in parallel with a cache, links, and says what is missing. `rust` lets cargo build what is written in Rust. `links` has the settings of `[link.x]`, `library` makes static and shared libraries |
| `target.rs` | Systems and processors |
| `runtime/` | The core in C, with its own README and tests |
| `device/` | A small runtime for microcontrollers, for `--target device`. `run.py` tests it in QEMU |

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
| `function.rs`, `call.rs`, `closure.rs`, `func_value.rs` | First lines, parameters and defaults. Calls. Function values, and their structs and constants |
| `expr.rs`, `binary.rs`, `text.rs`, `constant.rs` | Expressions, operators, putting texts together, static data |
| `branch.rs`, `looping.rs`, `pattern.rs` | `if`, `match`, `?`, loops, patterns |
| `opened.rs` | Lists whose items a loop reads or changes: the pointer and the count are taken out of the loop |
| `assign.rs`, `place.rs` | Changing something in its place |
| `task.rs`, `platform.rs` | Async functions as state machines. Services that the platform has |
| `intrinsic.rs`, `lanes.rs`, `kernel.rs` | The library, and kernels |
| `locale.rs` | Functions that write texts in the language of somebody, and the text with the tables that they get |
| `externs/` | Foreign libraries: `c`, `packed` for Rust, Swift and JavaScript, `rust` with the Rust side, and `swift` with the Swift side. `later` is for async functions of all of them, `callback` for function values that they get |
| `tidy.rs` | Finds variables that nothing reads, once a function is finished, so that no compiler warns |

## Views

`Views` in `views/mod.rs` is the `Host` for whole programs. It first decides everything, and then writes. So each function can be written on its own,
by any thread, in any order.

1. `reach.rs` finds the components that the program uses, from the `Roots`: the windows of an `app`, the tests, or what a library exports.
2. `facts.rs` looks at all uses of components: which properties somebody leaves out, and whether a use puts something on the root view.
3. `build.rs` makes a `Plan` (`plan.rs`) for each component: its frames, a name for each struct, field and function, where each cell is (`How`), and
   which bit of `dirty` each source has. Styles come from `mosaic_ir::style`, and equal ones are one table.
4. `frame.rs` writes the functions of a frame: make, update, remove, drop, `at`. The others are pieces that `Pieces::need` asks for.

A **frame** comes and goes as one: an instance, an item of a `for`, or a block that a view value shows. `if` and `match` stay in the frame around them.
The order in each function is the one of [runtime.md](../../docs/design/runtime.md); where the documents say nothing, that of the interpreter.

| File | |
|---|---|
| `app.rs` | `Roots`, themes, constants, windows, routes, `mos_app` and `main` |
| `structs.rs`, `inst.rs`, `cells.rs` | Structs of frames. Making an instance, its links to services and contexts. Setters, and functions of computed cells |
| `pieces.rs`, `nodes.rs`, `style.rs` | Views in order. Nodes with handlers, slots and gestures. Tables of styles, tokens and conditions |
| `carry.rs` | `carry`, `on drop`, and lists whose items have places between them |
| `choice.rs`, `lists.rs`, `made.rs` | `if`, `match` and what waits for a size. `for`, also lazy ones. View values and what `MakeView` gives |
| `loads.rs`, `gesture.rs`, `themed.rs`, `held.rs` | `async computed`. Gestures, layouts and draws. Views with a theme of their own. What a value of a component keeps |
| `calls.rs`, `reads.rs`, `site.rs`, `text.rs`, `codes.rs` | Calls of services. What code depends on. Code inside of a component: cells, events, tokens. Writing C around it |
| `pixel.rs` | `pixel` of a drawing or an effect: the texts for graphics cards, and the same function in C |
| `leave.rs` | The `exit` of what leaves, computed once more before it goes |
| `remove.rs` | Removing: tasks, `disappear`, inner scopes last to first |
| `testing.rs` | `test` blocks: the functions that `mosaic/test.h` calls |
| `exports.rs`, `border.rs` | What a library has around its components. How values go in and out of it, and its header |

Three things that are easy to get wrong:

- A **function value** runs for the instance whose code has made it, whoever calls it. The same holds for `focus.to`: the number of the component goes with it.
- **Themes.** A view with `theme:` is a place of its own for code that looks at the theme (`Spot`). Only programs whose code does so pay for it.
- A service with one implementation is used directly, and a service with several through a table of functions (`service_calls`). What a view provides
  goes through links, so that a change reaches those who look at it.

## Libraries

`--lib` makes an archive or a shared library, and a header with everything in it: a struct for each exported struct, `track_row_new`,
`track_row_set_title`, `track_row_on_play_all` and so on for each component, and the functions that every library has
([view.h](runtime/include/mosaic/view.h)). Functions and structs begin with the name of the library, such as `music_twice`.
The block that C holds for an instance is a `mos_guest` ([library.h](runtime/include/mosaic/library.h)).

- A property gets its value at the next call that lets the program go on, so several in a row are one cause.
- Inside of a function that hears an event, everything can be called. What it wants happens after it has returned.
- When a program stops, for instance because an index is out of range, the whole process ends with code 70, as it does for an executable.
- A shared library shows only the names in its header. A static one has all its names in the open, so **a program can have only one static library**
  made by Mosaic; more of them have to be shared, or one package.
- Not there: views inside of a window of another toolkit. A library opens windows of its own, or is driven by hand with input and pixels.
- For WebAssembly there is no such library: `mosaic_js` makes web and React components.

## Tests

| | |
|---|---|
| `tests/golden.rs` | The C of small programs. `MOSAIC_BLESS=1` writes it again |
| `tests/std.rs` | Every pure function of `std`, of the examples and of `of_std.mos`, with random arguments, against the interpreter |
| `tests/random.rs` | Random programs of `mosaic_fuzz` and `mosaic_ir`, against the interpreter |
| `tests/tasks.rs` | Random async functions: waiting for several at once, `defer`, cancelling in every moment, stops |
| `tests/kernels.rs` | Random kernels with every operation on lanes, on lists of every length around the number of lanes |
| `tests/externs.rs`, `tests/rust_js.rs` | Foreign functions in C and Rust, and in JavaScript with a small engine that isn't one |
| `tests/blocks.rs` | `extern` blocks of C and Rust as programs write them, from source to results |
| `tests/later.rs`, `tests/callbacks.rs` | Async foreign functions, and function values that a library keeps and calls later or from other threads |
| `tests/compilers.rs` | No warning from clang, GCC, MinGW, and clang in the place of Visual C++ |
| `tests/driver.rs` | The cache, several builds at once, messages |
| `tests/programs/` | Whole programs against the interpreter: every example, component of `std`, scenario of `spec/model` and program of `ports`. Trees and pictures after random events, with sanitizers, and all `test` blocks. `main.rs` says how to run a part. `FILE=… cargo test … a_file -- --ignored` does it for any program, with the events in the file `SCRIPT` if there is one |
| `tests/library.rs` | A library, used by a program in C |
| `tests/whole.rs` | One program with every level and for other systems: the same text and the same picture. Nothing in it that isn't used |
| `runtime/tests/run.py` | The core by itself, on many targets |

`MOSAIC_WAYS="clang checked,gcc -O2"` chooses compilers, `MOSAIC_CASES`, `MOSAIC_PROGRAMS` and `MOSAIC_SEED` make runs longer, and
`MOSAIC_ONLY=name` looks at one function. The files of a failure are kept, and the message says where; `MOSAIC_KEEP=1` keeps all.
