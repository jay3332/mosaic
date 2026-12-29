# Corrections for graphics cards from 25 December
Status: ready
Updated: 2026-12-29 22:25 UTC
Paths: `crates/mosaic_compute`, `crates/mosaic_shader`, `crates/mosaic_spirv`

What [`joins.patch`](../unfinished/joins.patch) and `nvidia-rounds` had when the work stopped, on the state of today:

- **Nobody pays twice for opening a card.** Once it is open, the next kernel only counts what it takes to prepare it, also if the card couldn't do what it was opened for.
- **GLSL for pictures that becomes SPIR-V hides factors as WGSL does**, because one compiler for Vulkan mixes up values in short branches.
- The tests ask each driver whether it keeps numbers below 2^-126 and rounds as it says, and know which versions of Mesa's software lose signs of zero.
- A component's default that reads a picture is an error where the default is used: the checker did that already, and has the case now.
- `nvidia-rounds` has nothing left: the test that it changes last is stricter here already.

## Decided
For HLSL the tests still expect that numbers near zero can become 0: what dxc makes for Vulkan never asks to keep them, whatever the driver can do.

## How it was tested
*Try* 52623369260 on GitHub, with Mesa's software and the Vulkan of Chrome: all tests of `mosaic_compute`, `mosaic_shader`, `mosaic_spirv`, `mosaic_vulkan` and `mosaic_check` passed except one of these new ones. It refused the second call, and a kernel is prepared with the first one by now. Corrected, and all 59 tests of the library `mosaic_compute` pass here.

Not tried again on a card of NVIDIA: whether hidden factors in GLSL help there was measured on 25 December only.
