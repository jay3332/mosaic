# mosaic_3d

Scenes in space, for product viewers, data, maps and games: meshes, glTF 2.0 with movement, materials that follow physics, lights with soft shadows,
light from all around, particles, what is at a point, and where a thing is in the picture. `GpuPainter` paints them with `mosaic_gpu`'s `Device`, and
`Painter` without a graphics card. Both give the same picture.

```rust
let mut scene = Scene::new();
let model = Arc::new(Model::from_gltf(&bytes, |name| std::fs::read(folder.join(name)).ok())?);
let chair = scene.add(model, Place::ORIGIN);
let floor = (Arc::new(Mesh::plane(4.0, 4.0)), Arc::new(Material::new(0xd0_d0d0)));
scene.add(Thing::Mesh(floor.0, floor.1), Place::ORIGIN);
scene.add(Light::sun(vec3(-1.0, -2.0, -1.0), 3.0), Place::ORIGIN);
scene.set_environment(Some(Environment::studio()), 1.0, 0.0);

let view = View::new(width, height, Camera::looking(vec3(0.0, 1.2, 3.0), Vec3::ZERO));
let picture = painter.paint(&mut scene, &view);             // Painter, or
gpu_painter.paint(device, &mut scene, &view, texture)?;     // GpuPainter, after `begin_frame` once in every frame
let hit = scene.hit_in(&view, x, y);                        // which object, where, its normal, which part of a model
let area = scene.area_in(chair, &view);                     // the rectangle around it in the picture
scene.set_place(chair, Place { turn: Turn::y(30.0), ..Place::ORIGIN });
scene.set_opacity(chair, 0.5);
```

Lengths have no unit, though those of lights and of glTF are meant as meters. Y is up, angles are in degrees, and what looks ahead looks towards -Z.

## What there is

- **Scene**: things are kept and changed. Each one is in another or in the scene, and moves, turns, grows and fades with it. A thing is a mesh with a
  material, one mesh in many places, a light, a model with its clips, particles, or a group. Meshes, materials and textures are shared with `Arc`. The
  same things in the same order give the same picture, and `set_before` changes the order.
- **Opacity** is that of a thing with everything in it, as if a picture without it were mixed with one that has it: what is inside doesn't show through.
- **Meshes** from numbers, or a plane, panel, box with or without round edges, ball, cylinder, cone, capsule, ring, or disc with or without a hole. `Parts`
  computes missing normals. One ball with a radius of 1 is enough for all balls: `set_own_place` gives a thing three sizes without changing what is in it,
  and `Place::rod` puts a cylinder between two points. Round shapes that are small in the picture take fewer corners, as long as nobody can see it.
- **Materials** as in glTF: color, roughness, metal, reflection, varnish, light of their own, and textures for color, relief, roughness, metal, occlusion and
  light. They cover all, are cut out, cover partly, are glass, add light, or show only the shadows that fall on them, to put a thing on a page. `plain` ones
  ignore light, for labels and data.
- **Lights**: sun, point, spot and rectangle. Each has a size, which makes shadows soft and reflections large. Points and spots get weaker with the distance,
  or stay as strong as they are (`without_fading`). At most 32 count for one picture, the strongest ones. A sun has up to four shadows for different
  distances, and a point six. All shadows of a picture together can show 4 million things; lights beyond that cast none.
- **Environments**: a studio, a sky, one color, or a panorama in Radiance's format (`.hdr`).
- **Particles** are computed from the time and a number alone. Any moment can be shown, also backwards, and tests see the same ones each time.
- **Movement**: bones and forms, clips that are mixed and faded, steps, lines and curves.
- **Finding**: what a ray meets first, also past some things (`hit_where`), and as another thing sees that place (`Hit::within`); where a place is in the
  picture and how far ahead (`View::point`), and whether something is before it (`is_seen`); the box around a thing in the world (`bounds_of`), and the
  rectangle around what can be seen of it (`area_in`). A picture may be larger than the box that its lens is for (`View::content`).
- **Another thread** can paint a copy of the scene, which shares everything large, and `Painter::paint_until` gives up as soon as it is told to.

