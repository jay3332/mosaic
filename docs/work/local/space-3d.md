# The renderer for `Scene3D`
Status: working
Updated: 2026-12-25 11:05 UTC
Paths: `crates/mosaic_3d`

Step 2 of [`space.md`](../../design/space.md#steps): [what the renderer lacks](space.md#what-the-renderer-lacks), points 1 to 9. Step 1 is on `local/space`, by somebody else at the same time. Begun there, and here since 10:45 UTC.

**`local/nvidia` is taken in** (`4d5000bb`, merge `9022141d`), before anything else: it corrects `mosaic_3d`, `mosaic_gpu`, `mosaic_paint`, `mosaic_shader` and `mosaic_compute`, and its test of random scenes is what the nine points add to. What comes later on that branch is taken in here too.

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

**What changed for those who use it already:** `Mesh::disc` has a second number, the radius of the hole (0 for none). `Camera::matrix`, `centered` and `projection` are gone; they weren't public. `Hit`s don't depend on opacity any more: what is nearly invisible is met too, as the design says.

## How it was tested
`cargo test --profile quick -p mosaic_3d` on the NVIDIA card: 86 tests pass, among them 40 random scenes with groups in groups that are partly there, things that show only shadows, lights that don't fade, discs with holes and boxes in larger pictures. Both painters agree in them within the old limits.

## To go on
Written, but not compiled when this was pushed: a slow search over all triangles to compare hits, boxes and seen places with (`src/scene/slow.rs`), and what pictures have to show (`tests/looks.rs`). Then: stopping at any moment, the numbers before and after, the README.
