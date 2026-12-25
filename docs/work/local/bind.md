# Declarations for foreign libraries
Status: working
Updated: 2026-12-25 00:32 UTC
Paths: as on the board: new crate `crates/mosaic_bind`

## Done

[The README of the crate](../../../crates/mosaic_bind/README.md) has the rules with their reasons.

- By hand first: declarations for sqlite3.h, zlib.h, marked, date-fns and maplibre-gl, in `tests/by_hand/`. The rules come from these.
- What both sides share: the model of a library, what chapter 18 allows, names, documentation made shorter, options, problems with a place, and the writer. The formatter leaves its text as it is.
- `examples/bind.rs` has the options that `mosaic bind` will have, and shows doubts and mistakes as it would.

**C**

- Reading: the preprocessor of the system's compiler (`-E -dD`), and a parser of our own for all of C's declarations, with the attributes of gcc, clang and Visual Studio. Comments come from the original file, by line, because gcc and clang both lose those behind `#define`.
- Constants from macros and enums, computed with C's types. Structs by value and as `out`. Constants that are pointers, such as `SQLITE_TRANSIENT`.
- Handles, and what closes them: by the name, by what the comments say, and by who gives and takes them. What would end one twice is left out, and a function whose name says more than the handle's is only a doubt: `XVendorRelease(display)` gives a number.
- Texts that have to be freed are handles of their own with a function that reads them. Callbacks that can be `NULL` are `none`. `curl_easy_setopt` gets one declaration for each type of its last argument.
- A count is only taken for the length of memory if its name and type fit: `opus_encode(pcm, frame_size)` and `snd_pcm_writei(buffer, size)` count frames. An `unsigned char *` without a word about it is memory, and not one byte.
- Names of parameters that only stand in comments, as in Xlib.
- Titles of groups, as the header has them. Doubts with a question, and at the end what is left out, by reason.
- All of the five results were read from the first to the last line, and the rules changed until nothing in them looked wrong.

**JavaScript**

- Finds the package and the files with its types, and reads them with a parser of our own. Functions with several forms, structs, enums, optional fields, handles, classes with constructors and methods, callbacks, promises, and files that export others.
- This half is still being worked on. Its part of this report and of the README is older than the code.

## How it was tested

In the container of the fifth machine: gcc 13.3, clang 18.1, Node 22, Ubuntu 24.04. Other tasks were building at the same time, with a load of 15 to 35 on 4 cores.

- `cargo test -p mosaic_bind`: 67 passed. `cargo clippy -p mosaic_bind --all-targets --no-deps -- -D warnings` and `cargo fmt -p mosaic_bind --check`: nothing.
- Each output goes to `mosaic_check` and fails on warnings too, goes through the formatter without a change, and is made twice for the headers in `tests/c`.

**C**

| Header | Declared | Left out | To check |
| --- | ---: | ---: | ---: |
| sqlite3.h 3.45 | 636 | 148 | 0 |
| zlib.h 1.3 | 72 | 54 | 1 |
| curl/curl.h 8.5 | 1203 | 35 | 11 |
| SDL2/SDL.h 2.30 | 1975 | 494 | 10 |
| lua5.4/lauxlib.h | 219 | 112 | 0 |

