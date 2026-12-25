# Declarations for foreign libraries
Status: ready
Updated: 2026-12-25 09:45 UTC
Paths: new crate `crates/mosaic_bind`; `crates/mosaic_tools/src/bind.rs`, `crates/mosaic_cli/src/commands/bind.rs` and their tests

## Done

[The README of the crate](../../../crates/mosaic_bind/README.md) has the rules with their reasons.

- By hand first: declarations for sqlite3.h, zlib.h, marked, date-fns and maplibre-gl, in `tests/by_hand/`. The rules come from these.
- What both sides share: the model of a library, what chapter 18 allows, names, documentation made shorter, options, problems with a place, and the writer. The formatter leaves its text as it is.
- **The command**: `mosaic bind sqlite3.h` and `mosaic bind marked`. It prints the declarations or writes them with `--out`, says how many there are, how many are left out and how many have to be checked, and looks for a package in the project's `node_modules`. The options are the ones of `examples/bind.rs`, and `--json` gives the same for programs.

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

- Finding: `exports` with conditions, `typesVersions`, `types`, a `.d.ts` next to `main`, `@types`, entries such as `date-fns/format`, files of the project. What to do is said for a package without declarations. Nothing outside of a package is read, whatever its links say.
- Reading: all of TypeScript's declarations, over all files that a name leads to: `export *`, `export =`, namespaces, `declare module`, `declare global`, parts of an interface in several places. Types are computed: generics with defaults, conditions with `infer`, mapped types, `keyof`, `typeof`, templates.
- Classes as handles with functions, properties, static members, events with their names, and one handle for a family of classes that extend each other. Options as structs, with their functions as parameters. Forms of a function joined. Values that need it are changed on the way: `Record` and `Map`, `RegExp`, `URL`, `null`, lists, errors.
- Values without a type in Mosaic are a `JsValue`, which JSON makes. What can't be said is left out, with a reason.
- What the declarations have and the code doesn't is left out, as far as the text of the code says it.
- The rules are in `tests/js/rules.txt` as small cases, and six packages of our own are in `tests/js` with their whole output.

## How it was tested

In the container of the fifth machine: gcc 13.3, clang 18.1, Node 22, Ubuntu 24.04. Other tasks were building at the same time, with a load of 15 to 35 on 4 cores.

- `cargo test -p mosaic_bind`: 81 passed. Without `MOSAIC_BIND_PROJECT`, the tests with real packages say that they did nothing. `cargo clippy -p mosaic_bind --all-targets --no-deps -- -D warnings` and `cargo fmt -p mosaic_bind --check`: nothing.
- **On GitHub's machine**, with the shared branch as of `64c997a4c` taken in: all tests of `mosaic_bind` pass, and those of the command. Three others are red there and have nothing to do with this branch: `fix::tests::certain_fixes_do_no_harm_together` in `mosaic_tools` (a `Link` with `href` twice), and `gallery::sizes` and `everything::every_example_runs` (compass, conduit, syncups) in `mosaic_cli`.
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
- `tests/c/run/people.mos` is a small program in Mosaic on top of the declarations of SQLite: it opens a database, adds people and reads them. The checker accepts it.
- Headers with random mistakes in them: 2000 for each header of `tests/c`, no panic (`MOSAIC_BIND_ROUNDS=2000`).
- How long it takes, `--release`, the time of the processor for the tool alone, best of 7: zlib.h and curl.h 0.01 s, sqlite3.h 0.06 s, SDL.h 0.10 s, openssl/ssl.h 0.33 s, gtk.h 0.63 s. The preprocessor needs 0.03 to 0.23 s more.

**JavaScript**

| Package | Declared | Left out | Expressions called | Members looked at |
| --- | ---: | ---: | ---: | ---: |
| three 0.188.0 | 3959 | 220 | 3492 | 4602 |
| lodash-es 4.18.1 | 2409 | 362 | 2381 | 4178 |
| maplibre-gl 6.23.1 | 1263 | 237 | 1114 | 1966 |
| chart.js 4.6.4 | 982 | 226 | 864 | 1326 |
| leaflet 1.9.4 | 836 | 116 | 762 | 1082 |
| zod 4.6.7 | 628 | 555 | 577 | 562 |
| date-fns 4.4.0 | 314 | 218 | 263 | 6 |
| luxon 3.7.2 | 295 | 35 | 251 | 356 |
| markdown-it 15.2.1 | 219 | 31 | 191 | 258 |
| marked 18.4.4 | 178 | 19 | 137 | 214 |
| highlight.js 11.13.0 | 67 | 7 | 52 | 2 |
| dayjs 1.11.23 | 55 | 2 | 48 | 78 |
| fuse.js 7.5.0 | 47 | 12 | 33 | 42 |
| idb-keyval 6.3.0 | 13 | 5 | 11 | 0 |
| nanoid 6.0.2 | 6 | 1 | 4 | 0 |

- **Compared with the packages themselves**, in Node 22 and in Chromium: `MOSAIC_BIND_PROJECT=folder cargo test -p mosaic_bind --test js whole_packages`. The checker accepts each output.

  | Project | Packages with types | Declared | Expressions called | Members looked at | of these not seen | Packages that differ | Not loaded |
  | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
  | those above with what they need | 85 | 19417 | 17027 | 22184 | 3652 | 16 | 1 |
  | many others | 475 | 61150 | 46756 | 53630 | 10983 | 50 | 18 |

  "Not seen" means that nothing could be made that has the member, so nothing is known about it. "Not loaded" are packages that need something that isn't there, or that take too long. The second row ran before the last merge and the last two corrections, which change what is written for four of its packages.
