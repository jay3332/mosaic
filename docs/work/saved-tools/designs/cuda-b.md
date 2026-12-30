# CUDA for kernels: design B

Read at `76e169b4`. *Measured*: `~/mosaic-work/scratch/cuda-design`, RTX PRO 6000 Blackwell, driver 580.159.04, nvcc 12.8.93, clang 23.1.7, under our limits, beside others' work; kernels by CUDA's events.

## What somebody with CUDA code does

```mosaic
kernel tone_map(pixel: Pixel, exposure: float32) -> Pixel {
  reference { … }              // what it means, and what runs without a card
  impl cuda "tone_map.cu"      // without a file, `impl cuda` is made from the reference
  verify sampled(100000) within 1
}
let shown = await in_background(() => tone_map.over(photo, exposure))
```
```c++
// tone_map.cu stays as it is, with its headers, main() and __global__ kernels. Mosaic calls only this:
__device__ float4 tone_map(float4 pixel, float exposure) { … }
```

Their function computes one item; the rest is Mosaic's. Several passes or cuFFT go through `extern c`, with lists on the processor. *Not now:* `__global__` kernels: block sizes would be part of the language.

## 1 A place beside Metal and OpenGL

`mosaic_compute/src/cuda.rs`, a Cargo feature for programs with `impl cuda`. All their kernels go there, and lists stay there. `impl gpu` alone never opens CUDA: opening takes 0.2 s and 580 MB of the card, and OpenGL is about as fast (0.7 to 1.5 times the time). CUDA adds exact results and people's own code.

```rust
pub struct Shader { /* as today */ pub cuda: Cow<'static, [Version]> }  // the first is made from the reference
pub struct Version { pub ptx: Cow<'static, str>, pub within: u32 }
impl Compute { // on a thread that doesn't paint
    /// CUDA when a kernel is worth a card, else what `self` has. `paints`: the UUID of the card that paints.
    pub fn or_cuda(self, paints: Option<[u8; 16]>) -> Self;
    /// Copies a result into a texture, and gives the texture back.
    pub fn show(&mut self, list: &Data, into: Texture, filled: impl FnOnce(Texture) + 'static);
}
impl Texture { // lent by OpenGL. The thread that paints opens and closes it, another one can fill it
    pub unsafe fn open(name: u32, size: [u32; 2]) -> Option<Self>;       // `None`: through the processor
    pub unsafe fn close(self);
}
trait Card { // one change. `None`: the driver still compiles, so the processor goes on
    fn program(&mut self, shader: &Shader, version: usize) -> Result<Option<Program>, Trouble>; … }
```

- **Driver.** `libcuda.so.1`, or `nvcuda.dll` from the system's folder only. 35 functions by name, as in `opengl.rs:24`; 13 for pictures may be missing.
- **Threads.** One computes and never waits (a start: 2 µs). A second one compiles with the driver's linker (`cuLinkComplete`); the first loads the code between kernels (0.2 ms). *Not* `cuModuleLoadDataEx` with PTX there: all calls of the painting thread wait, 118 ms; with the linker 0.02.
- **Context.** The primary one, no flags, never reset, released after an idle minute. *Not* our own: 580 MB more, and no other library could read our lists. One stream computes, one is for textures.
- **Memory.** `cuMemAllocAsync` and `cuMemFreeAsync` take 0.02 ms beside a kernel; `cuMemFree` waits for its end. After a second without work, `cuStreamSynchronize` gives the rest back to others. 64 MB take 6 ms through pinned memory. *Not* plain (7.5 to 11 ms), *not* managed (30 ms, and nobody sees when).
- **Pictures.** `image.values(f.over(…))` in a work stays on the card; lists that leave the work are brought back, so no turn waits. The thread that paints opens a texture, the other one fills it: 0.07 ms in 4K, 5.6 through the processor. *Not* a copy by the painting thread: beside kernels of 20 ms it arrived after 16 ms, this way after 2. The first takes 10 ms, so open it early. Vulkan lends a buffer (tried).

## 2 Machine code

`mosaic build` makes PTX for each version, and keeps it by a hash of text, options and compiler. The driver compiles it when a kernel is first needed.

| *Measured*, seven kernels | Time | Size | |
|---|---|---|---|
| **`clang`** | 40–90 ms | 2–58 KB | As fast as nvcc's, or up to 1.3 times faster |
| **`nvcc`** | 360–520 ms | 2–74 KB | |
| *Not* `nvcc` for 7 generations | 2.5–4 s | 48–269 KB | New cards need PTX anyway |
| *Not* NVRTC | 31–105 ms | | 110 MB to install, and finds no `cstdio` |
| The driver, from PTX | 12–120 ms | | Under 5 ms the next time, from its own cache |

