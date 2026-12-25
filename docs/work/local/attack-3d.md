# Findings in the 3D renderer: which are true, and their corrections
Taken over by the Mac, 2026-12-25 19:51 UTC

Status: ready
Updated: 2026-12-25 21:06 UTC
Paths: `crates/mosaic_3d`

Somebody read all of `mosaic_3d` line by line and listed 44 mistakes. The machine that had this branch corrected them and is off now, without a report. This one is written from its commits and from what the tests say on a Mac, so findings that may have been left out aren't named.

## Done

37 corrections, each in a commit of its own. Where no test is named, the one commit `e36fb4dea` may have it: it brought the tests for most of the first list, in `card.rs`, `rare.rs`, `strangers.rs` and beside the code.

| Commit | What it does | Test in the same commit |
| --- | --- | --- |
| `8df3a65f7` | Give shadows with few texels an edge instead of stopping the program. Only on the processor, see *For others* |  |
| `d9990ce59` | Name a texture for everything that a shader could look at, as browsers want it |  |
| `1a5f451f1` | Give meshes with 65,536 vertices large indices, because browsers keep one of the small ones for themselves |  |
| `51f6d1923` | Paint shadows again if something went wrong after their texture got another size |  |
| `a0ede05d0` | Ask a device only once for a shader that it refuses |  |
| `bf0299371` | Count the triangles of the picture too, as the statistics say |  |
| `295a05e9a` | Find labels where they are in the picture, also at its sides |  |
| `47ba6f349` | Make no triangles of one or two corners in a model |  |
| `8bdb29598` | Let every pixel of a texture count in its smaller versions, also if its size is odd |  |
| `618337757` | Limit how often a model can have the same numbers and pictures read | `the_same_numbers_again`, `many_wide_pictures` |
| `bceac519c` | Paint very many triangles in several goes, so that pictures of large scenes need little memory | `many_goes` |
| `a520a6627` | Notice that a matrix makes everything flat when only rounding says how flat, so that rays meet such things |  |
| `4785a97b8` | Keep right on the right side for a viewer who looks straight down |  |
| `d15777ef2` | Take the nearest lights if there are more equal ones than a picture can have |  |
| `ddab20850` | Paint pictures with more than 16,384 pixels in a row up to their edges |  |
| `eee4a76d6` | Mirror copies that face the viewer instead of turning them upside down |  |
| `245aebb83` | Take no more than all of the varnish and the occlusion that a model asks for |  |
| `16cbfee37` | Show a whole box also with very narrow and very wide lenses |  |
| `d9f92b7b3` | Give tangents that a form has moved their length back |  |
| `a4d326fc0` | Let all bits of a seed count for particles |  |
| `116a8667c` | Give the largest powers of two as numbers instead of infinity |  |
| `ac632003e` | Look up light from around at the last row of its square where it is |  |
| `0e767df73` | Refuse panoramas with other colors than red, green and blue |  |
| `cb86f975b` | Find what can be painted at once by its textures too, so that many pictures on the same mesh take no longer | `what_is_painted_at_once` |
| `760b26b91` | Forget the pixels of pictures as soon as a material has its textures, so that models with more large ones fit | `pictures_go_when_textures_are_there` |
| `367e09967` | Count names, texts, bones and colors of a model before their memory is taken | `a_text_is_counted` |
| `742fafeb0` | Free a panorama when its light is computed | `panoramas_go_when_the_sheet_is_there` |
| `4d16266a2` | Keep only the vertices that a mesh uses when a file has one list of them for many | `a_list_for_many_meshes` |
| `8d4188edc` | Let opacity have no say in smaller versions of a texture on something that covers everything | `opacity_that_does_not_count` |
| `b83c5083c` | Make nothing of shapes with a negative radius instead of triangles at random |  |
| `5099b2ca6` | Paint with fewer threads when the system gives no more of them |  |
| `d981dc891` | Refuse text files of glTF 1 instead of finding nothing in them | `other_versions` |
| `89f6ac5f6` | Count the forms of nodes twice, as each moment has another list of them | `many_forms_in_many_nodes` |
| `dea1790ea` | Refuse texts that aren't glTF instead of making an empty model of them |  |
| `888fc25b2` | Keep textures straight at the tips of balls and cones | `straight_at_tips` |
| `71dbed08f` | Keep the pixels of a picture as long as another material needs them, so that none is decoded twice |  |
| `41d842c34` | Halve pictures that are too large like light where they are colors, and without leaving out a column | `wide_pictures_by_what_they_mean` |

`2c31984fd`, `bd56bc472` and `d2ce3fda7` write down the limits of cards, lenses and models in the README and the documentation.

**Added on the Mac:**
- `what_is_refused` had files without a version, which aren't glTF any more since `dea1790ea`. They have one now.
- **Random scene 3285 is no unknown mistake.** Its rings are of colored glass, and a ring is behind itself. A card gives the color of the glass to what is behind the whole mesh first, and adds the reflections after that, so the farther ones keep their own color. The README says so since `2c31984fd`, and the test already left loose triangles of glass out for this reason. It leaves rings of glass out now too. With the ring opaque, 0.08 % of the pixels differ, and 4.64 % with glass.

## How it was tested

On an Apple M1 Max with Metal, with the shared branch of 18:50 UTC:

| | |
| --- | --- |
| All tests of `mosaic_3d` with all features | 118 pass, none fails |
| `card`, `rare` and `strangers` of this branch with the code of the shared branch | 17 of 23 fail, so these corrections are needed |
| 4,000 random scenes, card against processor | 6 are above the limits of the test |
| The same 6 with the code of the shared branch | As far off as here, to 0.1 % of the pixels |
| `cargo check` for Linux and WebAssembly, and of `mosaic_shell` and `mosaic_interp` | No errors |

The 6 scenes are 695, 1835, 1983, 2871, 3295 and 3478. In 2871, 40 rings are flattened into the same plane, and rounding says which is in front. In the others the edges of textures differ in single pixels.

The first run on GitHub found that `packed.spv`, the shaders for Vulkan, didn't fit their text any more. So one line of `shadow.glsl` is as it was, see below.

Not tested: models of Khronos (`MODELS`), and browsers.

## Questions
None.

## For others

- **`5d0460949` isn't joined yet, and it matters.** The branch was joined before it. Without it, `the_shaders_are_those_of_the_texts` in `tests/vulkan.rs` is red on Linux and Windows, because `shadow.glsl` has changed and `packed.spv` hasn't.
  Vulkan paints with the old shader until then, as it did before. The commit changes one line of `shadow.glsl` back, and this report. With it, all 118 tests pass with Metal and 400 random scenes too; on GitHub it wasn't looked at.

- `Model::from_gltf` refuses files that don't say their version, or another one than 2.
- Colored glass that is behind itself could be right on cards too, with two colors for each pixel (*dual-source blending*). WebGL 2 only has that as an extension, so it is left as it is.
- One line is left for whoever has the SDK of Vulkan, which this Mac doesn't: in `shadow.glsl`, `clamp(wide * h_depth, 1.0, limit)` should be `max(min(wide * h_depth, limit), 1.0)`, and then `ci/spirv.py` has to write
  `packed.spv` anew. GLSL doesn't say what `clamp` gives if the limit is below 1, which it only is when a light has very few texels. On the processor, where this stopped the program, it is corrected (`8df3a65f7`).
