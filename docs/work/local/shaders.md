# From functions to shaders
Status: ready
Updated: 2026-12-24 20:59 UTC
Paths: as on the board: the new crate `crates/mosaic_shader`, and `Cargo.lock` as a consequence

## Done

- `check(program, func)` gives an error `gpu.unsupported` for every construct that can't run on a graphics card, with the reason, the place and the calls that lead there. It is the translation without its text, so the two can't disagree.
- `translate(program, funcs, language)` writes functions as GLSL (ES 3.00 and 3.30 from one text), WGSL, Metal, HLSL or CUDA. It takes integers of up to 32 bits, `bool`, `float` and `float32`, dimensions, `Color`, structs, tuples, enums whose cases hold nothing, lists whose count is known, `for`, `match`, methods that change their value, and the reference of a kernel. Theme tokens and the parameters of a component become inputs.
- Integers are exact, and overflow, division by zero, shifts, positions and `panic` stop where the language says so. A graphics card can't stop, so the first stop is noted in `run.stop`, and `Module::stop` gives the reason, the place and the message. What is computed afterwards doesn't count.
- The loops of one run have at most 65,536 rounds together. After that it stops with `gpu.too_long`, because a shader that doesn't end freezes the screen.
- `Pixel::new` makes a whole shader for `mosaic_gpu::device::Shader` of a function `(at: Point, size: Size) -> Color`, and `Pixel::numbers` packs its numbers. This is for GLSL and Metal; the other languages have functions only, since no device takes them yet.

What isn't as in the interpreter, also said in the documentation of the crate:

- `float` has 32 bits, so something in between can overflow or become 0 earlier. Numbers below about 1.2e-38 can be taken for 0.
- GLSL and WGSL let the compiler round `a * b + c` once and divide by multiplying, and can't forbid it. So `float32` is the same as on the processor with Metal and CUDA (compiled with `-fmad=false`), but only nearly with GLSL and WGSL.
- GLSL, WGSL and HLSL let the compiler assume that nothing is NaN. `is_nan()` is right, other comparisons with NaN can give anything.
- `sin`, `pow` and the like are the graphics card's. Channels of mixed colors can be off by one.

## How it was tested

On a Mac with an M1 Max, macOS 26.3, on 2026-12-24. The reference is always the interpreter: result, reason of a stop and its place. There are about 140 functions with random arguments and edge cases (limits of each type, NaN, infinities, -0.0, remainders of negative numbers, shifts by too much), and random functions of 60 per seed.

| Language | What was done |
|---|---|
| Metal | Ran on the graphics card, as compute and as a pixel shader with the text that `mosaic_gpu` puts before it |
| GLSL ES 3.00 | Ran on the graphics card with WebGL 2 in Chrome without a window, also as a pixel shader |
| GLSL 3.30 | Ran on the graphics card with the OpenGL of macOS, also as a pixel shader |
| WGSL | Ran on the graphics card with WebGPU in Chrome |
| HLSL | Never ran as HLSL. The text ran on the processor as C++ with a few names defined, with the sanitizer for undefined behavior. By hand, clang 23 compiled it to LLVM IR for DXIL and SPIR-V. No `dxc` or `fxc`, no Direct3D |
| CUDA | Never ran on a card. The text ran on the processor in the same way. By hand, clang 23 compiled it to PTX. No `nvcc` |

```sh
cargo test -p mosaic_shader                                                  # 22 tests pass, 2 are ignored
cargo test -p mosaic_shader --test browser -- --ignored --nocapture          # needs Chrome; both pass
MOSAIC_SEEDS=25 MOSAIC_SEED=100 cargo test -p mosaic_shader --test metal     # more random functions
cargo fmt -p mosaic_shader --check
cargo clippy -p mosaic_shader --all-targets --no-deps -- -D warnings
```

All integers, stops, places, lists and structs are the same in every language. With Metal, other functions are at most about 4 units in the last place off. `naga` also reads all WGSL and GLSL, on every system, but knows no GLSL older than 4.40.

The random functions found mistakes of this translation that are fixed (a check for 0 that compilers dropped, constants that WGSL refuses), and three of Apple's compiler for Metal, which the translation now avoids. They are also there for shaders written by hand:

- `(x >> 16) % 10` with a `uint x` is wrong for most `x`, for every constant tried that isn't a power of two.
- `(x >> 16) / 10` can take the lower half of `x` if the same shader divides that too.
- A constant from 0xffffff80 on, divided by a variable, can give one too much: `0xfffffffe / 3`.

Not tested: other graphics cards and drivers (all of the above is one M1 Max), Windows, Linux, phones, Safari, Firefox, speed, and drawing through `mosaic_gpu` itself.

## Questions

1. What does a pixel show whose function stopped? Meanwhile it is magenta, so that nobody takes it for a picture.
2. Are 65,536 rounds right as the limit, and `gpu.too_long` as its name? Meanwhile both are so.

## For others

- `architecture.md`, table of crates: `mosaic_shader` | Functions as GLSL, WGSL, Metal, HLSL and CUDA, and what can't be | base, ir
- CI: `-p mosaic_shader` in `PARTS`. The tests for Metal and OpenGL only exist on macOS, and say so and pass if there is no graphics card. The one for HLSL and CUDA needs a C++ compiler with `-fsanitize=undefined`, and passes without a compiler.
- `Cargo.lock` gets 20 packages for `naga`, which only tests use.
- `gpu.md`, chapter 2: say that enums whose cases hold nothing are allowed (`min`, `max` and `clamp` need `Order`), that `while` and recursion aren't, and that `float32` is only nearly equal to the processor with GLSL and WGSL. It promises that it is equal.
- The specification, appendix E: `gpu.unsupported` and `gpu.too_long`.
- `mosaic_check`: it makes no `kernel` and no `draw` with `pixel` yet, so the tests build the kernel by hand and use a method of a component. `effect` with `behind: Layer` is refused.
- `mosaic_check`: `float(3 << x)` with an `int` x is an error, "`<<` doesn't work between a `float` and an `int`". The expected type reaches the 3.
- Whoever translates: programs should be optimized with the level for development at most, because `float.sin` and others are recognized by name.
