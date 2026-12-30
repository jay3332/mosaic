# The package `database`

Status: ready
Updated: 2026-12-30 22:08 UTC
Paths: packages/database, docs/design/{database,reach}.md, `files.whole_path` in std, crates/mosaic_{c,interp,js,play,rt,tools} and spec, .gitattributes

Row 8 of [reach.md 7](../../design/reach.md#7-what-a-first-release-needs), on top of `local/six-together` (now `48714cafe`). The design is [database.md](../../design/database.md), and the chapter for programs the [README](../../../packages/database/README.md).

## Done

- **The package**: `Database(path, steps:)`, `rows`, `first`, `column`, `run`, `all_or_none`, `changes`, `values`, `Blob`, `DatabaseError`, and `TestDatabase` for tests.
- **SQLite 3.55.0** isn't in this branch: `packages/database/sqlite/get.sh` fetches it with a fixed SHA-256 (9.8 MB, public domain). It is compiled along on every system. `c/database.c` sets its options, and answers a question in one foreign call, with JSON for the values and the rows.
- **`files.whole_path(path)`**, new in std: the path of a file for code in C or Rust that opens files itself. `MOS_INTERFACE` is 64 here, and becomes **68** with the next merge of the joined state. `..` isn't refused, because `files` doesn't refuse it either: `whole_path` gives what `files.read` would open. `paths.inside` is for names from others.
- **`json.fields_of<T>()`**, new in std: the names of a struct's fields in JSON, also of those that `json.encode` leaves out because they are `none`. The compiler puts a constant in its place, so no backend knows of it.
- **A slip in a name is an error**: a place without a field. The message also names the fields without a place, because that shows the slip. Before, `:titel` became `null`. A field that is `none` still is `null`. A struct may have more fields than the SQL has places; a tuple or a map may not.
- **The window goes on.** Every question runs on another thread. A cancel ends one that reads. `run` and the end of `all_or_none` go through once they have begun.
- `rows`, `first` and `column` refuse statements that write, outside of `all_or_none`: such a call could be cancelled after it has written, and then `changes` wouldn't say so.
- **Programs**: `examples/notes`, a list with a search in the texts, and `native`, which tests the package with SQLite itself.

## What packages with C are missing

1. The place of the files of an app. Done, as above.
2. **`mosaic run` can't run C.** A program with a database shows its views there, and stops at the first question.
3. **`mosaic test` can't test C.** So `native` is a program that tests itself, and an app has one database, so it has to be started several times to be several versions.

A smaller one, in *Left out* of the design: `"… where id = $id"` would read best, but a text with `$` is put together at once. It needs a kind of text that keeps its values apart.

**On `local/database`, a mistake of mine, repaired:** the first commit of this branch, `c50373294`, had old versions of 36 files of other work in it, so it undid changes that `six-together` had (`10e8bfedb`). They are back. Compared with `48714cafe`, the branch now changes nothing that isn't named in this report. Anything that took a commit of `local/database` in before this one has to look at that.

## How it was tested

- **`database.c`** alone, by hand, on Linux: gcc 12 with `-Wall -Wextra -fsanitize=address,undefined`, with the SQLite 3.40.1 of the system and a small program around it. No warnings and no findings, and its outputs were read: values and rows of each type, rules, steps, a newer file, transactions, the tables of a change with foreign keys, slips in names, and a stop after 100 ms.
- **In the interpreter**, with the binary of `six-5`, in which `files.whole_path` and `json.fields_of` were replaced, because they are newer: 10 tests of the package, 3 of `examples/notes`, and the program in the README. `mosaic check` finds nothing in `native`.
- **Transactions** are 4 of the tests of the package, with a stand-in for the C: three at once, a mistake in one, `database` in one (`.busy` after five seconds), and a view that goes away at five different moments.
- **On GitHub**: `gh workflow run try.yml --ref local/database -f packages=true` tests every package on three systems, with `native/try.sh` where there is one. 52804219065 passed for `f082c7900` on Linux, macOS and Windows, with SQLite itself: `native` is 2.2 MB, and 2.0 MB on macOS. 52842695577 passed for the same commit with `mosaic_rt mosaic_c mosaic_interp mosaic_tools` on Linux, and nothing left out.

## Repaired on the way

- **Async functions of C on macOS and Windows:** in a native program that runs nothing else on other threads, such a call wrote the end of its own stack over that of the program. After the first question a program could stop with `program.too_deep`, though it wasn't deep. On Linux the stacks lie the other way round, so there the check only found nothing any more. `mos_thread_begins` in the core tells them apart, and `crates/mosaic_rt/tests/c/services.c` looks at it. `knows_its_stack_after_a_call_of_c` in `crates/mosaic_cli/tests/program/build.rs` is a program without a database that shows the fault; Build runs it on three systems, with the tests that are there already. No run has had this test yet: it has only been through `mosaic check`.
  - *Can a function of the program run on such a thread, without `MOS_THREADS`?* No, by reading the code. A callback that C calls there doesn't run at once: `mos_callback_from_c` in `runtime/src/foreign.c` compares the address of a variable that each thread has (`home == &here`), and `mos_work_post` brings the arguments to the thread of the program. For Rust, `take_far` in `runtime/rust/border.rs` never says that a call is on the thread of the program, so `mos_callback_call` posts it too. The checker doesn't let one for C give a result there (`mosaic_check/src/externs/called.rs`). What comes after the call (`done`) runs on the thread of the program, and works in the background run in place.
- In a native program, a local with the name `result` that lives longer than a wait, in an async function that gives something, had the same name as the result of the task: "the C compiler doesn't accept program.c". The random tasks of `mosaic_c` use the name now.

## Not confirmed

- `files.whole_path` in a page, where it only gives `.failed`.
- iOS and Android, and the example in a window.
- That a page without `files.whole_path` keeps its size. Its JavaScript is a function of its own, and only functions that are used are taken along. That wasn't measured.

## Questions

**Where does the source of SQLite lie?** `sqlite3.c` and `sqlite3.h` are 10.5 MB. In git they are **2.5 MB** (`git pack-objects`); the whole repository is 91 MB by what GitHub says. What was once in the history of `main` is in every full clone for ever, and each new version of SQLite adds to it.

| | For | Against |
| --- | --- | --- |
| **1. In this repository**, as now | Nothing to do. A change of the language and of the package is one commit, and tests need no network | 2.5 MB for everybody who clones Mosaic, also without a database. And nobody can `mosaic add` a package in a folder of a repository yet |
| **2. With the package elsewhere** | `main` stays small, and `mosaic add database` works. That needs a repository of its own, such as `mosaic-database`: `mosaic-packages` is only the list with an address for each package, and can't have the package itself today | A change of the language that breaks the package shows later, or tests have to fetch it |
| **3. Fetched when a program is built**, with a fixed checksum | Nothing large lies anywhere | `[link]` has no key for that yet. Each first build needs the network and sqlite.org, and `--offline` fails. Packages with C could load anything from anywhere, which somebody has to look at |

**Recommended: 2, with the code of the package staying here.** The published repository `mosaic-database` has everything, SQLite too, so programs need nothing but `mosaic add`. This repository has the package without the two files, and a script of a few lines that fetches them with a fixed checksum, for tests on GitHub and for whoever works on the package. The language gets no new feature for it.

**To decide before this branch is taken in:** its commits have the files already, so a merge brings them into the history also if they are removed later. For 2 or 3, the branch has to be taken in as one new commit without them.

## For others

- `mosaic run` and `mosaic test` with C, as above.
