# Constants and types that belong to a trait

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_syntax, crates/mosaic_check (trait_types.rs, trait_consts.rs), crates/mosaic_ir (GenericParam, mono/traits.rs), std/core/collections.mos, examples/ports/puzzles, examples/ports/fluid, spec/src/chapters/{03,04,05}, editors

By the ninth machine: steps 1 to 6 of [traits.md](../../design/traits.md#10-order-of-building). On `local/signs-library`. Step 7, `std.num`, is on `local/std-num`, and random programs with types of traits are on `local/random-traits`.

## Done

- **`type Item` in a trait**, `type Item: Hashable`, `type Item = int` in an `extend`, `S.Item`, `Words.Item`, and `<S: Source<Item = int>>` or `<S: Source<Item: Hashable>>` in bounds. Inside, `S.Item` is a type parameter that nobody writes: `mono` fills it in, and the interpreter, C, JavaScript and shaders needed no change.
- **`const sides: int` in a trait**, with or without a value, as `T.sides` and `Self.sides`.
- **`trait Ranked: Named`**, apart from which each trait still gets an `extend` of its own.
- **Defaults**: `type Output = Self` and `trait Scaled<By = Self>`, as decided after the design.
- **Codes**: `trait.missing_function` is `trait.missing_member`. New are `trait.cycle`, `trait.unclear_type`, and the warning `trait.parameter` for a type parameter that follows from the type that has the trait. Forms of Rust and Swift are repaired: `associatedtype`, `typealias`, `Self::Item`, `<T as Source>::Item`, `where S.Item: Hashable`, `Item<'a>`, `static var sides: int { get }`, `Source<int>` for a named type.
- **Examples**: the traits of `puzzles` say `type Params` and `type Hand`, so `Midend<P, S, U>` is `Midend<S>` in 18 files. `Summable` has `const zero`, and `T.zero()` became `T.zero`.
- The editor offers the types behind `S.`. The specification, the skill, `language.md` and tree-sitter know all of it.

What differs from the design, or is left out:

- `S.Item.Key.Next…` may be as long as somebody likes. A limit of 60 ends what never ends. The design allows a name only right behind a type parameter.
- Constants of two types that need each other in a circle aren't found by the rule against circles.
- When a type has one trait for several operands and an `extend` names only the type of it, the first that fits counts.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Not by a run yet. A build of the command (Tool 52293781871) ran the three programs in `crates/mosaic_interp/tests/library` for this, and checked `puzzles` and `fluid`.

## Questions

None.

## For others

`GenericParam` has a third field, `origin`, and `GenericParam::written` makes one that somebody has written. Who counts type parameters for people asks `is_written()`.
