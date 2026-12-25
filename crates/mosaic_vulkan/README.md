# mosaic_vulkan

What painting and kernels need of Vulkan in common: the library, the cards, a device with memory and submissions, and errors. It has no dependencies but
`libc`, and doesn't know what it is used for. [Chapter 5 of `gpu.md`](../../docs/design/gpu.md#5-vulkan) says why it is made like this.

- **Nothing is loaded before it is needed.** `Card::all` opens the library of the system and its drivers, which takes a tenth of a second. Programs start
  where there is none, too. What was loaded stays until the program ends.
- **A device has one queue**, in which everything starts in order. `commands` gives what is being collected, `submit` starts it and returns a number, and
  `is_done` and `wait` ask for that.
- **All devices for a card share what is open.** Painting and kernels have a device each, with a queue of another kind if the card has one that only
  computes. For the driver they are one program: opening the card takes a tenth of a second, but only once, and what kernels have made can be painted.
  When a card goes from one open device of Vulkan to another, that takes 75 µs each time with the driver of NVIDIA. Between two kinds of queues it takes
  nothing that can be measured, but 170 µs between two queues of the kind that paints, so there is only one of each.
- **Memory comes in pieces of 4 to 64 MB**, which buffers share. `free` gives a buffer back when the card is done with everything that was collected until
  then, so nobody has to count that.
- **A card is lost** if the driver says so, or if the oldest submission takes ten seconds. From then on everything returns `Error::Lost` at once, for
  everybody who shares it, and what the devices have stays until the program ends, because nobody knows what the card still uses. `Device::open` opens
  the card again.

## Names

`src/vk/names.rs` has the functions, structures and numbers that are used, with the names of the C headers. `tools/vk.py` writes it from the registry of
Vulkan. To use more, add names there, and run it with the `vk.xml` of an SDK:

```sh
python3 -I tools/vk.py <SDK>/share/vulkan/registry/vk.xml
```

## Tests

`cargo test -p mosaic_vulkan` runs with every card that the system has, also with those that the processor imitates. `VK_DRIVER_FILES=<a file>` chooses one
driver, and older loaders want `VK_ICD_FILENAMES`.

With the feature `check`, which only tests turn on, the validation layer looks at every call, and also at what has to wait for what. A device that goes
away ends the test if the layer has said something. The layer is part of the SDK. If the system doesn't have it, tests say so, and this is how they find it:

```sh
VK_LAYER_PATH=<SDK>/share/vulkan/explicit_layer.d LD_LIBRARY_PATH=<SDK>/lib cargo test -p mosaic_vulkan
```

`tests/mistake.rs` makes two mistakes on purpose, and looks whether they are found.
