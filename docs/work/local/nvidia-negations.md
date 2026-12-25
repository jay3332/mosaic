# Comparisons with NaN, on cards of NVIDIA and in Mesa
Status: ready
Updated: 2026-12-25 13:43 UTC
Paths: `crates/mosaic_shader`

**This branch contains `local/nvidia` up to 74892b6af. Join it after `nvidia`, or with it.**

`!(a < b)` is true if one of both is NaN, and `a >= b` isn't. Two compilers for OpenGL make the second of the first, also where nobody wrote a negation: Mesa 26.2.4 of
`if a < b { 0 } else { 1 }`, and NVIDIA's of `if a < b { } else { … }`, which is wrong on the shared branch today.
Shaders now compare in a way that stays right when it is turned around.

## Done
- **Comparisons of numbers with a point go through the library**: `mo_less`, `mo_most` and `mo_same` in `library.txt`, for the six operators, equality of structures, and constants
  and ranges in `match` and `is`. `min`, `max` and `clamp` are made of them. `not` in `lower/ops.rs` is `!x` again.
- What they do depends on the language, in `mo_compared`:

  | Language | A comparison is | Why |
  | --- | --- | --- |
  | GLSL, NVIDIA's compiler, known by `GL_NV_shader_thread_group` | `uint(a < b) != 0u` | Right in every use that was tried, and free |
  | GLSL, all others, and WebGL 2 | `!isnan(a) && !isnan(b) && a < b` | The standard promises that `isnan` finds NaN where there is one, and little else |
  | WGSL | The same with the bits of `a` and `b` | WGSL has no `isnan` |
  | Metal, HLSL, CUDA | `a < b` | With fast arithmetic off, `/Gis` and `-fmad=false`, their standards promise it |

- `cases.mos` has 22 new functions `chosen_…`, most of them without a negation: choices between 0 and 1 and between `false` and `true`, early returns, `else if`, an `else` with nothing
  before it, loops, ranges, comparisons that are stored, passed on and combined.
- The random functions compare, negate and choose floats in every language now. Before, they had floats only where arithmetic is exact, and then only `<`. One of eight
  arguments with a point is NaN, and one of ten is close to the one before.
- The tests no longer look away where a comparison, `min`, `max` or `clamp` gets NaN, and NaN has to stay NaN in functions that only choose.

## How it was tested
`docs/work/local/negations/negations.c`, wrong of 384 results for each form:

| Form, `X` is `a < b` | NVIDIA 580.159.04 | Mesa 23.2.1 | Mesa 26.2.4 |
| --- | --- | --- | --- |
| `!X` | 60 | 0 | 60 |
| `((uint(X) ^ 1u) != 0u)`, also in a function, and with a number that the compiler doesn't know | 0 | 0 | 0 |
| `X == false`, `X ? 0 : 1` in all its forms, `if`, an early `return`, a loop, `X ^^ true` | 0 | 0 | 60 |
| `precise bool t = !X` | 60 | 0 | 0 |

`nvidia-negations/forms.py` beside this has 41 ways to use a comparison (negated once and twice, in `if`, `else if`, `&&`, `||`, a loop's end, stored, passed on, `mix`, as a number,
with nothing to do if it is true, before loops that a compiler has to jump over), six operators, and 256 rows of numbers with two different NaN. `choices.py` has `min`, `max`,
`clamp`, ranges and NaN that the shader makes itself. With OpenGL ES 3.0 and 3.1 and OpenGL 3.3 and 4.3, in pixels and in kernels:

| How the comparison is written | NVIDIA 580.159.04 | Mesa 23.2.1 | Mesa 26.2.4 |
| --- | --- | --- | --- |
| `a < b` | **wrong** in 13 uses: `!X`, `if (!X)`, `!X \|\| Y`, stored, passed on, a loop's end, `if (X) { } else { … }`; `!(a != b)` has 16 bits | **wrong** in `min`, `max`, `clamp` | **wrong** in 17 uses: `!X`, `X == false`, `X ? 0 : 1`, `else`, early returns, a loop's end, `1.0 - float(X)` |
| `precise bool r = a < b; return r;` in a function | **wrong**, as without | right | right |
| The same, and `return uint(r) != 0u;` | right | not tried | right, but refused in `300 es` |
| `uint(a < b) != 0u` | right | **wrong** in `min`, `max`, `clamp` | **wrong** |
| The bits say that neither is NaN, `&& a < b` | right | right | right |
| `!isnan(a) && !isnan(b) && a < b` | right | right | right |
| **What the library has** | right | right | right |

One thing is still wrong with NVIDIA, however it is compared: `(a - a) / (b - b)` isn't NaN, because the compiler makes 0 of `a - a`. That is arithmetic, see the sentence below.
`isnan` itself is right with all three. Mosaic writes no comparisons of vectors, so there is nothing to cure in them; `not(bvec2(X, Y))` and `mix` with a `bvec2` are among the uses.