The strength of lights is that of glTF, but without a camera's exposure: a white surface that faces a sun of strength 3.14 is white. Files whose sun has
100,000 lux need an `exposure` that is as small. Colors up to 0.8 stay what they are, and brighter ones go gently to white (Khronos PBR Neutral), so a
product has the color that its designer gave it.

## glTF

`.gltf` and `.glb`, with PNG and JPEG, and WebP with the feature `webp`. Extensions: instances, lights, varnish, stronger light, index of refraction,
specular (as a number), transmission, plain materials, small numbers, visibility, moved textures, and numbers packed with meshopt (`EXT_` and `KHR_`), as
`gltfpack -cc` and most tools for models on the web write them. Of the 123 models of Khronos's `glTF-Sample-Assets`, 118 are painted. The other five are
refused with the name of what they can't do without: cloth (two), shimmer, colors for shininess as older files have them, and textures in Basis Universal.

What isn't there, and what happens instead:

| Missing | Then |
| --- | --- |
| Draco, KTX2 | An error that names the extension, if the file can't do without it |
| Bending of light, thickness and color of volumes, cloth, shimmer, anisotropy | Left out: glass is as thin as paper |
| Rough glass | It is as clear as smooth glass, only its reflections are rough |
| Glass with holes from `MASK` | Its holes are clear, but still have a faint reflection |
| Textures for varnish | Their mean counts |
| Variants of materials | Those that the file has without choosing one |
| Points and lines | Left out |
| Roughness and metal that lie differently on the surface than the relief | Their mean counts |
| Occlusion without a place: the light has a texture that lies differently, and so has the color, or it isn't opaque | Left out |
| Smaller versions of textures with sharp pixels (`magFilter`) | The large one is there at every distance |

Files may come from strangers. Whatever is in them, the result is a model or an error, and at most 1 GB is used. `file` is asked for names that the file
chose, so check them.

- The 1 GB is counted before memory is taken. It includes the text itself, every place in which a mesh is, and the copy that each place with bones or forms
  bends for itself, so a model that is read can also be painted.
- What is only needed for a while counts too: all of it together may be 8 GB, or a small file could have the same numbers read for hours. A file whose
  numbers are read once takes at most 5 GB of that.
- An object of the text may have 256 names. `extras` and unknown extensions may have more.
- How long a picture takes isn't limited. A file of less than 1 kB can ask for 30,000 see-through triangles over each other. On a processor they took 25
  seconds for a picture of 160 by 120 pixels, so paint models of strangers with `Painter::paint_until`, which can be told to stop.
- Panoramas may have 67 million pixels, and fewer if they are very narrow.

## How it paints

Both painters take the same `Frame`: what can be seen, in which order, with which lights, and where the shadows are. Positions are relative to the viewer,
so numbers stay exact far away from the origin. The formulas are in `shade.rs`, `shadow.rs` and `environment.rs`, and once more in `gpu/*.glsl`.

- Reflections follow GGX, with the light that bounces more than once inside of rough surfaces. Tables for this are made by `examples/tables.rs`.
- Rectangles are exact integrals (linearly transformed cosines). What is around is averaged for six roughnesses into one texture, folded from an octahedron.
- All shadows share one texture. Closed meshes paint their far sides into it, open ones the sides that can be seen, and what is looked up is compared with
  the plane of the surface, so nothing shadows itself and nothing floats. Shadows are painted again only when something changed that casts them. Where
  something is only partly there, as many texels are left out as light gets through.
- Something with an opacity is painted when it is its turn among what can be seen through: first the distances of what is solid in it, and then only the
  surfaces that are nearest. What can be seen through in it comes after that, and there it is only nearly like a mixture of two pictures.
- Rays go through boxes in boxes: around the triangles of each mesh, those of a mesh that was bent, and around all things after 16 rays without a change.
- On cards, the same mesh with the same textures in many places is one draw call, also if they are things of their own, and up to four if some of them are
  so small that they take fewer corners. `mosaic_gpu` needs nothing beyond OpenGL ES 3.0 or WebGL 2 for it.
