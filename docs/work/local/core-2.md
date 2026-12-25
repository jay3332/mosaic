# The library of additions 18

Status: ready
Updated: 2026-12-25 05:50 UTC
Paths: `std/core`, and what its functions need in `mosaic_ir`, `mosaic_interp`, `mosaic_c`, `mosaic_js`, `mosaic_rt` and `mosaic_text`; the chapters 4, 15, 19 and 20; `language.md`, the guide and the skills; this report

## Done

Everything of *The library* but `Regex`, pictures and fonts, and what belongs to `std/ui` (94, 96, 49, 133, 136).

- **JSON**: `names: .camel`, `.kebab` and `.pascal` (89). `json.Json` for any value; a `Json?` tells a `null` from a missing name (92). `Instant`, `Date` and `Time` are texts as in RFC 3339, with `parse` and `iso` (91). They are read as JavaScript, Go, Python, PostgreSQL, .NET, Java, Ruby and GitHub write them.
- **Files and storage**: `files.write(…, overwrite: false)` with `already_exists`, which holds when two programs try at once (100). `files.changed(path)` and `storage.changed(key)` (134, 97). They compare with what the program has read or written last, so its own changes don't count, and nothing is lost between two calls. Natively one thread looks at everything four times a second; in a browser the pages of a site tell each other.
- **`share.send`** gives `.shared`, `.copied` or `.cancelled` (138). The sheets of macOS and iOS report what became of them.
- **`router.back(to:)`** (137), and `router.push` of the current place does nothing (95).
- **Numbers**: `wrapping_…` and `saturating_…` for all whole numbers, `sqrt`, `abs`, `clamp` and others for `float32`, float literals beside a `float32` as in `min(x, 0.5)` (129, 139). `sin`, `cos` and `tan` are exact for the usual angles (139).
- **Texts and lists**: `trim_start`, `trim_end` (139), `text.cells` (45), `list.swap` (100).
- **Tests**: `found.find(…)` and `found.find_all(…)` look inside of a view (98). The message lists what is in it.

`MOS_INTERFACE` is 6 here; the shared branch has 5.

## How it was tested

After joining the shared branch at `145ef2eb`:

- `mosaic_interp`: unit tests 116, library 22, programs, using and sessions. `mosaic_ir`, `mosaic_preview`, `mosaic_play` and the cells of `mosaic_text`.
- `mosaic_rt` with `test-host`: unit tests 32, core 7, layout 2, and all eight programs. In `services`, another program changes a file. `todo` failed on the shared branch as well: its expected text lacked the keyboard in the field for editing, which has `autofocus`. That line is corrected.
- `mosaic_js`: every function of the library with random values against the interpreter (12), tests, golden, and the browser's `platform` 28 of 28, also small. A second page changes files and values there, as another page does.
- `mosaic_c`: every function of the library and of the examples against the interpreter, with sanitizers, drawing, and texts in many languages; tasks; the tests of the runtime with clang and gcc.
- `mosaic_rt` compiles for macOS, iOS (simulator), Windows and wasm without a warning.
- Clippy has nothing about lines of this branch. The programs in the changed chapters of the guide (23) and in the changed skills (9) have no problems. The specification is set, and its grammar and codes are checked.

**Fails on the shared branch as well, and is left:** `small_programs` in `mosaic_c` (`List_Point_2` instead of `List_Point`, a name only); `survives_reading_and_writing` in `mosaic_js`, whose copy of the tests looks for `mosaic_abi/addresses.txt` in `target`.

**Never seen:** the sheets for sharing on a screen; Android's code isn't compiled here; `storage.changed` of the wasm build is compiled and hasn't run in a page.

## Answers of the board, built

- `int` has `wrapping_…` and `saturating_…` as members, as all whole numbers have, and the free functions are gone. All programs, tests and texts here use the members. Who writes `wrapping_add(a, b)` is told the new form.
- `json.same_name` is an error: with `names`, two fields, two cases or two parts of a case would have the same name in JSON. If `names` isn't written as one of the four, all of them count. In a generic function nothing can be said, and the specification leaves that open.
- Chapter 4 says that a function that makes a `Json` is the way to have another text.

## To go on

Nothing is half done. What fails on the shared branch `cbee095` and was left: `each_service_ends_in_a_turn_of_its_own` in `mosaic_interp` (the last line of the log is missing); the end of `seams.mos` there (`clock.now()` in the text of a view is refused; its first two mistakes are corrected here); 26 cases in `mosaic_check` whose messages have changed, which somebody has to read before `UPDATE=1`; programs of `examples` with warnings about `export`, which the board has decided; five tests of `mosaic_fuzz`; `services` in `tests/tests.rs` of `mosaic_js`: with "a watch that is still busy", JavaScript prints `done with a` once more at the end than the interpreter.

## For others

- All tests of the library in `mosaic_js` failed because of `zone_offset`: Node used the time zone of the computer, and for a moment that no calendar has, such as infinity, `utcOffset` gave NaN and not 0. The tests run in UTC now, and `utcOffset` gives 0. All pass.
- `test_host.rs` in `mosaic_rt` gives `items` the new kind of ranges; the crate didn't compile with `test-host`.
- `local/pictures` changes `mosaic.h` too and still has `MOS_INTERFACE` 5. Whoever joins both takes 7.
- `mosaic_preview` and `mosaic_play` know the new requests. In a preview, `files.changed` looks at the file four times a second, `storage.changed` never comes, because nobody else has the texts of a preview, and `share.send` gives `.cancelled`. The page of the playground has no files.
- **The owner wants hot reload and a live preview in editors for certain** (25 December). Both are in the design and on the board. `mosaic-preview` (`local/preview`) reloads on each save already, and `mosaic/preview` of the language server is still unanswered while the editors have a command for it.
- Commits outside of my paths, each by itself: float literals beside a `float32` (`mosaic_check`); comparisons in C and JavaScript leave out functions that need a component; `tests/json.mjs` asks a fresh process when V8 misreads keys; the routers in the ports `compass` and `conduit` have `back(to:)`, and the stand-ins of `files` and `share` in the examples the new parameters; `fill_rule` in the icons of the C examples, which an earlier commit of mine in `core` had broken.
- `platform.page.js` failed on every computer west of Greenwich: `-0` instead of `0`. Corrected.
- For `corrections`: `mosaic-fuzz run pure` still makes programs with `-` before a `uint64`, which the checker refuses (seed 700112).
- For `languages`: `ago_text` with an absurd month such as 2147483647 differs between JavaScript and the interpreter.
