# mosaic_shader

Turns functions of Mosaic into shaders, and says which ones can't be. `mosaic_gpu` paints with them, `mosaic_compute` runs them for every item of a list,
and the checker reports what a graphics card can't do. It writes GLSL, WGSL, Metal's language, HLSL and CUDA.

```rust
let problems = check(&program, func);                                 // `gpu.unsupported`, with the place and the calls that lead there
let module = translate(&program, &[func], Language::Wgsl)?;           // functions, for a shader that somebody else writes around them
let pixel = Pixel::new(&program, func, OnStop::Clear)?;               // a whole shader: from a position and a size to a color
let kernel = Kernel::new(&program, func, &[true, false])?;            // a whole program: for every item of the first list
let why = module.stop(number);                                        // what stopped, and where: `6 / a` in line 3
```

Results are those of the interpreter, except for what `src/lib.rs` lists: `float` has 32 bits, and rounding, numbers below 1.2e-38 and whether arithmetic
gives NaN are the card's own. An overflow, a position outside, a division by 0 and `panic` stop, as everywhere. With CUDA, a
kernel whose floating-point numbers are all `float32` gives the same bits as the interpreter, and `Kernel::exact_with_cuda` says which ones these are.

## How it works

`lower` writes one text in a dialect that looks like C, and `dialect.rs` spells it in each language. `library.txt` has the functions that a shader may need,
such as `a + b` that notices an overflow, and only those that it uses become part of it. `cuda.txt` has those that CUDA gets in its own words: they are
faster there, or give the same bits as the processor. Compile what is made for CUDA with `CUDA_OPTIONS`. The text of `translate_pixel` has none of them:
`mosaic_c` makes C of it, for processors.

A graphics card can't stop in the middle. The first stop is noted in `run.stop`, and what is computed afterwards doesn't count.

Loops count their rounds together in `run.rounds`, so that none hangs the screen, and end when there are too many or something has stopped. That costs time, so
it is done as seldom as possible (`repeat` in `lower/stmt.rs`):

- If all loops of a function that is called from outside can't take too many rounds, as far as that is known when translating, nothing is counted.
- Otherwise a loop with at most 1,024 rounds, together with those of the loops in it, only adds them. If they certainly take place, that is one addition for all
  of them, at the start of the function or of the round of a loop around. If a `break` can leave it, each round adds itself. So compilers can still unroll it.
- Every other loop looks in each round whether to go on. So does a function between two short loops if it hasn't looked for more than 1,024 rounds, and at its end if
  nobody comes after it.

A run stops exactly if its rounds are more than the limit, but it can take about 2,000 more until it notices.

## Mistakes of compilers that it works around

Shaders that are written by hand meet these as well. Each has functions in `tests/cases.mos`.

