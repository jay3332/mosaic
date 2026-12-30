# Mosaic against Slint

Written by `compare.mjs`, not by hand. Less is better in every line. A number is the middle of all rounds, and the small ones behind it are the lowest and the highest. "Takes less" says who does, and how many times as much the other one takes. Where rounds of both overlap, it is too close to say, and with one or two rounds also if it is less than 1.5 times. Slint can be made and used in several ways, and for each number the best one counts.

**The processor painted everything, on a private display without a real refresh rate.** So nothing here says how both do with a graphics card.

| Lines where | Mosaic takes less | Slint takes less | both are the same, or too close to say |
| --- | ---: | ---: | ---: |
| Size | 3 of 3, 3.2 to 3.6 times |  |  |
| Start | 6 of 6, 2.3 to 7.6 times |  |  |
| Memory | 4 of 4, 2.2 times |  |  |
| Doing nothing | 1 of 7, 2.2 times |  | 6 of 7 |
| Typing | 3 of 3, 1.9 to 2.5 times |  |  |
| Scrolling | 3 of 5, 2.3 to 2.8 times | 1 of 5, 1.3 times | 1 of 5 |
| Preview | 10 of 10, 1.7 to 10.8 times |  |  |
| Editor | 2 of 18, 1.9 to 4.9 times | 12 of 18, 1.7 to 76.9 times | 4 of 18 |
| The compiler alone | 7 of 8, 1.4 to 8.5 times |  | 1 of 8 |

Slint takes less here, and its number comes first:

- Scrolling, Rows: how uneven the time between two pictures is, ms: 1.5 <sub>1.4 – 1.5</sub> against 1.9 <sub>1.8 – 3.1</sub>. Without a real refresh, the X server makes one up from the moment when it is asked. Mosaic asks when it has drawn, which takes now more and now less time, and Slint paints by a timer of its own. Only a real display can say which one is even there.
- Editor, from opening it until a mistake is known in a file that nobody opened, ms: 71 <sub>67 – 80</sub> against 121 <sub>121 – 146</sub> with 100 components.
- Editor, from a key until its mistake is known, in a screen, ms: 1.7 <sub>1.6 – 2.0</sub> against 93.1 <sub>89.7 – 95.3</sub> with 100 components, 2.7 against 209.6 with 1,000 components. Mosaic's server checks the whole package again 25 ms after the last key, and only then says what is wrong.
- Editor, the same in what nearly everything uses, ms: 7.9 <sub>7.5 – 14.2</sub> against 91.2 <sub>86.4 – 93.6</sub> with 100 components, 88.8 against 221.3 with 1,000 components.
- Editor, the same in another file that uses it, ms: 10.4 <sub>8.8 – 10.4</sub> against 89.1 <sub>87.9 – 93.3</sub> with 100 components, 93.2 against 227.5 with 1,000 components.
- Editor, completion after a dot, ms: 2.6 <sub>2.2 – 3.8</sub> against 10.1 <sub>7.8 – 11.1</sub> with 100 components.
- Editor, renaming a property that many files set, ms: 2.7 <sub>2.1 – 2.8</sub> against 26.8 <sub>26.2 – 27.1</sub> with 100 components, 21.4 against 207.8 with 1,000 components. Mosaic's server checks all files that have the name twice, as they are and as they will be, to say so if the new name means something else there.
- Editor, memory at the end, MB: 35 <sub>34 – 35</sub> against 87 <sub>86 – 88</sub> with 100 components, 129 against 242 with 1,000 components.

## Small programs

