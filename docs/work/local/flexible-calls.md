# Calls without a type by themselves

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_check, crates/mosaic_interp, crates/mosaic_js, crates/mosaic_c, spec/src/chapters

On top of `local/both`. Writing three games in Mosaic showed three gaps.

## Done

Written, not compiled yet:

- A call of a generic function, struct or case whose type arguments nothing in it says, such as `Input(held: [.left])` and `Input()`, waits like `none` and `[]` do: as an argument, as an item, as a branch and beside `==` and `in`. The rule is "Expressions without a type" in chapter 4, and the code `body/lacks.rs`. It looks at how something is written and at the heads of what is called, reports nothing, and remembers its answer for each expression, so that calls in calls stay cheap.
- An expression only waits where it was `type.unknown` before, so no program that was accepted has other types.
- A lambda whose result is a plain value fits where an optional of an unknown type is expected: `keyed(3, key: x => x)` for `key: (T) -> K?`, and `xs.compact_map(x => x)`. The name of a function still has to fit exactly, as everywhere.
- `expect x == none` and `expect x is none` keep what `x` was, and show it with `none` on the other side: in the interpreter, in JavaScript and in C. For `!= none` there is nothing more to say.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Not yet. New cases in `generics.txt` and `calls.txt`, forms in `nesting.rs`, and `library/waiting.mos` for the interpreter, for JavaScript and for C, which takes the whole folder. What `expect` shows is in `blocks.rs` of the interpreter and in `programs/blocks.mos`, whose messages C compares with it, and `views.rs` asks JavaScript for the same.

## Questions

None.

## For others

`first([], 3)` and `both((1.5, none), 2.0)` were errors in the cases, and are right now.
