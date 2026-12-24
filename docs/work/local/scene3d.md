# The renderer beneath Scene3D
Status: ready
Updated: 2026-12-24 21:37 UTC
Paths: as on the board: the new crate `crates/mosaic_3d`, and `Cargo.lock` as a consequence. What had to change elsewhere is under *For others*

On [the fourth machine](machine-4.md).

## Done

[`crates/mosaic_3d`](../../../crates/mosaic_3d/README.md), 14,000 lines with tests, examples and shaders. It works without the rest of Mosaic.

- A **scene** that is kept: add, change, move, hide and remove things, which can be in each other. Paint it into a texture or a `Pixmap` of any size, and ask what is at a point: the object, the place, the normal, and which part of a model.
- **Two painters with the same picture**: `GpuPainter` on a `Device`, and `Painter` on the processor. Differences are 0.02 to 0.18 of 255 on average for the test scenes.
- Meshes and nine shapes, glTF 2.0 with bones, forms and clips that are mixed, materials with varnish and colored glass, sun, point, spot and rectangle lights with soft shadows, a studio, a sky and panoramas, particles. All of the list on the board is there.
- **What it adds to a program**: 317 kB for a scene with the painter for graphics cards, and 596 kB with glTF, more than half of whose part is PNG and JPEG, which other pictures in a program share. At `opt-level = "s"` it is 247 and 446 kB. The table in the README has every part by itself, and the features `gpu`, `gltf` and `webp` leave them out.

The README also says what isn't there and what happens instead: Draco, meshopt and KTX2, bending of light in glass, cloth, shimmer, anisotropy.

## How it was tested

On the fourth machine, with Mesa's software (llvmpipe), after taking in the shared branch at `81eb71f`:

- `cargo test -p mosaic_3d -p mosaic_gpu -p mosaic_image`: all passed. `clippy` without warnings with every combination of the features that makes sense, and `cargo check` for WebAssembly and arm64 macOS.
- Formulas against integrals computed by brute force, shadows against rays, hits against every triangle.
- Both painters against each other: four scenes in two qualities, at most 0.44 % of the pixels differ by more than 8. And 63 of the 64 models of `glTF-Sample-Assets` that I have, at most 2.92 %, in a lamp with a very fine relief. The 64th needs meshopt.
- I looked at most of these models next to the pictures that Khronos publishes. That found three mistakes, which are corrected. About 25 simple ones were only compared between the painters.
- 60,000 damaged glTF files without a panic.

On Windows, CI ran all tests of the crate; what needs OpenGL was skipped there. The other failures in that run were there before: they came with the shared branch at `81eb71f`.

Not tested: a real graphics card, Metal, a browser. CI has no Mac for `local/` branches. Only the changes in `web/gl.js` ran in Chromium. No numbers for the graphics card's own time exist.

## Questions

1. **How a scene gets into a window.** `GpuPainter` paints into a `Texture` of the same device, before `Window::paint` begins. What is missing is a way for `mosaic_gpu::Canvas` to paint such a texture in the middle of other views, with clips, opacity and layers. I propose `Canvas::texture(texture, rect, opacity)`, treated like a large image. [`compute`](../board.md#compute) needs the same for `Pixel`, so one of us should build it. Who?
2. **Passes without colors.** Shadows need only distances, but a `Pass` has to have a target, so 4 MB (`MEDIUM`) or 16 MB (`HIGH`) are there for nothing. I propose `target: Option<Target>` there and `format: Option<Format>` in `PipelineInfo`. For OpenGL it is a few lines. Metal should be done by somebody who can run it. Shall I do the OpenGL part, or `metal-2` both?
3. **meshopt**: many models on the web are packed with it. A decoder is about 400 lines and perhaps 10 kB. Draco and KTX2 would be several times as large. I propose meshopt only. Shall I?
4. **Materials that are a shader**, from chapter 3 of `gpu.md`: with `mosaic_shader` there now, a function of place, normal and time that gives a `Material` looks right to me, computed where textures are read now, so that lights and shadows stay the same. That needs a design in the language first, so it is yours.

## For others

Changes in crates that aren't mine, each in a commit of its own, with tests:

- `mosaic_gpu`: `TextureInfo::edges` instead of `repeat`, so that textures can repeat, mirror or end in each direction by itself. `Mix::Times` multiplies what is there with new colors, which colored glass needs. And a mistake: with `Cull::None`, OpenGL was never told which side is the front, so `gl_FrontFacing` was the wrong way around in shaders. The Metal part of the first two compiles but was never run. **For the Mac:** please run `cargo test -p mosaic_gpu --test device` and `cargo test -p mosaic_3d`.
- `mosaic_image`: `Options::raw` gives the numbers of a picture as they are in the file, without color profiles and premultiplying, for normals and roughness.
- `.github/workflows/ci.yml`: `-p mosaic_3d` in `PARTS`.

For `architecture.md`, in the table of crates and in the list of runtime crates:

| Crate | Job | May depend on |
|---|---|---|
| `mosaic_3d` | Scenes in space: meshes, glTF, materials, lights, particles, on graphics cards and without | paint; gpu, base and image as features |

`mosaic_gpu`'s test `blurs_match` failed once here with llvmpipe on the shared branch as it was, before any change of mine, and not since. I don't know why.

What `Scene3D` should know: `Quality::LOW` for machines without a graphics card, and while things move there. 960 by 600 pixels take 71 to 115 ms with four threads then, so it is for pictures that stand still, not for games. After the last movement, paint once more with `MEDIUM`.
