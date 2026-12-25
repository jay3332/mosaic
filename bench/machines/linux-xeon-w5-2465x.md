# Linux 6.8, Intel Xeon w5-2465X, NVIDIA RTX PRO 6000 Blackwell

The graphics card is the Max-Q Workstation Edition with 96 GB, with driver 580.159.04 and OpenGL ES 3.2, without a window. Ubuntu 22.04.5, Rust 1.101.0, 25
December 2026. Mosaic is at `d80be639`, with a small correction of `mosaic_gpu/src/sheet.rs` that came right after it.

**Everything was measured under limits.** The programs had 6 of the 16 cores, with two threads each, at low priority, and at most a third of the card. Builds of
this project were paused meanwhile. Times with several threads still vary more than the others. A card with little to do keeps a low clock and a slow bus, and
then takes longer than it could. What the system saw of it stands beside its times, but it looked ten times a second, and so mostly while the card had nothing
to do: at which clock it worked isn't known. Numbers are the middle in milliseconds, with the 10th and the 90th of a hundred in parentheses. What stands in one
row was measured in turns.

## Windows

`cargo run --release -p mosaic_gpu --example bench`: a window with 60 cards and 400 pieces of text, 60 frames for the card and 15 for `mosaic_paint`. Commands
are the time of the processor until the driver has everything. The time of the card is that of its own clock.

1920 x 1080, 60 in a second (the card at 345 MHz, 315 to 2280):

| Frame | Commands | The card | Until it is done | `mosaic_paint` | Its four threads |
| --- | ---: | ---: | ---: | ---: | ---: |
| The same again | 0.38 (0.32 to 0.64) | 0.013 (0.012 to 0.036) | 0.80 (0.38 to 1.45) | 3.86 (2.66 to 4.74) |  |
| A list scrolls | 0.17 (0.11 to 0.34) | 0.0033 (0.0022 to 0.010) | 0.56 (0.14 to 0.89) | 0.29 (0.21 to 0.62) |  |
| One card changes | 0.17 (0.098 to 0.28) | 0.0035 (0.0023 to 0.013) | 0.63 (0.13 to 1.25) | 0.16 (0.11 to 0.32) |  |
| A box moves | 0.17 (0.12 to 0.32) | 0.0033 (0.0024 to 0.0033) | 0.65 (0.18 to 1.10) | 0.44 (0.20 to 0.60) |  |
| All at half opacity | 0.52 (0.27 to 0.91) | 0.030 (0.029 to 0.031) | 1.04 (0.41 to 1.58) | 4.95 (4.14 to 6.50) |  |
| All blurred by 6 pixels | 0.76 (0.38 to 0.95) | 0.074 (0.073 to 0.075) | 1.25 (0.81 to 1.68) | 13.2 (12.5 to 22.0) |  |
| All blurred by 30 pixels | 0.72 (0.38 to 0.92) | 0.072 (0.071 to 0.073) | 1.24 (0.76 to 1.64) | 12.2 (11.0 to 19.7) |  |
| A bar that blurs what is behind it | 0.76 (0.46 to 0.94) | 0.041 (0.040 to 0.041) | 1.20 (0.82 to 1.69) | 4.32 (3.66 to 8.00) |  |

3840 x 2160, 60 in a second (the card at 1102 MHz, 210 to 2287):

| Frame | Commands | The card | Until it is done | `mosaic_paint` | Its four threads |
| --- | ---: | ---: | ---: | ---: | ---: |
| The same again | 1.11 (0.68 to 1.83) | 0.058 (0.057 to 0.11) | 1.55 (1.14 to 2.46) | 16.9 (11.5 to 18.8) |  |
| A list scrolls | 0.41 (0.30 to 0.97) | 0.0033 (0.0022 to 0.0052) | 0.90 (0.36 to 2.53) | 0.48 (0.42 to 1.17) |  |
| One card changes | 0.40 (0.30 to 0.78) | 0.0035 (0.0024 to 0.0056) | 0.58 (0.36 to 1.57) | 0.35 (0.29 to 0.81) |  |
| A box moves | 0.42 (0.36 to 0.80) | 0.0039 (0.0027 to 0.0089) | 0.45 (0.40 to 1.52) | 0.43 (0.30 to 1.06) |  |
| All at half opacity | 1.30 (0.98 to 1.79) | 0.12 (0.093 to 0.16) | 1.73 (1.30 to 2.88) | 21.7 (17.5 to 28.1) |  |
| All blurred by 6 pixels | 1.25 (0.95 to 2.15) | 0.24 (0.24 to 0.41) | 1.86 (1.57 to 3.06) | 84.4 (58.2 to 86.3) |  |
| All blurred by 30 pixels | 1.28 (0.83 to 1.60) | 0.32 (0.19 to 0.34) | 1.80 (1.61 to 2.78) | 64.0 (50.5 to 73.2) |  |
| A bar that blurs what is behind it | 1.28 (1.02 to 2.02) | 0.14 (0.088 to 0.17) | 1.94 (1.58 to 3.28) | 19.0 (12.6 to 20.9) |  |

