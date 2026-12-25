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
- **The faster place.** The first items show what a kernel costs on the processor. The card gets it when it could have saved as much as finding the card,
  preparing the kernel and a try that fails cost: 42 ms for the first kernel. The try shows what the kernel costs there, with the way of the data in both
  directions, and from then on the faster place is taken. The other one gets another try when it could have saved as much as that costs, and more rarely
  each time. No single measurement counts, because something else may have kept the computer busy at that moment. `memory` gives what was learned as a text,
  and `remember` takes it when the program runs again. It only counts for the same card.
- **Data moves once.** Lists go to the card when a kernel there needs them. Results stay until somebody reads them.
- **The screen goes on.** Work is cut into pieces of about 6 ms, by the time that the card itself says. For a loop of 10,000 rounds, one call of `poll`
  gives a card two pieces of 6.0 ms (`speed poll`). A kernel begins with the smallest piece that there can be (64 items, or 2,048 with WebGL 2), whatever
  `remember` was given, and pieces only grow as long as those before were short. If a number for all items has grown, such as a count of rounds, the
  first pieces have fewer items by as much. If a driver has no clock, there are only the moments at which somebody asked, and pieces take up to 24 ms.
  An item can't be cut, so a piece takes as long as its longest item, or half as long again. And nobody knows before that the next items of a list are
  far more expensive: then up to three pieces are too long.
- **A lost card is no error.** Every list on the card knows how it was made, and is made again: there, if the card comes back, or by the processor.
  After three losses nobody looks for a card any more. `lose` is for trying it.

## Cards

| System | With | Where |
| --- | --- | --- |
| macOS, iOS | Metal | `metal.rs` |
| Linux, Windows, Android | Vulkan from 1.1 on, with the Cargo feature `vulkan`, without a window or a context. A thread opens the card when kernels have run for as long as that takes (0.2 s), and until it is ready they run on the processor. `with_vulkan` chooses among several cards | `vulkan.rs` |
| The same | Compute shaders of OpenGL 4.3 or OpenGL ES 3.1, in a context that the program gives to `with_opengl`: that of `mosaic_gpu` has `make_current` and `find` for it | `opengl.rs` |
| Browsers | WebGPU, or else WebGL 2 by painting into textures, with `web/compute.js` in the page | `web.rs` |

Without any of these everything runs on the processor, with all threads. A driver that computes on the processor, such as llvmpipe, is only used if
`only(Some(Place::Card))` asks for a card, for tests. In browsers `wait` and `read` don't exist, because a card only goes on after the
program has returned: `poll` and `poll_read` do.

## Numbers

`cargo run --release -p mosaic_compute --example speed` runs four kernels on the processor and on the card in turns, compares the results, and says what the
crate chooses. Middle values of ten runs in milliseconds: the processor; the card, with sending the lists and reading the result; the card, if the lists are
there and the result stays. OpenGL, an RTX PRO 6000 Blackwell Max-Q (driver 580.159.04) and a Xeon w5-2465X, 25 December 2026. The program had 12 threads of low
priority and at most a third of the card. Mosaic was at `d80be639`: since then pieces of work on the card are shorter, and jobs with a million items or more
that are sent and read take about two thirds of these times. In one run the card was awake all the time (2,272 MHz, PCIe 5.0). In the other one it slept most of
the time, as cards do that have little to do (675 MHz in the middle, PCIe 1.0):

| Kernel, and the card | 1,000 items | 10,000 items | 100,000 items | 1,000,000 items | 10,000,000 items |
| --- | ---: | ---: | ---: | ---: | ---: |
| One addition, awake | 0.0017, 0.043, 0.018 | 0.011, 0.048, 0.018 | 0.080, 0.10, 0.019 | 1.77, 2.45, 0.028 | 24.0, 59.4, 0.14 |
| One addition, asleep | 0.0014, 0.057, 0.031 | 0.010, 0.085, 0.030 | 0.092, 0.48, 0.028 | 1.18, 3.72, 0.067 | 28.9, 72.1, 0.68 |
| The mean of 9 neighbours, awake | 0.0070, 0.046, 0.019 | 0.066, 0.055, 0.019 | 0.58, 0.18, 0.021 | 3.50, 2.76, 0.034 | 39.3, 58.0, 0.15 |
| The mean of 9 neighbours, asleep | 0.0071, 0.061, 0.026 | 0.066, 0.10, 0.030 | 0.60, 0.70, 0.031 | 3.77, 6.46, 0.043 | 40.7, 88.4, 1.81 |
| A hash with 16 multiplications, awake | 0.0071, 0.042, 0.018 | 0.064, 0.049, 0.018 | 1.40, 0.19, 0.020 | 2.00, 1.50, 0.030 | 35.1, 57.9, 0.14 |
| A hash with 16 multiplications, asleep | 0.0083, 0.062, 0.032 | 0.074, 0.090, 0.033 | 1.30, 0.75, 0.030 | 2.25, 4.60, 0.041 | 34.9, 73.6, 0.68 |
| 1,000 rounds of a loop, awake | 0.17, 0.043, 0.020 | 0.48, 0.082, 0.020 | 3.30, 0.15, 0.026 | 29.5, 1.34, 0.058 | 342, 59.8, 0.43 |
| 1,000 rounds of a loop, asleep | 0.17, 0.19, 0.032 | 0.51, 0.30, 0.031 | 3.18, 0.78, 0.034 | 31.2, 5.22, 0.070 | 342, 70.7, 0.74 |