[The README](README.md#the-programs) says what the counter, the to-do list and the 10,000 rows do, and how each number is taken. "Slint with the same in it" is `slint-software`: like Mosaic's programs, it has X11, Wayland and support for screen readers in it, and paints with the processor. "The smallest" is `slint-software-least-z`, without the last two.

### Size

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Counter: size, MB | 2.76 | 14.08 | Mosaic, 5.1 times | 8.77 | Mosaic, 3.2 times | the smallest |
| To do: size, MB | 2.82 | 15.84 | Mosaic, 5.6 times | 10.18 | Mosaic, 3.6 times | the smallest |
| Rows: size, MB | 2.79 | 15.65 | Mosaic, 5.6 times | 10.07 | Mosaic, 3.6 times | the smallest |

### Start

3 rounds, with 3 starts of each program in every one.

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Counter: first picture, ms | 19 <sub>17 – 21</sub> | 44 <sub>43 – 77</sub> | Mosaic, 2.3 times | 44 <sub>43 – 77</sub> | Mosaic, 2.3 times | the same |
| To do: first picture, ms | 19 <sub>17 – 21</sub> | 47 <sub>42 – 84</sub> | Mosaic, 2.5 times | 46 <sub>44 – 54</sub> | Mosaic, 2.4 times | the smallest |
| Rows: first picture, ms | 20 <sub>17 – 26</sub> | 53 <sub>45 – 75</sub> | Mosaic, 2.6 times | 49 <sub>47 – 55</sub> | Mosaic, 2.4 times | the smallest |
| Counter: processor time until the first picture, ms | 5.9 <sub>5.0 – 7.0</sub> | 44.7 <sub>43.7 – 59.6</sub> | Mosaic, 7.6 times | 44.7 <sub>43.7 – 59.6</sub> | Mosaic, 7.6 times | the same |
| To do: processor time until the first picture, ms | 6.3 <sub>5.5 – 7.0</sub> | 47.0 <sub>43.9 – 63.3</sub> | Mosaic, 7.5 times | 47.0 <sub>43.9 – 63.3</sub> | Mosaic, 7.5 times | the same |
| Rows: processor time until the first picture, ms | 6.9 <sub>6.5 – 8.4</sub> | 54.7 <sub>47.4 – 66.0</sub> | Mosaic, 7.9 times | 50.4 <sub>48.3 – 60.3</sub> | Mosaic, 7.3 times | the smallest |

### Memory

1 to 3 rounds.

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Counter: memory, MB | 4.8 | 12.7 | Mosaic, 2.7 times | 10.3 | Mosaic, 2.2 times | the smallest |
| To do: memory, MB | 5.2 | 14.5 | Mosaic, 2.8 times | 11.4 | Mosaic, 2.2 times | the smallest |
| Rows: memory, MB | 5.7 | 16.2 | Mosaic, 2.8 times | 12.7 | Mosaic, 2.2 times | the smallest |
| Rows: memory after scrolling, MB | 5.8 <sub>5.6 – 5.8</sub> | 15.7 <sub>15.7 – 16.1</sub> | Mosaic, 2.7 times | 12.7 <sub>12.5 – 12.8</sub> | Mosaic, 2.2 times | the smallest |

### Doing nothing

1 round.

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Counter: processor time, ms per second | 0.00 | 0.00 | the same | 0.00 | the same | the same |
| To do: processor time, ms per second | 0.00 | 0.00 | the same | 0.00 | the same | the same |
| Rows: processor time, ms per second | 0.00 | 0.00 | the same | 0.00 | the same | the same |
| Counter: threads that wake up, per second | 0.0 | 0.0 | the same | 0.0 | the same | the same |
| To do: threads that wake up, per second | 0.0 | 0.0 | the same | 0.0 | the same | the same |
| Rows: threads that wake up, per second | 0.0 | 0.0 | the same | 0.0 | the same | the same |
| Rows: processor time with a caret that blinks, ms per second | 0.30 | 0.64 | Mosaic, 2.2 times | 0.64 | Mosaic, 2.2 times | the same |

### Typing

3 rounds.

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rows: processor time for a key, ms | 1.08 <sub>0.97 – 1.13</sub> | 2.74 <sub>2.66 – 2.75</sub> | Mosaic, 2.5 times | 2.74 <sub>2.66 – 2.75</sub> | Mosaic, 2.5 times | the same |
| Rows: from a key until the list has changed, ms | 1.3 <sub>1.2 – 1.4</sub> | 2.3 <sub>2.3 – 2.4</sub> | Mosaic, 1.9 times | 2.3 <sub>2.3 – 2.4</sub> | Mosaic, 1.9 times | the same |
| Rows: the same, 95th percentile, ms<sup>1</sup> | 2.0 <sub>1.8 – 2.0</sub> | 13.0 <sub>10.5 – 14.3</sub> | Mosaic, 6.6 times | 13.0 <sub>12.5 – 13.9</sub> | Mosaic, 6.5 times | the smallest |

### Scrolling

3 rounds.

|  | Mosaic | Slint with the same in it | Takes less | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rows: processor time for a refresh, ms | 0.42 <sub>0.42 – 0.45</sub> | 1.16 <sub>1.12 – 1.17</sub> | Mosaic, 2.8 times | 1.16 <sub>1.12 – 1.17</sub> | Mosaic, 2.8 times | the same |
| Rows: the same, 99th percentile, ms | 1.01 <sub>0.93 – 1.24</sub> | 2.32 <sub>2.29 – 2.36</sub> | Mosaic, 2.3 times | 2.32 <sub>2.29 – 2.36</sub> | Mosaic, 2.3 times | the same |
| Rows: from one notch of the wheel until the list moves, ms<sup>2</sup> | 0.7 <sub>0.6 – 0.7</sub> | 17.2 <sub>17.1 – 17.4</sub> | Mosaic, 25.8 times | 17.2 <sub>17.1 – 17.4</sub> | Mosaic, 25.8 times | the same |
| Rows: how uneven the time between two pictures is, ms | 1.9 <sub>1.8 – 3.1</sub> | 1.5 <sub>1.4 – 1.5</sub> | **Slint, 1.3 times** | 1.5 <sub>1.4 – 1.5</sub> | **Slint, 1.3 times** | the same |
| Rows: pictures that come late, % | 0.0 | 0.0 | the same | 0.0 | the same | its defaults |

## Large projects

One interface in both languages, with a file for each component. [Its README](../large/README.md) says what is in it, how each number is taken, and what the ways of Slint are.

### Preview

100 components: 3 rounds. 1,000 components: 1 round.

|  | Components | Mosaic | Slint at its best | Takes less | Its best is |
| --- | ---: | ---: | ---: | ---: | ---: |
| from the start until the complete picture, ms | 100 | 113 <sub>112 – 121</sub> | 296 <sub>272 – 303</sub> | Mosaic, 2.6 times | software |
|  | 1,000 | 354 | 2,721 | Mosaic, 7.7 times | software |
| from saving a screen until the new picture, ms | 100 | 116 <sub>98 – 169</sub> | 294 <sub>276 – 314</sub> | Mosaic, 2.5 times | software |
|  | 1,000 | 517 <sub>452 – 583</sub> | 5,593 <sub>5,519 – 5,667</sub> | Mosaic, 10.8 times | software |
| from saving what nearly everything uses until the new picture, ms | 100 | 122 <sub>114 – 128</sub> | 284 <sub>266 – 336</sub> | Mosaic, 2.3 times | software |
|  | 1,000 | 490 <sub>394 – 586</sub> | 5,126 <sub>4,876 – 5,376</sub> | Mosaic, 10.5 times | software |
| memory after the start, MB | 100 | 67 <sub>64 – 68</sub> | 111 <sub>111 – 112</sub> | Mosaic, 1.7 times | software |
|  | 1,000 | 158 | 780 | Mosaic, 4.9 times | software |
| memory after four changes, MB | 100 | 83 <sub>81 – 83</sub> | 176 <sub>176 – 177</sub> | Mosaic, 2.1 times | software |
|  | 1,000 | 234 | 1,396 | Mosaic, 6.0 times | software |

### Editor

100 components: 3 rounds. 1,000 components: 1 round.

|  | Components | Mosaic | Slint | Takes less |
| --- | ---: | ---: | ---: | ---: |
| from opening the project until the first answer, ms | 100 | 38 <sub>38 – 47</sub> | 73 <sub>68 – 81</sub> | Mosaic, 1.9 times |
|  | 1,000 | 62 | 302 | Mosaic, 4.9 times |
| from opening it until a mistake is known in a file that nobody opened, ms | 100 | 121 <sub>121 – 146</sub> | 71 <sub>67 – 80</sub> | **Slint, 1.7 times** |
|  | 1,000 | 285 | 281 | too close to say |
| to a definition in another file, ms | 100 | 0.4 <sub>0.3 – 0.6</sub> | 0.4 <sub>0.4 – 0.5</sub> | too close to say |
|  | 1,000 | 0.5 | 0.6 | too close to say |
| from a key until its mistake is known, in a screen, ms | 100 | 93.1 <sub>89.7 – 95.3</sub> | 1.7 <sub>1.6 – 2.0</sub> | **Slint, 55.4 times** |
|  | 1,000 | 209.6 | 2.7 | **Slint, 76.9 times** |
| the same in what nearly everything uses, ms | 100 | 91.2 <sub>86.4 – 93.6</sub> | 7.9 <sub>7.5 – 14.2</sub> | **Slint, 11.5 times** |
|  | 1,000 | 221.3 | 88.8 | **Slint, 2.5 times** |
| the same in another file that uses it, ms | 100 | 89.1 <sub>87.9 – 93.3</sub> | 10.4 <sub>8.8 – 10.4</sub> | **Slint, 8.6 times** |
|  | 1,000 | 227.5 | 93.2 | **Slint, 2.4 times** |
| completion after a dot, ms | 100 | 10.1 <sub>7.8 – 11.1</sub> | 2.6 <sub>2.2 – 3.8</sub> | **Slint, 3.9 times** |
|  | 1,000 | 9.7 | 10.6 | too close to say |
| renaming a property that many files set, ms | 100 | 26.8 <sub>26.2 – 27.1</sub> | 2.7 <sub>2.1 – 2.8</sub> | **Slint, 9.8 times** |
|  | 1,000 | 207.8 | 21.4 | **Slint, 9.7 times** |
| memory at the end, MB | 100 | 87 <sub>86 – 88</sub> | 35 <sub>34 – 35</sub> | **Slint, 2.5 times** |
|  | 1,000 | 242 | 129 | **Slint, 1.9 times** |

### The compiler alone

100 components: 3 rounds. 1,000 components: 1 round.

|  | Components | Mosaic | Slint | Takes less |
| --- | ---: | ---: | ---: | ---: |
| looking for mistakes, ms | 100 | 76 <sub>75 – 78</sub> | 203 <sub>203 – 215</sub> | Mosaic, 2.7 times |
|  | 1,000 | 345 | 2,929 | Mosaic, 8.5 times |
| its memory at most, MB | 100 | 49 | 94 | Mosaic, 1.9 times |
|  | 1,000 | 112 | 759 | Mosaic, 6.8 times |
| writing code, ms<sup>3</sup> | 100 | 196 <sub>193 – 197</sub> | 255 <sub>248 – 255</sub> | Mosaic, 1.3 times |
|  | 1,000 | 5,140 | 3,534 | too close to say |
| its memory at most, MB | 100 | 71 | 102 | Mosaic, 1.4 times |
|  | 1,000 | 171 | 870 | Mosaic, 5.1 times |

<sup>1</sup> Under X11, Slint paints by a timer: what changes within 16 ms after a picture waits until they are over. So this says when a key came, and little about work.<br>
<sup>2</sup> One refresh of 16 ms by design: Slint lets a list glide for 180 ms, and its first picture is the beginning of that movement, where nothing has moved yet.<br>
<sup>3</sup> Mosaic writes a web page that is finished, and Slint C++ that still has to be compiled.

## What has no number

- Not measured yet in these rounds: Builds for development, Builds for release, projects with 5,000 components.
- A preview in the editor that follows each key, also before somebody saves. Slint has one, and Mosaic doesn't yet.
- Programs that paint with a graphics card, and programs under Wayland. The private display has neither.
- macOS and Windows.
- Slint's viewer and compiler with 5,000 components, because they need more than the 4 GB that one program may have here. Its builds with 1,000 weren't tried: with 100 components rustc needs 1.7 GB already.

## How it was measured

### Small programs

**These are not numbers to quote:** the processor painted everything, because there is no graphics card; the display was a virtual one without a refresh rate; other work ran on the computer at the same time; some programs were only measured once.

- When: 2026-12-25 16:12 UTC to 2026-12-25 16:24 UTC
- System: Ubuntu 22.04.5 LTS, x64
- Computer: 32 × Intel(R) Xeon(R) w5-2465X, with 453 fonts
- Display: a virtual display without a refresh rate (Xvfb), 1 pixel per point. Painted by: llvmpipe (LLVM 15.0.7, 256 bits)
- Other work on the computer, looked for in the pauses between programs: some
- Rounds: 1 to 3, in another order each time. Every number is the median, and the small ones are the lowest and the highest round
- Note: 12 of 32 threads at low priority, 6 of them for the measuring alone while times were taken. Slint with its defaults and the smallest one are from before two corrections: their crate `blocking` still had its mistake, so what they do when nothing happens is left out, and the smallest one still had its tables for unwinding, 7 to 8 % of it
- Versions: Mosaic: dd9724077; Slint: 1.19.1; Slint, software: 1.19.1; Slint, software, only X11, without accessibility and tables for unwinding, opt-level "z": 1.19.1
- With: `node run.mjs --virtual --no-build --only size --samples 1 --add --toolkits mosaic,slint,slint-software,slint-software-least-z`, `node run.mjs --virtual --no-build --only start,scroll,type --samples 1 --add --toolkits mosaic,slint,slint-software,slint-software-least-z`, `node run.mjs --virtual --no-build --only idle --samples 1 --add --toolkits mosaic,slint-software`, `node run.mjs --virtual --no-build --only idle --samples 1 --add --toolkits slint,slint-software-least-z`

### Large projects

- 2026-12-25, Intel(R) Xeon(R) w5-2465X, 6 of 32 threads at low priority, mosaic 0.1.0, slint-viewer 1.19.1, rustc 1.101.0, clang version 23.1.7, Mosaic dd972407 from the workflow of GitHub, without link-time optimization: `node measure.mjs <folder> preview editor check --add` with 100 and 1,000 components
