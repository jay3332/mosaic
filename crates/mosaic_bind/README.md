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
mosaic bind zlib.h --link z --only 'gz*' --needs 'gzopen=files'
mosaic bind marked --out src/marked.mos
cargo run -p mosaic_bind --example bind -- marked --project some/folder -o src/marked.mos    # the same without the rest of Mosaic
```

`Args` reads the options, so that the command, the example and the tests have the same ones. What only the command does is in
`mosaic_tools::bind`: it writes the place of a header of your own relative to the module, and never writes over a file with something else in it.

## How it is divided

| Files | What they do |
|---|---|
| `model.rs` | `Library`: everything a block can say. Both sides fill it, and nothing else goes to the writer |
| `rules.rs` | What chapter 18 allows. The sides ask `crosses` for each type. `problems` looks at a whole library before it is written |
| `names.rs` | The only place that knows which names are free and how a new one is made |
| `docs.rs` | Comments of a library, made shorter |
| `write.rs` | A library as text. The formatter leaves it as it is, and the same library always gives the same bytes |
| `options.rs`, `args.rs`, `problem.rs` | What somebody asks for, the same as words, and what is said when it doesn't work |
| `c/` | `compiler`: the preprocessor. `lexer`, `words`, `parse`, `value`, `tree`, `spell`: declarations. `family`: which files belong to the library. `comments`, `said`, `known`: what the documentation says about each function. `decide/`: the library |
| `js/` | `package`: finds packages and files. `lexer`, `parse`, `tree`: declarations. `world`: what names mean in all files of a package. `types`: what TypeScript computes. `code`: what the code really exports. `cross`: from a type to one of Mosaic, and how a value gets there. `decide`: the library. `held`: functions that are given |

A side reads first and decides then. `tree.rs` has what the library says, in its own words, with nothing left out. All rules below are in
`decide`. If a declaration is missing, look at which of the two it is.

The crate depends on `mosaic_base` and `mosaic_syntax`, and on nothing outside of the workspace.

**C** is preprocessed by the C compiler of the system (`-E -dD`): macros, folders and platforms are right by definition. A second run puts in
what the constants among the macros stand for. A parser of our own reads the rest, so nobody needs libclang. It gives up on one declaration at a
time, and never overflows the stack, however deep a header nests. The compiler is found in the order of `mosaic_c`: `MOSAIC_CC`, `CC`, `clang`,
`gcc`, `cc`, and `cl` on Windows. The form for `cl` has never been run.

Only files of the library itself count, not everything that they include. Those are the header, what it includes from its own folder if that is the
folder of one library (`SDL2/`), and what it includes with quotes from one that everybody uses (`/usr/include`). A header that only includes
others stands for them. So **a library with several headers** needs one of your own next to the module, and so does a header that wants a
macro before it:

```c
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
```

`--define` does the same for the reading only: the program includes the header as it is, and there is no key for macros in `link.x`.

**TypeScript** is read by a parser of our own, without npm or Node. A package has to be in `node_modules` already. Nothing is downloaded, and
nothing in a package is run.

- The file is found as TypeScript finds it: `exports` with its conditions, `typesVersions`, `types`, `main` with a `.d.ts` next to it, `@types/x`,
  and entries such as `date-fns/format`. For a package without any, the message names what to install or to write.
- All of the language is read, also what isn't used then. A file is only read when a name leads there: three.js has hundreds.
- `types` looks at a type from the outside, one level at a time, so types that hold themselves are no problem. What it can't compute
  is `Head::Computed`, never a guess. There is a limit for the depth, and one for the work.
- **A package can come from anybody.** A file is only read if it is inside of the folder of its package after all links are followed. There are
  limits for the size of a file, for all files together, and for how deep something nests. Texts of a package can't end a comment or a string of the
  block.
- **Declarations can say more than there is.** `code` looks for the exports in the code itself, as text. What isn't there is left out, and what
  only the default export has, is taken from there. If the declarations have two names for one thing, the one that the code surely has is taken.

## The rules

A wrong declaration compiles and then destroys memory, or gives a wrong value without a word. A missing one is noticed at once. So whenever
the two are weighed against each other: **leave it out, and say so.** Between the two is the doubt, for a declaration that is most likely
right and that somebody can decide in a minute.

`tests/by_hand/` has what was written by hand for five libraries, before there was any code. It is what the output should come near to.

### Names

- **Functions and constants keep their foreign names**, also `addDays`. Everybody finds them in the documentation of the library, and the
  specification has no rule for names in these blocks, because others give them.
- **What a library has no name for, gets one like Mosaic's own**: `new_map`, `map_set_zoom` for methods, `snake_case` for parameters.
- **A parameter without a name gets the one in its comment**, as Xlib writes them: `Display* /* display */`. Without that it is called
  after its type, or `arg2`.
- **Types are `UpperCamelCase`**: `Sqlite3Stmt`. If the library of Mosaic has a type with this name, the name of the package goes in front:
  `MaplibreGlMap`. A struct for C keeps its name, because the C code uses it and there is no `= "…"` for structs.
- **`= "…"` only if it has to be there**: a name that is a word of Mosaic gets `_` at its end, as `mosaic fix` does it, and one that is there
  twice a number. For JavaScript it is `"module.match"`, because `delete` alone isn't an expression.
- Ask `Names` for constants and C structs first, then functions, then types: the first can't change, the last can always.

### Handles

- **A handle is a pointer to something that the program can't look into**: a struct whose content the header hides (`sqlite3*`), a name for a
  pointer (`gzFile`), or a struct with known content that the library itself makes, which means that a function gives it or fills it in.
- **`close:` for C, if one function has only this handle as its parameter and says in its name that it ends it** (`close`, `free`, `destroy`,
  `finalize`, …). Without it, memory is never given back. With a wrong one, it is given back twice, which is worse. `--close
  sqlite3=sqlite3_close_v2` decides if there are several: that one is made for languages that close things late. `--close sqlite3=` says that
  there is none. The name mustn't say more than the names of the handle and of the functions that make one: `XVendorRelease(display)`
  gives a number, `snd_pcm_hw_free(pcm)` leaves the sound card open, and `av_packet_unref(packet)` only empties the packet next to
  `av_packet_free(&packet)`. Then there is a doubt instead.
- **A function that gives a handle with `close:` is only declared if it surely makes a new one**: its name has `open`, `create`, `new`,
  `copy`, … and it doesn't take another one of the kind, unless it copies. `sqlite3_db_handle(stmt)` gives the database that is open already.
  Mosaic would close it a second time.
- **No `close:` for JavaScript.** It collects its own garbage, and a map or a chart that no variable has any more should stay on the page.
- **What the comment says is worth more than the name**: "must be freed with", "do not free", "same pointer". A function whose comment tells
  how to end what it gives makes a new one.
- **A function that ends a handle in another way is left out**, and so is one that takes it over, if the handle has a `close:`:
  `sqlite3_close` next to `sqlite3_close_v2`. One that ends it only if a flag says so gets a doubt (`SDL_LoadBMP_RW(src, freesrc)`).
- **What ends one handle can end others too**, if its comment says so: `SDL_DestroyRenderer` frees the textures. That is a doubt at the type.
- **A function that puts a handle into another one** (`curl_mime_subparts`) may end it later. That is a doubt too, unless the comment says that
  nothing is kept.
- **A type of which only `none` can be given** is a handle too, without `close:`. It makes `sqlite3_exec(db, sql)` possible: `callback:
  Sqlite3Callback? = none`. The same goes for the data next to it and for places for something optional. Constants can be of such a type:
  `SQLITE_TRANSIENT`.
- A function that needs a handle which nothing gives is left out, since nobody could call it.
- **A handle that C gives is always `T?`**, as each pointer can be `NULL`, and headers say it in words at best.

### Texts and memory

- `const char *` is `string` as a parameter and `string?` as a result.
- **`char *` as a result** isn't `const`, so perhaps the caller has to free it. Mosaic copies it and never frees it. If the comment says who
  frees it, it is a handle: `type Sqlite3Text = "char*" close: sqlite3_free`. Reading it takes a function that libraries don't have, so there
  is a second block with `strstr` of the C library, which with an empty text gives the first one again. If the comment says that it belongs to
  the library, it is a `string?`. If it says nothing, it is one with a doubt.
- `const unsigned char *` as a result is a text if the name says so (`sqlite3_column_text`), otherwise with a doubt.
- **A pointer and a count are one parameter**: `const void *data, size_t size` is `Bytes`, `const float *values, int count` is
  `List<float32>`. The next parameter has to be a whole number with a name like `n`, `len`, `size` or `count`, and
  mustn't be about something else: `opus_encode(pcm, frame_size)` reads two numbers for each frame of stereo sound, and
  `snd_pcm_writei(buffer, size)` counts frames too, as the type `snd_pcm_uframes_t` says.
- `const char *text, int length` stays as it is: a `string` and an `int`. Many libraries take `-1` for all of it, and `Bytes` would make
  texts awkward. If the length is a `size_t`, or the name says that it is data, it is `Bytes`: a wrong length would be read beyond the end.
- **What takes two counts is left out**: `gzfwrite(buf, size, nitems, file)`, where only the product is right.
- The length has to be a number. In `g_base64_decode(text, &out_len)` it is that of the result.
- `const char *` for a type of its own is left out if it isn't any text: SQLite reads in front of a `sqlite3_filename`.
- Memory that the library fills (`char *buffer, size_t size`) is left out. Nothing in the specification can say it.

### `out`

- A pointer to a pointer to a handle is `out it: T?`.
- **A pointer to a number is `out`, but a header can't say it.** It could be the first of many, or a value that is read first. Then memory is
  destroyed, or the function gets 0. If the comment, the declaration (`_Out_`, `access`) or a word next to it says that it is set, filled or
  stored, it is certain. So is one that a macro of the library gives as `NULL`, the length of a text that is the result, and one among
  others that are certain. Otherwise there is a doubt. With a count behind it, it is memory that the library fills.
  So is `unsigned char *`, unless something says that it is one number: `EVP_DigestFinal_ex(ctx, md, s)` writes 64 bytes to `md`.
- **A place for a `const` pointer is another type**, unlike a `const` pointer. It is left out.
- **`long long *` isn't `out int64` where `int64_t` is `long`** (Linux), and nothing is where a pointer to an enum is. The C compiler refuses it.

### Numbers and constants

- `long`, and everything made of it except for `size_t` and its like, has 32 bits on Windows and 64 elsewhere. The file is for the system
  that it was made on. One doubt at the top of the file names the functions.
- **An enum is `uint32`, or `int` if one of its values is negative**, and so are its constants. If no type is this enum, they are just `int`.
  That is what gcc and clang take without a warning. Visual Studio's compiler has `int` for all. An `enum` of Mosaic would forbid values that a
  newer version adds, and flags.
- **Macros are constants if they stand for a number or a text.** The value is computed as C does it, with its types, casts, `sizeof` and
  `?:`, and the tests ask the compiler whether it is right. One that calls something isn't a constant, and neither is a `long double`, one
  that begins with `_`, or one that says how the library was built (`HAVE_…`).
- **A macro that takes arguments is never declared**, although C could call it: the header has no signature that `extern.mismatch` could
  compare. The function behind it is there. What the macro gives as `NULL` can be `none`.
- **`number` is `float`**, because `int` would stop the program at the first fraction. It is `int` if the name says that something is counted:
  `count`, `index`, `indexOf`, `daysInMonth`. `bigint` is `int64` with a doubt.

### Functions that are given to others

- **C has none.** A function that takes one is left out, unless the header says that `NULL` is allowed. Then it is a handle of which only
  `none` can be given.
- **Functions with any number of arguments** are left out, except for one kind: if the last known parameter is an option of an enum, as for
  `curl_easy_setopt`, there is one declaration for each type that the next argument can have. Strictly read, `extern.mismatch` forbids them.
- **In JavaScript they are just parameters.** If a later argument of the callback can't be said, it is left out, which JavaScript doesn't mind.
- **A function with a result can only be called during the call that it is given to** (`extern.callback`). So `sortBy(list, key)` is there, and
  `memoize(load)` or `customRandom(alphabet, size, random)` is not. The name, the result and the class say whether a function is kept.
- **A function in an object of options** becomes a parameter next to it, because a struct can't hold one: `on_click: (() -> void)? = none`. If there are
  more than eight, those that nobody has to give are left out.
- **A function that is given** is a value like others if it has no result, such as `watch(run) -> () -> void`, or if somebody says `--pure` for what
  gives it: `interpolateRgb("red", "blue")(0.5)`. Others are a handle with a function that calls it, because calling a function value with a result
  never counts as an effect in Mosaic, and this tool promises nothing. All that take and give the same share one: `type FloatToString = "Function"`
  and `float_to_string_call(it, value)`.
- **Events have a function each** if the declarations have their names: `map.on("click", …)` is `map_on_click(map, listener)`. `once` and `off` are left
  out: a function of Mosaic is another one for JavaScript each time, so nothing could be taken away.

### Structs

- For C, a struct crosses by value if all its fields do. It can also be `out`, if the comment says that it is filled in. A pointer to a
  struct as an argument can't be said at all, except for `none`.
- One that the library makes and takes back is a handle, also if its fields are known.
- **For JavaScript, an interface that has only data is a struct.** One with methods is a handle, because the program can't make one.
- `field?: T` is `field: T? = none`. A field that can be left out and can't be said is left out, and one that is needed takes the whole
  struct with it, and all functions that need it.
- **A field that is `none` isn't there.** `undefined` would replace the default in `{ ...defaults, ...options }`. The generator does this for a
  struct, and expressions that change a field do it too: `{ ...it, ...(it.scales && { scales: … }) }`.
- What is an option in one place and a thing of the package in another is there twice: a struct with what a program can say, and a handle with
  functions that read the rest.

### Types of TypeScript

- `T | undefined` and `T | null` are `T?`. A function that only knows `null` gets `null`.
- **`"left" | "right"` is an `enum`** if it has a name and all values can be names of cases, and otherwise `string`, with the values in the
  documentation. The text is the name of the case, so there is no way to rename one.
- **Of a union, a parameter takes the member that says most**, since each one is right: a type of the library before `string`, and `string` before a
  class of the browser and a number. A result has to be all of them. If it can't, it is a `JsValue`, or left out.
- **`JsValue` is any value**: `type JsValue = "any"`, with `js_value(json)` and `js_json(value)`. `any`, `unknown`, objects without a shape, and
  options that only JSON can say are one. This way `chart.js` gets its options, and `lodash` its lists.
- `Date`, elements of the page and the like are handles too: `JsDate` with `js_date(ms)`, `JsElement` with `js_element(id)`. A `URL`, a `RegExp` and an
  `Error` are texts, and the expression makes one of the other.
- `Promise<T>` is `async … -> Result<T, string>`, because each promise can fail. Another function gets a `Result` only if its documentation has
  `@throws`, or if it says `asserts`.
- `Record<string, T>` is a `Map`, and the expression changes it. What is like a list (`Iterable`, `Float32Array`, a class that extends `Array`) is a `List`.
- **Generics are their limits**: `T extends Point` is `Point`, and `T` alone is a `JsValue`. If all functions that make a class agree about its
  generics, it has these: `scaleLinear()` gives numbers.
- **Of several forms of a function**, the one that says most is taken, with the last parameters of longer forms as optional ones. A function that
  reads without an argument and changes with one becomes two: `scale_domain` and `scale_set_domain`.

### Classes

- **A class is a handle and functions**: `new_map(options)`, `map_zoom(map)`, `map_set_zoom(map, zoom)`, and `counter_from(text)` for a static one. A property is
  a function that reads it, and one that sets it if it can be set.
- **A class that nothing makes isn't there**, and neither is a function that needs it. What the package only makes itself, such as an event, has
  functions that read it, and no constructor.
- **What extends a class is one too**, if a function takes the base: `new_mesh` gives an `Object3D` of three.js. Mosaic has no types that extend others, so
  one handle for the whole family is the only way to give a mesh to `scene.add`.
- A class that extends one of another package has the functions of it as well, if that package is installed.
- An error of the package is a text, unless it has more to say. Then it is a handle.
- **Left out on purpose**: what is deprecated, `@internal`, begins with `_`, is another name for something that is there, or is called by the package
  itself.
- **`version` is the first number**, or the first two if it is 0: `4`, `0.3`. Changes that break something change these.
- An expression that would be too long to read is left out, with that as the reason.

### `needs` and `pure`

- **`needs { files }`** if a function of C has a text called `path`, `filename` or the like. Everything else comes from the person, with
  `--needs 'gzopen=files'`, because no header says it. A wrong service would keep a function from being used where it is harmless.
- **`pure` is a promise, and this tool makes none of its own.** With it, calls are moved, repeated and dropped. The one exception is
  `__attribute__((const))`, which is the same promise by the library itself. `--pure crc32` is the person's. Without it, everything works, only
  slower and not in `derived`.
- **A callback with a result may ask foreign functions**, as in `sumBy(values, it => float.parse(js_json(it) ?? "") ?? 0.0)`, and do nothing else. Only
  if `sumBy` is `pure` itself has the whole call the effects of its callback.

### Doubts

```mosaic
  // Check: Does the caller have to free the text? It is a `char *` without `const`, and Mosaic copies it and
  // never frees it.
  func shape_describe(it: Shape) -> string?