| Compiler | What it does | What one sees | What is written here |
| --- | --- | --- | --- |
| NVIDIA for OpenGL, driver 580.159.04 | Turns `!(a < b)` into `a >= b`, and `if (a < b) { } else { r = 1; }` into `if (a >= b) { r = 1; }` | The wrong branch if one of them is NaN | `mo_less(a, b)`: see `mo_compared` in `library.txt` |
| The same | Computes `!(a != b)` with 16 bits | 1000.1 is equal to 1000.2 | The same |
| Windows' own `D3DCompile` with `-Gis`, run by its software for Direct3D 11 | In some longer functions, a comparison is true with NaN | The wrong value of a `bool` | The same |
| NVIDIA for Vulkan, driver 580.159.04, also behind WebGPU | Turns `1.0 - f32(a < b)` into `f32(a >= b)` | 0 and not 1 if one of them is NaN | The same |
| Mesa 26.2 for OpenGL | Turns `!(a < b)` into `a >= b`, however the negation is written, and `if (a < b) { r = 0; } else { r = 1; }` too | The wrong branch or number if one of them is NaN | The same |
| Mesa 23.2 for OpenGL | Makes the machine's minimum of `if (b < a) { r = b; } else { r = a; }` | `b` and not NaN if `a` is NaN | The same |
| Mesa 23.1.0 to 26.1.4 for OpenGL | After `b = a` with lists, reads `a` in place of `b`, also when `a` has changed since | `for x in xs { xs[1] += x }` sees changed items | Each copy gets something else in an item that nobody reads: see `aparts` in `shape.rs`. Only native programs get this, because a page can't know the version |
| NVIDIA for OpenGL, driver 580.159.04 | Forgets the last change in `xs[p] = 1; t = xs; xs[q] = 2; y = t[r]` if it knows how large `q` and `r` can be | A number that was there before | `mo_index` is a branch, and the change stays |
| `naga`, `tint` and `dxc` 1.10 for Vulkan | Make a comparison of `a != b` that is false for NaN | `x != x` never finds NaN | `!mo_same(a, b)`, and `mo_is_nan` looks at the bits |
| NVIDIA for Vulkan, driver 580.159.04 | Crashes with SIGILL if a loop can end at the last 2 to 4 bits of something that the loop around it counts: `for j in 0..<(i & 3)`, or `if j == (i & 7) { break }` | The process that makes the pipeline ends. In Chrome that is the one for all graphics, so WebGPU is lost | A round of the loop around can go to the last number and skip the rest: `repeat` in `lower/stmt.rs` |
| The same, also behind WebGPU | Mixes up old and new values in short branches where one comes from another that changes too: `if (d) { s = s + z; y = s + 5; }` | `y` is `s + z + z + 5` for one such function in 50, without a message | `mo_keep()` in WGSL, a store that never happens, so that the branch stays one: `branches.rs` |
| The same, also behind WebGPU | Takes products of whole numbers for 0 if both factors are sums with a constant, mostly an even one: `x * x + x` with `x = b * 5 + 65536`. It makes such products itself: `y * c + y * 8` is `y * (c + 8)` for it | The product is missing, without a message. Of 1,200 random functions that multiply variables, 22 are wrong | `^ mo_zero()` on every factor that isn't data as it was read, in WGSL and in GLSL for pictures, which can become SPIR-V. That is always 0, and compilers can't know it: `factors` in `lower/ops.rs` |
| Apple for Metal, macOS 26.3 with an M1, also behind WebGL | Computes with 16 bits if it knows that both numbers have no more, and takes the wrong half | `(x >> 16) % 10` is wrong for most `x`, and `(x >> 16) / 10` can be | `mo_quotient` and `mo_left` in `library.txt` |
| The same | Takes a constant that is almost 2^32 for 2^32 when it divides it | `4294967294 / 3` is one too large | The same |
| Microsoft's `d3dcompiler_47.dll`, also called `fxc` | Can't change an item of an array in a structure if the position is computed, and unrolls every loop that does so | `error X3500: array reference cannot be used as an l-value`, or `X3511` for the loop | Such a variable is an array of one structure: `L0 x[1]; x[0].at[i] = v`. See `changed_at_positions` in `dialect.rs` |
| The same, and `dxc` for HLSL 2016 and 2018 | Keep the variable of a loop until the end of the function | A second loop with the same one gets `warning X3078`, and an error from `dxc` | Another name in `mo_rem_float` |

The optimizer of `fxc` takes `-0.0` for `0.0`, and `asfloat(x)` for 0 if the bits of `x` that it knows mean a number below 1.2e-38. Zeros
then lose their sign, also in `a % b`. Only `/Od` keeps them, which optimizes nothing.

Dividing by 0 is undefined in most of these languages, even where the result doesn't count. Compilers may then do it before the check that guards it, and drop
the check. So nothing is ever divided by 0 here: after a check that fails, the divisor is 1.

## HLSL

The text is for shader model 5.0 and later. These compilers take it, and all of them need `/Gis`:

| | How |
| --- | --- |
| Direct3D 11 and 12, with what every Windows has | `D3DCompile` in `d3dcompiler_47.dll` with `D3DCOMPILE_IEEE_STRICTNESS`, `cs_5_0` |
| Direct3D 12 | `dxc -Gis -denorm preserve -T cs_6_2`. HLSL 2021, which it takes if nothing else is said, 2016, 2018 and 202x give the same results. Shader model 6.0 does if numbers near zero don't matter |
| Vulkan | `dxc -Gis -T cs_6_0 -spirv -fspv-target-env=vulkan1.2`. Registers have to become different bindings: a kernel has `b0`, `u0`, `u1` and `t0`, so `-fvk-u-shift 1 0 -fvk-t-shift 3 0` puts them at 0 to 3. With `vulkan1.1`, `/Gis` ends in an error about `SignedZeroInfNanPreserve` |

**`/Gis` makes all arithmetic `precise`.** Without it a compiler may compute `a * b + c` with one rounding, change the order of a sum, and assume that no
number is NaN. Nothing in the text says `precise`, because the arithmetic of whoever calls these functions would need it as well. What it changes: DXIL loses
the flag `fast`, SPIR-V gets `NoContraction` and `SignedZeroInfNanPreserve`, and `fxc` marks each instruction. Without it, `small_not_contracted` in
`tests/cases.mos` was wrong for 26 of 400 arguments and `near_degrees` for 10, on a card of NVIDIA with Vulkan.

