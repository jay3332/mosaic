# Where the work stands, and what comes next

Written on 27 December 2026, when the work was stopped for want of budget. [stopped.md](stopped.md) is the older note on what was open before.

## Finished, on this branch

- **Commas** between cases, arms and values of a theme on one line, semicolons between statements, instead of two spaces. The old form still parses, and `mosaic fmt` rewrites it.
- **Smaller scripts for web pages**, with a limit that a program can set and a report of why a page has a script: [chapter 19 of the guide](../guide/19-shipping.md).
- **The design** for memory, layout, threads, operators, traits, annotations and waiting: [proposal.md](../design/proposal.md). Approved with every recommendation. Nothing of it is built.

Nobody has tried to break the first two on purpose yet. That was planned: odd programs through the old and the new formatter, which must only differ in separators, and pages with a smaller script against the same pages before.

## Unfinished

| What | Where | What is missing |
| --- | --- | --- |
| **Two warnings**: `save("a", true)` (`call.unnamed`) and `area(h, w)` for `area(w:, h:)` (`call.swapped`) | [unfinished/argument-warnings.patch](unfinished/argument-warnings.patch), against 58e5eddc5f | Built, with tests, but the last run wasn't seen to the end. Then `mosaic fix` over all `.mos` files, about 60 places. The files have commas now, so make those changes anew |
| **A small prelude**, modules of `std` for the rest | Branch `prelude-base`, `docs/work/small-prelude.md` there | One test of step 1, then steps 2 to 4. By far the largest piece |

The rules of the two warnings. *Unnamed:* a bare `true` or `false` for a parameter declared as `bool` or `bool?`, in a call with two or more arguments. Free are type parameters (`List.filled(9, false)`) and constructors that are items of a list or map, which is a table. The fix is certain, and names every argument behind it, too. *Swapped:* arguments without names whose own names lie crosswise to those of the parameters. Free are calls of a function in itself, a constructor in its own type, and a body that calls it both ways round. Two fixes, neither certain: swap them, or write the names.

## Tests that fail

The workflow *CI* is what `main` has to pass. *Whole* runs everything else, and 15 of its tests fail, all of them since before the commas. Some only need a file made anew, others may be real:

| Part | Tests |
| --- | --- |
| Checker, tools | `what_nobody_uses_may_be_impossible`, `every_function_of_the_library_is_known` |
| Prover | `questions_about_library_functions`, `everything_in_the_library_fits`, `examples_do_what_they_say` |
| Random programs | `random_programs_have_no_wrong_value`, `random_programs_find_what_is_open`, `what_is_open_still_goes_wrong`, `every_mistake_of_the_tables_is_found`. The first three: the generator writes effects where only pure code may stand (`effect.not_pure`). `features_appear_often`: `rows: [` comes up in 2 of 400 programs and not in 4. GitHub often stops this part before its end, so a list without that test doesn't mean that it passed |
| Web | `edges`, `parts`, `states_look_as_if_written_down` |
| Native, Vulkan | `no_compiler_warns`, `edges_do_the_same` |

They come before anything new. While they fail, nobody sees what else breaks.

## Next, in this order

**1. Repairs.** They need no new syntax. Each was tried and is real:

| | What goes wrong | How to see it |
| --- | --- | --- |
| 1 | Native code gives a **wrong result** when a mutating function goes through a list and its lambda reads the same value | `order.each(item => item.with(done: !order.items.all(i => i.done)))` with `each` changing `items` in place: the interpreter gives `false false false`, C gives `false true true`. The lambda has to own a second reference |
| 2 | `mosaic fix --all` hides mistakes: it writes `max(i, 0)`, `?? 0` or `?? ""`, which nobody chose | A call `price(prices, i)` where `i` may be -1. [guarded-memory.md 6](../design/guarded-memory.md#6-repairs) says what to offer |
| 3 | A constant's name as a pattern matches everything, and `mosaic fix` turns it into `_` | `const hello: int = 1`, `match n { case hello => …, case _ => … }` with `n` = 7 |
| 4 | `mosaic prove` refutes what is right about a map, | `state todo: Map<int, int> = [1: 7]` with `assert todo.count == 1` |
| | and proves something wrong | "proved" for `count >= 0`, though a function kept in a state sets it to -5. **Somebody works on it**: branch `claude/tender-archimedes-xxqk4s`. Look there first |
| 5 | Lists are copied without need | `let last = xs.last ?? 0`, then `xs.push(…)` in a loop: 326 ms for 64,000 items and not 0.14 |
| 6 | Each access in a loop is checked by itself | A blur over bytes takes 10.5 times as long as C, and 1.03 times with one check before the loop |
| 7 | A package can't bring JavaScript of its own. `impl web "./day.js"` in a package, also `extern js "./…"`, is looked for in the folder of the **app**, so whoever uses the package gets "`./day.js` isn't there" | `mosaic_tools/src/build/web.rs` gives `ship_js` only names and the app's folder. Each name needs the folder of the package that wrote it. C files in `[link]` of a package are found |

**2. `@allow(code, "reason")`**, as in [section 4 of the proposal](../design/proposal.md#4-silencing-a-warning). It is the first `@` of the language, so its grammar is the one of [annotations.md 8](../design/annotations.md#8-grammar).

**3. The rest of the proposal**, in the order of its section 12: `& ^ |` as in C, bits, operators, traits; parts without a copy; threads; the system.

**4. The first modules of the library:** bits, binary search, hashing, compression, CSV, paths, command-line programs.

**5. New goals of Jay's**, written down on the same day and not begun: programs for the command line, phones as complete as with Flutter, games in 2D and 3D, small devices. [reach.md](../design/reach.md) has the decisions, the steps with a proof for each, what a first release needs, and the order. Its small part, a failed `expect forall` that names the item, can go with the repairs.

**6. Standards on request**: WCAG 2.2 AA, pages that search and answer engines can read, and Lighthouse. [standards.md](../design/standards.md) has measurements, ten findings with their places, and the steps. **The ten findings can go with the repairs**: five of them are about WCAG, three of these are wrong in `examples/mail` today.
