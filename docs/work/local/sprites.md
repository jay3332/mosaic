# Many pictures with one call

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/drawing.mos, crates/mosaic_paint, crates/mosaic_gpu, crates/mosaic_scene, crates/mosaic_interp, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_js, one name each in crates/mosaic_bind and crates/mosaic_check, spec/src/chapters/11-layout.typ, docs/guide/16-drawing.md, docs/design/reach.md

By the ninth machine, on top of `local/both-next`. `canvas.sprites(sheet, list, smooth: true)` with the struct `Sprite`, as [reach.md 5](../../design/reach.md#many-pictures-at-once) now says it.

## Done

- **Standard library**: `Sprite` with `rect`, `part`, `mirrored`, `rotate`, `opacity` and `tint`, all but `rect` with a default, and the function of `Canvas`.
- **Processor** (`mosaic_paint`): `ImagePaint` can flip, tint and keep pixels hard. `Image::part` cuts a part out as a picture of its own and keeps it, up to about four times the pixels of the sheet.
- **Graphics card** (`mosaic_gpu`): the same three things. The shaders are as before: the tint is the color of the vertices. Small pictures with hard pixels are in a second atlas, whose textures give the nearest pixel.
- **Scene**: one step with the list. Edges on the screen are rounded there, so all renderers get whole pixels. A drawing (SVG) as a sheet asks for more pixels where it is enlarged.
- **Interpreter, C and `mosaic_rt`**: the list is lent, and copied once into the scene. `MOS_INTERFACE` is as it was on the branch.
- **Browsers**: `drawSprites`. A part is painted from a small canvas of its own if it is smooth, tinted or made smaller, and straight from the sheet otherwise.
- **Specification, guide, design, `mosaic docs`**, and `drawSprite` leads to `sprites` in messages.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

**Nothing in Rust has been compiled, and no test has run**: this machine can't build these crates. The JavaScript hasn't run either. What was done here:

- `gcc -fsyntax-only -Wall -Wextra` takes the header, the scene for tests in C and `tests/c/pictures.c`, and `mos_sprite` has the size and places that `abi::Sprite` should have.
- An older `mosaic check` takes the programs of the guide and of `mosaic_c/tests/programs/pictures.mos`, with `Sprite` and `sprites` declared in the program. The program of the test in `mosaic_interp` was checked in the same way.

New tests, for the machines that can build:

| Crate | Tests |
| --- | --- |
| `mosaic_paint` | `image::tests::parts_…`, `canvas`: flipped, tinted, hard |
| `mosaic_gpu` | `limits`: the same against the processor |
| `mosaic_scene` | `sprites::tests`, `tests::sprites`: the same pixels as single pictures in clips, no line at 2.7, 0.9 and 0.31, turns, order, tint, clip, a sheet that comes later |
| `mosaic_interp` | `library`: `many_parts_of_one_picture` |
| `mosaic_c`, `mosaic_rt` | `programs/pictures.mos`, `layout`, `c/pictures.c` |
| `mosaic_js` | `platform.page.js`: "draw: many parts of one picture" |

## Missing

- **Speed isn't measured**: neither 5,000 sprites with a slow card nor 2,000 on the web.
- In browsers, a tint that changes in every frame makes a new small canvas each time, a drawing (SVG) is cut at its natural size and so isn't sharp when it is enlarged smoothly, and a tint on a half transparent picture from another server isn't exact.
- A part that moves over a large sheet, such as a window over a map, is cut out again for every place.
- The table of sizes in `crates/mosaic_js/runtime/README.md` doesn't count `drawSprites`.

## Questions

- reach.md said that a program that isn't a game sees no sprite, and its table wanted `canvas.sprites` in the standard library. The table won, and the sentence now says "no world and no steps". Is that right?

## For others

- **`canvas.image` differs in browsers**, seen while reading and not changed: `drawImage` in `canvas.js` stretches the picture to the rectangle. The specification and the other targets cover it and cut what sticks out, which `coverWith` in the same file does.
- `ImagePaint` has three more fields. `ImagePaint::new(image, rect, opacity)` is what it was before.
