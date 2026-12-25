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
| NVIDIA for Vulkan, driver 580.159.04, also behind WebGPU | Turns `1.0 - f32(a < b)` into `f32(a >= b)` | 0 and not 1 if one of them is NaN | The same |
| Mesa 26.2 for OpenGL | Turns `!(a < b)` into `a >= b`, however the negation is written, and `if (a < b) { r = 0; } else { r = 1; }` too | The wrong branch or number if one of them is NaN | The same |
| Mesa 23.2 for OpenGL | Makes the machine's minimum of `if (b < a) { r = b; } else { r = a; }` | `b` and not NaN if `a` is NaN | The same |
| Mesa 23.1.0 to 26.1.4 for OpenGL | After `b = a` with lists, reads `a` in place of `b`, also when `a` has changed since | `for x in xs { xs[1] += x }` sees changed items | Each copy gets something else in an item that nobody reads: see `aparts` in `shape.rs`. Only native programs get this, because a page can't know the version |
| NVIDIA for OpenGL, driver 580.159.04 | Forgets the last change in `xs[p] = 1; t = xs; xs[q] = 2; y = t[r]` if it knows how large `q` and `r` can be | A number that was there before | `mo_index` is a branch, and the change stays |
| `naga` and `tint` for Vulkan | Make a comparison of `a != b` that is false for NaN | `x != x` never finds NaN | `!mo_same(a, b)`, and `mo_is_nan` looks at the bits |
| NVIDIA for Vulkan, driver 580.159.04 | Crashes with SIGILL if a loop can end at the last 2 to 4 bits of something that the loop around it counts: `for j in 0..<(i & 3)`, or `if j == (i & 7) { break }` | The process that makes the pipeline ends. In Chrome that is the one for all graphics, so WebGPU is lost | A round of the loop around can go to the last number and skip the rest: `repeat` in `lower/stmt.rs` |
| The same, also behind WebGPU | Mixes up old and new values in short branches where one comes from another that changes too: `if (d) { s = s + z; y = s + 5; }` | `y` is `s + z + z + 5` for one such function in 50, without a message | `mo_keep()` in WGSL, a store that never happens, so that the branch stays one: `branches.rs` |
| The same, also behind WebGPU | Takes products of whole numbers for 0 if both factors are sums with a constant, mostly an even one: `x * x + x` with `x = b * 5 + 65536`. It makes such products itself: `y * c + y * 8` is `y * (c + 8)` for it | The product is missing, without a message. Of 1,200 random functions that multiply variables, 22 are wrong | `^ mo_zero()` in WGSL on every factor that isn't data as it was read. That is always 0, and compilers can't know it: `factors` in `lower/ops.rs` |
| Apple for Metal, macOS 26.3 with an M1, also behind WebGL | Computes with 16 bits if it knows that both numbers have no more, and takes the wrong half | `(x >> 16) % 10` is wrong for most `x`, and `(x >> 16) / 10` can be | `mo_quotient` and `mo_left` in `library.txt` |
| The same | Takes a constant that is almost 2^32 for 2^32 when it divides it | `4294967294 / 3` is one too large | The same |

Dividing by 0 is undefined in most of these languages, even where the result doesn't count. Compilers may then do it before the check that guards it, and drop
the check. So nothing is ever divided by 0 here: after a check that fails, the divisor is 1.

## Tests

`cargo test -p mosaic_shader` needs no graphics card, except on a Mac, where it uses Metal and OpenGL. `naga` reads all WGSL and GLSL, and a C++ compiler runs
the texts for HLSL and CUDA on the processor if there is one. Where Linux has a card of NVIDIA, and NVRTC or `nvcc`, `tests/cuda.rs` runs the text for CUDA there,
and otherwise says what is missing. `cargo test -p mosaic_compute --test hlsl` runs the text for HLSL on graphics cards, if `dxc` is there, which the SDK of
Vulkan has. WebGL 2 and WebGPU need Chrome:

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
