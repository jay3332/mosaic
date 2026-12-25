# `page-state`: what a page keeps while its program changes

Status: ready
Updated: 2026-12-25 17:30 UTC
Paths: `crates/mosaic_js/runtime/src/again.js`, `crates/mosaic_js/src/code/again.rs`, `crates/mosaic_js/tests/again*`, `keeps_state` in the options of `mosaic_js` and `mosaic_tools::build`, `crates/mosaic_tools/src/run/page`, one row of `docs/design/tools.md`, and this

The second part of what the board gave after `build-5`. Web components come next, on a branch of their own.

## Done
- **`mosaic run --target web` keeps the state of a page when its source changes**, as a window does. The page writes down what it has, is loaded again, and each component finds its state by its path: the components around it and the keys of the items that it is in, as in the interpreter. Services keep theirs too.
- State stays if it has the same name and type. A type is the same if its fields, cases and conditions are. So a new field makes a `List<Note>` start again, and everything else stays.
- The focus, the caret, and what was scrolled stay. The focus follows its item when items change their order.
- If the changed program can't go on with the old state and stops, it starts again without it, once. Loading the page by hand always begins anew.
- Functions, tasks and handles belong to the program that made them and start again. So does what loads, and `mount` runs again, as in a window.
- A browser has room for about 5 MB. If a state is larger, large cells start again and the others stay.
- Nothing of this is in what `mosaic build` makes, with or without `--develop`.

## How it was tested
- `tests/again.rs` in Chromium: every form of value, six versions of a program one after the other, with a changed struct, a changed condition, items in another order, and a state that stops the new version.
- `mosaic run` with a real folder, edited while a hidden browser used the page: a text, an order, a type, a new state, a mistake and its correction.
- 32 of the 40 examples as `mosaic run` shows them, used and loaded again, state by state. Different afterwards is only what has to be: announcements, toasts, what loads or a `mount` sets, and one large list of `fluid`. The other 8 aren't pages or have no app.
- All tests of `mosaic_js` with a browser, `mosaic_cli` `live`. The runtime's own (`runtime/tests/run.mjs`) need `rolldown`, which this Mac doesn't have.

## Questions
None.

## To go on
- Firefox and Safari: only Chromium was tried.
- The interpreter doesn't mind a new field in a struct more than this does. Both could give it its default.

## For others
- **`view.shortcut` in tests of pages pressed Control on Macs too**, where programs wait for Command. So `apps/notes` failed its tests in a browser on every Mac. Corrected in `hands.js`, in a commit of its own.
- `mosaic run examples/ports/uptime --target web` said "a condition that no selector can say" in the state of 16:40 UTC.
