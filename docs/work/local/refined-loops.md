# Refinement types: loops, function values, arguments, traits and `clamp`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_check (`src/body/{order,changes,proof,terms,infer,loops,convert,type_args}.rs`, `src/refine`, `src/{traits,members,lacking}.rs`), crates/mosaic_fuzz (`src/facts`, `tests/facts`), spec/src/chapters/04-types.typ

By the ninth machine, on `local/both-next`. **None of it was ever compiled**, because `mosaic_check` is too large for this machine.

## Done

Written for the findings of [chapter 4](../findings/chapter-4.md) that were in `tests/facts/open.txt`:

- **4.3, loops and `defer`**: when the body of a loop is checked, what was proved in it is proved once more without the facts from before the loop that it ends. This looks at the lowered code, so it sees lambdas, services and names that the loop itself declares. The message says what the loop can change.
- **4.4, function values**: a call of one may read every state, so it is another value as soon as a state may have changed.
- **4.5, functions with one name**: an unknown value belongs to the function, not to its name.
- **4.8, arguments**: they count in the order in which they are written, although some are checked later. This also accepts a right program that was refused before: a value that only a later argument changes.
- **4.9, traits**: a refinement type doesn't have a trait whose functions give or change a `Self`. Its values count as those of the base there, so `percents.sum()` is an `int`.
- **4.10, zeros**: 0 and -0 are different constants.
- **4.11, `clamp`**: it has only ends that are values of the type, there is none if no value fits, and NaN gives the lower end if there is no upper one.
- A foreign function that isn't `pure` gives another value with each call. If a function without `needs` calls one, that function still counts as the same value twice.

19 programs left `open.txt`, one left `refused.txt`, one is new there, and `refine.txt` has six new cases.

## Still open

- **`view_names`** (closed since: [view-names](view-names.md)): a `let` of a view is computed again when a handler reads it after a change, and the `if` around the view doesn't count then. The same happens through a second `let` that reads the first (tried: it gives 101 instead of 6). A property keeps its value (tried).
- `rules` (9-10.3) and `during_updates` weren't part of this.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- Only `rustfmt` ran over the Rust code, so it can be parsed.
- With the command from before these changes, the programs of the new cases are accepted where they are wrong, and have no other error. The places and most of the words in `refine.txt` come from similar programs that it refuses. The notes about loops and arguments, the note about traits, `-0`, and "no value fits its condition" are written by hand.
- No test has run. First `refine` in `golden.rs` of `mosaic_check`, then `cargo test -p mosaic_fuzz --test facts`, then `examples.rs`, `library.rs` and `spec.rs` of `mosaic_check` and the library of `mosaic_interp`.

## Questions

1. (Yes, see [view-names](view-names.md).) Should a handler see the `let`s of its view as they were when it began? That would close `view_names` without refusing a program, but it changes chapter 14, and programs that read a `let` after a change to get the new value. To refuse it instead, the checker would have to forbid lambdas to read such a `let` at all.

## For others

- These are refused now, though they can be right: a bound such as `Summable` with a refinement type that is written out (`begin<Percent>(p)`), `bind` of a state with a refinement type to a component that asks for `Steppable`, and a function value that reads no state, asked for again after a state has changed (in `refused.txt`).
- In random programs, function values are only asked for in components and services with a state.
