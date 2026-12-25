# Corrections for chapters 7 and 8, parts 2 to 5

Status: working
Updated: 2026-12-25 19:47 UTC
Paths: `crates/mosaic_check/src` (most of all `comps/services.rs`, `comps/rules/{endless,missing,views}.rs`, `services/{mod,needs}.rs`, `body/names.rs`, `finish.rs`), cases there, `crates/mosaic_interp/tests`, `crates/mosaic_ir/src/opt/evaluate.rs`, `crates/mosaic_package/src/graph.rs`, sentences in chapters 4 to 8, 10, 11, 15 and 20

Begun by the eighth machine, taken over by [the third](machine-3.md) at 18:20 UTC on 25 December, and handed over again, because that one is switched off, too. The Mac took it over at 19:47 UTC on 25 December. It has `local/attack-7-8-fixes-2` to `-4` in it. The first three findings are in [`attack-7-8-fixes`](attack-7-8-fixes.md).

## Done

By the names of the new cases, compared with [the findings of chapters 7 and 8](../findings/chapter-7-8.md):

| Findings | What holds now |
| --- | --- |
| 7-8.5, 7-8.33, 7-8.39 | What an implementation adds, and what is private in a service, takes nobody else's place. Groups of tokens hide nothing in a service, which has none |
| 7-8.7, 7-8.35 | An implementation of a trait with other `needs`, or that asks more of its type parameters, is refused |
| 7-8.9 | A component can't make a service for itself |
| 7-8.14 | A type parameter can't bring a view into a state |
| 7-8.15 | Names of the module go before what a component can ask for, such as `dark` |
| 7-8.16, 7-8.21, 7-8.22 | An implementation has the kinds, types and defaults of its service, and leaves nothing open |
| 7-8.19, 7-8.20, 7-8.23, 7-8.36 | `services/needs.rs` follows views through values, functions and routes to the place that shows them. A service that is missing, and services that need each other in a circle, are found before the program starts |
| 7-8.30, 7-8.54 | `self.name` finds what is consumed. A `consume` behind the function that needs it isn't unused |
| 7-8.37 | A function with `needs` that is named as a value reads the context when it runs |
| 7-8.49 | A component that always shows itself through a `let`, a state or a function is reported |
| 7-8.59 | Two members of a service with one name give one error |
| 7-8.65 | The path of a dependency can't lead out of its repository |

Not in it: 7-8.83. `"$items.count"` and `"$self.n"` still get no proposal with braces. What is in is something beside it: a fix for a name behind `$` in a text writes `{ }`, in one place for all fixes, `finish.rs`.

Besides them, some of chapters 4 to 6: constants that need themselves through a default or a test, constants of types with type parameters, `.from` and `.clamp` where the type is expected, an optional that a call changes, and the type of bits and shifts of literals.

### Since it was taken over

- The shared branch of 17:57 is in. Nine files collided. In `comps/services.rs` both sides had corrected in which place the code of a service is checked. Now a service has one `home`: its own implementation, or `shape` if it leaves something open. All implementations take code over without reporting its mistakes again, so the table by members isn't needed.
- For a function where a service has a value, and the other way round, the messages of the shared branch stay, which show what the service says and have a fix.
- `kept_views` never ended if two functions named each other as values and any call gave a view for a type parameter. `cargo test --test golden` ran for a quarter of an hour because of that. Case: `state.txt`, "functions that name each other, beside a view for a type parameter".

## How it was tested

TESTED

## Questions

None.

## For others

NONE

## To go on

GOON
