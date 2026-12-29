# Traits for signs: `std.num`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/num.mos, std/core/collections.mos, crates/mosaic_check/src/{signs,library,bounds}.rs, examples/ports/fluid, spec/src/chapters/{04,07}

By the ninth machine: step 7 of [traits.md](../../design/traits.md#10-order-of-building), as decided at its top. On `local/trait-members`.

## Done

- **`std.num`** has `Add`, `Subtract`, `Multiply<By = Self>`, `Divide<By = Self>` and `Summable: Add`. Numbers, dimensions and vectors of the library have them. A type of a program says so: `extend Money: Add { }` if it has `func +`, or with the function in the braces.
- **`Summable` moved there** from the names that every module knows, because it asks for `Add`. A missing bound is offered with its import.
- A sign that gives something else than the trait says is reported with the right `type Output = …`.
- `fluid` writes `mixed` once instead of three times, with a trait of its own that lists the signs.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Not yet.

## Questions

None.

## For others

Programs with `extend X: Summable` need `import std.num.{Summable}` and `extend X: Add { }`.
