# Pulling a list down (`on pull`)

Status: ready

A `Scroll` tells how far a finger pulls it down beyond its start, and when the finger lets go: `on pull(p)`, with `p.distance` and `p.let_go`. The view that shows "Let go to refresh" can be written with it in the library.

It is an event of its own, not fields of `ScrollPosition` as `joined.md` said at first. Only programs with a handler get anything new, and only their lists can be pulled when they are shorter than their view.

Done: the scene, the native runtime, the interpreter, pages, the library, the specification (section "Wheel and scrolling"). Tests of programs pull with `found.pull(by)`, a finger that goes down by `by` and is lifted. The interface between C and the runtime has number 31.

Checked: `mosaic_scene` (609 tests), golden tests of `mosaic_check` and `mosaic_js`, page tests `layer.page` and `leak.page` with touch events. `library/pulled.mos` gives the same in the interpreter, in a browser (`mosaic dev` and release), in Node and natively. `lazy lists: what has the focus or is pressed stays` fails in `layer.page`, and does so without this change as well.
`mosaic_check` (147), `mosaic_ir`, `mosaic_syntax`, `mosaic_rt` and the golden tests of `mosaic_c` pass. Its tests of `std` need the address sanitizer, which can't run on the eighth machine; *Whole* on `local/joined` runs them.

Not done: the view that says "Let go to refresh". The ninth machine writes it with this.