- **What differs in the first row was read line by line.** Everywhere the types of the package aren't true, or a value needs something to happen first: @types/d3-scale has functions for `scaleSequentialQuantile` that the code lacks, highlight.js says that a `RegExp` is a text, luxon says `string` for settings that are `null`, and `Command.args` of commander isn't there before `parse`. Such a function stops the program with a message when it is called.
- **What differs in the second row was read up to 13 lines for each package.** There is one mistake of the tool: `compileToFunction` and `createBaseVNode` of vue are only there as `compile` and `createElementVNode`, because `vue/index.mjs` says `export * from './index.js'`, and that is older code whose names aren't read.
- **Programs**: 18 in Mosaic with real packages, 5 of them in a page, with 49 results. All are as written at their ends. They use the real blocks, through the checker, `mosaic_ir` and `mosaic_js`, as a released program.
- **The reader compared with TypeScript 6.0.3**, file by file: 18428 files give the same, and 6 are broken for both.
- Types without an end, circles, links that lead out, enormous files, and declarations with random mistakes: nothing hangs or fails (`tests/hostile.rs`).
- **Speed**, released, before the last changes, time of the processor, the best of 7 with a load of 22: three 0.62 s, maplibre-gl 0.58 s, chart.js 0.45 s, leaflet 0.14 s, highlight.js 0.01 s. **zod needs 1.2 s and lodash-es 2.9 s**, which is more than a second.

Never run: Visual Studio's compiler, macOS, Windows. No program in Mosaic has called a library in C through one of these files yet.

## Questions

1. Do functions from npm keep their names (`addDays`), or do they become `add_days`? The specification says nothing. Meanwhile they keep them, because people look them up.
2. Is it right that nothing from JavaScript gets a `close:`? Then a program that wants it writes it by hand. Meanwhile: yes.
3. **Can a function be the result of a foreign function in JavaScript?** The table of chapter 18 has a row for functions, and `mosaic_js` takes them. The sentence above it only names parameters, and the checker refuses results (`extern.type`, with a case in `extern.txt`). Meanwhile each kind of function that is given is a handle: `type FloatToString = "Function"`, with `float_to_string_call(it, value)`. With yes, `src/js/held.rs` goes away, and `interpolateRgb("red", "blue")(0.5)` works. d3 alone has more than a hundred such functions.
4. **May a callback with a result read objects of JavaScript?** See 20 below. Meanwhile: only with `--pure`.

## For others

**For `architecture.md`**: `mosaic_bind` | Declarations for C headers and npm packages | base, syntax. And `mosaic_tools` uses it.

**For the table in `tools.md`**, after `mosaic docs`: `mosaic bind <header or package>` | Writes the `extern` declarations for a C header or a package from npm, and says what is left out and why. `--out <file>` writes a file

**The library**: `std/ui/overlays.mos:97` (`Box(pad_top: 100px)`) gives the warning `style.literal` in each project that is checked. The tests of this crate therefore leave out warnings about files of `std`.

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
10. (Solved in `mosaic_js`: a field that is `none` isn't there, and last arguments that are `none` aren't either.)
11. **Values of enums in JavaScript** are the names of cases, so `"source-over"`, `"async"` and `"GET"` can't be cases. They become `string`.
12. `mosaic_ir::Extern` has functions only. Constants of a block don't arrive in the generators.
13. **`link.x` has no key for macros.** Some headers want one before them (`PCRE2_CODE_UNIT_WIDTH`). A header of one's own does it, and the crate says so. `defines = ["NAME=1"]` would be shorter.
14. **A macro with the name of a function** is what `mosaic_c` calls, because it writes `name(…)`. `hb_color_get_blue` of HarfBuzz and `TACchtype` of libthai then have another type, and the C compiler refuses the declaration. `(name)(…)` would call the function. To see it: `MOSAIC_BIND_HEADER=hb-aat` with the line `harfbuzz/hb-aat.h` in `tests/c/headers.txt`, and `cargo test -p mosaic_bind --test c whole_headers`.
15. **Macros that are used like functions** can't be declared, because the header has no signature for them: `lua_pop`, `lua_pcall`, `deflateInit`, `SDL_LoadBMP`. `mosaic_c` could call them as they are. If the C compiler accepts the call, more can't be known.
16. **A `Bytes` for `const char *text, size_t length`** fits what `mosaic_c` does, but texts then need `to_bytes()` in the program. A `string` could give both, with its real length.
17. **A struct that is first named between the parentheses of a function**, as in `selinux/restorecon.h`, is another struct for each function in C. The compiler refuses a pointer to it from outside. Nothing but a header of one's own that names the struct first helps.
18. **A function of Mosaic is a new one for JavaScript each time**, so nothing can take a listener away: `map.off("click", listener)`. Those functions are left out. A handle for a function that was given would solve it.
19. **A callback with a result can't be kept** (`extern.callback`), so `new Fuse(list, { getFn })` and `memoize(load)` can't be said. A file in JavaScript of one's own has to do it.
20. **A callback with a result has to be pure** (`effect.hidden`), and nothing that reads an object of JavaScript is. So `sumBy(values, it => …)` of lodash can't look into its values, unless somebody promises it: `--pure js_json`. The tool doesn't do that by itself, because JavaScript can change every object. How should such callbacks be possible? This is question 4 above.

## To go on

- **Finished**: both halves, with their tests, and the command `mosaic bind`.
- **Next**: names behind `export * from` older code (`all_names` in `src/js/code.rs` gives up there; vue shows it), then what the README has under "Not built yet". Then `foreign`, for which the list above says what chapter 18 lacks.
- **Waits for an answer**: questions 1 to 4 above. What is built does what stands behind "Meanwhile".
