# Fluid

Smoke in a window that follows the pointer: a simulation of a fluid on a grid, with glow, rays of light, and a panel to change all of it. The original has 18 small programs that the graphics card runs, most of them in each frame. Here the same formulas are functions, and the processor runs them.

## Where it comes from

- Original: [PavelDoGreat/WebGL-Fluid-Simulation](https://github.com/PavelDoGreat/WebGL-Fluid-Simulation), commit `a2d2929` of 12 November 2024, written in JavaScript and GLSL.
- By Pavel Dobryakov.
- License: MIT, see [`LICENSE`](LICENSE).

No picture, font or logo of the original is in this folder.

## Lines

| | Files | Lines of code |
| --- | --- | --: |
| Original | `script.js` | 1,369 |
| Original, the page and its styles | `index.html` | 190 |
| Mosaic | the 13 files in `src/` without tests | 841 |
| Mosaic, tests | at the end of the same files, and `model_tests.mos` | 503 |

Counted the same way on both sides: no blank lines, and no lines that are only a comment. The original has no tests. It also loads two libraries that aren't counted, dat.GUI for the panel and one for statistics. 350 lines of `script.js` are shaders, and more than 300 others are about their programs, textures and frame buffers. Of the 841 lines, 64 are the kernels that nothing calls yet.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `curlShader`, `vorticityShader`, `divergenceShader`, `pressureShader`, `gradientSubtractShader`, `splatShader`, `bloomPrefilterShader`, `sunraysMaskShader` | one function each in `shaders.mos`, with the same names | A shader reads textures. Here the formula gets plain numbers, so a test can put them in by hand. |
| `advectionShader`, `bloomBlurShader`, `bloomFinalShader`, `sunraysShader`, `blurShader` | `Fluid.advected`, `bloom_blur`, `ray`, `blurred` | They read from many places, so they get a whole grid and not numbers. |
| `clearShader`, `copyShader`, `colorShader`, `checkerboardShader` | a `map`, `Field.fitted`, `background:`, `draw Checkerboard` | The first three are one line each when one needn't be on the graphics card. |
| `baseVertexShader` with `vL`, `vR`, `vT`, `vB`, and `blit` | `Field.around` and `Raster.from` in `field.mos` | Two loops for all passes: one gives a cell its neighbors, the other tells it where it is. |
| `texture2D` with `gl.LINEAR` and `CLAMP_TO_EDGE` | `Field.at` | The card mixes four cells by itself. Here one sees how. |
| `createFBO`, formats with one, two or four channels | `struct Field<T>` with `float`, `Velocity` or `Light` in its cells | The type says what is in a grid. A pressure can't be taken for a color. |
| `createDoubleFBO` with `read`, `write` and `swap()` | nothing | A pass makes a new value from the old one, so nobody reads what is half written. |
| `dye`, `velocity`, `pressure` as global variables, and `step` | `struct Fluid` in `fluid.mos` | What lives on from frame to frame is one value. A test keeps the smoke of before and compares. |
| `curl`, `divergence`, `bloom`, `sunrays`, also global | local names in the functions that make them | They are made anew each time, and nothing has to remember them. |
| `resizeDoubleFBO`, `initFramebuffers` | `Fluid.fitted` | Asked in every frame. When the window and the settings are the same, it gives back the same smoke. |
| `applyBloom` with a list of frame buffers and blending | `bloom` in `bloom.mos` | Adding up the levels is a `fold`. |
| `displayShaderSource` with `#ifdef`, `Material`, `setKeywords`, `hashCode` | `display` in `display.mos` with three `if` | The original makes up to eight programs, so that the card has no `if` to ask for each pixel. |
| `captureScreenshot`, `render(target)`, `framebufferToTexture`, `normalizeTexture`, `textureToCanvas` | `painted` in `smoke.mos`, `colors` in `display.mos`, and `png.mos` | The window and the file are the same function with another size. The window shows its colors with `image.pixels`, without a file in between. |
| `pointers`, `splatStack`, `colorUpdateTimer`, `Math.random()` | `struct Inputs` and `struct Dice` in `inputs.mos` | With a seed as part of the value, a test knows which colors come. |
| seven listeners for the mouse, touches and keys | four handlers on the smoke, one for keys | A mouse, a finger and a pen are all pointers with an `id`. Keys only reach what is around the focus, so the window takes it back when a button goes away. |
| `startGUI`, and `onFinishChange` on five of its items | `controls` in `smoke.mos`, with `bind settings.…` | What depends on a setting reads it. Nothing has to be told that it changed. |
| what dat.GUI does by itself: close, scroll, and hide with H | `panel`, `hide_or_show` | It isn't in the source of the program, only in the library. Look there, too. |
| `config` | `struct Settings` in `settings.mos` | The same names. A test writes down only what it wants to be different. |
| `requestAnimationFrame(update)` | a loop in `mount` with `await clock.frame()` | It ends together with the view. |

## Kernels, `pixel` and `effect`

The task of this port was to find out which parts of such a program fit into Mosaic's three ways to the graphics card. **None of them runs in this program today.** Everything one sees is worked out by functions on the processor, and shown as a picture that is made for each frame.

**State that lives on** is the movement, the pressure and the color. A `kernel` is made for such lists of numbers. [`src/kernels.mos`](src/kernels.mos) has 11 of them, each with the function of `shaders.mos` as its `reference`:

| Pass | As a kernel |
| --- | --- |
| `splat`, `clear`, `bloom_prefilter`, `sunrays_mask`, `display` | Fits: each cell needs only itself. |
| `curl`, `vorticity`, `divergence`, `pressure`, `gradient_subtract`, `shading` | Fits in a roundabout way. A kernel gets one item of each list and can't look at the ones beside it, so the neighbors come as lists of their own in which everything has moved by a cell. Making these lists isn't a kernel. |
| `advection`, `sunrays`, `bloom_blur`, `bloom_final`, `blur`, `copy` | Doesn't fit a card. They read from places that depend on the cell or on the smoke itself. By the specification, a whole grid may be an argument that is the same for all cells, but the part of Mosaic that writes for cards has room for 60 such numbers. |

Only `src/kernels_tests.mos` calls these kernels: on the processor, where they run today, they are no faster than the functions. So that they aren't only a guess, a script made ordinary functions of all 11 and ran a frame with them, with the lists of neighbors made in a loop. The pressure, the movement and the shaded smoke were the same as in the program, to the last digit. The light with glow and rays was the same within 0.002, which is what the table for the brightness allows. The script isn't in this folder.

**What is only painted** is the glow, the rays, light and shade, and the checkerboard.

- A `pixel` gets a place and a few numbers. That is enough for the checkerboard. It isn't enough for the smoke, because it can't read a list. `Checkerboard` in `smoke.mos` has the original's shader as `pixel`. A `draw` with only that is an error today, so there is also a `paint`, which asks `pixel` for the color of each square. This does run, and was seen.
- An `effect` sees what is underneath as colors of the screen. The glow is made of what is brighter than white, and that is gone there. It also needs several smaller pictures, one from the other. The word `effect` isn't known to the checker yet.

## What was left out, and what is different

**Left out**

- The window that promotes the mobile app, its item in the panel, and the links to it, to Twitter and to Discord. The link to the original on GitHub is there.
- The statistics, the logo and the font with icons.
- `getSupportedFormat`, `MANUAL_FILTERING`, and what is switched off on weak graphics cards. There are no textures.
- `isMobile`. The original looks for a phone by its name, closes the panel there and takes a coarser grid. Here the width of the window decides about the panel, and the grid is the same everywhere.
- `LDR_LLL1_0.png`, the picture with noise that hides steps in soft light. A formula in `display.mos` does the same (`grain`). It is used where numbers become bytes, for the whole picture. The original adds its noise to the glow, before that is brightened.

**Different**

- *The grids are coarser at the start.* The color has 256 cells along the shorter side and not 1,024, the glow 128 and not 256, the rays 98 and not 196. The grid for the movement is the original's, 128. "Quality" goes up to the original's "High".
- *One light per cell.* The original works out light and shade for each pixel of the screen. Here the window does it for each cell of the color, and `Image` makes that larger. A saved picture has it for each pixel, as there.
- *Colors of a transparent picture.* The original writes colors into the file that are already mixed with how much smoke there is, although PNG wants them unmixed. So its smoke has dark edges. Here they are as PNG wants them.
- *A saved picture in front of a color* looks like the window. In the original, very bright smoke covers more than all of what is behind it there, because nothing limits the numbers of a texture. So in front of a light color its smoke is darker in the file than on the screen.
- *64 bits.* The original has 16 bits for each number in a texture.
- *Fingers.* When another finger comes down, the original gives all of them a new color and forgets their last movement. Here only the new one begins. When the first of two goes up, the original no longer follows the other one, because it knows them by their place in a list. Here it does. A mouse that is dragged over the panel goes on moving the smoke. In the original it stops at the edge of the panel.
- *Keys* reach what has the focus. Space on a button of the panel presses the button. In the original it always adds smoke. P is the letter here, and the place of the key there, where it also counts with Ctrl or ⌘. H hides the panel there, too, because dat.GUI does it, but no text says so. Here the hint does.
- *The panel* is light or dark, as the system is. That of the original is always dark. There, it can be made wider with the mouse, its button to close is at the end of the list, and each slider has a field to type a number. Here a slider with the focus moves by one step with the arrows.
- *The background color* has three sliders, because the library has no field to pick a color. Switches are called "Bloom enabled" and "Sun rays enabled", so that they make sense when they are read aloud.
- *Sliders go in steps* of 0.01, and "Vorticity" in steps of 1 as in the original.
- *While it is paused* and nothing changes, nothing is painted. The original paints the same picture 60 times per second.
- *Labels* for screen readers, a hint about the keys, and a panel in the lower half of a narrow window are new.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

All 56 tests pass.

- Each formula of `shaders.mos` with numbers that were worked out from the shader by hand.
- A splat that spreads evenly to all sides, and is round in a wide window. Smoke that keeps its amount while nothing moves and nothing fades. When it moves, it never gets brighter, but its amount changes: from 13.9 to 10.4 in a small window after five frames, the same in the model. The original's way to move it doesn't keep it. A push that carries the smoke along, with an eddy on each side that is the mirror of the other. Smoke that is squeezed at a wall.
- Whole frames against a second model of the shaders, which was written in another language by reading them: three steps in a wide window and two in a high one, the glow, the rays, the light of the picture, and that of a saved one that is finer than the smoke. Movement, pressure and color agree to nine digits, the light of the picture to 0.002. Another model, written later from the shaders alone, gives the same numbers. The models aren't in this folder. The original itself was not run.
- Fingers, colors that change, requests for splats, and files with and without a background.

The numbers of "the pressure makes room where the smoke is squeezed" show something about the original. With 20 rounds, as it has them, the smoke is squeezed less than with none. With 200 rounds it is squeezed more. The reason is that the original takes away twice the difference that the usual formula has: with half of it, in the model, 200 rounds leave about a quarter. It was kept as it is, because it is a part of how the smoke looks.

4 tests render `Smoke`: splats that are asked for with a key, a pause, both files of a screenshot, and a narrow window.

The window was painted and used with a small program around Mosaic's own engine, because `mosaic run` and `mosaic render` aren't there yet. This was done in 1280 × 800 and 390 × 844, light and dark, and in sizes down to 900 × 340 while the smoke was there:

- the start, the smoke after up to 45 frames, dragging, colors that change, "Low" and "Medium"
- the panel at the side and at the bottom, all of its parts open, scrolling, closing and opening
- a colored background, the checkerboard, light and shade, rays and glow switched off
- the keyboard alone: P, H, Tab through the panel, the arrows on a slider, Space on a switch and on "Random splats", and P and H right after a button has gone away
- a drag that goes on while the window changes its size four times, up to 2000 × 320 and 320 × 1200
- "Take screenshot" with files that only a test sees. Another program could read both files, 819 × 512 pixels with and without a background. The clear one in front of black is the other one, up to 2 of 255 steps.

**Not seen:** several fingers at once, because that program has one pointer. They are only in tests of `Inputs`. It also hasn't run as an app on a real system, and nothing of it on a graphics card.

**Times.** These are times of **the interpreter**, the best of three runs on a machine that was busy with other work, for a window of 1280 × 800. They say nothing about compiled programs, which weren't measured.

| | One frame |
| --- | --: |
| "Very low", 128 cells along the shorter side | 1.8 s |
| "Low", 256, as at the start | 2.9 s |
| "Medium", 512 | 8.9 s |
| "High", 1024, as in the original | 33 s |

So today one can't play with it. As in the original, no frame moves the smoke by more than a 60th of a second, so a slow window shows the same movement slowly, and not in jumps.

## Worth reading

- [`src/field.mos`](src/field.mos): one struct for all grids, and `around`, one loop for five different passes.
- `Fluid.step` in [`src/fluid.mos`](src/fluid.mos): the whole simulation, from the eddies to the smoke that moves. It is the same order as in the original, without a word about textures.
- [`src/inputs.mos`](src/inputs.mos): what people do, and random numbers, as a value that a test can hold in its hand.
