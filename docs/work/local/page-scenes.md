# Scenes in pages

Status: working
Updated: 2026-12-30 08:30 UTC
Paths: `crates/mosaic_js` (scenes only), `crates/mosaic_space`, a new crate for the module, `crates/mosaic_tools/src/build/web*`, `tools/libraries.py`, chapter 21, `docs/design/space.md`

The rest of step 8 of [space.md](../../design/space.md): `Scene3D` and all things in space for web pages. `MOS_INTERFACE` 62, if it needs one.

## Plan

1. `mosaic_space` as a WebAssembly module, which paints with WebGL 2. A page loads it when its first scene comes into sight. Pages without a scene get nothing of it.
2. Each thing is an element without a look of its own. So `for`, `if`, names, roles, the focus and keys are those that the runtime has already, and only pictures, hits and places come from the module.
3. A scene that stands still, then motion and models, then hits, drags, hands, pins and the focus.
4. The programs with scenes that run natively run in pages, next to the interpreter.

Lines (`Line`) come from `local/scene-lines` and aren't built here.

## Done

Nothing yet.
