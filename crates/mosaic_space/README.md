# mosaic_space

Keeps the things of a [`Scene3D`](../../docs/design/space.md), finds out how much room they take, and gives pictures of them.
It stands between `mosaic_scene`, which knows only numbers, and the renderer [`mosaic_3d`](../mosaic_3d/README.md).

```rust
use mosaic_abi::{NodeKind, PropId, Shot, Space as _};

let mut space = mosaic_space::Space::new();
let scene = space.add(NodeKind::SceneView);
let ball = space.add(NodeKind::Mesh);
space.arrange(scene, &[ball]);
space.describe(ball, &[(PropId::Shape, &[1.0, 0.5])]);          // Case 1 of `Shape` is `.sphere(radius:)`.
space.describe(scene, &[
    (PropId::Distance, &[4.0]),
    (PropId::Environment, &[0.0, 1.0, 1.0, 0.0]),               // The studio, both strengths, not seen itself.
]);
let around = space.around(scene);                               // The upright cylinder around everything.
let shot = Shot { width: 400, height: 300, room: [0, 0, 400, 300] };
let mut pixels = vec![0; 400 * 300];
space.paint(scene, &shot, &mut pixels);
```

- **It is behind a trait**, `mosaic_abi::Space`. A program gets it only if it shows a scene: whoever runs the program gives
  `mosaic_scene` a function that makes one. So all others have nothing of the renderer in them.
- **Values are numbers**: the fields of a struct one after the other, for an enum the number of the case and then its parts,
  four numbers from 0 to 1 for a color, and degrees for an angle. The names of the cases are in `made.rs`, and a test compares
  them with `std/ui/scene3d.mos`.
- **Equal pictures for equal scenes**, however they became what they are. The renderer goes by the order in which things were
  added, so all things of a scene are added again when their order changes.
- **Shapes, materials and environments are shared** while something has them. A thousand equal boxes have one mesh.
- **Numbers that make no sense do no harm.** What is missing is 0, a negative length is 0, and a place that isn't finite
  counts nowhere.
- It paints at once, on the thread that asks, with the middle quality of the renderer.

`cargo test -p mosaic_space` compares where things are seen with the formulas of the
[specification](../../spec/src/chapters/21-space.typ).
