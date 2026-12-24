# Declarations for foreign libraries
Status: working
Updated: 2026-12-24 20:27 UTC
Paths: as on the board: new crate `crates/mosaic_bind`

## Done

Begun. The plan:

- **C**: the compiler of the system does the preprocessing (`-E -dD -C`), so macros, include folders and platforms are right by definition. A reader of our own takes the declarations, their comments and the macros. No libclang.
- **JavaScript**: a reader of our own for `.d.ts` files, which follows `exports`, `types` and `import` in a package that is there. Nothing is downloaded, and nothing in a package is run.
- Both give the same model of a library. What people would do by hand is decided there: handles with `close:`, `out` parameters, texts, constants, structs, what is left out and why.
- One writer turns it into Mosaic, and the formatter and the checker have to accept every file.

## How it was tested
## Questions
## For others
