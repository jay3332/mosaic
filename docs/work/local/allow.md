# `@allow(code, "why")`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_syntax, crates/mosaic_check/src/{allow,codes/annotations}.rs, crates/mosaic_prove/src/check, crates/mosaic_tools/src/diff, editors, spec chapters 2, 3 and 7

On top of `local/argument-warnings`, which stands on `local/joins-syntax`.

## Done

- The parser reads `@allow(code, "why")` in front of declarations, members, statements and views, and `mosaic fmt` puts each on a line of its own. `Module.annotations` has all of a file, each with what it is about: what follows, without what stands in braces there.
- The checker leaves the warning out. Errors: `annotation.argument` (unknown name, name of an error, no reason) and `annotation.place` (in front of an `import`). Warning: `annotation.unused`, with a certain fix. It isn't given while the program has errors.
- `layout.overflow` can be allowed where `mosaic prove` gives it too.
- `mosaic diff` lists new ones, in JSON as `allowed_warnings`.
- The grammar in the specification, the guide, and the highlighting for tree-sitter, TextMate, Sublime, highlight.js and Prism.
- `try.yml` has `-f update=true`: a run writes the expected texts anew and gives them as a patch, for machines that can't compile.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Not finished yet.

## Questions

None.

## For others

- `@repr` and `@no_alloc` can use the same parser: `annotations()` in `parser/annotation.rs` knows only the name `allow`, and the grammar in chapter 3 too.
- Nothing says that an `@allow(layout.overflow, …)` isn't needed any more, because the checker can't know what the prover finds.
- `mosaic fmt` doesn't move a `///` that stands behind an annotation. There are no annotations in front of parameters and arms of a `match`.
