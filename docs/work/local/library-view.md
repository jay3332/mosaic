# What a component needs in a window of another program

Status: ready
Updated: 2026-12-29 06:45 UTC
Paths: crates/mosaic_rt/src/embed.rs, crates/mosaic_rt/src/embed/access.rs, crates/mosaic_rt/src/turns.rs, crates/mosaic_c/runtime/include/mosaic/view.h, crates/mosaic_scene/src/input/{focus,order}.rs, crates/mosaic_scene/src/access/mod.rs, crates/mosaic_c/tests/library

*Whole* 52447904835 passed in all its parts with this in it, on deb91a294 of `local/joined`.

By the eighth machine: items 2, 4, 6 and 7 of the list in `embed.md`. All of it is in `mosaic/view.h`.

## Done

- **The accessibility tree**: `mosaic_access` gives all items with role, name, value, place, state and what can be done to them, and says whether anything is different from the last call. `mosaic_assist` does it. A program that never asks pays nothing.
- **Tab leaves an instance** behind its last view and, with shift, before its first one: `mosaic_key` gives `false`, and nothing in it has the focus. The next Tab comes in at the end it is sent to. A modal layer keeps the focus. Windows of the library's own go round as before.
- **The size it would like**: `mosaic_natural`, as of the last picture.
- **The pointer**: `mosaic_cursor`. **Input methods and the keyboards of phones**: `mosaic_text_field` says where the caret is, what kind of text it is, the text and the selection; `mosaic_compose`, `mosaic_replace` and `mosaic_select` write.
- **Repaired**: a library without windows couldn't be built at all, since `turns::system` wasn't there for the feature `embed`. No run on GitHub sees this: the tests in `mosaic_c/tests/library.rs` are ignored, and no workflow asks for them. `whole.yml` should run `cargo test -p mosaic_c --test library -- --ignored`; I can't change workflows.

## Not there

- Where each letter is, for screen readers that read letter by letter. The scene knows it (`AccessText`).
- `mosaic_compose` for a word that is already in the field (`over`), as keyboards of Android do.
- A height for a width without a picture: resize, take the picture, ask.

## For the ninth machine

The Qt guide can now set the cursor, answer `inputMethodQuery` and `inputMethodEvent`, give a `sizeHint`, let Tab go on, and build a `QAccessibleInterface` from the tree. The key handler has to pass the focus on when `mosaic_key(view, "tab")` gives `false`; the guide's way of finding the end itself isn't needed any more. **It has to change together with this**: the class sends Tab each time that it gets the focus with Tab, but moves the focus out on its own, so the instance still has its old one. With one field, Tab would then go straight out again. Once the class gives Tab to the instance and follows the answer, both are right.

## How it was tested

On Linux: `use.c` with the shared library, built with all warnings as errors, prints what `music.txt` says. It goes in and out with Tab, composes, replaces, selects, reads the tree, presses and writes through it, and calls everything from inside an event and after `mosaic_end`. All names of the library are in the header. All 604 tests of `mosaic_scene` pass, one of them new. Not run: the static library with sanitizers, which can't allocate here; macOS and Windows; a real screen reader or input method.
