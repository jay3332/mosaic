# The server for editors, second part: the changed file first
Status: working
Updated: 2026-12-25 16:35 UTC
Paths: this report; `crates/mosaic_check`, `crates/mosaic_lsp`; `table.rs`, `symbol.rs` and `source.rs` in `mosaic_base`; the syntax tree in `mosaic_syntax`; three tables of `mosaic_ir`; `workspace.rs` in `mosaic_tools`

Branch: `local/race-editor-2`, on top of `local/race-editor`, which is handed in by itself.

## What I chose

Nothing about a program is kept from one check to the next but the messages on the screen. Instead, the server hears about a mistake three times, from the nearest to the farthest:

1. **The file that somebody changes** is looked at alone, with the names and types of the files that it needs. What is wrong with its code is known after that. It takes as long with 1,000 components as with 100.
2. **The files that import it** come next, if a change can be seen from outside at all: those that are open, those of the same folder, and at most 32, on up to four threads.
3. **Everything** is checked behind that, and tells what it knows at two moments: when the code of all files is checked, and at the end, when the rules about the whole program are through. What it says replaces what the looks have said.

A look says exactly what the check of everything says about the same file at the first moment. So a message can come late, but it never comes and goes. The names and types of `std/` are shared by all of them, and nobody copies them any more.

What I left out on purpose: results by file or by component that are kept until something changes. See the questions.

## For whoever works in the checker

1. `Checker::code` is the first half of a check: names, types and code. What it has found is said before the rest is looked at (`Diagnostic::is_early`). `Checker::finish` is the second half: a new rule about the whole program is a line in its list `steps`.
2. What was said early stays. The second half only adds messages.
3. The first half says the same about a file when only this file is looked at. So ask for the code of something elsewhere with `global`, `cell_code`, `default_value` and `template_says`, and ask the project, not `self.modules`, which files there are. If a rule needs a file that nobody imports, `needed.rs` has to add it.
4. A new table in `Checker` has to be `Clone`: the compiler says so. If it is large, make it a `Table` or a `SharedMap` and add it to `Checker::share`. Whoever forgets that loses some time and nothing else.
5. The nodes of the syntax tree have a largest size (`ast.rs`). What makes one larger goes into a `Box`.

What reminds you: the compiler, those sizes, `tests/kept.rs` for 1 to 3 (it says how to repeat what failed), and `nothing_comes_and_goes` in the tests of `mosaic_lsp`.