| Elsewhere | `a < b` | What the library has |
| --- | --- | --- |
| WebGL 2 in Chrome 159 on the card, over OpenGL | **wrong** as in OpenGL | right |
| WebGL 2 in Chrome 159 on the card, over Vulkan | right | right |
| WGSL on the card, by `tint` in Chrome and by `naga` for Vulkan | **wrong** in `1.0 - f32(a < b)`; `a != b` is false for NaN | right |
| WGSL with lavapipe 23.2.1 and 26.2.4, by `naga` | `a != b` is false for NaN | right |
| HLSL by `dxc` 1.4.370 for Vulkan, on the card, with and without `-Gis` | as WGSL | the same, but without `a != b` |
| HLSL the same way, lavapipe 23.2.1 and 26.2.4 | `a != b` is false for NaN | right |
| Metal and Apple's OpenGL on GitHub's Mac, fast arithmetic off | right in `cases.mos` and the random functions | is `a < b` in Metal |

**The tests with the cure**, `mosaic_compute --test functions`, kernels in OpenGL ES 3.1, and `mosaic_shader --test browser` in Chrome 159 on the card:

| | All of `cases.mos` | Random functions, 60 for each seed (`MOSAIC_SEED`) |
| --- | --- | --- |
| NVIDIA 580.159.04 | right | right in 124 of 124 seeds |
| Mesa 26.2.4 | right | right in 60 of 60 |
| Mesa 23.2.1 | `too_many_rounds` and `too_many_masked` are wrong, without the cure too | right in 12 of 20. Four of the others were looked at: the same functions are wrong however shaders compare, see *For others* |
| WebGL 2 over OpenGL, WebGPU | right | right in 9 of 9 |
| WebGL 2 over Vulkan | right | right in 1 of 1 |
| GitHub's Mac: pixels and kernels in Metal, pixels in Apple's OpenGL | right | right in 1 of 1 |

**Would the tests have found it?** The same tests, with the library written the old ways:

| How shaders compare | NVIDIA: wrong in `cases.mos`, seeds that find it | Mesa 26.2.4 |
| --- | --- | --- |
| `a < b`, and `not` is `!x` | 14 functions, 16 of 24 seeds | 18 functions, 24 of 24 |
| `a < b`, and `not` is `((uint(x) ^ 1u) != 0u)`, as on the shared branch today | 1 function, `chosen_otherwise`, 9 of 24 | 14 functions, 24 of 24 |

The compiler is known by the macro `GL_NV_shader_thread_group` (`nvidia-negations/macros.py` shows which there are). All 4,148 reports with that name on opengl.gpuinfo.org are
from drivers of NVIDIA. `GL_NV_gpu_shader5` would be wrong: an OpenGL over Metal on an Apple M3 Pro has it too. The libraries of Mesa 23.2.1 and 26.2.4, with all their drivers, have
neither name. A card of NVIDIA that lacks the name gets the form with `isnan`, which is right there and only slower.

## Cost
`nvidia-negations/cost.py`, loops that do nothing but compare, on the card, milliseconds, the least of 40, on all 12 threads:

| Loop | `a < b` | Both bits | `isnan` | `uint`, chosen for NVIDIA | `precise` |
| --- | --- | --- | --- | --- | --- |
| `min` and `max` | 0.082 | 0.205 | 0.174 | 0.079 | 0.178 |
| `clamp` | 0.066 | 0.097 | 0.082 | 0.066 | 0.160 |
| Negations | 0.078 | 0.178 | 0.171 | 0.078 | 0.175 |
| `abs` | 0.093 | 0.212 | 0.197 | 0.091 | 0.188 |
| A distance | 0.175 | 0.403 | 0.392 | 0.175 | 0.428 |

So `precise` would have cost as much as looking at the bits. It also reaches back into what was computed before, where it keeps the compiler from joining a multiplication and an
addition: three of the five loops gave other numbers with it.

The example `effect` of `mosaic_gpu` on the card, `--profile quick`, the middle by the card's clock, milliseconds, the whole window and the round glass. A program that
can switch between the forms took all of these; what NVIDIA's compiler gets from it is the text of the library:

| | Shared branch | With the cure | Plain `a < b` and `!x` |
| --- | --- | --- | --- |
| `effect 1`, one after the other | 0.0787, 0.0092 | 0.0786, 0.0095 | 0.0790, 0.0091 |
| `effect 10` | 0.0791, 0.0093 | 0.0793, 0.0092 | not tried |
| `effect 1` while the card was slow | not tried | 0.165, 0.0177 | 0.165, 0.0176 |

So the cure costs nothing that can be seen. For some minutes at a time the card needed almost twice as long for everything, whatever the shaders looked like. I didn't note its clock, so why is
only a guess. A pair with `effect 10` fell into that with one half (0.131 with the cure, 0.0809 without) and says nothing. During the 0.0791 above, tests of mine used the card as well.

In the first of these rows, `isnan` for NVIDIA too took 0.0811 and 0.0093, both bits 0.0798 and 0.0092, `precise` 0.0836 and 0.0094.

