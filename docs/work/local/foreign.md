# C, second round
Status: working
Updated: 2026-12-28 08:23 UTC
Paths: crates/mosaic_c/src/code/externs, crates/mosaic_c/runtime/src/foreign.c, crates/mosaic_js/src/code/externs.rs, crates/mosaic_js/runtime/src/extern.js, crates/mosaic_syntax and mosaic_check for `count:` and `free:`, spec/src/chapters/18-interop.typ, docs/design/cores.md 13

Taken over by the ninth machine on 27 December. Joined with `red` and `joins-syntax`, and through them with everything the shared branch has. The collisions with `bind-2` in chapter 18 are resolved as its report says.

## Done
All of step 4 in `cores.md`:
- **118**: an `out` number and a list with 64 bits fit both `long *` and `long long *` of a header. The C compiler is asked with `_Generic` about the type of the whole function, so nothing is compiled twice, and a pointer to 32 bits is still refused.
- **Bytes in a text from C that aren't UTF-8** become U+FFFD, by the rule of browsers. The decoder gave the same as that of Python for 300,000 made-up inputs.
- **Memory from C**: `count:` and `free:` for results and `out` parameters, `out` for texts.
- **Handles keep open what they need.** A statement of a database keeps the database, also through structs, lists and handles between them. Who closes the database closes its statements first, the newest first. Two calls whose handles need the same one don't run at the same time. This holds in C, Rust and JavaScript under native programs, and on the web.

One decision differs from the design: a `count:` may only use numbers, parameters, `out` values, constants, `xs.count`, `+ - * /` and functions of the block that aren't `async`. Everything else would run in the middle of a call of C.

Corrected on the way: a function that closes a handle on the web gives its result now, which was lost. Calls in `await (a(), b())` count as awaited in C ("this function needs a component"): that was `small_programs`, `random_tasks`, `a_block_of_c` and `functions_in_…` in the table of `whole`.

## How it was tested
Try 52249391537 for `mosaic_c`: all tests passed but one, `no_compiler_warns`, for a doubled pair of brackets that `joins-syntax` has corrected already. The run for the joined branch is still to come.

## Questions
None.

## For others
- The grammars of the editors other than ours (tree-sitter, TextMate, Prism, highlight.js) don't know `count:` and `free:` yet. They need Node, which this machine doesn't have.
- Next here: `keep`, `cancel:` and functions for C.
