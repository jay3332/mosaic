# A device for Vulkan
Status: working
Updated: 2026-12-25 14:48 UTC
Paths: `crates/mosaic_vulkan` and `crates/mosaic_spirv` (both new), `crates/mosaic_compute`, `crates/mosaic_gpu`, `crates/mosaic_3d/src/gpu`, `crates/mosaic_shell/src/gpu.rs`, `ci/spirv.py`, `docs/design/gpu.md`

## Done
- **One design out of two** is [chapter 5 of `gpu.md`](../../design/gpu.md#5-vulkan): the decisions, why, what was rejected, and five steps.
- **Kernels run with Vulkan** (step 1), on the card and on lavapipe, compared with the interpreter: all 152 functions of `cases.mos`, lists, whole lists, stops, losses. `Compute::new()` finds the card without a window if the crate has the feature `vulkan`. `mosaic_vulkan` has the loader, cards, a device, memory, submissions and errors, and `mosaic_spirv` makes the modules.
- **What the first runs found**: a tangent ends the compiler of the driver like a division when rounding to even is asked for; `naga` 27 asks for atomic operations in a way that isn't allowed; a large buffer that went away took the piece of memory with it that should stay; loaders of 2022 refuse the newer way to ask the validation layer about synchronization. All of this is corrected.
- **Mesa's software before version 25 ends loops too early**: after 65,535 rounds of eight items together (`LP_MAX_TGSI_LOOP_ITERATIONS`), and says nothing. `too_many_rounds` and `too_many_masked` give something else there, with Vulkan and with OpenGL. That it is this and nothing of ours is computed: for 24 seeds with eight items each, a simulation that ends all loops after 65,535 rounds gives the same first wrong item and the same wrong number as lavapipe, and nothing wrong for the same three seeds. The tests leave out functions called `too_many…` for these versions.
- **The two designs didn't contradict each other.** One said that Vulkan needs 215 to 300 ms to open, the other 130 to 160. Run in turns, their programs need the same, and the second one's takes between 145 and 252 ms. For memory, one gave what a program has in proportion (PSS), the other what is resident and what is its own. Both are right.
- **Rounding to even can't be asked for everywhere**, as was planned: `RoundingModeRTE` and a division in one kernel end the compiler of the driver 580.159.04 with SIGILL.
- **All kernels of a program share what is open of a card, and so will everything that it paints.** `speed` showed why: it has two `Compute`, and each time the card went from one `VkDevice` to the other, it needed 85 µs, so that sending a list seemed to take three times as long as with OpenGL. `Device::open` finds what is open for the same work, and opens it again if it was lost. Painting and kernels stay apart, as the design says, and now there are numbers for it, see `both.c` below.
- **A small kernel takes 25 µs there and back instead of 41**, if its lists are there (OpenGL: 22). The processor reads the times and the item that stopped itself, in memory of the card that it reaches, instead of copies that the card makes. And it asks again and again for 100 µs before it sleeps, because waking it up took 20 to 35 µs.
- **Lists get to the card without a copy** where the processor reaches all of its memory, as here. 40 MB need 2.3 ms instead of 3.5, and memory for them is there after 1 ms instead of 14 to 25. The card computes as fast with it.
- **Results are copied once instead of twice** on their way from the card to the program, with every place for kernels: `Answer` has them as programs get them.
- **A stopped program doesn't lose its card.** Only the time in which somebody waits counts for the ten seconds, and at most a second between two questions. On lavapipe, the random functions of seed 3 failed once with `the graphics card doesn't answer any more`. The ten seeds had been paused for 20 s in that run, which is probably why, but nobody saw when. The same seed passed three times afterwards.
- **HLSL has run on a card for the first time**, and it had a mistake. `crates/mosaic_compute/tests/hlsl.rs` gives the functions that `mosaic_shader` writes for it to `dxc`, which makes SPIR-V of them, and runs that with Vulkan. A number has no type of its own in HLSL and takes that of the other operand. So `(-3) >> n` shifted zeros in from the left, because `n` is unsigned, and `a < (7 >> n)` compared without the sign. As C++ the same text was right, so `processor.rs` couldn't see it. `mosaic_shader` now writes `int(-3) >> n`. The test fails if `dxc` warns about anything.
- **Tests of kernels don't need a card any more**, on any system: if there is no driver for Vulkan, they take SwiftShader from Chrome, which GitHub's computers have (`check::of_chrome` in `mosaic_vulkan`). So kernels have run on Windows for the first time.
- **Long lists come back in parts** of 2 MB instead of all at once, and the first piece of memory of each kind has 1 MB instead of 4, because a card gets memory of the computer slowly: for 33 MB that took 62 ms.
- **This driver computes wrong numbers in short branches, and `mosaic_spirv` works around it.** `local/nvidia` had found the mistake with WebGPU. In kernels, up to 3 % of random functions with one short `if` are wrong on the card, with whole numbers that wrap and with numbers with a point: `if c { s = s + z; y = s + 5 }` can add `z` to `y` twice. The compiler gives each instruction the condition of the branch, and takes new values for old ones. The same happens in a loop with at most one round, behind `if c { continue }`, and in branches with one statement each, because the compiler joins those with the same condition.
  - What helps is `OpMemoryBarrier` for the subgroup at the beginning of each branch that changes a variable of the function or returns something computed, and where a round goes on behind something that may leave it. The compiler then keeps the jump. Of 21,600 functions, 90 were wrong without it, and none with it. Which branches those are is in `risky` in `crates/mosaic_spirv/src/lib.rs`.
  - Jumps cost time where items go different ways. With a million items: nothing for checked sums, loops, whole lists and the fractal in `cost.mos`, 22 to 27 % in three loops that branch all the time, 3.1 times the time in a loop that does nothing but swap. With 6,400 items the card isn't full, and the same four take 1.4 to 2.0 and 8.4 times as long. Other meanings of the barrier (acquire, release, the memory of groups or of pictures) cost exactly the same. For the workgroup and the memory of lists it is faster (swaps 3.1 times instead of 8.4), but then 1 of 3,600 functions was wrong. For the whole card it is 6 to 20 times as slow as no barrier. A module that speaks of subgroups has to ask for `GroupNonUniform`: `spirv-val` and the layer don't say so, only the specification does (VUID-StandaloneSpirv-SubgroupVoteKHR-07951).
  - **For WebGPU, whose language has no such barrier, an early end that never happens does the same**: `if never { return … }` at the beginning of the same branches, where `never` is a number from outside that is always 0. None of 1,200 functions was wrong with it, 31 without (as SPIR-V, not through a browser). It costs less than the barrier where items go different ways (swaps 2.3 times instead of 8.4, the others 1.04 to 1.21), but 7 to 9 % in long loops and 37 % in the hash. `atomicLoad` there leaves 2 of the 1,200 wrong, and an `atomicMin` that changes nothing none, but takes 18 to 42 times as long.
  - Drivers of others get the modules without them: `Card::module` in `mosaic_vulkan` takes them out. On lavapipe they cost up to 30 %.
  - No help: `DontFlatten`, weights of branches, and asking for a pipeline that isn't optimized, which changes nothing at all. `OpSelect` or bits with a mask instead of a branch: some functions stay wrong.
  - **Never use `DontInline`.** None of 3,600 was wrong with it, but then one function lost the card, and another one ran for more than 5 s, though it has no loop. This compiler can't do calls.
  - The programs are in `scratch/vulkan-kernels/arms`: `sets2.sh` compares a set of functions on the card with lavapipe, `barrier.py` changes modules, `cost-run` measures two in turns.
- **It also computes wrong products, without any branch, and there is no cure in the repository yet.** `local/nvidia-arms` found it with two random functions that stay wrong with barriers, here is when it happens: `x * z + x`, where both `x` and `z` are a product or a sum of others plus an even number, as in `let x = b * 5 + 65536; x * x + x`. The card takes the product for 0. With a mask, `((x * z) & 255) + x` is wrong with small even numbers too, for example with `x = b * w + 8`, also with checked arithmetic. Right are: odd numbers, `+ b` instead of `+ x`, `^ x`, a constant for `z`, and `z = b + 8` with nothing else in it. 65 of 324 and 69 of 294 forms that were made for this are wrong, and none of 21,600 random functions, which hardly multiply variables. WebGPU has the same.
  - What helps: `z ^ zero` before the product, or after it, where `zero` comes from outside and the compiler can't know it. No help: barriers, `OpUMulExtended`, `z * x`, `x * (z + 1) - x`, and going through a number with a point. `mksquares2.py`, `mkproducts.py` and `mul.py` in `scratch/vulkan-kernels/arms` show all of this.
- **Two threads that both used kernels could lose the card**, which came up at 14:13 UTC, when a second test began to run beside the first one. With the driver 580.159.04 the card can wait forever if one thread makes a pipeline while another one submits something to the same device, and after 5 seconds the driver says that the device is lost. A program of 90 lines in C, without anything of ours, does it too (`race.c` in `scratch/vulkan-kernels/race`). So `Shared::queue` is held around `vkCreateComputePipelines` now.
  - Runs of two threads with 120 pipelines each, on two processors: without a lock, 1 of 10 lost the card, and with a lock for pipelines alone 1 of 14. With the lock of the queue, none of 240 did, also if memory is made and given back meanwhile and pipelines are destroyed. None of 60 did if each thread has its own device, without any lock, so painting and kernels don't disturb each other.
  - After one of the four losses in tests, opening the card again never came back from the driver, and the program waited for that thread when it wanted to end. It waits 5 seconds at most now.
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
| `both.c`: 60 pictures of 1920×1080 with 160 layers, one each 8.3 ms, while kernels run without a pause, two pieces at once. Five runs in turns through `quiet` | A picture alone: 0.9 ms. With pieces of 7 ms it is done after 3.0 ms (2.7 to 3.2) if painting and kernels have a device each, 4.5 (3.5 to 4.8) with two queues of one device, and 14.2 (14.1 to 14.3) in one queue, as with OpenGL. With pieces of 1 ms: 1.9, 2.2 and 2.7. The kernels do as much in all three ways |
| `two.c` in `scratch/vulkan-kernels/read`: a submission without commands, there and back | 9 to 12 µs again and again, 28 after 1 ms without work, 47 to 57 after 5 ms. 85 if another device had one before, or another queue of the kind that paints, but 10 after one in a queue that only computes, of the same device |
| `small.c` in `scratch/vulkan-kernels/read`: new memory of 1, 4 and 8 MB that the processor reads | The first time 0.35, 4.4 to 5.4 and 2.6 to 22 ms, afterwards 0.2, 1.0 and 7 to 11. Memory only for the card: 0.06 to 0.14 |
| `back.c` there: 33 MB from the card to the program, eleven times in turns, middle | 62 ms with new memory for all of it, 3.8 if that is there, 3.2 in two parts of 4 MB in turns. 40 MB: 90, 31 and 26, because the program itself then gets new memory for every list |
| `parts.c` there: the same without that memory, 15 times in turns | Two parts of 4 MB 1.9 ms, of 2 MB 2.0, of 1 MB 3.4. More parts on their way don't help |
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

**Nobody has tried yet:** any window; Windows with a card, Android, and cards of AMD and Intel; a lost device, and whether windows keep theirs when a kernel hangs.

**Kernels**, with the validation layer 1.4.370 and its checks of synchronization, which said nothing. The programs of `cargo test -p mosaic_vulkan -p mosaic_spirv -p mosaic_compute --no-run`, through `small`, with

```sh
SDK=~/mosaic-work/dl/vulkansdk/1.4.370.0/x86_64; ICD=/usr/share/vulkan/icd.d
export VK_LAYER_PATH=$SDK/share/vulkan/explicit_layer.d LD_LIBRARY_PATH=$SDK/lib SPIRV_VAL=$SDK/bin/spirv-val DXC=$SDK/bin/dxc VK_ICD_FILENAMES=$ICD/nvidia_icd.json:$ICD/lvp_icd.x86_64.json
```

| What | What came out |
| --- | --- |
| `mosaic_vulkan`: all 9 tests with every card, 12:11 UTC | Pass on the card and on lavapipe (Mesa 23.2.1) |
| `mosaic_spirv`, `modules`, with `spirv-val` and `MOSAIC_SEEDS=10`, 11:48 UTC | All 5 tests pass: the kernels of `cases.mos`, the random ones of ten seeds, and 10 shaders for pictures are right |
| `mosaic_compute`: unit tests, `lists`, `whole`, `painting`, `context`, 12:11 UTC | 22, 10, 2, 1 and 3 pass, on the card and on lavapipe with Vulkan, and on the card with OpenGL |
| `lists`, `where_kernels_run` | Failed in 2 of 4 runs around 10:50 UTC with OpenGL: see *For others*. Passes since |
| `functions`, all functions, 12:12 UTC | 53,077 runs on the card and 52,277 on lavapipe, 282 of them stop, 1,352 with arguments for which nothing is promised, all others as in the interpreter. On lavapipe without `too_many…`, see above. The furthest off on the card, in units in the last place: tangent 4,275, sine 952, cosine 581 (near their zeros), power 114, exponential 18, contrast 4.8 |
| `functions`, random ones, seeds 1 to 10, 11:57 UTC | Pass on the card and on lavapipe, each in a process of its own, with 111,644 runs on each. 6, 8 and 10 ended the compiler of the driver with SIGILL before `mosaic_shader` wrote loops around loops in another way |
| `hlsl`, all functions, 12:12 UTC | 63,600 runs on the card and 62,800 on lavapipe, 10,523 of them stop, all as in the interpreter |
| `hlsl`, random ones, seeds 1 to 10, 11:57 UTC | Pass on the card and on lavapipe, 240,000 runs on each. Before the correction, 7 functions of the seeds 2, 5, 7, 9 and 10 were wrong, and `dxc` had warned about the type in each of them |
| All of these with lavapipe of Mesa 26.2.4 and LLVM 22 (`other.sh`), 12:08 UTC | Pass, also `too_many_rounds` and `too_many_masked`. 53,077 runs of functions and 63,600 with HLSL |
| The same with SwiftShader, which comes with Chrome, 12:09 UTC | `mosaic_vulkan`, the unit tests and `hlsl` pass. It doesn't promise to round to the nearest, so exact kernels with sums stay on the processor, as they should. `functions` and `whole` didn't know that such cards exist, and are corrected |
| `gh workflow run try.yml --ref local/vulkan-try -f crates='mosaic_vulkan mosaic_spirv mosaic_compute' -f system=…`, 12:14 UTC, together with the shared branch | **Linux (x86-64), Windows (x86-64) and macOS (ARM): all tests pass, with SwiftShader from the Chrome that is there**, without the layer. On macOS only the unit tests take Vulkan, the others Metal. One round earlier, without Vulkan, `mosaic_shader`, `mosaic_gpu` and `mosaic_interp` passed on Linux, too, and clippy and `cargo fmt` said nothing. `mosaic_check` fails in `suggest`, `certain` and `golden`, as on the shared branch itself |
| The same with the barriers, 13:27 UTC | Linux and Windows: all pass, with `short_branches_do_the_same` and `where_barriers_are`. clippy and `cargo fmt` say nothing. So they do on macOS |
| `mosaic_shader`: unit tests, `check`, `validate`, `processor`, 11:52 UTC | 7, 8, 4 and 1 pass. `processor` failed first, see `cases.mos` in *For others* |
| `cargo check -p mosaic_vulkan -p mosaic_compute -p mosaic_spirv --all-targets --target x86_64-pc-windows-gnu`, 12:08 UTC | No error and no warning |

## How to go on
**Step 1, kernels**, is there. What is open:
- Nobody has lost a real card. The tests imitate it: `lose`, a submission that is never done, and work that somebody forgets.
- On Windows, kernels have only run with SwiftShader, not with a card. Android, and cards of AMD and Intel: not tried.
- With Vulkan, another thread could prepare kernels, so that nobody waits for the compiler of the driver (`Card::program` would need an answer for "not yet"). Where the processor reads the memory of a card fast, as with those that are part of it, results could do without a copy. Neither is done.

What the next steps can use:
- `Device::open(&card, vk::QUEUE_GRAPHICS_BIT)` is a device for painting, which all windows share. `Shared::queue` gives its queue, also for showing pictures, while nobody else has it. **Hold it while you make a pipeline**, or the card can be lost, see above. So a thread that prepares pipelines for painting stops the pictures as long as the compiler works, unless it has a device of its own.
- Painting has to turn on more than kernels do. `Shared::new` in `shared.rs` makes the device: `dynamicRendering` and `synchronization2` of 1.3 go into its features, and `VK_KHR_swapchain` into its extensions, if `work` is painting. `Instance::get` in `card.rs` makes the instance, once for the whole program: the extensions for surfaces (`VK_KHR_surface`, and one for Wayland, X11 or Windows) have to be asked for there, if the loader lists them. That needs `vkEnumerateInstanceExtensionProperties` in `vk.py`.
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
- `crates/mosaic_compute/src/job.rs` and `costs.rs`: **a kernel that was slow in one place once never goes there again.** With OpenGL, the time of a piece is that of the clock, with the compiler of the driver and every interruption of the thread in it. `where_kernels_run` failed 2 of 4 times for that: in one of them the card seemed to cost 23.9 µs for each item, 20 times what one thread needs, in the other 1.8 µs instead of about 0.0001. From then on 400,000 items took 0.4 to 1.5 s instead of 1 to 11 ms. It also happens to the processor: `speed` once gave `blur` to the card for 100 items, which took 69 times as long, because the first glance at one thread had been interrupted. Perhaps the least of the first two pieces should count, and a place that loses by much should get another try now and then.
- [`architecture.md`](../../design/architecture.md), table of crates: `mosaic_vulkan`, "Vulkan: the loader, cards, memory and submissions", nothing; `mosaic_spirv`, "Shaders and kernels as SPIR-V, for the tools", nothing but `naga`. The first one belongs to the runtime crates below the table. `mosaic_compute` isn't in it yet either.
- `.github/workflows/ci.yml`: `PARTS` doesn't have the two new crates. With the packages `mesa-vulkan-drivers`, `vulkan-validationlayers` and `spirv-tools` of Ubuntu there and in `try.yml` and `whole.yml`, kernels would run on lavapipe, with the layer. The login of this computer may not change workflows, so somebody else has to do it.
- `crates/mosaic_shader/src/lower/expr.rs`: the correction for HLSL above, one line in `shift`, which writes `int(…)` around numbers in all languages. The new case `shifts_of_constants` is in `cases.mos`.
- `crates/mosaic_shader/tests/cases.mos`: `small_near_vectors` and `small_near_mixed` add squares now. The test was wrong for them: it allows 6 units in the last place, but `a + b * t` can be close to 0 while its parts aren't. With every step rounded as well as 32 bits can, it is up to 248 units off, more than 6 for 1 of 1,732 values and more than 16 for 1 of 5,063 (400,000 random arguments). With the old text, `processor` failed with 8 of 30 seeds for `small_near_vectors`, and with none for the new one. One random sequence runs through all functions, so any new case can bring it up.
- `crates/mosaic_shader/tests/common/mod.rs`: `Judge` has a second switch, `near`. With Vulkan, sums and products are those of the processor, but sines and quotients are only as near as WGSL promises. `local/cuda` changes the same struct.
- `mosaic_shader`: quotients could be exact on every card if the remainder were computed in integers and the last digit corrected. Then kernels that divide wouldn't be `nearly`. Not tried.
- `local/cuda` changes `System` and `Shader` in `mosaic_compute/src/lib.rs`, and so does this branch: each adds a case and a field.
