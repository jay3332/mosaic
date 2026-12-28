# The tests of the prover that fail
Status: working
Updated: 2026-12-28 07:12 UTC
Paths: `crates/mosaic_prove`, and the components of `std/ui` that it refutes

Part of [`green.md`](green.md), on `local/green-prover`: `questions_about_library_functions`, `everything_in_the_library_fits` and `examples_do_what_they_say`.

## Done
- `questions_about_library_functions` passes. Two computed sizes that are almost the same may be in either order, so the smallest counterexample was 7px less 2⁻²⁴, which only that slack allows. It failed in the run, and the search gave up. Now it first looks for one as if nothing was rounded, as the search for components does with other things that hold in most runs. Only a run makes a refutation, as before.

## How it was tested
## Questions
## For others