1920 x 1080, one after the other (the card at 450 MHz, 367 to 1102):

| Frame | Commands | The card | Until it is done | `mosaic_paint` | Its four threads |
| --- | ---: | ---: | ---: | ---: | ---: |
| The same again | 0.22 (0.13 to 0.25) | 0.023 (0.021 to 0.024) | 0.25 (0.16 to 0.28) | 3.18 (2.49 to 3.80) | 1.42 (0.98 to 2.01) |
| A list scrolls | 0.058 (0.053 to 0.10) | 0.0034 (0.0033 to 0.0037) | 0.073 (0.066 to 0.12) | 0.23 (0.14 to 0.43) | 0.43 (0.22 to 1.55) |
| One card changes | 0.076 (0.043 to 0.094) | 0.0037 (0.0034 to 0.0039) | 0.089 (0.056 to 0.11) | 0.11 (0.070 to 0.14) | 0.17 (0.10 to 2.21) |
| A box moves | 0.078 (0.047 to 0.14) | 0.0038 (0.0036 to 0.0042) | 0.092 (0.060 to 0.16) | 0.16 (0.12 to 0.20) | 0.20 (0.12 to 0.67) |
| All at half opacity | 0.25 (0.14 to 0.30) | 0.054 (0.052 to 0.058) | 0.32 (0.21 to 0.36) | 5.65 (3.89 to 7.23) | 2.21 (1.38 to 3.00) |
| All blurred by 6 pixels | 0.30 (0.15 to 0.34) | 0.13 (0.13 to 0.14) | 0.70 (0.56 to 0.76) | 19.2 (15.6 to 21.7) | 18.9 (15.1 to 20.1) |
| All blurred by 30 pixels | 0.30 (0.23 to 0.35) | 0.12 (0.11 to 0.12) | 0.72 (0.65 to 0.82) | 17.3 (11.8 to 18.4) | 17.0 (11.5 to 18.0) |
| A bar that blurs what is behind it | 0.28 (0.15 to 0.30) | 0.064 (0.061 to 0.068) | 0.35 (0.23 to 0.38) | 4.22 (2.88 to 4.70) | 3.10 (2.89 to 4.95) |

3840 x 2160, one after the other (the card at 255 MHz, 180 to 517):

| Frame | Commands | The card | Until it is done | `mosaic_paint` | Its four threads |
| --- | ---: | ---: | ---: | ---: | ---: |
| The same again | 0.98 (0.54 to 1.06) | 0.10 (0.095 to 0.11) | 1.63 (1.24 to 3.06) | 16.9 (11.0 to 20.7) | 6.29 (4.64 to 8.67) |
| A list scrolls | 0.29 (0.17 to 0.35) | 0.0052 (0.0033 to 0.0055) | 0.71 (0.19 to 1.08) | 0.43 (0.26 to 0.50) | 1.02 (0.72 to 2.42) |
| One card changes | 0.29 (0.16 to 0.34) | 0.0052 (0.0036 to 0.0056) | 0.73 (0.18 to 1.36) | 0.20 (0.18 to 0.29) | 0.47 (0.31 to 2.70) |
| A box moves | 0.25 (0.17 to 0.35) | 0.0052 (0.0038 to 0.0055) | 0.65 (0.18 to 1.23) | 0.31 (0.22 to 0.41) | 0.47 (0.44 to 0.66) |
| All at half opacity | 0.98 (0.60 to 1.17) | 0.16 (0.15 to 0.17) | 1.49 (1.01 to 2.35) | 28.4 (20.6 to 29.6) | 8.19 (7.90 to 11.2) |
| All blurred by 6 pixels | 1.09 (0.94 to 1.16) | 0.40 (0.38 to 0.43) | 2.10 (1.72 to 3.77) | 74.4 (58.6 to 86.6) | 75.1 (56.5 to 85.2) |
| All blurred by 30 pixels | 1.06 (0.57 to 1.16) | 0.33 (0.31 to 0.35) | 1.84 (1.30 to 2.20) | 51.4 (50.7 to 75.3) | 49.9 (48.9 to 73.3) |
| A bar that blurs what is behind it | 0.57 (0.55 to 1.12) | 0.14 (0.087 to 0.15) | 1.21 (0.96 to 1.87) | 17.9 (12.4 to 20.2) | 19.0 (12.8 to 19.9) |