Cards of AMD can only be estimated here: the driver of Mesa 23.2.1 also compiles for cards that aren't there, and says how long a program keeps the card (`vulkan.py loops`, `glslang`,
`RADV_FORCE_FAMILY=navi21 vulkan stats`, *Inverse Throughput*, less is better). `uint` and `precise` are as `a < b` there:

| Loop | `navi21`: `a < b`, `isnan`, both bits | `gfx1100` | `vega10` |
| --- | --- | --- | --- |
| `min` and `max` | 212, 276, 372 | 155, 219, 315 | 496, 624, 816 |
| `clamp` | 196, 196, 292 | 139, 139, 235 | 432, 432, 624 |
| Negations | 196, 228, 260 | 147, 179, 211 | 432, 496, 560 |
| `abs` | 244, 244, 308 | 171, 171, 235 | 560, 560, 688 |
| A distance | 484, 548, 708 | 331, 395, 555 | 1072, 1200, 1520 |

The three shaders of `crates/mosaic_gpu/tests/programs.glsl` grew from 16,444 to 17,180 bytes.

## Why not `precise`
Mesa 26.2.4 refuses it in `#version 300 es`, which the renderer asks for first. WebGL 2 and WGSL don't have it. With NVIDIA it is wrong alone, and slow. And it changes results elsewhere.

## The sentence for the specification
In `spec/src/chapters/11-layout.typ`, the choice after `gpu.too_long`, and with the same words in `docs/design/gpu.md` where it says that the last digits can differ:

> On a graphics card, `float` has 32 bits, and the last digits of a result may differ from [types]. Arithmetic that gives NaN, such as `0.0 / 0.0`, may give any number there. What is
> NaN is compared as in [operators], also by `min`, `max`, `clamp`, `match` and `is_nan`, except in a browser whose WebGL or WebGPU has no NaN, which their standards allow.

What the standards say:
- GLSL ES 3.00, 4.5.1: "NaNs are not required to be generated", "However if NaNs are generated, isnan() should return the correct value".
- WGSL: "Implementations may assume that overflow, infinities, and NaNs are not present during shader execution".
- Metal 4.1, 8.1: "NaNs must be supported […] (with fast math disabled)". Mosaic disables it in both places.
- Direct3D 11.3, 3.1.3.1: "The comparisons EQ, GT, GE, LT, and LE, when either or both operands is NaN returns FALSE. The comparison NE, when either or both operands is NaN returns TRUE."

## What nobody has tried
- Other versions of NVIDIA's driver. `uint(a < b) != 0u` rests on what the compiler of 580.159.04 does, and on no standard. `forms.py es 310_es compute` says within seconds whether it
  is right with another one, and so do `chosen_otherwise` and `negated_less` in `cases.mos`. If it isn't, the `#ifdef` in `mo_compared_glsl` goes, and NVIDIA gets `isnan` as well.
- Cards of Intel, real cards of AMD, phones, Windows. HLSL only went through Vulkan.
- What browsers do on Windows and on Macs is only read in their source. ANGLE, which WebGL goes through there, compiles with fast arithmetic unless a shader has `isnan` in it
  (`OutputHLSL.cpp`, `ProgramExecutableMtl.mm`). So looking at the bits would not have been enough there, and `isnan` is. Dawn, which is WebGPU in Chrome, keeps NaN on Direct3D 12 and
  on Macs with a card of Apple.

## Questions
None.

## For others
- **Mesa 23.2.1, which Ubuntu 22.04 has, gets some loops over lists wrong.** The random functions found it, with every way to compare. Three of them, cut
  down, all have a loop over a list that is changed inside of the loop. The smallest that is still wrong:
  ```
  export func small_list(a: int, b: uint8) -> int {
    var xs = [a & 1023, 2, 5]
    for i in 0..<int(b) & 3 { for j in xs { xs[1] += j } }
    return xs[int(b) % 3]
  }
  ```
  For 26 and 1 it gives 61 and not 35: the loop inside goes through a copy of `xs`, and Mesa reads `xs` itself, which has changed. Mesa 26.2.4 and NVIDIA are right. I only saw it with
  its software renderer, and don't know whether its drivers for AMD and Intel do the same. This is a task of its own.
- `too_many_rounds` and `too_many_masked` are wrong with Mesa 23.2.1 too, before and after this change. Both have loops with more rounds than others in `cases.mos`. Not examined.
- The question in `nvidia.md` whether `!plain` and `!glass` in `mosaic_3d/src/gpu/shade.glsl` are turned around: no. Both are bits of a whole number.
- `crates/mosaic_gpu/tests/programs.glsl` is made from this library and has to be written again whenever it changes: `MOSAIC_BLESS=1 cargo test -p mosaic_gpu --test programs browsers`.
- `local/vulkan` and `local/cuda` change `crates/mosaic_shader` too, and will get conflicts with this: in `lower/expr.rs`, `library.rs`, `cases.mos` and `tests/common/mod.rs`.
