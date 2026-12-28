# Fixed lists inside of their struct

Status: working
Updated: 2026-12-28 13:30 UTC
Paths: crates/mosaic_c, crates/mosaic_fuzz, crates/mosaic_interp/tests/library

Step 14 of section 10 in `docs/design/low-level.md`, on top of `local/both`.

## Plan

- `Ty::Refined` with its `count` is still there after `mono`, so the IR stays as it is. The representation is decided in `types/layout.rs`: a field of type `T[n]` gets a type of its own there, the *held* form of the list (`Repr::Fixed`, `struct { T at[n]; }`), if its items are plain and it takes at most 1 kB. Everything that asks for the type of a field in C asks `Layouts::field_ty`.
- Only fields are held. Every other value of the type `T[n]` stays a list. Between the two there are three functions for each held type: a list of it, and it from a list that is lent or taken.
- Reading a held field as a value makes a list, wherever nothing better is known. Directly on the field work: an index, `get`, `count`, loops, `==`, giving it to a field of the same type, and assignments through places.
- The functions made for types (equality, hashes, JSON, packing, text for tests) either go through the items or make a list and use the function of the list.
