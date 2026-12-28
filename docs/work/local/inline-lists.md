# Fixed lists inside of their struct

Status: written, not compiled yet
Updated: 2026-12-28 13:59 UTC
Paths: crates/mosaic_c, crates/mosaic_fuzz, crates/mosaic_interp/tests/library

Step 14 of section 10 in `docs/design/low-level.md`, with `local/both-next` merged.

## Done

- `types/layout.rs` decides: a field `T[n]` of a struct of the program lies in it as `struct { T at[n]; }` (`Repr::Fixed`), if it takes at most 1 kB and its items are numbers, `bool`, `char`, `Color`, enums, optionals, tuples, structs or fixed lists, with nothing counted in them. Everything that wants the type of a field in C asks `Layouts::field_ty`. The IR is as it was.
- `types/fixed.rs` has the type in C, its way to a list and back, and equality, hash and order. JSON, packing and texts make a list and use its functions.
- `code/held.rs` works on the field where it is: `s.m[i]`, `s.m[i][j]`, `count`, `get`, assignments through places, loops, `forall` and `exists`, parts `s.m[a..<b]`, `==` of two such fields, a field given to another one, literals and `List.filled` with a constant count, constants. `let m = s.m` makes no list if its items are only looked at.
- Everything else reads the field as a list that is made for it: passing it to a function, storing it, functions of the library such as `map`. A function that changes it (`s.m.swap(0, 1)`, `f(&s.m)`) gets a list, which is written back. A loop that waits also goes through a list.
- These fields stay lists: larger ones, items with owners (`string`, lists, functions), `T[0]`, items that contain their own struct, and structs of `std` and of foreign functions. So do variables, states, parameters, and the parts of tuples and enums.
- `types/mark.rs`: such a field has nothing to mark for other threads, and can go to them.
- Random programs have fields `T[n]` in structs, read and change their items, and go through them.

## How it was tested

- `inline_lists.mos` passes in the interpreter, with a command built before this work. It has not run as C or JavaScript.
- A file written by hand with the same forms of C compiles without a warning (GCC, `-Wall -Wextra -Wpedantic`).
- The programs in `tests/inline_lists.rs`, and one with the forms that random programs now write, pass the checker.
- The Rust was only formatted and read. `mosaic_c` and `mosaic_fuzz` were not compiled.

## Questions

None.

## For others

- To run: `cargo test -p mosaic_c --test inline_lists --test blocks --test golden --test random --test std --test tasks --test externs`, and `cargo test -p mosaic_fuzz`.
- Missing: passing `s.m` to a function that only looks at the list still allocates. A list on the stack, or a lent part as in `docs/work/local/slices.md`, would do.
- A loop `for i in 0..<n` checks each index into such a field, unless the checker has proved it. For lists the loop plans can do that once.
