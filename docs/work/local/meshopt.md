# Packed models for `mosaic_3d`
Status: ready
Updated: 2026-12-25 00:50 UTC
Paths: `crates/mosaic_3d`

On [the fourth machine](machine-4.md).

## Done

**Models that are packed with meshopt are read**, with `EXT_meshopt_compression` and with the newer `KHR_meshopt_compression`. `gltfpack -cc` and most tools for models on the web write them, and their
meshes and movements take a third of the bytes (between 12 % and 43 % for the 22 models with more than 20 kB of them, pictures not counted). Nothing has to be said or chosen: `Model::from_gltf` just reads them.

- All of it is in one new module, `src/gltf/packed.rs`: vertices in versions 0 and 1, triangles, other indices, and all four filters (directions, turns, numbers with a point, colors). 430 lines, no dependency, no `unsafe`.
- Files with unpacked numbers for those who can't unpack don't load these any more.
- Packed bytes can't do harm: each list has the size that the file names, which counts for the limit of 1 GB before anything is unpacked, and whatever is cut off, too long or senseless is an error.
- It adds 18 kB to a program that reads glTF, or 11 kB with `opt-level = "s"`.

The 64th model of Khronos's `glTF-Sample-Assets`, the one that was missing, is painted now. Draco and KTX2 are still refused with their names.

## How it was tested

On the fourth machine, Linux, 4 cores of a 2.1 GHz Xeon. Mostly nothing else was running (load average below 2).

- **Against meshoptimizer 1.3.0**: 5,000 random lists, packed and unpacked by its own code. All without a filter are the same to the byte. With filters, less than 1 % of the items differ, by one of 32,767 or 65,535 steps, because halves are rounded to the other side. 18 lists are in the repository and always tested (63 kB).
- **Whole models**: the 64 models, each packed by `gltfpack` 1.3 in four ways (`-c`, `-cc`, `-cz`, `-cc -vi -vpf -vn 16`), painted next to what meshoptimizer unpacks from them. All 256 pictures are the same to the byte.
- **Damage**: 60,000 files with random damage, half of them packed, and each list cut off at every byte.
- Both painters show Khronos's test model for meshopt in the same way.
- Speed: `PACKED=<file> cargo test --release -p mosaic_3d lists_that -- --nocapture`, 200 to 700 MB/s for vertices, 900 MB/s for indices.
- Size: `--example model` before and after, with fat LTO, one codegen unit, `panic = "abort"`, stripped.
- `cargo fmt`, `clippy` with all targets, and all tests of the crate.

The README says how to repeat each of them. `tools/packed.mjs` and `tools/unpacked.mjs` need `npm install meshoptimizer` in some folder, and nothing in the repository depends on it.

## Questions

None.

## For others

- For `assets` and the generator: a `.glb` that is packed stays packed in a finished program. It could be packed by the build itself one day; that needs an encoder, which isn't here.