- On the processor, a picture is divided into squares of 64 pixels for as many threads as there are, up to eight. Edges have four samples, and each pixel of a
  triangle is shaded once. The result is the same for every number of threads and on every system. At most two million triangles are painted at a time, or as
  many as the picture has pixels if these are more, so larger scenes don't take more memory for it.

`Quality::LOW`, `MEDIUM` and `HIGH` differ in the size of the shadows' texture (1024, 2048 and 4096) and how often it is looked at. `LOW` gives all shadows
the same narrow edge. Without shadows (`shadows: 0`) the texture isn't made.

- What is nearer to the viewer than a 5,000th of the way to the farthest thing is cut away. `hit_in` still meets it.
- When the viewer moves, shadows are painted again as well: how finely a place has to be painted depends on where it is seen from.
- Cards paint the colored glass of one mesh in two steps: first the color that all of it gives to what is behind it, and then its reflections. So where a ray
  goes through it several times, as through a ring, the farther reflections keep their own color. `Painter` gives them that of the glass before them.

## Numbers

What it adds to a program for Linux with x86-64, in kB, with fat LTO, one codegen unit, `panic = "abort"`, stripped:

| | `opt-level = 3` | `opt-level = "s"` |
| --- | ---: | ---: |
| A scene that is only kept and asked what is at a point | 99 | 77 |
| `Painter`, on top of that | 257 | 189 |
| `GpuPainter` instead of `Painter` | 218 | 170 |
| `GpuPainter`, if `Painter` is there too | 67 | 61 |
| glTF, with PNG and JPEG, on top of `Painter` or `GpuPainter` | 296 | 218 |
| WebP in it | 82 | 50 |

The lines for `GpuPainter` don't count `mosaic_gpu`, which most programs with a window have anyway. Without the features `gpu` and `gltf` nothing of them
is built. Materials, meshes, movement and particles belong to the first two lines, because a scene can't know what isn't used in it.

`cargo run --release -p mosaic_3d --example speed card` paints with a device that takes everything and does nothing, so this is what the crate itself needs
for each frame. The middle of 51 frames on one core of a virtual machine with four cores of a 2.1 GHz Xeon. Little else was running, but others share the
processor:

| Scene | Draw calls | Bytes sent | Nothing changes | Something moves |
| --- | ---: | ---: | ---: | ---: |
| 14 balls in the sun | 2 | 7 kB | 0.01 ms | 0.01 ms |
| A point, a spot and a rectangle of light | 6 | 5 kB | 0.01 ms | 0.01 ms |
| Fire, smoke, confetti and an arm that bends | 59 | 51 kB | 0.11 ms | 0.10 ms |
| 1,024 boxes, each a thing of its own | 1 | 127 kB | 0.20 ms | 0.26 ms |
| 10,000 boxes, each a thing of its own | 1 | 1.2 MB | 3.7 ms | 4.1 ms |

What moves casts a shadow only among the boxes.

A picture of 1920 by 1080 pixels with `MEDIUM` takes 84 MB of textures: 66 MB for four samples and their distances, 16 MB for shadows' distances, and 1 MB
for what is around.

`speed` without an argument measures `Painter`. 960 by 600 pixels on the same machine, in milliseconds, with one thread and with four:

| Scene | `LOW` | `MEDIUM` | `HIGH` |
| --- | ---: | ---: | ---: |
| 14 balls in the sun | 402, 106 | 562, 135 | 700, 191 |
| A point, a spot and a rectangle of light | 296, 71 | 675, 166 | 1056, 296 |
| Glass, holes, reliefs | 410, 94 | 542, 132 | 650, 158 |
| Particles and an arm | 440, 115 | 594, 152 | 770, 217 |

