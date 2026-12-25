# Effects: `pixel` in the program, the scene, the interpreter and both painters
Status: ready
Updated: 2026-12-25 06:55 UTC
Paths: `mosaic_ir` (views), `mosaic_check/src/shaders.rs` and its cases, `mosaic_scene` (painting), `mosaic_interp` (pixels, frames, drawing), `mosaic_paint`, `mosaic_gpu`, `mosaic_shader`, `mosaic_compute`, chapters 11 and 17, `gpu.md`, `examples/glass.mos`

## Done
- **The program**: `Component::pixel` beside `CompKind::Draw`, with the function and whether it sees what is behind. `mono` and `opt` keep it, the validator knows its type, and the printer shows it.
- **Helpers**: functions of modules, types and drawings may take a parameter `behind: Layer`. Nothing else may have or keep it.
- **The scene**: `Canvas::pixels` paints with a function. An effect gets what is behind it from the painter, at the scale of the display, and is painted again when something behind it changes. Terminals leave effects out.
- **The interpreter**: `mosaic_shader::Pixel` makes the shader, and `Options.shaders` says what runs it (`mosaic_gpu::SHADERS`). Without a card, the same function is asked for each pixel. `layer.at` works. A pixel that stops is magenta, and `Runtime::warnings` tells the problem with its place, once. For stops on a card, give `Renderer::stops()` to `Runtime::shader_stopped`.
- **Mathematics**: for pixels, `sin`, `pow` and the like run as `mosaic_ir::math`, which gives the same bits as `math.mos`: `sin` takes 0.15 µs instead of 1.6. Everything else still runs the library.
- **The specification**: chapter 11 has `pixel`, effects, `gpu.unsupported`, what is behind and the groups, and the sentence about views that fill a line. `language.md` and `gpu.md` follow.
- **The example**: `examples/glass.mos`, a radio in the evening. A round glass bends the picture behind it, and is moved by dragging or with the arrow keys. The controls stand on glass as well.

And from additions 20:
- **Pictures in `pixel`** (149): `picture.at(x, y)` and `picture.value(x, y)`, with parts of the width and the height, smooth between the pixels or with `smooth: false` in cells. `image.values(numbers, width: …)` makes a picture with one `float32` for each pixel, which is gray where it is shown. A shader reads up to 4 pictures, also in structs, tuples and lists, and can choose between them. The four nearest pixels are mixed in the shader itself, so the card and the processor give the same. Anything else than `pixel` and what it calls gets `gpu.unsupported`.
- **A picture that a drawing asks for is in the same frame** if the program has it in memory. It was there one frame later, so a drawing with a new `image.pixels` in each frame never showed any.
- **Lists for all items in kernels** (148): in `blurred.over(places, field)` each item reads `field[at - 1]`, goes through `field` with `for`, and asks for its `count`. An index outside stops the program for the first such item. `mosaic_shader::Kernel` makes a buffer of such a parameter, for Metal, GLSL 4.30 and WGSL, and `mosaic_compute` has `Arg::Whole`. WebGL 2 has no such buffers, so its text is empty and the processor computes. The interpreter said "void instead of list", because the call in `over` lost a copy of the list.
- **Clips and holes** (172): `canvas.clip` takes a `Rect` or a `Path`, and with `fill_rule: .even_odd` a second outline is a hole, there and in `fill_path`.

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

## How it was tested
On an Apple M1 Max, after the shared branch at `abdc710d` was taken in. "Before" is that branch alone, where I ran everything that fails here.

| | passed | failed | fails before, too |
|---|---|---|---|
| `mosaic_shader` | 26 | 0 | |
| `mosaic_compute` | 27 | 0 | |
| `mosaic_paint` | 134 | 0 | |
| `mosaic_gpu` | 67 | 0 | |
| `mosaic_scene` | 497 | 1 | `keys_without_a_focus` |
| `mosaic_ir` | 170 | 1 | `deep_json` |
| `mosaic_interp` (`--lib`, `pixels`, `library`) | 147 | 1 | `seams` |
| `mosaic_check` | 133 | 6 | `every_name_is_there_once`, `certain`, `examples`, `golden`, `lowered`, `themes` |
| `mosaic_tui` | 130 | 2 | `other_colors`, `stuck_terminal` |
| `mosaic_tools` | 145 | 3 | the three of `docs::tests` |
| `mosaic_lsp` | 96 | 2 | `hovers_explain_facts`, `renaming_reaches_every_use` |
| `mosaic_js` (`--lib`) | 37 | 5 | four of `css::rules`, `parts_are_those_of_the_runtime` |
| `mosaic_c` (`--lib`) | 15 | 0 | |

- Then I took in `28728d8d`. There everything compiles, and these ran again: `mosaic_shader` 26 passed, `mosaic_gpu` 67, `mosaic_compute` 27, `mosaic_paint` 134, `mosaic_interp` 152 with `seams` failing as before, and of `mosaic_check` the tests of the library and the cases of `drawing`, 5. The other suites of the table didn't run again.
- `mosaic_rt`, `mosaic_fuzz`, `mosaic_prove`, `mosaic_preview` and `mosaic_cli` were compiled with their tests, which didn't run.
- **Both painters**: 20 pictures with shaders are compared, also turned, clipped, in layers and with pictures that are read. No channel is off by more than 2 of 255.
- **Kernels** with whole lists run on Metal against the interpreter. Their GLSL and WGSL were only read by `naga`, and ran on no driver. `clipPath` in JavaScript was only checked for its syntax.
- `check_grammar.py`, `diagnostics.py --check` and `properties.py --check` have no problems, and the specification compiles.

## Questions
None. The one about `image.values(numbers, width: …)` in the place of a second `image.pixels` is answered: yes.

## To go on
Nothing of the task itself is missing. What could follow:
- The generators for the web and for C need pixels, pictures and `image.values`: see below.
- Kernels with whole lists should run once on a real driver for OpenGL and in a browser with WebGPU.
- The interpreter computes pixels on one thread, because its values can't go to others. `gpu.md` speaks of parallel bands.

## For others
- **Generators** (`mosaic_js`, `mosaic_c`): `Component.pixel` has the function for `mosaic_shader::Pixel`. They don't know these intrinsics yet: `layer.at`, `image.at`, `image.value` and `image.values`. The scene's `Pixels` has `pictures`, the function gets them with `Backdrop::picture`, and `Picture::of_numbers` makes one of numbers.
- **Interface in C**: `mos_canvas_clip_rect` and `mos_canvas_clip_path` stand for `mos_canvas_clip`, and `mos_canvas_fill_path` has the rule. In JavaScript `fillPath` has it as well, and there is `clipPath`.
- **Windows with the interpreter**: give `Options.shaders = Some(&mosaic_gpu::SHADERS)`, and `Renderer::stops()` to `Runtime::shader_stopped`.
- A `theme:` on a view or a component changes nothing in the IR.
- **The shell on the Mac** didn't compile with `accent` and `text_scale` in `Appearance`. It has their defaults now, so `accent` is `none` there until somebody reads `NSColor.controlAccentColor`.
- One of 20,000 random pictures (seed 12143) is different on the card, because of a strong `backdrop_blur` that was there before.