## Starts

`cargo run --release -p mosaic_gpu --example bench start`: ten starts of a program for each row, until the first frame with a blur is done. Memory is that of the
process at the end, and the part of it that it doesn't share, in MB.

1920 x 1080:

|  | Another thread | Connecting | First frame | Second frame | First blur | Memory in MB, its own part | On the card |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| The card, and its driver has kept nothing |  | 285 (274 to 318) | 3.45 (2.85 to 5.55) | 0.21 (0.20 to 0.36) | 233 (224 to 253) | 130, 129 | 53 |
| The card, and its driver has kept the shaders |  | 80.2 (66.0 to 94.2) | 3.65 (3.20 to 6.49) | 0.22 (0.20 to 0.35) | 3.96 (3.88 to 10.1) | 52, 52 | 53 |
| The same, prepared by a thread: nothing was kept | 536 (525 to 613) | 42.2 (36.6 to 46.3) | 3.53 (3.24 to 3.73) | 0.32 (0.20 to 0.37) | 5.76 (3.91 to 6.26) | 119, 118 | 53 |
| Prepared by a thread, and the shaders were kept | 102 (94.4 to 110) | 36.8 (34.9 to 41.2) | 3.42 (3.05 to 4.07) | 0.20 (0.20 to 0.31) | 3.97 (3.88 to 5.73) | 55, 54 | 53 |
| `mosaic_paint` |  |  | 6.93 (5.81 to 8.17) | 3.10 (2.38 to 3.98) | 14.5 (14.1 to 21.3) | 20, 19 |  |

3840 x 2160:

|  | Another thread | Connecting | First frame | Second frame | First blur | Memory in MB, its own part | On the card |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| The card, and its driver has kept nothing |  | 272 (270 to 291) | 4.88 (3.83 to 5.46) | 1.04 (1.01 to 1.12) | 225 (222 to 237) | 134, 133 | 125 |
| The card, and its driver has kept the shaders |  | 69.8 (66.5 to 81.4) | 4.76 (4.29 to 4.98) | 1.07 (1.04 to 1.18) | 5.09 (5.00 to 5.14) | 56, 56 | 125 |
| The same, prepared by a thread: nothing was kept | 539 (524 to 556) | 38.6 (36.4 to 41.4) | 4.76 (3.91 to 5.65) | 1.10 (1.07 to 1.61) | 5.21 (5.06 to 7.60) | 123, 122 | 125 |
| Prepared by a thread, and the shaders were kept | 96.4 (92.8 to 102) | 36.7 (34.8 to 46.4) | 4.60 (4.37 to 4.96) | 1.12 (1.07 to 1.29) | 5.16 (5.06 to 7.94) | 59, 58 | 125 |
| `mosaic_paint` |  |  | 21.5 (20.9 to 24.5) | 11.2 (10.4 to 12.2) | 61.9 (59.4 to 63.8) | 76, 76 |  |

## Effects

`cargo run --release -p mosaic_gpu --example effect 10`: `examples/glass.mos` at 1920 by 1080. The first frames are from ten starts for each row (`effect 0`).

|  | Least | Middle | By the clock of the card |
| --- | ---: | ---: | ---: |
| The interpreter, one thread, everything | 3,752 | 4,013 (3,825 to 4,113) |  |
| The interpreter, one thread, the round glass | 48.2 | 49.4 (48.9 to 49.5) |  |
| The card, the first frame, if the driver has kept nothing | 2,214 | 3,244 (2,272 to 3,266) |  |
| The card, the first frame, if it has kept the shaders | 19.0 | 28.4 (19.4 to 30.7) |  |
| The card, everything, until it is painted (21 starts) | 0.12 | 0.15 (0.12 to 0.33) | 0.079 (0.079 to 0.081) |
| The card, the round glass, until it is painted | 0.032 | 0.032 (0.032 to 0.033) | 0.0092 (0.0090 to 0.0093) |

## 3D

`cargo run --release -p mosaic_3d --example speed driver`: 60 frames of the card for each number, and 10 pictures of `Painter`. For new shadows, something small
moves. The card was at 457 MHz in the middle (172 to 2,287) for the small pictures, and at 180 (172 to 427) for the large ones. In a second run with the shaders
of `a3b1b7e6f`, the small pictures took the card 1.6 times as long in the middle, and the large ones 0.66 times.

960 x 600:

| Scene | Commands | The card | Until it is done | New shadows: commands | The card | `Painter`, one thread | `Painter`, all threads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 14 balls in the sun, `LOW` | 0.041 (0.033 to 0.13) | 0.10 (0.10 to 0.11) | 0.44 (0.44 to 0.54) | 0.11 (0.056 to 0.23) | 0.12 (0.12 to 0.12) | 459 (430 to 483) | 82.9 (69.2 to 97.8) |
| 14 balls in the sun, `MEDIUM` | 0.034 (0.033 to 0.035) | 0.13 (0.13 to 0.13) | 0.44 (0.44 to 0.44) | 0.057 (0.055 to 0.065) | 0.14 (0.14 to 0.15) | 523 (519 to 652) | 92.5 (90.0 to 99.2) |
| 14 balls in the sun, `HIGH` | 0.036 (0.032 to 0.097) | 0.18 (0.18 to 0.19) | 0.44 (0.44 to 0.51) | 0.058 (0.055 to 0.15) | 0.21 (0.21 to 0.22) | 689 (686 to 692) | 129 (115 to 132) |
| A point, a spot and a rectangle of light, `LOW` | 0.036 (0.034 to 0.057) | 0.077 (0.075 to 0.099) | 0.12 (0.11 to 0.46) | 0.092 (0.088 to 0.11) | 0.087 (0.085 to 0.11) | 274 (272 to 278) | 49.6 (47.7 to 51.3) |
| A point, a spot and a rectangle of light, `MEDIUM` | 0.036 (0.035 to 0.12) | 0.12 (0.12 to 0.12) | 0.44 (0.44 to 0.54) | 0.093 (0.090 to 0.20) | 0.13 (0.13 to 0.13) | 623 (618 to 635) | 115 (109 to 119) |
| A point, a spot and a rectangle of light, `HIGH` | 0.039 (0.035 to 0.047) | 0.25 (0.24 to 0.29) | 0.45 (0.44 to 0.46) | 0.095 (0.089 to 0.10) | 0.28 (0.27 to 0.31) | 997 (987 to 1,014) | 188 (177 to 197) |
| Glass, holes, reliefs, `LOW` | 0.053 (0.052 to 0.11) | 0.10 (0.10 to 0.10) | 0.46 (0.41 to 0.51) | 0.085 (0.083 to 0.21) | 0.11 (0.11 to 0.12) | 379 (371 to 396) | 67.3 (64.1 to 72.0) |
| Glass, holes, reliefs, `MEDIUM` | 0.053 (0.052 to 0.11) | 0.12 (0.12 to 0.27) | 0.46 (0.46 to 0.52) | 0.085 (0.082 to 0.090) | 0.14 (0.13 to 0.14) | 487 (478 to 491) | 88.4 (83.2 to 89.0) |
| Glass, holes, reliefs, `HIGH` | 0.053 (0.052 to 0.057) | 0.15 (0.14 to 0.15) | 0.46 (0.46 to 0.46) | 0.085 (0.084 to 0.091) | 0.17 (0.17 to 0.18) | 616 (614 to 618) | 105 (104 to 110) |
| Particles and an arm, `LOW` | 0.18 (0.18 to 0.20) | 0.073 (0.072 to 0.20) | 0.59 (0.27 to 0.61) | 0.23 (0.22 to 0.24) | 0.080 (0.079 to 0.20) | 421 (416 to 425) | 75.7 (70.2 to 76.5) |
| Particles and an arm, `MEDIUM` | 0.18 (0.18 to 0.36) | 0.082 (0.081 to 0.084) | 0.59 (0.28 to 0.77) | 0.23 (0.22 to 0.24) | 0.092 (0.092 to 0.094) | 555 (548 to 577) | 96.3 (93.1 to 97.4) |
| Particles and an arm, `HIGH` | 0.18 (0.18 to 0.19) | 0.097 (0.095 to 0.098) | 0.59 (0.58 to 0.60) | 0.23 (0.22 to 0.23) | 0.12 (0.11 to 0.12) | 701 (691 to 707) | 119 (117 to 124) |

1920 x 1080:

