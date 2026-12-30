# mosaic_vulkan

What painting and kernels need of Vulkan in common: the library, the cards, a device with memory and submissions, and errors. It has no dependencies but
`libc`, and doesn't know what it is used for. [Chapter 5 of `gpu.md`](../../docs/design/gpu.md#5-vulkan) says why it is made like this.

- **Nothing is loaded before it is needed.** `Card::all` opens the library of the system and its drivers, which takes a tenth of a second. Programs start
  where there is none, too. What was loaded stays until the program ends.
- **A device has one queue**, in which everything starts in order. `commands` gives what is being collected, `submit` starts it and returns a number, and
  `is_done` and `wait` ask for that. Whoever makes a pipeline takes `queue` as long as that lasts: if another thread submits something to the same device
  meanwhile, the card can be lost with the driver of NVIDIA.
- **Everybody who does the same with a card shares what is open**: all kernels of a program, and everything that it paints. Opening a card takes a tenth of
  a second, and going from one that is open to another takes the card 85 µs each time (measured with NVIDIA). Painting and kernels don't share, so a
  kernel that hangs leaves the windows alone, and pictures don't wait for kernels where a card has only one queue.
- **Memory comes in pieces of 1 to 64 MB**, which buffers share. `free` gives a buffer back when the card is done with everything that was collected until
  then, so nobody has to count that. If the processor reaches all memory of the card, as with a resizable BAR, it writes there directly.
- **A card is lost** if the driver says so, or if somebody waits ten seconds for the oldest submission. From then on everything returns `Error::Lost`
  at once, for everybody who shares it, and what the devices have stays until the program ends, because nobody knows what the card still uses.
  `Device::open` opens the card again.

## Names

`src/vk/names.rs` has the functions, structures and numbers that are used, with the names of the C headers. `tools/vk.py` writes it from the registry of
Vulkan. To use more, add names there, and run it with the `vk.xml` of an SDK:

```sh
python3 -I tools/vk.py <SDK>/share/vulkan/registry/vk.xml
```

## What drivers do

Numbers with a point are where drivers differ. `Card::floats` has what a driver says about itself, and this is what each of them does:

| | NVIDIA 580.159.04 | Mesa's software, 24.0 | Mesa's software, 25.2 | Mesa's software, 26.2 | SwiftShader of Chrome 159 |
| --- | --- | --- | --- | --- | --- |
| Rounding to even, if a shader asks for it (`shaderRoundingModeRTEFloat32`) | Yes, but a division or a tangent in the same shader ends the process with SIGILL | Yes | Yes | Yes | Doesn't offer it |
| Keeping NaN, infinities and the sign of zero (`shaderSignedZeroInfNanPreserveFloat32`) | Yes | Offers it, but `-0.0 + 0.0` is -0.0 | The same | Yes | Yes |
| Numbers below 2^-126. Nobody here offers to keep them (`shaderDenormPreserveFloat32`) | They count as 0 | Keeps them | Keeps them | They count as 0, whatever the shader asks for | They count as 0 |
| Loops | Go to their end. `for j in 0..<(i & 3)` in a loop over `i` ends the process with SIGILL | End after 65,535 rounds of eight items together, without a word | Go to their end | Go to their end | Go to their end |
| Short branches and products of sums | [Wrong without help](../mosaic_shader/README.md#mistakes-of-compilers-that-it-works-around) | Right | Right | Right | Right |

So a kernel with exact sums or products only runs with a driver that offers to round to even, and the processor computes it otherwise. Numbers below 2^-126
can always become 0 on a card. Mesa's software and SwiftShader compute with the processor, and only tests take them.

## Tests

`cargo test -p mosaic_vulkan` runs with every card that the system has, also with those that the processor imitates. `VK_DRIVER_FILES=<a file>` chooses one
driver, and older loaders want `VK_ICD_FILENAMES`. If the system has no driver at all, tests take the one that comes with Chrome, SwiftShader, which computes
with the processor. So they do something on computers without a card too, on Linux, Windows and macOS, but there without the layer.

With the feature `check`, which only tests turn on, the validation layer looks at every call, and also at what has to wait for what. A device that goes
away ends the test if the layer has said something. The layer is part of the SDK. If the system doesn't have it, tests say so, and this is how they find it:

```sh
VK_LAYER_PATH=<SDK>/share/vulkan/explicit_layer.d LD_LIBRARY_PATH=<SDK>/lib cargo test -p mosaic_vulkan
```

`tests/mistake.rs` makes two mistakes on purpose, and looks whether they are found.
