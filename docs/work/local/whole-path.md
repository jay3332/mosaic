# What the package `database` needs of Mosaic

Status: working
Updated: 2026-12-31 00:22 UTC
Paths: `files.whole_path` and `json.fields_of` in std, crates/mosaic_{c,interp,ir,js,play,rt,tools}, spec, docs/design/{database,reach}.md, .github/workflows/try.yml

For 0.2.0. The package itself goes to [`mosaic-database`](https://github.com/jay3332/mosaic-database), with SQLite, its tests and its example. That happens after 0.1.0, because it needs the two functions below. Nothing of it is here, and no commit of this branch has the source of SQLite. [The design](../../design/database.md) stays here.

## Done

- **`files.whole_path(path)`**, new in std: the path of a file for code in C or Rust that opens files itself. `MOS_INTERFACE` is **70** for it. `..` isn't refused, because `files` doesn't refuse it either: `whole_path` gives what `files.read` would open. `paths.inside` is for names from others.
- **`json.fields_of<T>()`**, new in std: the names of a struct's fields in JSON, also of those that `json.encode` leaves out because they are `none`. The compiler puts a constant in its place, so no backend knows of it.
- **Repaired:** in a native program, a local with the name `result` that lives longer than a wait, in an async function that gives something, had the same name as the result of the task: "the C compiler doesn't accept program.c". The random tasks of `mosaic_c` use the name now.
- **`try.yml -f packages=true`** runs the tests of everything in `packages`, on three systems.

**Why no test here fetches the package:** the parts that it uses have tests of their own here, and `mosaic_cli` has a program that calls C on another thread. Fetching would need the network and a new commit in two places for each change. A change of the language that the package doesn't fit shows in the workflow of `mosaic-database`, which builds the newest `main`. So it shows after the merge, and not before.

## How it was tested

On `local/database`, before the package went away, and on another base:

- Run 52804219065 for `f082c7900`: the package on Linux, macOS and Windows with SQLite itself, which uses both functions.
- Run 52842695577 for the same commit: `mosaic_rt mosaic_c mosaic_interp mosaic_tools` on Linux.

Here:

- **Pages don't grow by a byte.** The pages of `counter`, `todo`, `dashboard`, `mail`, `darkroom` and a small one that reads a file, built by the commands of 8c3cb88ef (Tool 52850836138) and of the same with this branch, d068b86c5 (Tool 52868498544): all files are equal.
- With that second command, the package passes `check`, `test` and `fmt`, and `mosaic audit` finds nothing wrong in its example.

No run of the tests has passed for this branch yet.

## A question that was asked

*Can a function of the program run on a thread of an async C function, without `MOS_THREADS`?* Its check of the depth would use the stack of another thread. No, by reading the code:

- `mos_callback_from_c` in `runtime/src/foreign.c` compares the address of a variable that each thread has (`home == &here`). From another thread, `mos_work_post` brings the arguments to the thread of the program.
- For Rust, `take_far` in `runtime/rust/border.rs` never says that a call is on the thread of the program, so `mos_callback_call` posts it too.
- What comes after the call (`done`) runs on the thread of the program, and works in the background run in place.

## Not confirmed

- `files.whole_path` in a browser, and on phones. A page that calls it can be built, and has the message that it always gives there.

## Questions

None.

## For others

- `mosaic run` and `mosaic test` can't run C. A program with a database shows its views in `mosaic run`, and stops at the first question.