| Scene | Commands | The card | Until it is done | New shadows: commands | The card | `Painter`, all threads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 14 balls in the sun, `LOW` | 0.053 (0.033 to 0.10) | 0.23 (0.23 to 0.23) | 0.46 (0.44 to 0.52) | 0.092 (0.056 to 0.15) | 0.24 (0.24 to 0.24) | 204 (192 to 215) |
| 14 balls in the sun, `MEDIUM` | 0.034 (0.032 to 0.062) | 0.41 (0.41 to 0.44) | 0.74 (0.72 to 0.77) | 0.057 (0.055 to 0.10) | 0.44 (0.43 to 0.46) | 268 (260 to 290) |
| 14 balls in the sun, `HIGH` | 0.034 (0.033 to 0.069) | 0.56 (0.55 to 0.58) | 0.77 (0.74 to 1.06) | 0.057 (0.054 to 0.10) | 0.61 (0.60 to 0.64) | 402 (365 to 407) |
| A point, a spot and a rectangle of light, `LOW` | 0.036 (0.035 to 0.077) | 0.32 (0.31 to 0.33) | 0.44 (0.44 to 0.49) | 0.093 (0.089 to 0.18) | 0.33 (0.32 to 0.35) | 154 (151 to 165) |
| A point, a spot and a rectangle of light, `MEDIUM` | 0.036 (0.035 to 0.042) | 0.48 (0.46 to 0.50) | 0.75 (0.74 to 0.75) | 0.092 (0.089 to 0.11) | 0.50 (0.49 to 0.52) | 365 (355 to 384) |
| A point, a spot and a rectangle of light, `HIGH` | 0.059 (0.037 to 0.17) | 0.99 (0.96 to 1.02) | 1.38 (1.05 to 1.49) | 0.10 (0.091 to 0.27) | 1.03 (1.01 to 1.06) | 651 (614 to 690) |
| Glass, holes, reliefs, `LOW` | 0.053 (0.051 to 0.060) | 0.37 (0.36 to 0.39) | 0.46 (0.46 to 0.77) | 0.088 (0.083 to 0.17) | 0.40 (0.38 to 0.41) | 203 (197 to 205) |
| Glass, holes, reliefs, `MEDIUM` | 0.059 (0.053 to 0.13) | 0.43 (0.42 to 0.89) | 0.77 (0.77 to 1.42) | 0.085 (0.084 to 0.098) | 0.45 (0.44 to 0.48) | 272 (267 to 284) |
| Glass, holes, reliefs, `HIGH` | 0.055 (0.053 to 0.13) | 0.52 (0.50 to 0.53) | 0.77 (0.76 to 1.07) | 0.087 (0.083 to 0.14) | 0.56 (0.55 to 0.58) | 382 (345 to 394) |
| Particles and an arm, `LOW` | 0.19 (0.18 to 0.26) | 0.28 (0.27 to 0.29) | 0.60 (0.59 to 0.96) | 0.23 (0.22 to 0.27) | 0.29 (0.28 to 0.30) | 239 (229 to 249) |
| Particles and an arm, `MEDIUM` | 0.20 (0.18 to 0.38) | 0.32 (0.31 to 0.34) | 0.91 (0.69 to 1.10) | 0.24 (0.23 to 0.36) | 0.34 (0.32 to 0.36) | 344 (326 to 358) |
| Particles and an arm, `HIGH` | 0.26 (0.19 to 0.33) | 0.38 (0.37 to 0.39) | 0.96 (0.89 to 1.05) | 0.29 (0.23 to 0.44) | 0.41 (0.39 to 0.43) | 419 (403 to 429) |

## Kernels

`cargo run --release -p mosaic_compute --example speed`: ten runs one after the other. First with a card that was awake all the time (2,272 MHz, PCIe 5.0):

One addition:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0006 (0.0005 to 0.0007) | 0.042 (0.041 to 0.045) | 0.022 (0.022 to 0.023) | 0.018 (0.017 to 0.019) |
| 1,000 | 0.0017 (0.0012 to 0.0021) | 0.043 (0.042 to 0.048) | 0.023 (0.022 to 0.024) | 0.018 (0.017 to 0.021) |
| 10,000 | 0.011 (0.0061 to 0.011) | 0.048 (0.044 to 0.054) | 0.027 (0.025 to 0.029) | 0.018 (0.017 to 0.020) |
| 100,000 | 0.080 (0.075 to 0.097) | 0.10 (0.096 to 0.18) | 0.063 (0.057 to 0.11) | 0.019 (0.018 to 0.023) |
| 1,000,000 | 1.77 (0.94 to 2.38) | 2.45 (0.98 to 2.87) | 2.08 (0.66 to 2.55) | 0.028 (0.028 to 0.031) |
| 10,000,000 | 24.0 (22.6 to 28.5) | 59.4 (42.2 to 71.2) | 55.8 (38.6 to 67.1) | 0.14 (0.14 to 0.14) |

The mean of 9 neighbours:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0012 (0.0011 to 0.0017) | 0.047 (0.045 to 0.054) | 0.023 (0.023 to 0.025) | 0.019 (0.018 to 0.024) |
| 1,000 | 0.0070 (0.0069 to 0.0094) | 0.046 (0.046 to 0.055) | 0.023 (0.023 to 0.026) | 0.019 (0.019 to 0.023) |
| 10,000 | 0.066 (0.063 to 0.088) | 0.055 (0.052 to 0.072) | 0.029 (0.026 to 0.033) | 0.019 (0.019 to 0.023) |
| 100,000 | 0.58 (0.47 to 1.04) | 0.18 (0.14 to 0.30) | 0.083 (0.065 to 0.095) | 0.021 (0.020 to 0.026) |
| 1,000,000 | 3.50 (2.12 to 7.74) | 2.76 (1.24 to 2.94) | 2.18 (0.69 to 2.43) | 0.034 (0.029 to 0.037) |
| 10,000,000 | 39.3 (34.9 to 53.8) | 58.0 (45.7 to 66.8) | 51.3 (39.0 to 60.0) | 0.15 (0.15 to 0.18) |

