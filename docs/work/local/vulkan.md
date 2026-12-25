# A device for Vulkan
Status: working
Updated: 2026-12-25 10:10 UTC
Paths: `crates/mosaic_vulkan` and `crates/mosaic_spirv` (both new), `crates/mosaic_compute`, `crates/mosaic_gpu`, `crates/mosaic_3d/src/gpu`, `crates/mosaic_shell/src/gpu.rs`, `ci/spirv.py`, `docs/design/gpu.md`

## Done
- **One design out of two** is [chapter 5 of `gpu.md`](../../design/gpu.md#5-vulkan): the decisions, why, what was rejected, and five steps.
- **Kernels run with Vulkan** (step 1), on the card and on lavapipe, compared with the interpreter: all 152 functions of `cases.mos`, lists, whole lists, stops, losses. `Compute::new()` finds the card without a window if the crate has the feature `vulkan`. `mosaic_vulkan` has the loader, cards, a device, memory, submissions and errors, and `mosaic_spirv` makes the modules.
- **What the first runs found**: a tangent ends the compiler of the driver like a division when rounding to even is asked for; `naga` 27 asks for atomic operations in a way that isn't allowed; a large buffer that went away took the piece of memory with it that should stay; loaders of 2022 refuse the newer way to ask the validation layer about synchronization. All of this is corrected.
- **Mesa's software before version 25 ends loops too early**: after 65,535 rounds of eight items together (`LP_MAX_TGSI_LOOP_ITERATIONS`), and says nothing. `too_many_rounds` gives something else there, with Vulkan and with OpenGL. The test leaves it out for these versions.
- **The two designs didn't contradict each other.** One said that Vulkan needs 215 to 300 ms to open, the other 130 to 160. Run in turns, their programs need the same, and the second one's takes 145 ms in a quiet moment and 252 in a busy one. For memory, one gave what a program has in proportion (PSS), the other what is resident and what is its own. Both are right.
- **Rounding to even can't be asked for everywhere**, as was planned: `RoundingModeRTE` and a division in one kernel end the compiler of the driver 580.159.04 with SIGILL.
- **Barriers for everything are slow**, 3.4 µs of the card for each pass instead of 1.3. The layout doesn't matter on this card.

## How it was tested
On the card that `machine-8.md` on the branch `local/machine-8` describes, with small programs in C, through `ci/share.py`. They lie in `~/mosaic-work/designs` and `~/mosaic-work/scratch/vulkan-design` on that computer, not in the repository.

| What | What came out |
| --- | --- |
| `open.sh`: the programs of both designs in turns, six times, in new processes, while nothing was built | Until the device is ready, median without the first round. Vulkan: 169 and 179 ms (143 to 252), 151 and 166 with only the driver of this card. OpenGL: 63 and 65 ms (53 to 79) |
| The same, the first time, when the driver compiles the shaders of the interface | Vulkan 446 ms, OpenGL 489 |
| The same, memory | Vulkan: 139 MB in proportion, 145 resident, 31 to 33 of its own; with one driver 88, 92 and 20 to 22. OpenGL: 48, 46 and 9 to 16 |
| `two.c`: a second device in one process, three times | 78 to 123 ms, 10 MB in proportion, 3.5 of its own |
| `two.c`: 1,000 buffers with 64 kB | An allocation for each: 58 to 65 µs to make one, 47 to 68 to free it. In a block: 0.3 and 0.05 |
| `passes.c`: 2,000 empty passes | On the card 3.4 µs each with barriers for everything. With exact stages 1.33, no matter if layouts change or all is `GENERAL`. 1 to 2 µs more on the processor. No message of the validation layer (1.4.370), and two errors for a mistake made on purpose |
| `plus.c`: five formulas of sums, differences and products with `NoContraction`, 960,000 inputs each: usual ones, tiny ones, random bits | The processor's results bit for bit, with and without `RoundingModeRTE`, wherever no number below 2^-126 takes part. The card takes those for 0 |
| `exact.c`: quotients and roots | 286,151 of 960,000 and 80,486 of 479,629 differ. On lavapipe everything is the same, tiny numbers too |
| `try.c`: 29 operations with `RoundingModeRTE` | 25 compile. The four with a division don't: `x / y`, `1.0 / x`, `x / 2.0`, `mod(x, y)`. On lavapipe `x / y` compiles |
| `sizes.py`: 14 modules, packed | 7,964 bytes for the interface, 20,723 for 3D. With a constant instead of modules for variants: 6,873 and 15,496 |

To see the crash, make a pipeline of this with `glslc --target-env=vulkan1.1`. The process ends with status 132, and says nothing if its output goes into a pipe:

```glsl
#version 450
#extension GL_EXT_spirv_intrinsics : require
spirv_execution_mode(extensions = ["SPV_KHR_float_controls"], capabilities = [4467], 4462, 32);
layout(local_size_x = 64) in;
layout(std430, binding = 0) buffer A { float a[]; };
void main() { a[gl_GlobalInvocationID.x] = a[gl_GlobalInvocationID.x] / 2.0; }
```

From others: the shares of cards are those of gpuinfo.org on 2026-12-25 (`VK_KHR_dynamic_rendering` 79.85 % on Windows and 97.48 % on Linux, `VK_KHR_push_descriptor` 89.74 % and 97.25 %). What Mesa's drivers promise is in `docs/features.txt` of its version 27.0.0-devel (`VK_KHR_unified_image_layouts`, `VK_KHR_push_descriptor`), and the 4,096 allocations in `src/nouveau/vulkan/nvk_physical_device.c`. That 27 % of Android's devices have Vulkan 1.3 comes from Google's numbers of November 2025, as one of the designs quotes them. The numbers of lines are estimates.

**Nobody has tried yet:** any window; Windows, Android, and cards of AMD and Intel; a lost device, and whether windows keep theirs when a kernel hangs; what `naga` makes together with the mode for rounding on this driver.

**Kernels, 09:50 UTC**, with the validation layer 1.4.370 and its checks of synchronization, which said nothing. The programs of `cargo test -p mosaic_vulkan -p mosaic_spirv -p mosaic_compute --no-run`, through `small`, with

```sh
SDK=~/mosaic-work/dl/vulkansdk/1.4.370.0/x86_64; ICD=/usr/share/vulkan/icd.d
export VK_LAYER_PATH=$SDK/share/vulkan/explicit_layer.d LD_LIBRARY_PATH=$SDK/lib SPIRV_VAL=$SDK/bin/spirv-val VK_ICD_FILENAMES=$ICD/nvidia_icd.json:$ICD/lvp_icd.x86_64.json
```

| What | What came out |
| --- | --- |
| `mosaic_vulkan`: six tests with every card | Pass on the card and on lavapipe (Mesa 23.2.1) |
| `mosaic_compute`, unit tests, `whole` | Pass on both |
| `functions`, all 152 functions | 50,463 runs on the card and 50,063 on lavapipe, 279 of them stop, all as in the interpreter |
| `functions`, random ones, seeds 1 to 10 | All pass on lavapipe. On the card 1 to 5, 7 and 9 pass. 6 (`small_random40`), 8 (`small_random59`) and 10 (`small_random5`) end the process with SIGILL, in the compiler of the driver, with the texts that `mosaic_shader` writes at the moment |
| `painting`: kernels with OpenGL in the context that also paints, as before | Passes on the card |
| `cargo check -p mosaic_vulkan -p mosaic_compute --features mosaic_compute/vulkan --target x86_64-pc-windows-gnu`, and `mosaic_compute` for `wasm32-unknown-unknown` | No error and no warning |

## How to go on
**Step 1, kernels**, is there. What is open:
- Three of the ten seeds end the compiler of the driver, see above. The correction belongs to `mosaic_shader` ([`nvidia.md`](nvidia.md), number 1 of what fails). When it is there: `MOSAIC_SEEDS=10 cargo test -p mosaic_compute --test functions random -- --nocapture`.
- Nobody has lost a real card. The tests imitate it: `lose`, a submission that is never done, and work that somebody forgets.
- Windows is only compiled. Android, and cards of AMD and Intel: not tried.
- `dxc -spirv` could make modules of the HLSL that `mosaic_shader` writes, which has never run.

What the next steps can use:
- `mosaic_vulkan::Device` has one queue, and makes buffers. Textures need the same blocks of memory, but not in one block with buffers. To use more of Vulkan, add its names to the lists in `crates/mosaic_vulkan/tools/vk.py`, and run that.
- A device that goes away ends the test if the validation layer has said something. Turn on the feature `check` of `mosaic_vulkan` for tests, as `mosaic_compute` does, and set the variables above.
- `mosaic_spirv::pixel` translates both texts of `mosaic_shader::Pixel::glsl`, with the bindings of step 2.

**Step 2, the painter.** Before each text come the numbers as a block (`target`, `u[16]`) at binding 0, and `t0` to `t4` at 1 to 5. Positions are those of Metal, with a viewport of negative height. `out` and `in` get their places by name, and attributes with 16 bits become `ivec4`.
- `pipeline` can only say that the driver refused a shader, not why. `what_is_wrong_with_a_shader` in `mosaic_gpu/tests/device.rs` looks for the word that the compiler complains about, and there are no words of SPIR-V for such a text. So Vulkan needs a case of its own there: a shader that comes without words is an error that says so.
- `spirv-opt -Os` makes the modules larger, because it inlines. These do well: `--strip-debug --eliminate-dead-functions --convert-local-access-chains --eliminate-local-single-block --eliminate-local-single-store --eliminate-dead-code-aggressive --ssa-rewrite --local-redundancy-elimination --eliminate-dead-code-aggressive --merge-blocks --compact-ids`.
- Packed, a word is the smaller one of itself and its distance to the last new number, with a bit that says which, in 1 to 5 bytes. A small LZ over all modules together follows. `small.py` and `lz.py` of the first design do both.

**Step 3, 3D.** Casters without holes need no shader for pixels and none of the three outputs of `caster.vert`; those with holes write no color. Otherwise the layer warns. `Kind::Behind` takes `Depth::Test`.

**Step 4, windows.** The semaphore for showing belongs to the image, not to the frame. Images keep what they showed if `clipped` is false, so the copy could be only what has changed since. `TRANSFER_DST` isn't promised for them: without it, OpenGL paints.

## Questions
None.

## For others
- [`architecture.md`](../../design/architecture.md), table of crates: `mosaic_vulkan`, "Vulkan: the loader, cards, memory and submissions", nothing; `mosaic_spirv`, "Shaders and kernels as SPIR-V, for the tools", nothing but `naga`. The first one belongs to the runtime crates below the table. `mosaic_compute` isn't in it yet either.
- `.github/workflows/ci.yml`: `PARTS` doesn't have the two new crates. With the packages `mesa-vulkan-drivers`, `vulkan-validationlayers` and `spirv-tools` of Ubuntu, kernels would run there on lavapipe, with the layer.
- `crates/mosaic_shader/tests/common/mod.rs`: `Judge` has a second switch, `near`. With Vulkan, sums and products are those of the processor, but sines and quotients are only as near as WGSL promises. `local/cuda` changes the same struct.
- `mosaic_shader`: quotients could be exact on every card if the remainder were computed in integers and the last digit corrected. Then kernels that divide wouldn't be `nearly`. Not tried.
- `local/cuda` changes `System` and `Shader` in `mosaic_compute/src/lib.rs`, and so does this branch: each adds a case and a field.
