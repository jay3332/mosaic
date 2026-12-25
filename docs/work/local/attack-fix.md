# Eight serious findings of chapter 4
Status: working
Updated: 2026-12-25 20:04 UTC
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

RESULTS

## Questions

None.

## For others

Nothing.
