# Values that NVIDIA's compiler for Vulkan mixes up in short branches

Status: working
Updated: 2026-12-25 14:20 UTC
Paths: crates/mosaic_shader, docs/work/findings/nvidia-vulkan-branch.md

## Done

- The cause, seen in the machine code of the driver 580.159.04: a short branch becomes instructions that are skipped one by one. The old and the new
  value of a variable are in the same register, and instructions are still joined afterwards. So one of them reads a value that is
  overwritten already, or two that write the same register change places.
- When it happens: the sides of a branch change two values or more, and one of them is computed from another one that changes. What follows
  a `break`, `continue` or `return` counts as a side too. `if`, `select` and `switch` end alike, whole numbers and fractions too.
- The cure is written, but not compiled yet: `branches.rs` puts a call of `mo_keep` into such branches in WGSL. It writes to a buffer if a
  number is not 0 that always is, so the branch stays a branch. OpenGL, WebGL, Metal, Direct3D and CUDA keep their text.
- `ptxas` doesn't have the mistake: 0 of 6,606 programs, with the one in the driver and the one of CUDA 12.8.

## How it was tested

So far with programs of my own through glslang, 416 rows each: 14,400 without a wrong one, where 0.2 to 1 % are wrong without the cure.

## Questions

None.

## For others

Not ready: don't take it in yet.