A hash with 16 multiplications:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0011 (0.0010 to 0.0013) | 0.042 (0.041 to 0.048) | 0.022 (0.022 to 0.024) | 0.017 (0.017 to 0.021) |
| 1,000 | 0.0071 (0.0068 to 0.0079) | 0.042 (0.041 to 0.050) | 0.022 (0.022 to 0.025) | 0.018 (0.017 to 0.022) |
| 10,000 | 0.064 (0.061 to 0.072) | 0.049 (0.046 to 0.060) | 0.027 (0.025 to 0.028) | 0.018 (0.016 to 0.022) |
| 100,000 | 1.40 (0.48 to 2.84) | 0.19 (0.13 to 0.27) | 0.087 (0.062 to 0.097) | 0.020 (0.020 to 0.027) |
| 1,000,000 | 2.00 (1.70 to 3.69) | 1.50 (1.01 to 3.02) | 0.92 (0.66 to 2.60) | 0.030 (0.028 to 0.038) |
| 10,000,000 | 35.1 (32.6 to 52.7) | 57.9 (45.9 to 70.2) | 54.3 (41.8 to 65.9) | 0.14 (0.14 to 0.16) |

1,000 rounds of a loop:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.017 (0.017 to 0.019) | 0.043 (0.043 to 0.049) | 0.022 (0.020 to 0.024) | 0.019 (0.019 to 0.023) |
| 1,000 | 0.17 (0.17 to 0.17) | 0.043 (0.043 to 0.050) | 0.022 (0.022 to 0.026) | 0.020 (0.019 to 0.023) |
| 10,000 | 0.48 (0.45 to 0.54) | 0.082 (0.063 to 0.14) | 0.031 (0.029 to 0.038) | 0.020 (0.019 to 0.025) |
| 100,000 | 3.30 (2.64 to 4.35) | 0.15 (0.12 to 0.18) | 0.074 (0.061 to 0.091) | 0.026 (0.024 to 0.029) |
| 1,000,000 | 29.5 (27.1 to 33.6) | 1.34 (1.04 to 3.35) | 0.73 (0.62 to 2.77) | 0.058 (0.058 to 0.062) |
| 10,000,000 | 342 (311 to 383) | 59.8 (47.8 to 61.1) | 55.7 (43.7 to 57.2) | 0.43 (0.43 to 0.43) |

The same with a card that slept most of the time (675 MHz in the middle, 180 to 2,295, mostly PCIe 1.0):

One addition:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0005 (0.0005 to 0.0008) | 0.066 (0.063 to 0.071) | 0.034 (0.031 to 0.037) | 0.030 (0.028 to 0.032) |
| 1,000 | 0.0014 (0.0011 to 0.0025) | 0.057 (0.055 to 0.062) | 0.029 (0.029 to 0.030) | 0.031 (0.025 to 0.034) |
| 10,000 | 0.010 (0.0060 to 0.013) | 0.085 (0.081 to 0.093) | 0.042 (0.040 to 0.047) | 0.030 (0.028 to 0.036) |
| 100,000 | 0.092 (0.083 to 0.11) | 0.48 (0.35 to 0.54) | 0.18 (0.17 to 0.20) | 0.028 (0.026 to 0.032) |
| 1,000,000 | 1.18 (0.83 to 1.36) | 3.72 (3.46 to 5.48) | 1.71 (1.67 to 3.25) | 0.067 (0.035 to 0.074) |
| 10,000,000 | 28.9 (22.3 to 44.7) | 72.1 (69.3 to 76.7) | 56.2 (53.3 to 61.8) | 0.68 (0.61 to 0.87) |

