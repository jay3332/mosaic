# The package `database`

Status: working
Updated: 2026-12-30 08:41 UTC
Paths: packages/database, docs/design/{database,reach}.md, `files.whole_path` in std, crates/mosaic_{c,interp,js,play,rt,tools} and spec, .gitattributes

Row 8 of [reach.md 7](../../design/reach.md#7-what-a-first-release-needs), on top of `local/six-together` (`10e8bfedb`). The design is [database.md](../../design/database.md), and the chapter for programs the [README](../../../packages/database/README.md).

## Done

- **The package**: `Database(path, steps:)`, `rows`, `first`, `column`, `run`, `all_or_none`, `changes`, `values`, `Blob`, `DatabaseError`, and `TestDatabase` for tests.
- **SQLite 3.55.0** lies in it as it was published (9.8 MB, public domain, checked against the SHA3-256 of its page) and is compiled along on every system. `c/database.c` sets its options, and answers a question in one foreign call, with JSON for the values and the rows.
- **`files.whole_path(path)`**, new in std: the path of a file for code in C or Rust that opens files itself. `MOS_INTERFACE` is **62**. `..` isn't refused, because `files` doesn't refuse it either: `whole_path` gives what `files.read` would open. `paths.inside` is for names from others.
- **The window goes on.** Every question runs on another thread. A cancel ends one that reads. `run` and the end of `all_or_none` go through once they have begun.
- `rows`, `first` and `column` refuse statements that write, outside of `all_or_none`: such a call could be cancelled after it has written, and then `changes` wouldn't say so.
- **Programs**: `examples/notes`, a list with a search in the texts, and `native`, which tests the package with SQLite itself.

## What packages with C are missing

1. The place of the files of an app. Done, as above.
2. **`mosaic run` can't run C.** A program with a database shows its views there, and stops at the first question.
3. **`mosaic test` can't test C.** So `native` is a program that tests itself, and an app has one database, so it has to be started several times to be several versions.

Smaller ones, all in *Left out* or *Ask* of the design:

- `"… where id = $id"` would read best, but a text with `$` is put together at once. It needs a kind of text that keeps its values apart.
- `json.encode` leaves out a field that is `none`. So a slip in the name of a place can't be told from `none`, and gives `null`.

## How it was tested

- **`database.c`** alone, by hand, on Linux: gcc 12 with `-Wall -Wextra -fsanitize=address,undefined`, with the SQLite 3.40.1 of the system and a small program around it. No warnings and no findings, and its outputs were read: values and rows of each type, rules, steps, a newer file, transactions, the tables of a change with foreign keys, and a stop after 100 ms.
- **In the interpreter**, with the binary of `six-5`, in which `files.whole_path` was replaced by another function, because it is newer: 6 tests of the package, 3 of `examples/notes`, and the program in the README. `mosaic check` finds nothing in `native`.
- The order of transactions, with a stand-in for the C: two at once, a mistake in one, `database` in one (`.busy` after five seconds), and a view that goes away at six different moments. That was by hand, and isn't in the repository.

## Not confirmed

- **Nothing in Rust was compiled.** `files.whole_path` hasn't run anywhere, neither natively nor in the interpreter or a page.
- The package was never built: neither `sqlite3.c` with these options nor `native`. That is `sh packages/database/native/try.sh`.
- Windows, macOS, iOS and Android.
- That a page without `files.whole_path` keeps its size. Its JavaScript is a function of its own, and only functions that are used are taken along. That wasn't measured.

## For others

- `mosaic run` and `mosaic test` with C, as above.
