# review

Status: working
Updated: 2026-12-25 08:05 UTC
Paths: the report, and corrections of up to 20 lines

## Done

Read: `background` (step 1), `moments`, `core-2`. Next are `corrections-2`, `language-2`, `same-release` and `effects`.

Corrected, one commit each, with a test:

- **The Try workflow left out all tests that need a feature**, without a word: `library`, `blocks`, `pixels`, `words` and `components` of `mosaic_interp`, all but the unit tests of `mosaic_prove`, `core` of `mosaic_rt`. Who has tested `mosaic_interp` only with Try hasn't run the tests of the library.
- `storage`: when the disk was full in the middle of a write, everything that was stored afterwards was gone at the next start.
- `90deg.tan()` was `-Infinity`, because the cosine was -0.
- A program without a display that waits for `files.changed` or `storage.changed`, as in the example of the library, took 20 s for a picture and warned.
- `files.changed` on the web didn't tell of a file that was made after the program had found that it isn't there. In `mosaic run`, a write that failed hid what others had changed.
- In a preview, only one of two parts of a program that wait for the same file was told of a change, and none if the program had read the file first.
- `found.find` and `found.find_all` were missing on the web, so a test with them couldn't be built.
- Files with names of more than about 240 bytes couldn't be written, and the unfinished file of a program that was stopped stayed in `files.list`.
- `trim` on the web took quadratic time for a text with many spaces in the middle.
- In a window from right to left, `drag` and `scroll` in a test went the other way than on the web.
- `found.shown.box` of a link in a text was empty.
- `1e-99999999999999999999kb` was taken for 0 bytes without a word, and `0x10 px` had the certain correction `0x10px`, which is an error.
- The specification said that `names` leaves all keys of maps alone. Cases of an enum are renamed there too, in every target.

## For others

By crate, the worst first.

- `mosaic_interp`, `mosaic_js`, `mosaic_c`, chapter 4: **a cleared optional comes back.** `struct Settings { name: string? = "Ana" }` with `name: none` is written as `{}` and read as `"Ana"`. Both follow the specification. See it with `json.decode<Settings>(json.encode(Settings(name: none)))`. It should write `null` when a field has a default other than `none`: `json/write.rs:110`, `code/json.rs:256`, `types/json.rs:245`.
- `mosaic_check` `body/expr.rs:319`: sizes with a point are only exact up to 2⁵³ bytes: `9007199254740993.0b == 9007199254740992b`. Chapter 2 says that bytes are counted exactly.
