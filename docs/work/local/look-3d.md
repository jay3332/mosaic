# A second look at models from strangers
Status: ready
Updated: 2026-12-25 03:04 UTC
Paths: this report and `crates/mosaic_3d`

## Done

The README promised that any file becomes a model or an error, with at most 1 GB. That wasn't so: small files stopped the program for as long as we waited, or took more than 3 GB. Now all of those that we made are refused, or read within 0.4 s. Three rules of glTF were also broken. One thing stays open: painting has no limit of time (see *Questions*).

**A small file stops the program or takes its memory.** We stopped the old program after 25 s, or at 3 GB.

| File | Before | Now |
| --- | --- | --- |
| 2.9 MB: a scene with 300,000 nodes at its top | stopped after 25 s | read in 0.04 s |
| 3.1 MB and 3.5 MB: an object with 400,000 names | stopped after 25 s | refused in 0.03 s |
| 400 kB: 20,000 nodes with one large mesh with bones | stopped after 25 s | refused in 0.04 s |
| 767 kB: 5,000 materials that need the mean of one picture | stopped after 25 s | read in 0.03 s |
| 870 kB: 30,000 nodes with a mesh of 30,000 parts | over 3 GB | refused, 54 MB |
| 364 and 376 bytes: 60 million corners without normals | over 3 GB, and 1.5 GB | refused, up to 381 MB |
| 15 kB: 1,000 forms of a mesh without normals | over 3 GB | refused, 1 MB |
| 4.5 kB: 200 nodes that each bend a mesh of a million vertices | read, then over 3 GB when it is measured or painted | refused, 110 MB |
| 424 bytes: a mesh in 3 million places | read, then over 3 GB when painted | refused, 34 MB |
| 2.8 kB: 500,000 things around 32 lights | read, then over 3 GB when painted | painted in 7 to 13 s, 561 MB |
| 32 MB: millions of lists with one number | 1.26 GB | refused, 30 MB |
| 4 MB: a panorama with one column and a million rows | 9.7 s | refused |

The causes were searches through whole lists for each node, and memory that was taken before it was counted, or not counted at all.

**What people see**

- **Mirrored figures were inside out.** If a skeleton is in a node with a negative scale, as programs write for left and right halves, its front was invisible and its inside was shown. The sides now follow the node that the skeleton is in, as glTF says.
- **Materials without light were too bright** if they also had light of their own, which files have for programs that don't know `KHR_materials_unlit`. That light is ignored now.
- **Relief was wrong** if a mesh has tangents but no normals. glTF says that such tangents are ignored, and now they are.
- **Cameras in flat nodes** (one axis scaled to 0) looked in a wrong direction.
- **In browsers** (32 bits), a movement with 65,536 times and as many forms looked right and stopped the program when it was played. Now it is an error. This concerns models made by code, and we haven't built a glTF file for it.
- Names of files with `%+5` were read as if that were a number.

**New limits**, all in the README: 256 names in an object of the text (`extras` and unknown extensions may have more), 4 million things in all shadows of a picture together (lights beyond that cast none), and no very narrow panoramas.

**Left as it is**

- Meshes in many places (`EXT_mesh_gpu_instancing`) don't change their form, and those whose places have only attributes of their own aren't shown.
- A material that uses three sets of places in textures gets the wrong one for the third.
- Movements and bones with values that aren't numbers make a model invisible, instead of an error.
- A mesh with bones but without their weights is an error for the whole model.
- Panoramas packed in the oldest way (before 1991) can't be read.

These five come from reading the code, not from trying files.

## How it was tested

On an Apple Mac with arm64, 10 cores and 32 GB, while other work kept it busy.

- `cargo test -p mosaic_3d` after taking in the shared branch: all 78 pass. That includes both painters compared on this Mac's graphics card. Clippy is clean, also without features. No other crate depends on this one.
- New: `tests/strangers.rs` with 5 tests, and 3 tests next to the code. With the old source, 4 of the 5 fail: one didn't end in 25 s, and three give wrong results. The fifth, `many_things_in_many_lights`, passes with it too and guards the new way to paint shadows. The one for flat matrices fails with the old function. Those for the limits of shadows and panoramas test functions that weren't there.
- **No test in the repository for the overflow with 32 bits**: we ran a small program with wasmtime. It stopped with the old source and gives an error with the new one.
- 3,000 random small models against positions computed separately from the text of the specification, in Python: 5,701 comparisons, none differs by more than 0.00001. They have trees, matrices, sparse, strided and normalized lists, bones, forms and all three kinds of movement.
- 1,500 textured squares without light against colors computed the same way: 380,460 pixels, none is off by more than rounding. This covers repeating, moved and turned textures, both sets of places, colors of vertices, and the three modes of opacity. Pixels on the edge between two texels were left out.
- The specification's formula for turned textures can be read in two ways. Ours fits the example with the lower left quarter in the extension's text; the other one doesn't.
- 1,020,000 damaged files, read and painted by both painters, with checks for overflow: about 239,000 could be read, and none panicked, took more than 2.5 s or more than 1.1 GB. For cards there was a stand-in that checks sizes of buffers and textures, not a driver.
- 20 models cut at every byte, also with the length in the header corrected: 581,304 files, none is read.
- Large honest models still work: 3 million vertices with 6 million triangles take 457 MB, and a million triangles without normals 280 to 297 MB.
- Speed of ordinary pictures: about the same in the one round that was quiet enough to compare. The second round varied up to twofold, so a small difference would not have been seen. The scene that moves was only compared in part.

Nobody tried this on Windows, Linux or phones, and nobody timed the hostile files in a browser. Colors of lit materials weren't computed separately.

## Questions

1. **Should painting have a limit?** A file of 600 bytes asks for 30,000 see-through triangles over each other. It is read at once and stays small, but a picture of 160 by 120 pixels took 25 s on the processor, and 300,000 of them didn't end in 40 s. A limit would also hit honest scenes with much smoke or foliage. Until someone decides, the README says to paint models of strangers where this can be stopped.

## For others

- `Skin` has a new field `root`, the node that the whole skeleton is in. Code that makes one by hand has to name it; `None` is how it was before.
- Models that would have needed more than 1 GB when painted are now refused when they are read.
- Nothing outside of the crate was changed.
