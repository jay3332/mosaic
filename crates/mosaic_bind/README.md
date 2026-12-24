# mosaic_bind

Writes the declarations of foreign libraries: `extern` blocks ([chapter 18](../../spec/src/chapters/18-interop.typ)) for C headers and for
packages from npm. It writes what somebody would write by hand who knows Mosaic and the library, leaves out what can't be said, and marks
what isn't certain.

```rust
let options = COptions { link: vec!["sqlite3".into()], ..Default::default() };
let bound = bind_c("sqlite3.h", &options)?;                       // or `bind_js("marked", &options)`
std::fs::write(format!("{}.mos", bound.module), &bound.text)?;    // also: `warnings`, `checks()`, `library`
```

```sh
cargo run -p mosaic_bind --example bind -- zlib.h --link z --only 'gz*' --needs 'gzopen=files'
cargo run -p mosaic_bind --example bind -- marked --project some/folder -o src/marked.mos
```

The example takes the options that `mosaic bind` will have. They are read by `Args`, so that the command, the example and the tests have the
same ones.

## How it is divided

| Files | What they do |
|---|---|
| `model.rs` | `Library`: everything a block can say. Both sides fill it, and nothing else goes to the writer |
| `rules.rs` | What chapter 18 allows. The sides ask `crosses` for each type. `problems` looks at a whole library before it is written |
| `names.rs` | The only place that knows which names are free and how a new one is made |
| `docs.rs` | Comments of a library, made shorter |
| `write.rs` | A library as text. The formatter leaves it as it is, and the same library always gives the same bytes |
| `options.rs`, `args.rs`, `problem.rs` | What somebody asks for, the same as words, and what is said when it doesn't work |
| `c/` | `compiler`: the preprocessor. `lexer`, `parse`, `value`, `tree`: declarations. `comments`: documentation. `decide`: the library |
| `js/` | `package`: finds the file with the types. `lexer`, `parse`, `tree`: declarations. `decide`: the library |

A side reads first and decides then. `tree.rs` has what the library says, in its own words, with nothing left out. All rules below are in
`decide.rs`. If a declaration is missing, look at which of the two it is.

The crate depends on `mosaic_base` and `mosaic_syntax`, and on nothing outside of the workspace.

**C** is preprocessed by the C compiler of the system (`-E -dD`): macros, folders and platforms are right by definition. A second run puts
in what the constants among the macros stand for. A parser of our own reads the rest, so nobody needs libclang. It gives up on one
declaration at a time. The compiler is found in the order of `mosaic_c`: `MOSAIC_CC`, `CC`, `clang`, `gcc`, `cc`, and `cl` on Windows. The
form for `cl` has never been run.

**TypeScript** is read by a parser of our own, without npm or Node. A package has to be in `node_modules` already. Nothing is downloaded, and
nothing in a package is run.

## The rules

A wrong declaration compiles and then destroys memory, or gives a wrong value without a word. A missing one is noticed at once. So whenever
the two are weighed against each other: **leave it out, and say so.** Between the two is the doubt, for a declaration that is most likely
right and that somebody can decide in a minute.

`tests/by_hand/` has what was written by hand for five libraries, before there was any code. It is what the output should come near to.

### Names

- **Functions and constants keep their foreign names**, also `addDays`. Everybody finds them in the documentation of the library, and the
  specification has no rule for names in these blocks, because others give them.
- **What a library has no name for, gets one like Mosaic's own**: `new_map`, `map_set_zoom` for methods, `snake_case` for parameters.
- **Types are `UpperCamelCase`**: `Sqlite3Stmt`. If the library of Mosaic has a type with this name, the name of the package goes in front:
  `MaplibreGlMap`. A struct for C keeps its name, because the C code uses it and there is no `= "…"` for structs.
- **`= "…"` only if it has to be there**: a name that is a word of Mosaic gets `_` at its end, as `mosaic fix` does it, and one that is there
  twice a number. For JavaScript it is `"module.match"`, because `delete` alone isn't an expression.
