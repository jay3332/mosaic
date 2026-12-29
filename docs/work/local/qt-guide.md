# The widget for Qt with everything that the library can do

Status: working
Updated: 2026-12-29 01:15 UTC
Paths: docs/guide/into-qt.md, docs/guide/18-other-languages.md, crates/mosaic_cli/tests/examples/embedded/qt, docs/work/local/embed.md

By the ninth machine, on top of `local/library-view` and `local/library-values`: items 2, 4, 6 and 7 of the list in `embed.md`, for Qt.

## Done

- **Tab** goes to the component first (`focusNextPrevChild`), and to the next widget when it isn't used there. It comes in at the end that it is sent to. If nothing else in the window can have the focus, it goes round.
- **The pointer**, and **the size**: `sizeHint` is there before the window is shown, because it takes a picture first, and follows what changes.
- **Input methods**: what is being composed, corrections, selections, and what `inputMethodQuery` is asked for, with characters counted as Qt counts them. An input method is only on while a text field has the focus.
- **Screen readers**: `mosaic_access.cpp`, a file of its own that needs no call. It is 364 lines long. Until somebody asks for the items, the library doesn't make the tree.
- **Events are sent as a signal after the call of the library.** Before, a dialog that a slot opened stopped all instances, because the library does nothing while it calls.
- The guide says what can cross now, and what is still missing.

## Not there

- For screen readers: where each letter is (the library doesn't tell), rows and columns of tables, levels of headings, how many entries a long list has, and picking something up to carry it. Reading out at once needs Qt 6.8.
- Shortcuts of the program take keys from a field in the component. The class would have to accept `ShortcutOverride`.
- `heightForWidth`: it would need a picture for each width.
