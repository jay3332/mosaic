# Branches of the ninth machine, tried

Status: working
Updated: 2026-12-30 09:10 UTC
Paths: docs/work/local/tries.md

What was written without a compiler, compiled and tested on the computer of the tenth machine: Linux, x86-64, 16 threads, Chromium. Several other builds ran at the same time. Baseline: `local/six-together` fa5c6beb5, which `local/gate` tests as a whole. Repairs for the joint state are on `local/tries-repairs`.

## `an_installed_page_opens_addresses_and_files`

**Not the service, and not the test: the generator of pages.** The address does arrive after the reload: `history.state` is `["/", "/lists/7", "/lists/8"]`, and the page still shows "list 7". The test never went from `/lists/…` to `/lists/…` before the reload, so that isn't what differs.

`Facts::of` (`mosaic_js/src/code/view/facts.rs`) works out which properties can change. It added those of routes only after it had followed what is made of them. In `route "/lists/:id" => One(id: route.id)` the `id` of `One` counted as fixed, and the page had no code that updates it. So every program whose route hands its parameter on to a component kept showing the first one, when somebody went to another place of the same route. It has nothing to do with `arrivals`.

Repaired on `local/arrivals-again`. `links_find_a_router_that_nothing_else_uses` goes from one book to another now, and fails without the repair.

## `local/six-together` 10e8bfedb: `table-pages`, `phone-habits`, `newcomer-5`, `small-hits`

| What | Result |
| --- | --- |
| `mosaic_js` | Didn't compile (`is_control` in `element.rs`). You have repaired it in 1de1593b1, and mine is dropped |
| `mosaic_check` | 313 passed. **`golden` fails**, in `style.txt`, *values of css in quotes*. It comes from `newcomer-5` (bc819a079), and is yours to repair, since the messages are yours |

**`golden`:** `Text(…, align: "center")` gives the new fix `use text_align` now. The expected text still has the note, which is easy. But the fix also fails the rule that a fix may bring no new error: with `text_align: "center"` there is one `type.mismatch` more. Either the fix changes the value as well (`text_align: .center`), or it is only offered when the value isn't a text in quotes.
