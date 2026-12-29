# Pulling a list down (`on pull`)

Status: working

A `Scroll` tells how far a finger pulls it down beyond its start, and when the finger lets go: `on pull(p)`, with `p.distance` and `p.let_go`. The view that shows "Let go to refresh" can be written with it in the library.

It is an event of its own, not fields of `ScrollPosition` as `joined.md` said at first. Only programs with a handler get anything new, and only their lists can be pulled when they are shorter than their view.

Done: the scene, the native runtime, the interpreter, pages, the library, the specification (section "Wheel and scrolling").
Checked: `mosaic_scene` (609 tests), golden tests of `mosaic_check` and `mosaic_js`, page tests `layer.page` and `leak.page` with touch events. `lazy lists: what has the focus or is pressed stays` fails in `layer.page`, and does so without this change as well.
Left: a way to pull in tests of programs, the generated list of events in C (`tests/names.h`) and in the specification, a program that runs in all backends.
