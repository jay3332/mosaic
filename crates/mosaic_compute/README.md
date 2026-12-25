# mosaic_compute

Runs a function for every item of lists: `kernel.over(list)`, on a graphics card where that is faster, and otherwise on the processor. It is part of
programs, and knows nothing of the compiler. `mosaic_shader::Kernel` writes the shaders.

```rust
let kernel = Kernel::new(shader, |items, columns, out| { /* the same on the processor, which says what is right */ });
let mut compute = Compute::new();
let numbers = compute.list(1, vec![1, 2, 3]);               // values of one word each
let job = compute.over(&kernel, vec![Arg::Each(numbers)])?;  // Err: `kernel.counts`
let result = compute.wait(job)?;                             // or `poll`, a few milliseconds at a time. Err: the first item that stops, and why
let other = compute.over(&second, vec![Arg::Each(result)])?; // the result has stayed on the card
```

## What it promises

- **The result is that of the processor, or there is an error.** Kernels of integers give the same words on a card. If items stop there, the first one
  is computed again by the processor, which says why. Numbers with a point have 32 bits on a card and may round in another way, so kernels with them
  only go there after `Kernel::nearly`.
- **The faster place.** The first items show what a kernel costs on the processor. If a card could be worth it, more of them show what it costs there,
  with the way of the data in both directions. `memory` gives what was learned as a text, and `remember` takes it when the program runs again. It only
  counts for the same card.
- **Data moves once.** Lists go to the card when a kernel there needs them. Results stay until somebody reads them.
- **The screen goes on.** Work is cut into pieces of about 6 ms. An item that takes longer than that can't be cut.
- **A lost card is no error.** Every list on the card knows how it was made, and is made again: there, if the card comes back, or by the processor.
  After three losses nobody looks for a card any more. `lose` is for trying it.

## Cards

| System | With | Where |
| --- | --- | --- |
| macOS, iOS | Metal | `metal.rs` |
| Linux, Windows, Android | Vulkan from 1.1 on, with the Cargo feature `vulkan`, without a window or a context. A thread opens the card when kernels have run for as long as that takes (0.17 s), and until it is ready they run on the processor. `with_vulkan` chooses among several cards | `vulkan.rs` |
| The same | Compute shaders of OpenGL 4.3 or OpenGL ES 3.1, in a context that the program gives to `with_opengl`: that of `mosaic_gpu` has `make_current` and `find` for it | `opengl.rs` |
| Browsers | WebGPU, or else WebGL 2 by painting into textures, with `web/compute.js` in the page | `web.rs` |

Without any of these everything runs on the processor, with all threads. In browsers `wait` and `read` don't exist, because a card only goes on after the
program has returned: `poll` and `poll_read` do.

## Size

What it adds to a program that uses it, with `opt-level = 3`, thin LTO and `panic = "abort"`, stripped, without the shaders. The program already has
`mosaic_paint`:

| | Without | With | Difference |
| --- | ---: | ---: | ---: |
| macOS arm64 | 510,752 | 583,904 | 73,152 |
| WebAssembly | 244,105 | 288,949 | 44,844, compressed 15,047 |

Pages also need `web/compute.js`: 22,308 bytes, compressed 7,128. A program that doesn't use the crate doesn't have it.

## Tests

`cargo test -p mosaic_compute` runs every function of `mosaic_shader`'s tests and random ones on the card, and compares with the interpreter. It also goes
through long lists, chains of kernels and lost cards. All work is short, because the card draws the screen too. Tests print which cards they found, and compare nothing where there is none.
They try every way that the system has: Metal, or Vulkan on a card, Vulkan on the processor (Mesa's lavapipe) and OpenGL. The validation layer of Vulkan
looks at everything if it is installed: see [`mosaic_vulkan`](../mosaic_vulkan/README.md#tests).

- `MOSAIC_SEED` and `MOSAIC_SEEDS` choose other random functions.
- `MOSAIC_ANGLE` is a folder with ANGLE's `libEGL` and `libGLESv2`, for testing OpenGL ES where the system has none. With SwiftShader next to them, no
  graphics card is needed, also on macOS.

In a browser, with WebGPU and with WebGL 2:

```sh
rustup target add wasm32-unknown-unknown
cargo test --release -p mosaic_compute --test browser -- --ignored --nocapture --test-threads 1
```

`MOSAIC_CHROME` is the browser if it isn't where it usually is, and `MOSAIC_SOFTWARE=1` says that it has no graphics card.