- gcc and clang get a call of each function and constant, written as `mosaic_c` does it: `MOSAIC_BIND_HEADER=all cargo test -p mosaic_bind --test c whole_headers`. They accept everything from 95 headers, among them OpenSSL, GTK, GLib, FFmpeg, libgit2, libxml2, Python and X11. Without the variable the test takes a few of them.
- `MOSAIC_BIND_HEADER=all cargo test -p mosaic_bind --lib real_headers other_systems`: what was read agrees with the compiler about sizes, offsets and values, for the same headers with gcc and clang, and for a few with the compilers for ARM (64 and 32 bits) and MinGW.
- 4579 headers of this system went through the example, all below `/usr/include` in up to two folders except for C++ and a few others. None made it panic or take a minute. 3033 gave a file. The other 1546 gave a message with the reason: a missing header or folder, or "Only <gtk/gtk.h> can be included directly."
- gcc and clang then got the files of 2244 of the 3033, taken at random except for 430. They accept 1876 and refuse 368. In 360 of these the first mistake is in the header itself, which doesn't compile alone. The tool names the missing type for most of them. 8 are the fault of the declarations: `hb_color_get_blue` in five headers of HarfBuzz, `thai/wtt.h`, `selinux/restorecon.h` and `sqlite3ext.h`. The last one is solved. For the others see 14 and 17 below. This ran with the code as it was between 23:40 and 23:55, before the last changes. The 95 headers above ran with the last code.
- Programs run with the real libraries, with the sanitizers for addresses and undefined behavior: SQLite (writes and reads rows, frees messages, closes in any order), zlib, curl (reads a file), Lua, SDL (without a display). They are C on top of the glue that `tests/common/cc.rs` writes, not Mosaic.
- `tests/c/run/people.mos` is a small program in Mosaic on top of the declarations of SQLite: it opens a database, adds people and reads them. The checker accepts it. Because it doesn't know the types in an `extern` block, the test also puts ordinary functions with the same types in its place. Changes that are wrong in the program are found then.
- Headers with random mistakes in them: 2000 for each header of `tests/c`, no panic (`MOSAIC_BIND_ROUNDS=2000`).
- How long it takes, `--release`, the time of the processor for the tool alone, best of 7: zlib.h and curl.h 0.01 s, sqlite3.h 0.06 s, SDL.h 0.10 s, openssl/ssl.h 0.33 s, gtk.h 0.63 s. The preprocessor needs 0.03 to 0.23 s more.

**JavaScript**, at 21:06: Node looks at each expression of the package in `tests/js`. The packages that npm installs with marked, date-fns, chart.js, maplibre-gl, zod, zustand and nanoid went through without a mistake of the tool (`MOSAIC_BIND_PROJECT=folder`).

Never run: Visual Studio's compiler, macOS, Windows. No program in Mosaic has called a library through one of these files yet: `mosaic_check` makes nothing of an `extern` block for `mosaic_c`.

## Questions

1. Do functions from npm keep their names (`addDays`), or do they become `add_days`? The specification says nothing. Meanwhile they keep them, because people look them up.
2. Is it right that nothing from JavaScript gets a `close:`? Then a program that wants it writes it by hand. Meanwhile: yes.

## For others

**For `architecture.md`**: `mosaic_bind` | Declarations for C headers and npm packages | base, syntax

**The checker** looks at almost nothing in an `extern` block, and gives nothing of it to the generators: no code in `mosaic_check` fills `Program::externs`. It accepts types that don't exist, `Map<View, int>` for C, `out b: string`, `close:` with a function that isn't there, and two parameters with one name. All codes `extern.*` are in `NOT_YET` of `crates/mosaic_check/src/codes/tests/checked.rs`. `src/rules.rs` of this crate has the table as code, if that helps.

**`mosaic_js`** didn't compile on the commit that this branch began with (`look::EDGES` in `src/css/finish.rs`). It is right on the shared branch now.

What the specification, chapter 18, makes impossible or awkward. Nothing of this was changed:

1. **Bytes can't come from C.** `gzread`, `compress`, `sqlite3_column_blob`: nothing can say "memory of this size, which the function fills", or "a pointer and a count as the result". This is what is missing most.
2. **A pointer to a struct as an argument** can't be said: `SDL_RenderFillRect(renderer, &rect)`, `deflate(stream, flush)`.
3. **Functions with any number of arguments**: "the number of parameters is the same" forbids `curl_easy_setopt`, without which curl can do nothing. The crate writes one declaration for each type that the last argument can have, `func curl_easy_setopt_string(…) = "curl_easy_setopt"`, and `mosaic_c` would compile it. The sentence should allow this.
4. **`extern.mismatch`** wants "the same type or another name for it". By the letter, that forbids what `mosaic_c` accepts and what libraries need: `sqlite3_free(void *)` as the `close:` of something, `const void *` for `Bytes`, `const unsigned char *` for `string`. The crate follows `mosaic_c`.
5. **Enums of C** are `unsigned` for gcc and clang if no value is negative, and `int` for Visual Studio's compiler. A file is right for one of them only. Both could be accepted.
6. **`long`** has another size on Windows. One block can't say it, and `needs` or `when` don't help.
7. **`out x: int64` for `long long *`** is refused by the C compilers on Linux, where `int64_t` is `long`. `mosaic_c` could put a variable of the right type in between, as it does it for handles. The same goes for `out` with an enum. Meanwhile both are left out.
8. **Structs and constants have no `= "…"`**: `struct tm`, which has no other name, can't be declared, and a constant whose name is a word of Mosaic neither.
9. **A text that has to be freed** needs "a second function that reads it", which libraries don't have. The crate declares `strstr` of `string.h` for it, which gives its first argument again. A function of Mosaic for this would be clearer.
10. **`none` in a struct for JavaScript** arrives as a field with `undefined`, and this replaces the default in `{ ...defaults, ...options }`. marked and many others do that. A field that is `none` shouldn't be there.
11. **Values of enums in JavaScript** are the names of cases, so `"source-over"`, `"async"` and `"GET"` can't be cases. They become `string`.
12. `mosaic_ir::Extern` has functions only. Constants of a block don't arrive in the generators.
13. **`link.x` has no key for macros.** Some headers want one before them (`PCRE2_CODE_UNIT_WIDTH`). A header of one's own does it, and the crate says so. `defines = ["NAME=1"]` would be shorter.
14. **A macro with the name of a function** is what `mosaic_c` calls, because it writes `name(…)`. `hb_color_get_blue` of HarfBuzz and `TACchtype` of libthai then have another type, and the C compiler refuses the declaration. `(name)(…)` would call the function. To see it: `MOSAIC_BIND_HEADER=hb-aat` with the line `harfbuzz/hb-aat.h` in `tests/c/headers.txt`, and `cargo test -p mosaic_bind --test c whole_headers`.
15. **Macros that are used like functions** can't be declared, because the header has no signature for them: `lua_pop`, `lua_pcall`, `deflateInit`, `SDL_LoadBMP`. `mosaic_c` could call them as they are. If the C compiler accepts the call, more can't be known.
16. **A `Bytes` for `const char *text, size_t length`** fits what `mosaic_c` does, but texts then need `to_bytes()` in the program. A `string` could give both, with its real length.
17. **A struct that is first named between the parentheses of a function**, as in `selinux/restorecon.h`, is another struct for each function in C. The compiler refuses a pointer to it from outside. Nothing but a header of one's own that names the struct first helps.

## To go on

- **Finished**: the half for C, with its tests and its part of this report.
- **Half done**: the half for JavaScript, in `crates/mosaic_bind/src/js/`. Each declaration is compared with the package itself in Node (`crates/mosaic_bind/tests/js`), and what that finds is mended one after the other, at the moment in `types.rs`, `decide.rs` and `cross.rs`: arrays and maps that a package declares itself, and names that a package gives twice. The parts of this report and of the README about JavaScript are older than the code, also the numbers.
- **Next**: run the packages of `tests/js` again and write the numbers down; take in the shared branch, which only collides in `Cargo.lock` if at all; then the command `mosaic bind` in `mosaic_cli`, whose options are those of `examples/bind.rs`; then `foreign`, for which the list under *For others* says what chapter 18 lacks.
- **Waits for an answer**: the two questions above. What is built does what stands behind "Meanwhile".
