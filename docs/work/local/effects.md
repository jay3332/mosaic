# Effects: `pixel` in the program, the scene, the interpreter and both painters
Status: working
Updated: 2026-12-25 08:00 UTC
Paths: `mosaic_ir` (views), `mosaic_check/src/shaders.rs` and its cases, `mosaic_scene` (painting), `mosaic_interp` (pixels, frames, drawing), `mosaic_paint`, `mosaic_gpu`, chapter 11, `gpu.md`, `examples/glass.mos`

## Done
- **The program**: `Component::pixel` beside `CompKind::Draw`, with the function and whether it sees what is behind. `mono` and `opt` keep it, the validator knows its type, and the printer shows it.
- **Helpers**: functions of modules, types and drawings may take a parameter `behind: Layer`. Nothing else may have or keep it.
- **The scene**: `Canvas::pixels` paints with a function. An effect gets what is behind it from the painter, at the scale of the display, and is painted again when something behind it changes. Terminals leave effects out.
- **The interpreter**: `mosaic_shader::Pixel` makes the shader, and `Options.shaders` says what runs it (`mosaic_gpu::SHADERS`). Without a card, the same function is asked for each pixel. `layer.at` works. A pixel that stops is magenta, and `Runtime::warnings` tells the problem with its place, once. For stops on a card, give `Renderer::stops()` to `Runtime::shader_stopped`.
- **Mathematics**: for pixels, `sin`, `pow` and the like run as `mosaic_ir::math`, which gives the same bits as `math.mos`: `sin` takes 0.15 µs instead of 1.6. Everything else still runs the library.
- **The specification**: chapter 11 has `pixel`, effects, `gpu.unsupported`, what is behind and the groups, and the sentence about views that fill a line. `language.md` and `gpu.md` follow.
- **The example**: `examples/glass.mos`, a radio in the evening. A round glass bends the picture behind it, and is moved by dragging or with the arrow keys. The controls stand on glass as well.

## Time for a frame
`cargo run --release -p mosaic_gpu --example effect`: the example at 1920×1080, on an Apple M1 Max.

| | least | middle |
|---|---|---|
| Card, everything | 3.3 ms | 4.5 ms |
| Card, only the round glass | 0.3 ms | 0.6 ms |
| Card, the first frame, which compiles the shaders | 252 ms | |
| Processor, everything | 13,244 ms | 15,930 ms |
| Processor, only the round glass | 150 ms | 253 ms |

The processor's times are those of the interpreter, on one thread. A picture that is computed as a whole is far too slow there, a small effect is bearable. `gpu.md` speaks of parallel bands: the interpreter doesn't have them, because its values can't go to other threads.

## Questions
None.