```

- One form, right above the declaration: `// Check:`, a question that can be answered with a look into the documentation, and why it
  matters. What is about the whole library stands at the top of the file.
- They have to be rare, or nobody reads them. For sqlite3.h there is none among 636 declarations, for SDL.h there are 11 among 1976, and in packages
  from npm only numbers of 64 bits have one. If a rule
  makes many, leave out instead, or find a better rule.
- Several of the same kind in one function are one doubt.

### What is left out

- At the end of the file, by reason, with the first six names and how many more there are. The full list is in `Bound::library`.
- What the parser couldn't read is there too. If a type is missing, because the header needs another one before it, a warning names the type.
- A reason goes on from the name: "`sqlite3_exec` takes a function, which can't be given to C". It is one of few fixed texts, so that they can be
  grouped.
- A header can declare what the installed library was built without. Only what a program uses has to be there.
- A type that nothing needs is dropped, without a word.
- What nobody would look for isn't listed: names that begin with `_`, macros that aren't constants, what other headers declare.

### Documentation

- The first paragraph becomes `///`, up to 300 characters. `--docs full` takes all of it, `--docs none` nothing. What is decided doesn't depend
  on it.
- A comment belongs to what follows it, to what stands before it on the same line, or, if an empty line follows, to what is right above it.
  zlib.h has it this way. One comment can be for several functions: the first one shows it.