The mean of 9 neighbours:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0012 (0.0011 to 0.0019) | 0.069 (0.068 to 0.079) | 0.035 (0.032 to 0.036) | 0.036 (0.029 to 0.038) |
| 1,000 | 0.0071 (0.0070 to 0.010) | 0.061 (0.059 to 0.071) | 0.030 (0.028 to 0.033) | 0.026 (0.025 to 0.030) |
| 10,000 | 0.066 (0.062 to 0.089) | 0.10 (0.098 to 0.12) | 0.044 (0.041 to 0.051) | 0.030 (0.029 to 0.033) |
| 100,000 | 0.60 (0.45 to 8.73) | 0.70 (0.63 to 0.78) | 0.21 (0.19 to 0.28) | 0.031 (0.027 to 0.035) |
| 1,000,000 | 3.77 (2.29 to 6.09) | 6.46 (4.85 to 10.2) | 1.74 (1.66 to 3.67) | 0.043 (0.036 to 0.055) |
| 10,000,000 | 40.7 (36.4 to 66.7) | 88.4 (67.3 to 105) | 56.3 (49.1 to 70.9) | 1.81 (1.75 to 1.84) |

A hash with 16 multiplications:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0014 (0.0011 to 0.0016) | 0.071 (0.064 to 0.071) | 0.036 (0.032 to 0.037) | 0.034 (0.028 to 0.037) |
| 1,000 | 0.0083 (0.0068 to 0.0089) | 0.062 (0.056 to 0.066) | 0.032 (0.028 to 0.033) | 0.032 (0.026 to 0.033) |
| 10,000 | 0.074 (0.061 to 0.078) | 0.090 (0.082 to 0.098) | 0.043 (0.040 to 0.050) | 0.033 (0.028 to 0.034) |
| 100,000 | 1.30 (0.43 to 2.93) | 0.75 (0.49 to 1.13) | 0.20 (0.18 to 0.29) | 0.030 (0.028 to 0.033) |
| 1,000,000 | 2.25 (1.75 to 4.51) | 4.60 (3.43 to 7.37) | 1.76 (1.66 to 5.26) | 0.041 (0.036 to 0.085) |
| 10,000,000 | 34.9 (33.3 to 45.1) | 73.6 (69.7 to 79.9) | 55.7 (53.4 to 63.5) | 0.68 (0.44 to 0.87) |

1,000 rounds of a loop:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.017 (0.017 to 0.021) | 0.071 (0.060 to 0.073) | 0.034 (0.030 to 0.037) | 0.031 (0.029 to 0.035) |
| 1,000 | 0.17 (0.17 to 0.20) | 0.19 (0.058 to 0.23) | 0.030 (0.029 to 0.032) | 0.032 (0.026 to 0.038) |
| 10,000 | 0.51 (0.43 to 0.59) | 0.30 (0.23 to 0.48) | 0.051 (0.044 to 0.057) | 0.031 (0.026 to 0.035) |
| 100,000 | 3.18 (2.59 to 9.08) | 0.78 (0.58 to 0.96) | 0.20 (0.18 to 0.21) | 0.034 (0.034 to 0.038) |
| 1,000,000 | 31.2 (27.6 to 57.9) | 5.22 (3.48 to 6.92) | 1.75 (1.64 to 4.65) | 0.070 (0.064 to 0.089) |
| 10,000,000 | 342 (292 to 390) | 70.7 (65.3 to 77.7) | 54.3 (49.2 to 61.8) | 0.74 (0.51 to 0.92) |

The same after 17 ms without work before each run (`speed 17`). The card was at 345 MHz in the middle (180 to 1,447), its bus mostly at PCIe 1.0:

One addition:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0077 (0.0046 to 0.0088) | 0.46 (0.22 to 0.62) | 0.049 (0.032 to 0.061) | 0.61 (0.15 to 3.06) |
| 1,000 | 0.0095 (0.0049 to 0.012) | 0.43 (0.27 to 0.93) | 0.038 (0.033 to 0.046) | 0.33 (0.088 to 2.48) |
| 10,000 | 0.021 (0.016 to 0.025) | 0.40 (0.23 to 0.75) | 0.056 (0.039 to 0.063) | 0.32 (0.15 to 0.61) |
| 100,000 | 0.16 (0.14 to 0.27) | 0.80 (0.39 to 0.86) | 0.22 (0.11 to 0.31) | 0.52 (0.23 to 2.82) |
| 1,000,000 | 1.71 (1.00 to 2.76) | 3.47 (1.31 to 5.55) | 1.72 (0.69 to 1.74) | 0.39 (0.23 to 0.90) |
| 10,000,000 | 29.2 (22.9 to 48.5) | 73.6 (51.8 to 87.3) | 60.0 (45.2 to 70.7) | 0.83 (0.28 to 1.17) |

