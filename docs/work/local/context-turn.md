# A context changes with the views

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Paths: crates/mosaic_c, crates/mosaic_fuzz, spec, docs, skills

A context behaves like a property: whoever reads it gets the old value until the views of its provider are updated. The interpreter, pages and the machine of `mosaic_fuzz` did that already. Built on `local/loose-ends`.

- **Rule:** chapter 8 ("Contexts") with an example, chapter 14 (the table of cells, "Watches"), `docs/design/runtime.md`, the guide (`10-shared-state.md`), and the texts for agents.
- **Native programs:** what is provided was computed when somebody asked for it, except in a `for` or from a `let`. Now it is a piece of the views in all places, as it was there. That takes away `get` and `in` of a context's struct and about 240 lines of the generator. No symbol of the runtime has changed.
- **Program:** `context_after_a_change.mos` in the corpus has a handler that reads after a change, the function that it calls, a task, two watches in one turn, a context that is made from another one, and one in a `for`.
- **Random programs:** a `provide` often gives a state as it is, a handler for an event of a component in it changes that state, and the component reads the context right behind the event. A `watch` often looks at a context by itself. `contexts_are_read_behind_a_change` counts them: in 400 programs, 150 lines print a context by itself instead of 17, and 34 contexts get a state as it is instead of 10. All seeds of programs with an interface that has contexts give other programs now.
- **Library and examples:** nothing relies on the old way. All that provide a value that can change were read: `only_near`, `card_pad`, `link_color`, `note_ink`, `has_cross` and `menu` in `std/ui`, and the examples board, notes and compass. The values are read by views, by computed values, or by handlers that haven't changed them before. The functions in `menu` reach the states of the menu directly.

## What has run

All of it on `batch-2`, which has this branch. *Try* 52864724558 (check, scene, lsp, prove, mcp), 52863786084 (tools, cli, preview) and 52858756826 (c) have passed. An earlier *Try*, 52859423696, failed in two tests, `themes_can_be_read_with_more_contrast` and `everything_in_the_library_fits`, which aren't about contexts. In the CI run 52856439380 the tests on Linux, with the interpreter, have passed, and so have the runtimes for C and pages. Its two jobs that failed are the runtime library and the specification.