- **A comment above three or more declarations is the title of a group**: "basic stack manipulation". Constants without one are grouped by
  what their names begin with.

## Tests

- `tests/c/*.h` and `tests/js/*/` are the cases. The options stand on the first line: `// bind: --link shapes`. What comes out is next to
  them, as `.mos`. `UPDATE=1 cargo test -p mosaic_bind` writes these files.
- `common::sound` is for each output: chapter 18 allows it, the formatter leaves it as it is, and `mosaic_check` says nothing, no warnings
  either.
- `common::cc` writes a call of each function as `mosaic_c` does it, and gives it to gcc and clang, whichever are there.
- `tests/c/run/*.c` are programs that use these calls as a program in Mosaic would. They run with the real SQLite, zlib, curl, Lua and SDL, with
  the sanitizers for addresses and undefined behavior. `people.mos` uses the declarations of SQLite in Mosaic, and goes
  through the checker.
- `tests/js/rules.txt` has small declarations, with what becomes of them behind `=>`: one case for each rule above.
- **`common::node` compares declarations with the package itself**, in Node or in a page. Each expression is called with a module around the real one, so
  that each path is looked at and nothing happens. Then what makes a handle without needing one is really called, and what is read from it is
  compared with its type. It runs the package, but Node may only read the project.
- `tests/programs/*.mos` are programs that use real packages. They go through the checker and `mosaic_js`, and run in Node, or in a page for those in
  `page/`. What each function gives stands at the end.
