# What C keeps, calls and is told
Status: working
Updated: 2026-12-28 13:06 UTC
Paths: crates/mosaic_c/src/code/externs, crates/mosaic_c/runtime (`foreign.c`, `foreign.h`, `mosaic.h`), crates/mosaic_check/src/externs, crates/mosaic_syntax, crates/mosaic_ir (`Opaque`, `ExternFunc`), crates/mosaic_rt/src/foreign.rs, spec/src/chapters/18-interop.typ

Step 10 of `docs/design/cores.md`, on top of `local/both`. **Apart from `mosaic_syntax`, no Rust in it has been compiled yet**, and none of the tests in Rust has run.

## Done

- **`keep`** in front of a text, `Bytes`, a list of numbers or a function of an `extern c` block. The program holds the value until the handles are closed that the call gives, or else the first one that it gets.
- **`cancel:`** behind a type of handles, for C and Rust. If a task is cancelled while an `async` call runs, the function is called for each handle of the call and those that it needs.
- **Functions that C calls.** The C compiler finds out whether the `void *` comes first or last in the header. During the call they run at once and may give something, later or from another thread they are a turn of their own.
- Four codes: `extern.keep`, `extern.cancel`, `extern.callback_result` and `extern.context`. The last one only comes when a program is built, from an assertion in the C file for the library.
- Grammar, formatter, chapters 2, 3 and 18, the skill, mistakes for `mosaic_fuzz`. `MOS_INTERFACE` is 21.
- The interpreter and JavaScript need nothing: neither runs C.

What the design doesn't say, or says in another way:

- A call that is cancelled before it has begun never begins, if its handle has a `cancel:`.
- If a call gives several handles, all of them hold what C keeps. If at run time there is none, the value is let go right after the call.
- A handle that C gives to a function is lent. It is the one that the program has already, or else one that the program never closes. A handle that a function gives to C is held until the call ends.
- A null for a text without `?`, or a negative count, stops with `extern.result` in functions too.
- A `pure` function with `keep` counts as one that keeps its arguments.
- All lists of one function for C have the same type of count, and at most 256 types of a function are compared with the header.

## How it was tested

- `cargo check -p mosaic_syntax --tests` passes, `spec/check_grammar.py` finds no problems.
- `runtime/tests/foreign.c` is new and passes with all builds of gcc, and with its address, undefined and thread sanitizers. `ownership`, `tasks`, `turns`, `threads`, `order` and `stops` pass with `gcc -O1`. No other compiler was there, so clang, wasm and MSVC are untested.
- A sample of the generated C, written by hand, compiles with gcc.
- To run: `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_c`, `mosaic_rt`, `mosaic_interp`, `mosaic_prove`, `mosaic_shader`, `mosaic_lsp`, `mosaic_tools`, `mosaic_mcp`, `mosaic_fuzz`, and `skills/check.py`. New tests in `mosaic_c` are three in `tests/blocks.rs`.
- **Expected lines are missing** in `crates/mosaic_check/tests/cases/extern.txt` for "what ends a call", "what C keeps" and "functions that C calls": `UPDATE=1 cargo test -p mosaic_check --test golden`, and then read them. "what can't be passed to C" has changed.

## Questions

None.

## For others

- A cancel in the short moment before the function in C begins can come too early for a library that forgets it, as `sqlite3_interrupt` does. Then the call runs to its end, and its result is dropped.
- A missing `void *` is recognised by the types that the header most likely has. In a header that differs in something else too, it is `extern.library`.
- On Windows, pointers to `long` aren't matched. Such headers give `extern.library`.
- The grammars of other editors (tree-sitter, TextMate, Prism, highlight.js) don't know `keep` and `cancel:` yet, as with `count:` and `free:`.
- Ending C in the middle with `longjmp` belongs to step 11.
