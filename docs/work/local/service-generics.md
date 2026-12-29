# Generic functions of services

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_ir/src/mono.rs, crates/mosaic_ir/src/mono/{service,rewrite}.rs

## Done

- A service can have generic functions, as the specification says. They passed the checker before, and then every program with one stopped with "Nothing says what T is here", without a place.
- Each combination of types that something calls has a function of its own, in the service and in every implementation of it. `CallService` in the IR is as it was: the types follow from the values and the result.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). `crates/mosaic_interp/tests/library/service_generics.mos` is the test. In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

## Questions

None.

## For others

- After `mono`, the functions of a service that aren't generic come first, in their order, and the instances after them.
