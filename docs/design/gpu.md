# GPU: drawing, shaders, 3D and compute

Requested by Jay on 2026-12-24. Decision: yes to all four parts below, with one rule.

**The rule: everything that runs on a GPU has a plain definition that runs without one.** The definition is what tests, proofs and
machines without a suitable GPU use. Target-specific versions (Vulkan, Metal, CUDA) are additions that must match it. This is rule 2 of the language, and it is
what lets a program tuned for CUDA still run on a phone.

| Part | Why it is worth having |
|---|---|
| Drawing the interface on the GPU | Smooth scrolling and animation at 4K and 120 Hz. Blur and large shadows become cheap |
| Shaders | Expressive interfaces without a second language, with types, tests and previews |
| 3D | Product viewers, data, maps, games-like interfaces, in the same tree, state and events as everything else |
| Compute | Images, video, audio, particles, simulation and local models without leaving the language |

Not a goal: replacing CUDA, PyTorch or a game engine. Those are reached with `extern` and `platform`.

## 1 Drawing the interface

`mosaic_gpu` implements the `Painter` trait: rounded rectangles, shadows, gradients and glyphs as instanced quads evaluated by distance functions, paths by coverage masks,
layers and blur as passes. One set of shaders is written in Mosaic's shader form and translated to WGSL, GLSL ES 3, SPIR-V, MSL and HLSL. The renderer is chosen at startup: GPU when it is
present and not a software emulation, otherwise the CPU renderer. `renderer = .cpu` or `.gpu` in `app` forces it; size-focused builds can leave the GPU renderer out.

## 2 Shaders

A `draw` with a `pixel` function instead of `paint` is a shader. It is an ordinary pure function from a position to a color.

```mosaic
draw Aurora(time: Duration, low: Color, high: Color) {
  func pixel(at: Point, size: Size) -> Color {
    let x = at.x / size.width
    let y = at.y / size.height
    let wave = (x * 6.0 + time / 1s).sin() * 0.1
    return low.mix(high, 100% * (y + wave).clamp(0.0, 1.0))
  }
}
```

- Used like any view: `Aurora(time: elapsed, low: color.accent, high: color.surface, height: 200px)`. Parameters become uniforms.
- An `effect` form receives what is underneath: `func pixel(at: Point, size: Size, behind: Layer) -> Color`, with `behind.at(p)`.
- Allowed in shader code: numbers, `bool`, `Color`, enums whose cases hold nothing, structs and tuples of these, lists whose count is known, `for`, and pure functions made of the same. Not `while` and
  not recursion. Anything else is the error `gpu.unsupported`, naming the construct and the calls that lead to it.
- It reads up to 4 pictures, which are parameters of the type `image`: `picture.at(x, y)` and, for one number per pixel from `image.values(numbers, width: …)`, `picture.value(x, y)`. The four
  nearest pixels are mixed in the shader itself, so that all cards and the processor give the same. A picture that isn't loaded yet is clear.
- Integers are exact, and stop where they do on the processor. `float` is computed in 32 bits there. `float32` makes that explicit, and is equal on the processor with Metal and CUDA. GLSL and WGSL let the
  compiler round `a * b + c` once and divide by multiplying, so the last digits can differ there. `sin`, `pow` and the like are the graphics card's.
- A card can't stop, so a run notes its first stop, and what comes after doesn't count. While developing, such a pixel is magenta, and the problem is shown with its place. In a finished program it is clear.
- The loops of one pixel have at most 65,536 rounds together, those of one item of a kernel 16,777,216. More stops with `gpu.too_long`, because a shader that doesn't end freezes the screen.
- Without a GPU the same function runs on the CPU: in parallel bands once it is compiled, and on one thread while it is interpreted. Compiled for a system, it is the text of the shader in C: with 32 bits, the same stops, and the same limit for loops. It only gets the numbers
  that a card gets, so it can run after the drawing was painted and on any thread. The interpreter and JavaScript compute with 64 bits and don't count the rounds.
- An effect sees what is in the same group: what is behind it since the nearest view around it that has `opacity`, `blur` or `blend`. Terminals leave effects out.
- In browsers all shaders share one WebGL 2 context, because a page can only have about 16. Where there is none, the function runs as JavaScript for each pixel, with the same colors. No browser tells a page what is behind an element, so for an effect
  the runtime paints that once more into a canvas, from what the page says about itself, whenever something there may have changed. This leaves out what is typed into a field, lines under texts, the … of a text that is cut off, what is selected, and pictures from other servers. A
  picture from another server can only be read by `pixel` if that server allows it (CORS), and is clear otherwise.

## 3 3D

`Scene3D` is a view. Its children are 3D objects, which take part in state, `for`, `if`, animation, events and accessibility like other views.

```mosaic
component ProductViewer {
  property product: Product
  state turn = 0deg

  Scene3D(label: product.name, height: 360px, on drag(d) => turn += 0.5deg * (d.delta.x / 1px)) {
    Camera(position: .at(0.0, 1.2, 3.0), look_at: .zero, field_of_view: 40deg)
    Light(.sun(direction: .at(-1.0, -2.0, -1.0)), strength: 3.0)
    Environment(.studio)
    Model(asset("chair.glb"), turn: .y(turn))
    Mesh(.plane(width: 4.0, depth: 4.0), material: Material(color: color.surface_sunken, roughness: 0.9))
  }
}
```

- Objects: `Mesh`, `Model` (glTF 2.0), `Light`, `Camera`, `Environment`, `Group`, `Particles`. Materials are physically based, or a shader.
- Meshes accept `on click`, `on hover` and `on drag`; the hit position is part of the event.
- A CPU rasterizer renders the same scene for tests, previews, terminals and machines without a GPU, at lower quality settings.

## 4 Compute

Kernels gain a data-parallel form and GPU versions.

```mosaic
kernel tone_map(pixel: Pixel, exposure: float32) -> Pixel {
  reference {
    let c = pixel.rgb * exposure
    return Pixel(c / (c + 1.0), pixel.a)
  }
  impl gpu
  impl cuda "tone_map.cu"
  impl metal { … }
  verify sampled(100000) within 1
  keep if self.speedup >= 1.5x
}
```

- `await tone_map.over(pixels, exposure: 1.2)` runs it for every item. The runtime picks the CPU version, the portable GPU version or a vendor version by data size and hardware, and data stays on the GPU between kernels.
- A list that is one value for all items is a buffer: `blurred.over(places, field)` lets each item read `field[at - 1]`. An index outside of it stops the program for the first such item, as everywhere. The card reads 0 there and notes the stop. WebGL 2 has no such buffers, so the processor computes these.
- `impl gpu` without a body is generated from the reference and works on every GPU (WebGPU, Vulkan, Metal, Direct3D 12). With a body it is hand-written portable compute code with workgroups and shared memory.
- `impl cuda`, `impl metal`, `impl vulkan`, `impl d3d12` are for one kind of GPU, written in Mosaic with that platform's operations or given as a source file. They are chosen only where they exist, match and win.
- `requires cuda` on an `app` makes a target explicit for software that has no use without it. It is reported at startup in words, never as a crash.
- Floating-point versions are compared `within` a stated number of units in the last place, because GPUs round differently. Such kernels are reported as tested, not proved.

## Order of work

1. `Painter` GPU implementation with GL ES 3 / WebGL 2, then Vulkan, Metal and Direct3D.
2. Shader subset checker, and translation to GLSL and WGSL, with CPU execution by the interpreter and the C backend.
3. `Scene3D` on the same device layer, with the CPU rasterizer.
4. Data-parallel kernels, `impl gpu`, then vendor versions.
