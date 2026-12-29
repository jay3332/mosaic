# The widget for Qt with everything that the library can do

Status: ready
Updated: 2026-12-29 16:40 UTC
Paths: docs/guide/into-qt.md, docs/guide/18-other-languages.md, crates/mosaic_cli/tests/examples/embedded/qt, docs/work/local/embed.md

By the ninth machine, on top of `local/library-view` and `local/library-values`: items 2, 4, 6 and 7 of the list in `embed.md`, for Qt.

## Done

- **Tab** goes to the component first (`focusNextPrevChild`), and to the next widget when it isn't used there. It comes in at the end that it is sent to. If nothing else in the window can have the focus, it goes round.
- **The pointer**, and **the size**: `sizeHint` is there before the window is shown, because it takes a picture first, and follows what changes. No layout makes the widget lower than that, because beside a `QLineEdit` everything below the first lines was cut off. A component that scrolls needs another size policy, which the guide names.
- **Input methods**: what is being composed, corrections, selections, and what `inputMethodQuery` is asked for, with characters counted as Qt counts them. An input method is only on while a text field has the focus.
- **Screen readers**: `mosaic_access.cpp`, a file of its own that needs no call. It is 364 lines long. Until somebody asks for the items, the library doesn't make the tree.
- **Events are sent as a signal after the call of the library.** Before, a dialog that a slot opened stopped all instances, because the library does nothing while it calls.
- The guide says what can cross now, and what is still missing.

## Not there

- For screen readers: where each letter is (the library doesn't tell), rows and columns of tables, levels of headings, how many entries a long list has, and picking something up to carry it. Reading out at once needs Qt 6.8.
- Shortcuts of the program take keys from a field in the component. The class would have to accept `ShortcutOverride`.
- `heightForWidth`: it would need a picture for each width.

## How it was tested

[Run 52467705255](https://github.com/jay3332/mosaic/actions/runs/52467705255) for b876cac16, with the files as they stand in the guides. The programs of all four guides were built and used, and the two tests of libraries in `mosaic_cli` pass. For Qt that is 6.10.2 on Linux without a display, with all warnings as errors:

- Tab and Shift+Tab through two components beside each other with three stops each, in from both ends and out again, round when nothing else can have the focus, and in again after the focus went elsewhere by itself.
- A click on a field, and from one component to the other. The test gives the widget the focus itself, because Qt only does that for events of the system.
- The pointer over stars, fields and nothing. The size before the window is shown, with a longer title, and with a line that comes and goes.
- "é" out of an accent and a letter, composing that is given up, a correction, an emoji, and a selection.
- The tree through `QAccessible::queryAccessibleInterface`: names, roles, states, places, pressing, the focus, a slider, writing and selecting in a field, and the messages about what changed. All items go with their widget.
- A slot that waits, as a dialog does: the stars are painted meanwhile.

Two runs before it failed: 52428003667 and 52445370122. They found the layout that cut the widget off, and the click in the test.

After the run, `local/both-next` was taken in, without conflicts. **No run has seen the two together**: it changes the scene and the runtime, but not `view.h`. Only `docs/guide/check.py` was run on the result, for the guide into Qt and chapter 18.

Not tested: a real screen reader or input method, real clicks, Qt on macOS and Windows, Qt before 6.10, a display with a scale, the wheel, what is read out by itself, and components with a dialog or a list to choose from in them.

## For others

The first two are from reading the library, and no program has shown them:

- `view.h` says that a function which the library calls "can call everything too: what it wants happens after it has returned". That holds for properties. Input is dropped: `input` in `embed.rs` returns when `go_on` does. The smallest example is `mosaic_focus(view, false)` in the function for an event. `use.c` even expects `mosaic_key` to give `false` there.
- Nothing takes the focus away inside of an instance. If somebody clicks into its first field, then elsewhere in the program, and comes back with Tab, the second field gets the focus. Something like `mosaic_blur(view)` would be enough.
- Row 12 in `docs/design/reach.md` still says that the library lacks screen readers, Tab that leaves, the size, the pointer and unfinished input.
