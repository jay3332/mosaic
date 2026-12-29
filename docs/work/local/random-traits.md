# Random programs with types and constants of traits

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_fuzz

By the ninth machine, on top of `local/trait-members`. **Taken from:** "How to know that it is right" of [traits.md](../../design/traits.md#10-order-of-building).

## Done

Written, not compiled yet:

- Traits with one to three types, with and without bounds and defaults, also `type X: Other` where `Other` has types of its own. Constants with and without a value, which use `Self.k` of those before them. Functions that take and give these types, `static` and `mutating` ones, and defaults. Traits above traits, also `trait B: A<X = int>`.
- `extend` for structs, enums, `int`, `string`, and `extend<A: T, B: T> Pair<A, B>: T` with `A.X`, `(A.X, B.X)` or `List<A.X>` as its type.
- Generic functions with `S: T`, `S: T<X = int>`, `S: T<X: Hashable>`, `B: T<X = A.X>`, `<K, S: T<X = K>>`, two bounds, and without any value of `S`. A generic struct with fields of the types `S.X?` and `List<S.X>`.
- The evaluator picks the function by the type and fills in `S.X` itself (`src/belong.rs`), so each line that a program prints is known without the compiler. The generator is `src/make/belong.rs`.
- One feature, `members`, for `--only` and `--without`. The shrinker takes types, constants and functions out of traits.
- Five more mistakes in `rules_types.txt`: a type that isn't given, one without its bound, `T.Elem` that doesn't exist, a constant with another type, and an `extend` without the trait above.

Left out:

- The twin with a type parameter for each type of a trait. Traits have no type parameters in the tree of this crate, so it would be a second generator. The evaluator says what is right without it.
- Traits with type parameters and defaults for them (`trait Scaled<By = Self>`), traits with types in the bounds of added functions, and types of traits in the properties of components.

A seed gives another program than before.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Not yet. `cargo test -p mosaic_fuzz --test programs traits` looks at the programs alone, and `--test parts traits` compares 64 of them. For more: `mosaic-fuzz run pure --only members --mixing 100 --count 1000`.

## Questions

None.

## For others

Nothing yet.