For so many items the card is faster, if the lists are sent and the result is read:

| Kernel | Awake | Asleep | After 17 ms without work (`speed 17`) |
| --- | --- | --- | --- |
| One addition | never | never | never |
| The mean of 9 neighbours | 10,000 to 5 million | never | hardly ever |
| A hash with 16 multiplications | 10,000 to 5 million | hardly ever | 50,000 to 1 million |
| 1,000 rounds of a loop | from 500 on | from 2,000 on | from 2,000 on |

- **If the lists are only on the card and the result stays, the card is at least as fast for any number of items**, because reading a list takes as long as
  computing there: 20 µs, or 30 if the card sleeps.
- Sending a word takes 0.2 to 0.6 ns, and reading one 0.6. If the card sleeps, that is 1.5 to 3.3 and 1.7. After 17 ms without work, as between two pictures,
  the first answer takes 0.2 to 0.6 ms. Reading 10 million words takes 5.5 ns for each, mostly for memory that is new to the program.
- **What the crate chooses** takes at most 2.2 times as long as the best in all of these runs, if it knows what a kernel costs. A test of `costs.rs` watches that.
  It learns the costs while the kernel runs, and two properties are tested with a made-up card and clock (`tests.rs`): a program never loses more with a card
  than the card could have saved until then, and a pause of the system, at whatever moment, costs at most two tries (24 ms) besides itself. Results never
  depend on the place.
- A kernel has one cost for each item, whatever numbers it gets. If an item takes much longer with some of them, such as a count of rounds, the crate chooses
  as for the cheaper one of the last two lists: then it may keep a list here that would be faster on the card.
- If the lists are here and the processor needs less than 0.2 ms, the crate doesn't ask. With an awake card, sending such a kernel would be up to 3.9 times faster.
- The first run of a kernel on a card takes 2 to 3 ms if the driver has kept it, and 7 to 31 if not (`speed start`), on the thread that asks. Until the card could
  have saved that and what a try costs, the kernel stays on the processor, so one that has little to do in all doesn't get there. Before the first kernel, the
  crate expects 30 ms, and then what the last one took.

## Size

What it adds to a program that uses it, with `opt-level = 3`, thin LTO and `panic = "abort"`, stripped, without the shaders. The program already has
`mosaic_paint`:

| | Without | With | Difference |
| --- | ---: | ---: | ---: |
| macOS arm64 | 510,752 | 583,904 | 73,152 |
| WebAssembly | 244,105 | 288,949 | 44,844, compressed 15,047 |
| Linux x86-64, only the processor | 465,648 | 550,024 | 84,376 |
| Linux x86-64, with the feature `vulkan` | 465,648 | 618,872 | 153,224 |

Pages also need `web/compute.js`: 26,140 bytes, compressed 8,438. A program that doesn't use the crate doesn't have it.

## Tests

`cargo test -p mosaic_compute` runs every function of `mosaic_shader`'s tests and random ones on the card, and compares with the interpreter. It also goes
through long lists, chains of kernels and lost cards, and `context` through contexts of OpenGL that are lost, have no more memory, or belong to several threads.
All work is short, because the card draws the screen too. Tests print which cards they found, and compare nothing where there is none.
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

`MOSAIC_CHROME` is the browser if it isn't where it usually is, and `MOSAIC_SOFTWARE=1` says that it has no graphics card. What a page says when a card is missing,
lost or refuses something, and what WebGL 2 does without memory, needs only Node, so `cargo test` runs it too: `tests/page.mjs` and `tests/memory.mjs` pretend to be such cards.