- Ask `Names` for constants and C structs first, then functions, then types: the first can't change, the last can always.

### Handles

- **A handle is a pointer to something that the program can't look into**: a struct whose content the header hides (`sqlite3*`), a name for a
  pointer (`gzFile`), or a struct with known content that the library itself makes, which means that a function gives it or fills it in.
- **`close:` for C, if one function has only this handle as its parameter and says in its name that it ends it** (`close`, `free`, `destroy`,
  `finalize`, …). Without it, memory is never given back. With a wrong one, it is given back twice, which is worse. `--close sqlite3=sqlite3_close_v2`
  decides if there are several: that one is made for languages that close things late. `--close sqlite3=` says that there is none.
- **A function that gives a handle with `close:` is only declared if it surely makes a new one**: its name has `open`, `create`, `new`,
  `copy`, … and it doesn't take another one of the kind, unless it copies. `sqlite3_db_handle(stmt)` gives the database that is open already.
  Mosaic would close it a second time.
- **No `close:` for JavaScript.** It collects its own garbage, and a map or a chart that no variable has any more should stay on the page.
- **A handle that C gives is always `T?`**, as each pointer can be `NULL`, and headers say it in words at best.

### Texts and memory

- `const char *` is `string` as a parameter and `string?` as a result.
- **`char *` as a result** isn't `const`, so perhaps the caller has to free it. It is left out if the comment says something about freeing, and
  gets a doubt otherwise. Mosaic copies it and never frees it.
- `const unsigned char *` as a result is a text if the name says so (`sqlite3_column_text`), otherwise with a doubt.
- **A pointer and a count are one parameter**: `const void *data, size_t size` is `Bytes`, `const float *values, int count` is
  `List<float32>`. The next parameter has to be a whole number with a name like `n`, `len`, `size` or `count`.
- `const char *text, int length` stays as it is: a `string` and an `int`. Many libraries take `-1` for all of it, and `Bytes` would make
  texts awkward.
- Memory that the library fills (`char *buffer, size_t size`) is left out. Nothing in the specification can say it.

### `out`

- A pointer to a pointer to a handle is `out it: T?`.
- **A pointer to a number is `out`, but a header can't say it.** It could be the first of many, or a value that is read first. Then memory is
  destroyed, or the function gets 0. If the comment says that it is set, filled or stored, it is certain. Otherwise there is a doubt.
  With a count behind it, it is memory that the library fills.
- **`long long *` isn't `out int64` where `int64_t` is `long`** (Linux), and nothing is where a pointer to an enum is. The C compiler refuses it.

### Numbers and constants

- `long`, and everything made of it except for `size_t` and its like, has 32 bits on Windows and 64 elsewhere. The file is for the system
  that it was made on. One doubt at the top of the file names the functions.
- **An enum is `uint32`, or `int` if one of its values is negative**, and so are its constants. That is what gcc and clang take without a
  warning. Visual Studio's compiler has `int` for all. An `enum` of Mosaic would forbid values that a newer version adds, and flags.
- **Macros are constants if they stand for a number or a text**, after the preprocessor has put in everything else. One with a cast or a call
  isn't. Neither is one that begins with `_`.
- `number` is always `float`. JavaScript has no other, and `int` would stop the program at the first fraction. `bigint` is `int64` with a doubt.

### Functions that are given to others

- **C has none.** A function that takes one is left out. If the header says that `NULL` is allowed, there is a way that isn't built yet: a
  handle for the type of the pointer, and `callback: Callback? = none`. Nothing but `none` can be given then. `sqlite3_exec` in `by_hand` shows
  it.
- In JavaScript they are just parameters. If a later argument of the callback can't be said, it is left out, which JavaScript doesn't mind. A
  function as a result can't be said.

### Structs

- For C, a struct crosses if all its fields do. **This isn't built yet**; functions with one are left out. A pointer to a struct as an
  argument can't be said at all.
- **For JavaScript, an interface that has only data is a struct.** One with methods is a handle, because the program can't make one.
- `field?: T` is `field: T? = none`. A field that can be left out and can't be said is left out, and one that is needed takes the whole
  struct with it, and all functions that need it.

