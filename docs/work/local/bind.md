# Declarations for foreign libraries
Status: working
Updated: 2026-12-24 21:06 UTC
Paths: as on the board: new crate `crates/mosaic_bind`

## Done

The frame of the crate and one thin way through each side. [Its README](../../../crates/mosaic_bind/README.md) has the rules with their reasons.

- By hand first: declarations for sqlite3.h, zlib.h, marked, date-fns and maplibre-gl, in `tests/by_hand/`. The rules come from these.
- What both sides share: the model of a library, what chapter 18 allows, names, documentation made shorter, options, problems with a place, and the writer. The formatter leaves its text as it is.
- C: the preprocessor of the system's compiler (`-E -dD`), and a parser of our own for declarations, constants and comments. Handles with `close:`, `out`, texts, `Bytes` and lists with their count, constants from macros and enums, doubts, and what is left out.
- JavaScript: finds the package and the file with its types, and reads it with a parser of our own. Functions with several forms, structs, enums, optional fields, handles, classes with constructors and methods, callbacks, promises.
- `examples/bind.rs` has the options that `mosaic bind` will have, and shows doubts and mistakes as it would.

`-C` for the preprocessor turned out to be worse than reading the headers a second time: the comments behind `#define` are lost or in the wrong place. So comments come from the original file, by line.

Missing, and next: for C, structs, handles as constants, callbacks that can be `none`, and functions with any number of arguments. For JavaScript, packages with more than one file (`export * from`), so date-fns, chart.js, zod and zustand give nothing yet, only a warning; properties and static methods; `export =` and `declare module`.

## How it was tested

In the container of the fifth machine: gcc 13.3, clang 18.1, Node 22. Other tasks were building at the same time.

- `cargo test -p mosaic_bind`: 47 passed. `cargo clippy -p mosaic_bind --all-targets --no-deps -- -D warnings` and `cargo fmt -p mosaic_bind --check`: nothing.
- Each output goes to `mosaic_check` and fails on warnings too, goes through the formatter without a change, and is made twice.
- For C, gcc and clang get a call of each function, written as `mosaic_c` does it. With all of sqlite3.h 3.45, zlib.h 1.3, curl.h 8.5, SDL.h 2.30, lua.h 5.4, png.h and math.h both accept everything that is declared.
- For JavaScript, Node looks at each expression of the package in `tests/js`. The twenty packages that npm installs with marked, date-fns, chart.js, maplibre-gl, zod, zustand and nanoid all go through without a mistake of the tool (`MOSAIC_BIND_PROJECT=folder`). Four of them have no types, two have `declare module`, which isn't read yet, and four only say that other files have everything. Whether their declarations are what somebody wants was looked at only for marked, nanoid and a part of maplibre-gl.
- How much is declared: sqlite3.h 654 with 119 left out and 5 to check, curl.h 1205, 33 and 16, SDL.h 1969, 223 and 26, zlib.h 73, 46 and 1.
- How long it takes, with the example built by `cargo build`, clang as the preprocessor and a load of 5 on 4 cores: zlib.h 0.07 s, sqlite3.h 0.08 s, curl.h 0.08 s, SDL.h 0.32 s, maplibre-gl 0.12 s, marked 0.01 s.
- `--target x86_64-pc-windows-msvc` with clang gives `int` for `long`, with headers that need nothing else.

Never run: Visual Studio's compiler, macOS, Windows. No program has called a library through one of these files yet: `mosaic_c` and `mosaic_js` weren't asked.

## Questions

1. Do functions from npm keep their names (`addDays`), or do they become `add_days`? The specification says nothing. Meanwhile they keep them, because people look them up.
2. Is it right that nothing from JavaScript gets a `close:`? Then a program that wants it writes it by hand. Meanwhile: yes.

## For others

**For `architecture.md`**: `mosaic_bind` | Declarations for C headers and npm packages | base, syntax

**The checker** looks at almost nothing in an `extern` block. It accepts types that don't exist, `Map<View, int>` for C, `out b: string`, `close:` with a function that isn't there, and two parameters with one name. All codes `extern.*` are in `NOT_YET` of `crates/mosaic_check/src/codes/tests/checked.rs`. `src/rules.rs` of this crate has the table as code, if that helps.

**`mosaic_js`** didn't compile on the commit that this branch began with (`look::EDGES` in `src/css/finish.rs`). It is right on the shared branch now.

What the specification, chapter 18, makes impossible or awkward. Nothing of this was changed:

1. **Bytes can't come from C.** `gzread`, `compress`, `sqlite3_column_blob`: nothing can say "memory of this size, which the function fills", or "a pointer and a count as the result". This is what is missing most.
2. **A pointer to a struct as an argument** can't be said: `SDL_RenderFillRect(renderer, &rect)`, `deflate(stream, flush)`.
3. **Functions with any number of arguments**: "the number of parameters is the same" forbids `curl_easy_setopt`, without which curl can do nothing. One declaration for each type that somebody needs would do: `func setopt_text(…) = "curl_easy_setopt"`.
4. **`extern.mismatch`** wants "the same type or another name for it". By the letter, that forbids what `mosaic_c` accepts and what libraries need: `sqlite3_free(void *)` as the `close:` of something, `const void *` for `Bytes`, `const unsigned char *` for `string`. The crate follows `mosaic_c`.
5. **Enums of C** are `unsigned` for gcc and clang if no value is negative, and `int` for Visual Studio's compiler. A file is right for one of them only. Both could be accepted.
6. **`long`** has another size on Windows. One block can't say it, and `needs` or `when` don't help.
7. **`out x: int64` for `long long *`** is refused by the C compilers on Linux, where `int64_t` is `long`. `mosaic_c` could put a variable of the right type in between, as it does it for handles. The same goes for `out` with an enum. Meanwhile both are left out.
8. **Structs and constants have no `= "…"`**: `struct tm`, which has no other name, can't be declared, and a constant whose name is a word of Mosaic neither.
9. **A text that has to be freed** needs "a second function that reads it", which libraries don't have.
10. **`none` in a struct for JavaScript** arrives as a field with `undefined`, and this replaces the default in `{ ...defaults, ...options }`. marked and many others do that. A field that is `none` shouldn't be there.
11. **Values of enums in JavaScript** are the names of cases, so `"source-over"`, `"async"` and `"GET"` can't be cases. They become `string`.
12. `mosaic_ir::Extern` has functions only. Constants of a block don't arrive in the generators.