- `tests/hostile.rs`: types without an end, circles, links that lead out, enormous files, texts that try to end the block, and declarations with random
  mistakes.
- Real packages aren't in the repository: `npm ci` in `tests/packages` gets those that the tests use, and `MOSAIC_BIND_PROJECT=some/folder` names
  another folder, whose `node_modules` the tests take then. `whole_packages` looks at all that is there, and at some of it with
  `MOSAIC_BIND_ONLY=leaflet,three`. A page needs `NODE_PATH="$(npm root -g)"` with `playwright`. The reader is compared with TypeScript's own
  for each file; `MOSAIC_BIND_TYPESCRIPT` names another TypeScript, before version 7.
- `whole_headers` lets the compilers judge everything in the headers that the system has. `real_headers` in `src/c/tests.rs` compares what was
  read with what they know: sizes, offsets, values. Both take only a few of the lines in `tests/c/headers.txt`, and `other_systems` a few
  headers with the compilers for ARM and Windows. `MOSAIC_BIND_HEADER=all` takes all of them, which needs minutes, and `=openssl` those
  with this in their line.
- `broken_headers` changes headers at random places and wants no panic, no endless loop, and the rest of the declarations.
  `MOSAIC_BIND_ROUNDS=3000` tries more of them.
- `tests/names.rs` tries every word that could be one of Mosaic's, in each place, through the checker.

## Not built yet

C: `async`, for functions that take long. Memory that the library fills, macros as functions, pointers to structs: chapter 18 has no words for
them.

JavaScript: a function that is given and has fields of its own, without a name for that type: only the function is there. Streams, and iterators that
give one value after the other. Modules that change the types of others (`declare module "dayjs" { interface Dayjs … }`) are only read if the package
itself names them, so plugins are missing.