**Comparisons with NaN** should then be as everywhere: false, and `!(a < b)` is true. With `D3DCompile` they aren't always, so they are guarded as in the table above. The exception is `a != b` with `dxc` for Vulkan, see the table above. In DXIL
it is right.

**Numbers below 1.2e-38** count as 0 in Direct3D, before and after each operation and in comparisons: `1e-45 > 0.0` is false. From shader model 6.2 on,
`-denorm preserve` asks a card to keep them. With Vulkan, that option is only for drivers that offer `shaderDenormPreserveFloat32`. Those of NVIDIA and
Mesa's software don't. The first takes these numbers for 0, and so does Mesa 26.2, while older versions keep them: see
[what drivers do](../mosaic_vulkan/README.md#what-drivers-do).

**Cards of NVIDIA with Vulkan** also compute wrong numbers around a short `if`, see above, and this text does nothing against it. Through `dxc`, 13 of 555 random
functions with such branches and `float` were wrong, and 2 of 555 with whole numbers. A `DeviceMemoryBarrier()` in each branch makes all of them right. Products of
two sums can be wrong as well: `((x * x) & 1023) + x` with `x = b * 5 + 8`. Mosaic doesn't take this way, because `mosaic_spirv` makes what it runs with Vulkan. Nobody
has tried yet whether the driver for Direct3D makes the same mistakes.

What Direct3D promises for the rest, by its [specification](https://microsoft.github.io/DirectX-Specs/d3d/archive/D3D11_3_FunctionalSpec.htm), in units in the
last place where nothing else is said:

| | Direct3D |
| --- | --- |
| `+ - *` | The nearest number, as on the processor |
| `a / b` | It may be `a * (1 / b)` with a reciprocal that is off by 1. For `b` above 8.5e37 that may be 0, and NaN if `a` is infinite |
| `sqrt` | 1 |
| `exp2`, `log2` | 2^-21 of the result. From 0.5 to 2, `log2` may be off by 2^-21 |
| `sin`, `cos` | 0.0008 from -100π to 100π, and nothing beyond. That is more than WGSL allows, which is 2^-11 |

`fxc` makes `exp`, `log` and `pow` of `exp2` and `log2`, so `pow` is off by as much as `exp(y * log(x))` is, and it computes `atan` by itself.

## Tests

`cargo test -p mosaic_shader` needs no graphics card, except on a Mac, where it uses Metal and OpenGL. `naga` reads all WGSL and GLSL, and a C++ compiler runs
the texts for HLSL and CUDA on the processor if there is one. Where Linux has a card of NVIDIA, and NVRTC or `nvcc`, `tests/cuda.rs` runs the text for CUDA there,
and otherwise says what is missing. On Windows, `tests/direct3d.rs` compiles the text for HLSL with what Windows has, and runs it with Direct3D 11 on the
card and with WARP, which is software. `cargo test -p mosaic_compute --test hlsl` runs it with Vulkan, if `dxc` is there, which the SDK of Vulkan has, and
makes DXIL of it. WebGL 2 and WebGPU need Chrome:

```sh
cargo test --release -p mosaic_shader --test browser -- --ignored --nocapture
```

Each runs the functions of `tests/cases.mos` and random ones, and compares results and stops with the interpreter. These variables choose what runs:

| Variable | |
| --- | --- |
| `MOSAIC_SEED`, `MOSAIC_SEEDS` | The first seed for random functions, and how many seeds |
| `MOSAIC_SOURCE` | Another file in place of `cases.mos` |
| `MOSAIC_ONLY` | Only functions with this in their name |
| `MOSAIC_CASES` | How many arguments each function gets: 400 |
| `MOSAIC_WRITE` | A folder for the texts |
| `MOSAIC_CHROME`, `MOSAIC_CHROME_ARGS` | The browser, and more arguments for it, such as those that choose a driver |
| `MOSAIC_NVRTC`, `MOSAIC_NVCC`, `MOSAIC_CLANG` | The compilers for CUDA, if they aren't in the usual place. Clang is only used if this says where it is |
| `MOSAIC_CUDA_OPTIONS` | More options for them, such as `-arch=compute_75` |
| `MOSAIC_ALL` | With 1, `float32.sin`, `exp` and `pow` are compared for all numbers with CUDA, and not for every 251st |

How far the functions of a card of NVIDIA are off, and how long they take:

```sh
cargo test -p mosaic_shader --test cuda_functions -- --ignored --nocapture --test-threads 1
```