### Types of TypeScript

- `T | undefined` and `T | null` are `T?`.
- **`"left" | "right"` is an `enum`** if it has a name and all values can be names of cases, and otherwise `string`. The text is the name of the
  case, so there is no way to rename one.
- **Of a union, a parameter takes the member that says most**, since each one is right: a type of the library before `string`, and `string` before a
  class of the browser and a number. A result is left out, since any can come.
- `Promise<T>` is `async … -> Result<T, string>`, because each promise can fail. A function that isn't async gets no `Result`, although it could throw.
- Generics are their limits: `T extends Point` is `Point`, and `T` alone is any type, which can't be said.
- Of several forms of a function, the first one that can be said is taken.
- A class is a handle and functions. A method that gives `this` gives nothing, as the program has it already. `Date` and other classes of the
  browser are handles too: `type JsDate = "Date"`.
- **`version` is the first number**, or the first two if it is 0: `4`, `0.3`. Changes that break something change these.

### `needs` and `pure`

- **`needs { files }`** if a function of C has a text called `path`, `filename` or the like. Everything else comes from the person, with
  `--needs 'gzopen=files'`, because no header says it. A wrong service would keep a function from being used where it is harmless.
- **`pure` is a promise, and this tool makes none of its own.** With it, calls are moved, repeated and dropped. The one exception is
  `__attribute__((const))`, which is the same promise by the library itself. `--pure crc32` is the person's. Without it, everything works, only slower
  and not in `derived`.

### Doubts

```mosaic
  // Check: Does the caller have to free the text? It is a `char *` without `const`, and Mosaic copies it and
  // never frees it.
  func shape_describe(it: Shape) -> string?
```

- One form, right above the declaration: `// Check:`, a question that can be answered with a look into the documentation, and why it
  matters. What is about the whole library stands at the top of the file.
- They have to be rare, or nobody reads them. For sqlite3.h there are 5 among 654 declarations. If a rule makes many, leave out instead, or find a
  better rule.
- Several of the same kind in one function are one doubt.

### What is left out

- At the end of the file, by reason, with the first six names and how many more there are. The full list is in `Bound::library`.
- A reason goes on from the name: "`sqlite3_exec` takes a function, which can't be given to C". It is one of few fixed texts, so that they can be
  grouped.
- A type that nothing needs is dropped, without a word.
- What nobody would look for isn't listed: names that begin with `_`, macros that aren't constants, what other headers declare.

### Documentation

- The first paragraph becomes `///`, up to 300 characters. `--docs full` takes all of it, `--docs none` nothing. What is decided doesn't depend
  on it.
- A comment belongs to what follows it, to what stands before it on the same line, or, if an empty line follows, to what is right above it.
  zlib.h has it this way.

## Tests

- `tests/c/*.h` and `tests/js/*/` are the cases. The options stand on the first line: `// bind: --link shapes`. What comes out is next to
  them, as `.mos`. `UPDATE=1 cargo test -p mosaic_bind` writes these files.
- `common::sound` is for each output: chapter 18 allows it, the formatter leaves it as it is, and `mosaic_check` says nothing, no warnings either. The
  checker doesn't look into `extern` blocks much yet, so most of the work is done by `rules.rs`.
- `common::cc` writes a call of each function as `mosaic_c` does it, and gives it to gcc and clang, whichever are there.
- `common::node` lets Node look at each expression, if it is there. It runs the package, so it is only for those in `tests/js`.
- `whole_headers` takes the headers that the system has. `MOSAIC_BIND_PROJECT=some/folder` does the same with all packages in a project.
- `tests/names.rs` tries every word that could be one of Mosaic's, in each place, through the checker.

## Not built yet

C: structs, constants of a handle's type, callbacks that can be `none`, functions with any number of arguments, names of parameters that only the
comment has. JavaScript: other files (`export * from`, `import`), `export =`, `declare module`, namespaces, properties and static methods, interfaces that extend
others, types that TypeScript computes, objects as JSON.
