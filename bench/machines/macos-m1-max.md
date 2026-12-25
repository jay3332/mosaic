# macOS 26.3.1, Apple M1 Max

Ten cores, 120 Hz, a display of scale 2, 25 December 2026. Nobody used the computer and nothing was built. Spotlight worked beside it: about 77% of the processor was idle, with a load average of 15 to 30. Everything was measured in two passes half an hour apart, each three times. Numbers are the median of the six runs, with the least and the greatest.

Mosaic is at `145ef2eb`, unless it says something else.

## The budgets of the design

From [Performance budgets](../../docs/design/architecture.md#performance-budgets).

| What | Budget | Measured | |
|---|---|---|---|
| Lex and parse, one core | 1 M lines/s | 2.73 M lines/s (2.70 to 2.75) | met |
| Create 1,000 rows natively, scale 1 | 5 ms | 3.29 ms (3.25 to 3.40) | met |
| The same at scale 2 | 5 ms | 4.28 ms (4.24 to 4.42) | met |
| Update one text in a 10,000-node scene, to pixels | 1 ms | 0.054 ms at scale 2, without the pixels | probably met: painting one card of a window at scale 1 takes 0.048 ms on the processor |
| Prove one typical component | 10 ms | | not measured as a whole: no question of `solver-bench` has a median over 0.61 ms |
| Check 100,000 lines, recheck after one line, hello world in size and memory, the web | | | not measured |

The rows are measured in the scene, without a program and without a window.

## More of Mosaic

| What | Median | Least to greatest |
|---|---|---|
| Layout of 100,007 nodes | 6.12 ms | 6.10 to 6.14 |
| The same with another window width | 1.67 ms | 1.66 to 1.78 |
| Scroll 1,000 rows by 40 px, scale 2 | 0.49 ms | 0.48 to 0.51 |
| Change the theme of them, scale 2 | 1.29 ms | 1.27 to 1.70 |
| Show a lazy list of 1,000,000 rows, scale 2 | 2.60 ms | 2.54 to 2.69 |
| Create 100,000 views in one | 32.2 ms | 31.9 to 33.1 |
| Paint a window of 1920 × 1080 on the processor, one thread | 2.05 ms | 2.04 to 2.06 |
| The same with four threads | 0.75 ms | 0.75 to 0.76 |

At 120 Hz a frame has 8.3 ms.

`examples/glass.mos` in a window of 1920 × 1080 on the graphics card, at `60f3a60c`: a frame takes 2.94 ms until it is painted (2.85 to 3.05), the round glass alone 0.31 ms. The first frame with its shaders took 234 ms the first time and 8 to 13 ms in the five runs after it, so the system had probably kept them. On the processor the whole frame takes 3.0 s and the glass alone 51 ms.

## The interpreter, before and after `quick-interp`

One pass at a time, old and new in turns; the second pass is shown. C is `clang` with the same program.

| Program | Before | After | C |
|---|---|---|---|
| collatz | 332 ms | 164 ms | 16.1 ms |
| mix | 343 ms | 216 ms | 81.2 ms |
| fib | 238 ms | 169 ms | 8.3 ms |
| waves | 291 ms | 153 ms | 49.9 ms |
| sieve | 607 ms | 357 ms | 12.6 ms |
| bodies | 188 ms | 24.0 ms | 0.6 ms |
| words | 165 ms | 119 ms | 26.4 ms |
| 5,000 structs sorted by a tuple, 20 times | 357 ms | 14.4 ms | |
| powers | 501 ms | 67.7 ms | |

A start costs more than before: a program that does nothing takes 1,296 M instructions instead of 983 M (444 M instead of 314 M without optimizing). The two builds are not the same state of the shared branch, so this may come from the library, which has grown.

## AppKit and SwiftUI

**Not valid by the rule of the script**, which wants a load average of at most 2. All six runs agree within some percent, so they are shown as a first impression. These are the programs of [`bench/native`](../native/README.md) made with Apple's toolkits. There is no program of Mosaic in it yet, so this compares nothing with Mosaic.

| Second run of the second pass | First frame | Memory, idle | A key, main thread | A frame of scrolling, main thread |
|---|---|---|---|---|
| AppKit, counter | 154 ms | 18.7 MB | | |
| SwiftUI, counter | 176 ms | 20.3 MB | | |
| AppKit, todo | 216 ms | 22.4 MB | | |
| SwiftUI, todo | 226 ms | 25.0 MB | | |
| AppKit, rows | 198 ms | 23.8 MB | 23.4 ms | 2.63 ms |
| SwiftUI, rows | 209 ms | 24.6 MB | 23.2 ms | 3.05 ms |

Typing filters 10,000 rows.

## To take them again

`syntax/bench`, `layout/speed`, `scene/bench`, `paint/bench` and `solver/bench` are examples of their crates, built with `--release --example`. The programs of Apple's toolkits: `node bench/native/apps/appkit/shared/measure.mjs`.
