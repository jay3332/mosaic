# What a program does in a call of the native library, and `mosaic_blur`

Status: working
Updated: 2026-12-29 17:04 UTC
Paths: crates/mosaic_rt/src/embed.rs, crates/mosaic_c/runtime/include/mosaic/view.h, crates/mosaic_scene/src/input, crates/mosaic_c/tests/library, docs/guide/into-qt.md

Two findings of `qt-guide.md`.

- **Input during a call was dropped.** `view.h` said that a function which the library calls, such as the one for an event, can call everything. That held for properties only. `mosaic_focus`, `mosaic_key`, `mosaic_type` and the rest did nothing in there. `mosaic_resize` and `mosaic_set_appearance` were remembered, but the scenes that were there never heard of it. Now all of it waits until the call is over and then happens in the order in which it came, together with the properties. Until then input counts as used, because nobody knows yet. If the instance is freed first, its input goes with it.
- `mosaic_update`, `mosaic_frame` and `mosaic_end` still do nothing during a call, and `view.h` says so now.
- **`mosaic_blur(view)`** takes the focus away inside of an instance, so that Tab comes in at an end again. In the scene it is `Input::LeaveFocus`, which is what Tab behind the last view does. The guide for Qt uses it.

`MOS_INTERFACE` stays: neither the compiler's C nor the core knows about this.
