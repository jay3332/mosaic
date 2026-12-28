# Everything in one state

Status: working
Updated: 2026-12-28 16:10 UTC
Paths: all of the branches below

By the ninth machine, on `local/both-next`. `local/both` is moved up to it when the tests of GitHub have passed. The eighth machine takes it into `local/joined`, and that comes back here.

## Done

In it, each with its own report in this folder:

- The language: `lent`, `fixed-lists`, `slices`, `inline-lists`, `hash`, `enum-numbers`, `bits`, `signs-library`, `trait-members`, `std-num`, `field-facts`, `refined-loops`, `flexible-calls`, `tasks`, `modules`, `prelude` (the small prelude, behind `MOSAIC_PRELUDE=small`).
- Libraries of C: `foreign`, `foreign-enums`, `foreign-keep`.
- Views and pages: `site-routes`, `site-pages`, `site-steps`, `sprites`, `key-up`, `small-additions`, `additions-2`, `offset-percent`, `templates`, `audit`.
- Messages: `argument-warnings`, `allow`, `expect-items`, `commas-attack`.
- What attacks and random programs found: `hunt-both`, `lent-corrections`, `web-attack`, `random-traits`.
- `joined` of the eighth machine up to 6ecc1155b: threads, works in the background, the command line and reads.

Found and corrected while joining:

- **The value of a `set` in a rule of a style was worked out also while its condition didn't hold**, so a function for `int where self < 10` got a 100. It isn't any more where the condition is the proof. This was the last known hole of refinement types in rules.
- Random programs with types of traits: constants of generic extensions forgot the bounds of their type parameters; a trait with the same trait above it twice gave "two types with the name"; literals for a `List<T.Item>` were judged before `T` was known.
- `int * float` passed without an error once numbers had the traits of `std.num`.
- A lambda beside an `&x` lost its effects, so pure code could call it.
- `key e { … }` was missing in the grammar for editors and in random programs. Those have handlers for keys now, too.
- A program whose `extend int: Trait` is checked apart from others was looked for in the wrong project by the test of random programs in C.
- `shortcut shift+z` works in `mosaic try` too, as `view.shortcut("z", shift: true)` in tests.
- A loop checks its indexes into a list of a struct (`s.m[i]` with `m: float32[64]`) once before it starts, as for other lists.
- `Plain` is only in programs that use it.

## How it was tested

Not yet as a whole.

## Questions

None of its own. Those of the branches are in their reports.

## For others

- New codes, runtime functions and cases of the interpreter's library go into lists that many branches change. After a merge, `dup-methods.py crates/*/` finds what Git joined twice.
