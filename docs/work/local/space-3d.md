# The renderer for `Scene3D`
Taken over by the Mac, 2026-12-25 20:15 UTC

Status: handed over
Updated: 2026-12-25 22:05 UTC
Paths: `crates/mosaic_3d`

Step 2 of [`space.md`](../../design/space.md#steps): [what the renderer lacks](space.md#what-the-renderer-lacks), points 1 to 9. Step 1 is on `local/space`, by somebody else at the same time. Begun there, and here since 10:45 UTC.

**`local/nvidia` is taken in** up to `cf76eca0`, and the shared branch of 14:55 UTC (`dd972407`). Both had changed the table of compilers in the README of `mosaic_shader`: the rows are those of the shared branch, and the paragraph after it that of `local/nvidia`. Four places in `mosaic_3d` were changed on `local/nvidia` and here: how glass is mixed (it now also fades), which things are painted once for each side, rays that meet flat things (here is one way for hits and for pins), and the helpers of `tests/same.rs` (they are in `tests/ways` now).

**How to go on**, in this order: take in `local/space` again, which now has the shared branch of 20:55 UTC; run `python3 ci/spirv.py` where the Vulkan SDK is, because Vulkan is broken on this branch until then; correct two tests in `slow.rs` that fail by their own mistakes; run the scene tests of the interpreter with the new renderer, and Clippy.

## Done
What there is now, by the numbers of the list:

| | What | Where |
| --- | --- | --- |
| 1 | `View::point(at)`: pixels to the right and down, and how far ahead; nothing if it is behind the viewer. `View.content`: the box in the picture that the lens is for, if the picture is larger | `view.rs` |
| 2 | `Scene::bounds_of(id)` in the world, and `Scene::area_in(id, &view)`, the smallest upright rectangle in the picture around a thing and all that is in it | `scene.rs`, `outline.rs` |
| 3 | `Scene::hit_where(&ray, &counts)` goes through everything for which `counts(id)` is false, with all that is in it. `Scene::matrix(id)`: its inverse takes a hit to the thing. `Scene::is_seen(at, &view)` for pins. After 16 rays without a change, a tree over all boxes is made. Things that were bent have a tree of their own | `scene.rs`, `hit.rs` |
| 4 | `Scene::set_opacity(id, opacity)`, for a thing with all that is in it | `scene.rs`, `frame.rs` |
| 5 | `Cover::Shadow` | `material.rs` |
| 6 | `Scene: Clone`, and `Painter::paint_until(scene, view, threads, &stop)`, which gives nothing if it was stopped | `paint.rs`, `threads.rs` |
| 7 | An open shape with one side casts its shadow from its front only: `Draw::casting` | `frame.rs` |
| 8 | `Scene::set_own_place(id, place)` moves and scales the thing itself, not what is in it, so that one `Mesh::sphere(1.0)` is enough for all balls. Round shapes take fewer corners where nobody can see it. `Scene::remove` doesn't depend any more on how much else is there | `scene.rs`, `shapes.rs` |
| 9 | `Light.fades`, `Mesh::disc(radius, hole)`, `Place::rod(from, to, radius)` for `Mesh::cylinder(1.0, 1.0)` | `light.rs`, `shapes.rs`, `math.rs` |

**What changed for those who use it already:** `Mesh::disc` has a second number, the radius of the hole (0 for none). Something closed with holes (`Cover::Cut`) keeps light away with all of its walls that can be seen, no longer only with those that are away from the light. So light falls through the holes to its inside, and not through the wall between them: the green cylinder in `examples/pictures.rs` is the only thing that looks different in the four pictures of the examples. `Camera::matrix`, `centered` and `projection` are gone; they weren't public. `Hit`s don't depend on opacity any more: what is nearly invisible is met too, as the design says.

### How steps 3 and 4 use it
- **A picture beside the program**: `let mut copy = scene.clone();`, and in a thread `Painter::paint_until(&mut copy, &view, threads, &stop)`. `stop` is asked every few milliseconds by all threads: whether a newer picture is wanted, or whether ten seconds are over. The painter stays with the thread, because it keeps the shadows. While something moves, `view` has fewer pixels, `content` as many times smaller, and `Quality::LOW`.
- **The box of the picture** of a thing: `scene.area_in(id, &view)`. If nothing of it is seen there is none, and then it is the box of the scene.
- **Hits**: `scene.hit_where(&view.ray(x, y), &|id| …)`, where the function says no for what is `inert`, and for a drag also for the thing that is dragged. It is asked for the thing and for everything that it is in. What has `Cover::Shadow` is never met. For the 16 by 16 points of a thing without a pointer, these are 256 calls for points in its box.
- **`at` and `normal`** for the thing with the handler: `hit.within(&scene.matrix(id)?)`. Nothing if it is flat.
- **Pins**: `view.point(place)` gives the point and `z`, and `scene.is_seen(place, &view)` whether the pin is shown.
- **Shapes**: one mesh for all balls, `Mesh::sphere(1.0)`, and `scene.set_own_place(id, Place::ORIGIN.scaled(radius))`. So a radius that is animated makes no new mesh, on cards all of them are one call, and what is in the thing stays as large as it is. The same for cylinders, cones, discs without a hole, planes, panels and boxes without round edges, with three sizes. Capsules, rings and round edges need a mesh for each shape. A rod is `Mesh::cylinder(1.0, 1.0)` at `Place::rod(from, to, radius)`.
- **Opacity**: `scene.set_opacity(id, opacity)`. Rays meet the thing all the same, as the design says.
- **Lights**: `Light::point(strength).without_fading()`.
- **Another order** (wished for in [the report of step 1](space.md#for-others), and not one of the nine points): `scene.set_before(id, next)` puts a thing before another one in the same thing, or after all of them. From the last one of the new order to the first one, `set_before(ids[i], ids.get(i + 1))` changes only what isn't there yet, and nothing has to be added again.
- **To remove a list** of things, call `scene.remove(id)` for each: it takes the same time whatever else is there. Removing 20,000 of 50,000 took 20 seconds before, and takes milliseconds.

## How it was tested
`cargo test --profile quick -p mosaic_3d` on the NVIDIA card, at 14:29 UTC, for commit `78af3be4`, which has the shared branch of 14:01 UTC: **all 112 tests pass**, and `cargo clippy -p mosaic_3d --all-targets --no-deps -- -D warnings` and `cargo fmt --check` are quiet. **What came after that isn't built yet**: the shared branch of 14:55 UTC, the newest state of `local/nvidia`, `Cover::Shadow` that costs nothing where it isn't used, points of pictures that meet what faces the viewer as it is painted, and the tests for all of that.

**Each of the nine points was broken on purpose**, 30 places in a copy of the crate, one at a time, to see that a test fails: 26 did. For the other four there are new tests now.

- **Both painters** paint 40 random scenes alike, with groups in groups that are turned, squashed, mirrored and partly there, cloth that moves, things that show only shadows, lights that don't fade, discs with holes, shapes that are made with fewer corners, and boxes in larger pictures. 2,800 more were compared by hand (`SCENES=2400 SEED=1000`, `SCENES=400 SEED=40`): five are beyond the limits of the test. In two (3179, 3226) all of the background differs by 1 of 255; in two (1863, 2891), textures with strong waves differ where triangles meet; in one (2871), both sides of flat rings are at the same distance. That is what their pictures show, and nothing in them looks like one of the nine points, but the code before them can't paint these scenes, so it isn't proved.
- **What rays meet, what can be seen, and the boxes** in the world and in the picture are compared with a slow search over all triangles with 64 bits (`src/scene/slow.rs`), in 60 to 80 random scenes and for cloth that moves. With `SCENES=500` none of 20,000 rays, 11,120 places and the boxes of 2,470 things in pictures differed, and no pixel was beside its box. One of these tests failed all the same, because it asked for a sixth of the places to be hidden, and it was 16 %; now it asks for a tenth.

- **Shadows** are compared with rays to the light, now also inside of boxes with holes: at most 14 of 2,328 places differ, and 0 to 4 in the other scenes.

The pictures of `tests/looks.rs` were looked at, in both painters: nothing of the inside shows through what is partly there, and with few corners everything looks like with many.

What the new tests found, all corrected:

- **The box of many things that face the viewer was too small**, if their mesh isn't around its middle or if they are stretched. So rays missed them. It was so before the nine points, too.
- Something that is turned in something flat is only flat up to rounding. Rays missed it, because the way back into the mesh isn't exact enough. `Matrix::inverse` gives nothing now if something is as flat as that, and rays look at its triangles in the world.
- On cards, something that shows only shadows and ignores light was painted with its color.
- A picture was only stopped after everything that casts shadows was sorted, which takes long for hundreds of thousands of things.
- Two tests expected too much: the same byte from both painters, and a tenth of the triangles where a quarter is right.

## Numbers
Before (`490fa1e2`) and now, in turns, the middle of all rounds, on a Xeon w5-2465X. Measured under limits, times vary.

- **Paint on the processor**, `speed` with 6 threads for the program (`calm`), 3 rounds: with one thread all 24 numbers are from 4 % less to 6 % more, with four threads they vary by 20 % in both directions.
- **What this crate needs for a frame on a card**, `speed card`, 11 rounds, in ms, when nothing changes and when something moves: 1,024 boxes 0.314 and 0.416, now 0.313 and 0.421; 10,000 boxes 5.58 and 6.89, now 5.26 and 6.36; fire, smoke and an arm 0.161 and 0.160, now 0.149 and 0.148. The boxes have 307,200 triangles in the picture and the shadows instead of 2,076,672. The first picture of something took up to 3 ms longer, because all smaller meshes were made at once; now each is made when it is needed (not measured yet).
- **Hits**, `speed find`, 14 rounds, in µs: one ray after a change in 10,000 boxes 276, now 261; each of 256 rays 167, now 23. In 1,024 boxes 24.4, now 23.9, and 15.3, now 2.1.
- **Stopping**, `speed stop` with four threads: 3 to 14 ms after it was told to, and 41 ms at the longest of 360 pictures.
- **Size** with `opt-level = "s"`, in kB: a scene 82.9, now 95.2; `Painter` on top of it 199.4, now 211.7; `GpuPainter` on top of both 58.7, now 60.2. Which functions that is isn't looked at yet.

## To go on
1. Build and test what is new (see above), and then with 400 to 500 scenes.
2. Look at what became larger. Measure first pictures again, and `speed driver` before and after.
3. The numbers in the README.
4. Take in what is new on `local/nvidia` and the shared branch.

## For others
- **Step 1** (`local/space`): `Mesh::disc(a)` in `crates/mosaic_space/src/made.rs:61` becomes `Mesh::disc(a, 0.0)`, or gets the radius of the hole. `View` has a new field, `content`, which is nothing if the lens is for the whole picture; `View::new` sets it. With it, padding that isn't equal needs no larger picture that is cut.
- **`docs/design/space.md:518`** says how large the renderer is. The numbers are new: see the README.
- **`bench/machines/linux-xeon-w5-2465x.md`**, "3D": the example paints the same four scenes as before, so the table stays right as far as [Numbers](#numbers) says. `speed find` and `speed stop` are new and aren't in it.
- **`mosaic_gpu`** has no comparison of distances for "as near as". What is painted twice, first its distances and then its color, is therefore painted a bit nearer the second time (`NEARER` in `src/gpu/mod.rs`). Two surfaces of a fading thing that are nearer to each other than that may both be mixed in. A comparison with "or as near" would do it exactly, and then `Frame::depths` could go.
- **Not tried:** Metal and WebGL. The shaders are translated for Metal when they are built, but only a Mac can compile the result. What is new in them uses nothing that wasn't used there before.