`speed driver` paints with a real card and with `Painter` in turns. 1920 by 1080 pixels, in milliseconds, on an RTX PRO 6000 Blackwell Max-Q (OpenGL, driver
580.159.04) and with eight threads of a Xeon w5-2465X, 25 December 2026. The middle of 60 frames by the clock of the card, when nothing changes, and when
something small moves, so that shadows are painted again; and of 10 pictures of `Painter`. The program had 12 threads with low priority and at most a third of
the card. Mosaic was at `d80be639`, and the shaders have changed a little since. The system saw the card at 172 to 427 of 2,280 MHz, but mostly while `Painter`
painted and the card had nothing to do: at which clock it worked isn't known. In a second run, nearly all pictures took two thirds of these times:

| Scene | The card: `LOW` | `MEDIUM` | `HIGH` | `Painter`: `LOW` | `MEDIUM` | `HIGH` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 14 balls in the sun | 0.23, 0.24 | 0.41, 0.44 | 0.56, 0.61 | 204 | 268 | 402 |
| A point, a spot and a rectangle of light | 0.32, 0.33 | 0.48, 0.50 | 0.99, 1.03 | 154 | 365 | 651 |
| Glass, holes, reliefs | 0.37, 0.40 | 0.43, 0.45 | 0.52, 0.56 | 203 | 272 | 382 |
| Particles and an arm | 0.28, 0.29 | 0.32, 0.34 | 0.38, 0.41 | 239 | 344 | 419 |

So the card has time for each of them in `HIGH`, and is 460 to 1,030 times as fast as `Painter`, which is for single pictures. The commands take 0.03 to 0.3 ms
of the processor. Smaller pictures, one thread and the spreads are in [`bench/machines`](../../bench/machines/linux-xeon-w5-2465x.md).

Unpacking meshopt gives 200 to 700 MB of vertices in a second, and 900 MB of indices (one thread of the virtual machine). A million vertices of 24 bytes take
about 40 ms.

What an environment looks like for rough surfaces is computed when it is seen first. That takes 40 to 55 ms on one core, and 15 to 25 ms on four.

## Tests

`cargo test -p mosaic_3d`. What needs a graphics card is skipped without a driver; Mesa's software is enough (`apt-get install libegl1 libgl1-mesa-dri`).

| Test | What it does |
| --- | --- |
| Next to the code | Compares formulas with integrals computed by brute force, and shadows with rays. In random scenes, what rays meet, what can be seen, and the boxes around things in the world and in the picture are compared with a slow search over all triangles (`src/scene/slow.rs`). Pictures are stopped at any moment |
| `same` | Paints scenes with both painters and compares them, also random ones: everything there is, in groups that are turned, squashed, mirrored and partly there |
| `looks` | What pictures have to show, in both painters: opacity is a mixture of two pictures, a page shows only shadows, and with fewer corners nothing looks different |
| `vulkan` | The same with Vulkan, for which `VK_ICD_FILENAMES` chooses the driver. Without one it takes SwiftShader from Chrome |
| `gltf` | Files made in the test: a complete one, every way to be wrong, and thousands with random damage. The complete one is there packed by `gltfpack`, too |
| `strangers` | Small files that would take forever or all memory, and rare rules of glTF: mirrored skeletons, materials without light, tangents without normals |
| `packed` | Lists that meshoptimizer itself has packed and unpacked: all filters, both versions, and each of them cut off and damaged |
| `card` | What `GpuPainter` asks of a device, with one that only writes it down: what WebGL refuses, large meshes, and errors |
| `rare` | What few scenes have: shadows with hardly any texels, mirrored labels, very wide pictures, more equal lights than a picture has |

- `PICTURES=<folder>` saves what `same` and `looks` paint.
- `SCENES=<count>` looks at so many random scenes instead of 40 to 80, beginning with number `SEED`.
- `MODELS=<folder>` lets it compare every model in a folder, such as Khronos's `glTF-Sample-Assets`.
- `FILES=<count>` damages more files.
- `PACKED=<file>` compares more lists, which `tools/packed.mjs` makes, and says how fast that is.
- `PACKED_MODELS=<folder>` paints packed models next to what meshoptimizer unpacks from them, which `tools/unpacked.mjs` writes. They have to look the same.
- `cargo run --release -p mosaic_3d --example model file.glb out.png [clip] [seconds] [degrees]` paints a model, and `--example pictures <folder>` the
  scenes of the tests.