The mean of 9 neighbours:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0065 (0.0045 to 0.0078) | 0.49 (0.28 to 2.24) | 0.052 (0.038 to 0.060) | 0.56 (0.22 to 2.64) |
| 1,000 | 0.017 (0.014 to 0.019) | 0.39 (0.28 to 0.56) | 0.045 (0.040 to 0.050) | 0.60 (0.14 to 2.49) |
| 10,000 | 0.099 (0.095 to 0.21) | 0.39 (0.26 to 1.61) | 0.056 (0.042 to 0.062) | 0.53 (0.062 to 0.64) |
| 100,000 | 0.66 (0.55 to 2.75) | 0.97 (0.37 to 1.83) | 0.22 (0.11 to 0.27) | 0.32 (0.19 to 0.56) |
| 1,000,000 | 2.83 (2.25 to 3.22) | 5.02 (1.68 to 5.37) | 1.73 (0.69 to 1.76) | 0.57 (0.23 to 0.63) |
| 10,000,000 | 44.8 (37.8 to 60.9) | 83.5 (47.7 to 89.1) | 56.5 (32.1 to 63.3) | 2.23 (0.38 to 2.39) |

A hash with 16 multiplications:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.0071 (0.0046 to 0.0089) | 0.39 (0.24 to 0.54) | 0.043 (0.034 to 0.051) | 0.28 (0.13 to 0.55) |
| 1,000 | 0.018 (0.015 to 0.018) | 0.39 (0.19 to 0.94) | 0.045 (0.036 to 0.048) | 0.31 (0.18 to 0.36) |
| 10,000 | 0.081 (0.076 to 0.089) | 0.31 (0.26 to 0.62) | 0.048 (0.040 to 0.074) | 0.25 (0.19 to 0.60) |
| 100,000 | 2.16 (0.59 to 3.25) | 0.40 (0.30 to 1.37) | 0.12 (0.11 to 0.24) | 0.25 (0.16 to 0.55) |
| 1,000,000 | 2.62 (2.44 to 3.38) | 1.47 (1.29 to 3.84) | 0.80 (0.67 to 1.73) | 0.26 (0.16 to 0.69) |
| 10,000,000 | 47.9 (33.5 to 67.7) | 73.3 (51.7 to 78.5) | 57.4 (47.4 to 67.9) | 0.50 (0.35 to 3.30) |

1,000 rounds of a loop:

| Items | The processor | The card, there and back | Reading a result | The card, if everything stays there |
| --- | ---: | ---: | ---: | ---: |
| 100 | 0.025 (0.023 to 0.027) | 0.55 (0.26 to 0.88) | 0.044 (0.032 to 0.067) | 0.21 (0.16 to 0.59) |
| 1,000 | 0.19 (0.19 to 0.20) | 0.29 (0.20 to 0.63) | 0.040 (0.032 to 0.067) | 0.22 (0.13 to 0.48) |
| 10,000 | 1.22 (0.63 to 3.48) | 0.30 (0.19 to 0.60) | 0.046 (0.042 to 0.067) | 0.22 (0.088 to 0.49) |
| 100,000 | 4.93 (2.90 to 8.44) | 0.51 (0.38 to 0.85) | 0.16 (0.10 to 0.22) | 0.25 (0.20 to 0.60) |
| 1,000,000 | 42.3 (29.5 to 58.0) | 2.19 (1.38 to 3.98) | 1.21 (0.67 to 1.77) | 0.28 (0.24 to 0.56) |
| 10,000,000 | 474 (340 to 663) | 70.2 (53.8 to 74.1) | 57.9 (49.0 to 65.3) | 0.93 (0.80 to 1.33) |

The first time that a program uses a kernel on the card (`speed start`):

| Kernel | The driver has kept | Connecting | The first run | The second run |
| --- | --- | ---: | ---: | ---: |
| One addition | nothing | 344 (298 to 367) | 10.4 (6.71 to 15.8) | 0.055 (0.053 to 0.061) |
| One addition | the shaders | 114 (73.4 to 140) | 3.07 (1.76 to 12.4) | 0.061 (0.056 to 0.067) |
| The mean of 9 neighbours | nothing | 272 (265 to 284) | 15.4 (15.3 to 15.9) | 0.057 (0.055 to 0.060) |
| The mean of 9 neighbours | the shaders | 63.8 (58.9 to 71.8) | 2.01 (1.69 to 2.43) | 0.058 (0.056 to 0.068) |
| A hash with 16 multiplications | nothing | 296 (276 to 321) | 6.67 (6.41 to 7.57) | 0.053 (0.052 to 0.059) |
| A hash with 16 multiplications | the shaders | 61.6 (58.1 to 65.3) | 1.59 (1.54 to 1.74) | 0.054 (0.052 to 0.064) |
| 1,000 rounds of a loop | nothing | 299 (267 to 359) | 31.2 (30.1 to 34.1) | 0.056 (0.054 to 0.067) |
| 1,000 rounds of a loop | the shaders | 68.1 (59.8 to 100) | 1.95 (1.57 to 2.24) | 0.063 (0.054 to 0.49) |