- Our text takes `clang` first: with chapter 3 it calls nothing of NVIDIA, so our header (60 lines) is enough (tried, 60–185 ms). Files take `nvcc` first, for its headers. *Not* our own writer of PTX: the driver doesn't optimize (text of `clang -O0` runs 8 to 75 times as long).
- **Older cards:** the compiler's lowest target (`sm_52`, `sm_75`), and `.version 6.0` in place of nvcc's 8.7, which asks for a new driver. With this driver, results stayed right.
- **To install:** clang or NVIDIA's toolkit for building, the driver for running. Mosaic ships nothing of NVIDIA. Without a compiler a note says so, and the program uses what else there is.

## 3 The same results

- The branch has `CUDA_OPTIONS` (for clang `-ffp-contract=off`), and exact `sin`, `exp` and `pow` for `float32`. All operations in the PTX then say `.rn`, so the driver can't fuse them. The language has no `fma`. nvcc's defaults make 1 of 152 functions wrong, `-use_fast_math` 6.
- **`float` gets its 64 bits:** functions translated from `std/core/math.mos`, two words in lists (one today), `while` with counted rounds. *Measured:* all 152 functions of `cases.mos` equal the interpreter, stops too, except two with helpers for colors that still have 32 bits; before, 22 were off. 4 million times `sin`, `cos` and `ln` take 2.5 ms, 0.02 with 32 bits, 470 on one core. *Not* 32 bits, unless a file wants them: results would depend on the place.
- Overflow, shifts and an index outside are as in the text today. A stop is the least item by `atomicMin`; the processor computes it again and names the place.

## 4 Files, `requires cuda`, and the choice

`int`, `uint32`, `bool`, `float32`, `float`, `Color` are `int`, `unsigned`, `bool`, `float`, `double`, `unsigned`; a struct is any plain struct of its size; a list for all items is `const T*, int`. A stop is `mosaic_stop()`; `assert` is compiled out, because it ends the context.

- **Fit.** 17 lines of templates after the file compare the types; `static_assert` becomes `kernel.signature`: "parameter 2 doesn't fit `exposure: float32`, which is `float`" (tried).
- **Verified** against the reference on a card. `mosaic.lock` keeps the outcome with a hash of file, reference and options. Without both, the version is left out, and `kernel.unchecked` says so.
- **Language.** `Impl = "impl" name (string | Body)?`; `gpu`, `cuda`, `within n` in chapter 17; `kernel.file`; in between `enum ImplBody { Code(FuncId), FromReference, File { path, text } }`. `requires cuda` in `app`: without a compiler the build fails, without a card a page at the start says so.
- **Choice.** A turn never asks a card. In a work the processor goes on until the code is there; then the versions get pieces of the result in turns. CUDA's events compare versions, because they don't see other programs; the clock compares card and processor, because it does. `remember` keeps both.
- **A check for nothing:** the first piece repeats what the processor computed to measure itself. If an item differs, that version is out on this computer, and `reports` says so.

## 5 Many kernels, and trouble

- **Many in a frame:** each starts when the one before has answered, because that may have stopped: 6 µs.
- **Busy:** beside kernels of 20 ms of another program, 1 ms by the events was 3.3 by the clock. Work moves to the processor. Painting takes 1.5 ms (most 4.4) beside kernels, 0.13 alone. Pieces stay at 6 ms.
- **No memory:** at most half of what is free, then `Refused`, and the processor computes.
- **Lost:** after a wrong pointer CUDA gives the same error until the process ends (`cuda.h`, 700). So it isn't opened again; lists are made anew, as today, with OpenGL or the processor.
- **Two cards:** the one that paints, by its UUID, else the first. *Not* one kernel on both.

## 6 Order

`float` and `while`; `cuda.rs` with the tests of the other cards; PTX in `mosaic build`; files, checker, specification, lock; choice and check; textures, then Vulkan; `requires cuda` and the example.

**Risks.** A wrong pointer in a file ends CUDA for the whole program. Small cards have few units for 64 bits. *Not tried:* other drivers and cards, Windows, two cards, a lost one, full memory.

**For others.** `job.rs:376` trusts the card's own time (Metal, WebGPU), so a busy card looks free.
