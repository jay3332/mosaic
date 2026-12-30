# mosaic_stage

Scenes in space for web pages, as one WebAssembly module. On a page, a [`Scene3D`](../../docs/design/space.md) and the things in it are
elements like all others. This crate is all that elements can't do: it keeps where things are, moves them, paints them, and says which one is at a point.
The other side is `runtime/src/scene.js` in [`mosaic_js`](../mosaic_js/README.md).

```rust
use mosaic_abi::{NodeKind, PropId, Shot};
use mosaic_stage::Stage;

let mut stage = Stage::default();
let (scene, ball) = (1.0, 2.0);
let next = stage.frame(0.0, false, &[
    0.0, scene, f32::from(NodeKind::SceneView as u8),            // There is a scene,
    0.0, ball, f32::from(NodeKind::Mesh as u8),                  // and a thing,
    2.0, scene, 1.0, ball,                                       // which is in it.
    3.0, ball, f32::from(PropId::Shape as u8), 1.0, 2.0, 1.0, 0.5, // It has a shape: a flag for a value, how many numbers, and these.
]);
assert_eq!(next, f64::INFINITY);                                 // Nothing moves.
```

- **What a page says is one list of numbers for each frame.** `stage.rs` has the messages. The answer is when the next frame is needed.
- **Motion is that of `mosaic_motion`**, which `mosaic_scene` uses too. Things, hits and pictures are those of `mosaic_space`.
- **One context for all scenes.** The page has one canvas that isn't in it. Each scene copies its picture from there, because browsers give a page only
  a few contexts.
- **Four modules** come from it: `scene` paints with WebGL 2 and `soft` with the processor, both also as `scene_models` and `soft_models`, which can read files with
  models. A page gets the first two that it needs, and loads one of them.

`tools/build.py OUT.wasm --features card,models` builds one, and a smaller one with `rustup component add rust-src`. rustup gets the target
`wasm32-unknown-unknown` by itself here, because `/rust-toolchain.toml` asks for it, but not if `RUSTUP_TOOLCHAIN` is set: then the script says what to do. `mosaic build` finds them in `lib/mosaic/wasm32-unknown-unknown`, where `tools/libraries.py` puts them for a release, and
otherwise calls the script once, as it does for the libraries of native programs.
