# Loose ends

Status: working
Paths: crates/mosaic_solver, crates/mosaic_package, crates/mosaic_fuzz, crates/mosaic_interp, crates/mosaic_rt, spec

| Point | State |
| --- | --- |
| Five cases in `refine.txt` | Repaired before this branch. The command of 760430c26 finds all errors at the places that the cases expect |
| `loops` refused as a state | Right: it changes `rows` and `box`, and a `Text` calls it. The case expects it |
| Round 137 of `nothing_makes_it_fail` | Repaired before this branch: a generic struct with an enum or a struct counted as one with a fixed size. The cases are in `binary.txt` |
| `mosaic-fuzz run --write` | Only `run grammar` wrote anything, and all others ignored it. Now every `run` writes its programs. With `mistakes`, `changed` and other commands it is an error |
| A view inside an `until` that isn't awaited | Works. It is `spawn until(() => view.…)`, whose condition is asked in a turn. Looking at a view is allowed there now, as on pages. Doing something with one still stops the test, and chapter 15 says so |
| `targets = [.web]` in `mosaic.toml` | One message in every form, also where it isn't TOML: the targets stand in the `app`, with the line to write there |
| Several `watch` on one context | Decided: in the order of the tree, and in each instance as they are written. Chapter 14 says so, and `watches_of_a_context.mos` in the corpus asks for it |
| `to_f64` | The nearest float for every fraction, from the smallest to `f64::MAX`. Beyond that it is an infinity, as for programs, which chapter 5 says now |

The method of `to_f64` agreed with the exact division of Python for 120,018 fractions, written again there.

## Open: when a context changes

By chapters 8 and 14, a context has what its `provide` gives *now*, so its watches start in the same round as those of the provider. Native programs do that. The interpreter, pages, `docs/design/runtime.md` and the machine of `mosaic_fuzz` set it when the views of the provider are updated, like a property, so its watches start one round later. That shows only if a watch of something else prints or changes something in the same turn, or if a handler reads the context after it has changed what is provided.

One side has to give way, and somebody has to decide which:

- **Like a property.** The two chapters and native programs change. A handler then sees one value of a context for all of its turn.
- **Now.** The interpreter, pages, the machine of `mosaic_fuzz` and the model in `order.page.js` change.

I would take the first. Nothing was changed for it here.

## Not confirmed

Nothing here is compiled yet, and no test of the branch has run. `watches_of_a_context.mos` is right with the command of 760430c26 in the interpreter, also with optimized code and in a window. It has run neither natively nor on a page. The command of 760430c26 stops at `until_spawned_in_a_test.mos`, as it should without the repair.
