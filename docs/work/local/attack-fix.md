# Eight serious findings of chapter 4
Status: ready
Updated: 2026-12-25 22:04 UTC
Paths: `spec/src/chapters/04-types.typ`, `std/core/collections.mos`, `std/ui/charts.mos`, and in the crates `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_prove` and `mosaic_fuzz` what the table below names

The findings 4.13, 4.14, 4.16, 4.17, 4.18, 4.19, 4.24 and 4.26 of [chapter-4.md](../findings/chapter-4.md). The third machine wrote them, and the Mac has taken them over at 19:25 UTC. The branch is `local/attack-fix-2`.

## Done

| Finding | Now |
| --- | --- |
| 4.13 | If the condition of a refinement type stops, `from` gives `none`, also if it stops in a function that it calls (`mosaic_ir/src/stops.rs`) |
| 4.14 | Two `extend`s whose types would contain themselves are accepted, and no longer end the compiler |
| 4.16 | A call that only a label could tell apart says so, with each function as a fix |
| 4.17 | `chunked` stops for a size below 1. So `nice_step` of a chart has an answer for every span, too |
| 4.18 | `none` without a type is `type.unknown` |
| 4.19 | An alias takes its type parameters in its own order |
| 4.24 | `Map<K, V>` with an open `K` can't be written as JSON, and the message says what can |
| 4.26 | `a / b` between whole numbers where a `float` is expected or stands beside it is `type.whole_division`, also in a sum or a product |

**Better help**, which came with it: a `Result` that is used as its value, a task that is used as its result, `route` alone, and `go(held)`, `go("held")` and `go .held` for `go held`.

Since it was taken over:

- Three of the new fixes led to another error. `go(idle)` where a value stands gets no fix, because `go idle` is a statement. In a text, `$route` becomes `${route.id}`. `.ok()` and `.error` on a `Result` have their own message again.
- `what_nobody_uses_may_be_impossible` in `mosaic_check/tests/library.rs` failed on the shared branch too: its program exported a component with a private type, and gave `int` a member twice.

## How it was tested

On macOS, with the shared branch of 21:30 UTC (`bf016b058`) taken in:

- `mosaic_check`, `mosaic_ir` and `mosaic_interp`: all tests pass. Four needed a correction after the merge: `names_of_files` (`B.md` and `b.md` are one file on macOS), `stops.mos` (texts on one line are read as one), `pixels` (a program with a `pow` of its own has to say which one it means, by 4.16), and `what_nobody_uses_may_be_impossible`, see *For others*.
- `mosaic_js`: `css` and `library` pass. `mosaic_prove`: `fixes` and `messages` pass.
- `mosaic_fuzz`: four tests are red, and the same four on the shared branch alone: `every_mistake_of_the_tables_is_found` (`style.none` says nothing), and three of `facts`, see *For others*. `features_appear_often` too (`rows: [` twice).
- Clippy says nothing about the five crates.
- The programs of all eight findings do what they should, and `mosaic check` accepts all 40 examples. Both were looked at before the last merge.

Before the last merge, all tests of `mosaic_js`, `mosaic_c` and `mosaic_prove` ran: 300 pass, 6 fail, in five files. Those of `mosaic_js` pass now, and so do `fixes` and `messages`. `library` of `mosaic_prove` failed for time (`PointerMenu` took 32 s) and for components of the library that aren't proved to fit, as on the shared branch, and wasn't repeated.

Nothing ran on Linux or Windows.

## Questions

None.

## For others

- **`mosaic check` says nothing about a call that `build` and `test` refuse**, without a place in the source: `func twice<T: Steps>(x: T) -> T` with a `mutating` method of `Steps`, called with a refined `int` ("could make a value that isn't a `Stars`"). It isn't new: since constants are computed from the used part of a program only, no test finds it by accident any more. The rule is in `mosaic_ir/src/mono/rewrite.rs`, `call_trait_mut`, and the checker should say it at the call.
- `mosaic_fuzz`: 5-6.6 is corrected, since what changes something is refused in `forall` and `exists` (`effect.not_pure`). The generator behind `tests/facts.rs` still writes such calls, 89 in 1,024 programs, and expects the mistake that it called `quantifiers`. Leave them out there, and take 5-6.6 out of `tests/facts/open.txt`.
- `chunked` is corrected in `constants-4` too. Take that one, and leave out `pieces_of_nothing` in `mosaic_interp/tests/library.rs`.
