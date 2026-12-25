# Effects, part 3: `pixel` and effects in C
Status: working
Updated: 2026-12-25 10:05 UTC
Paths: `mosaic_c`, `mosaic_rt`, and this report

## WebGL on a graphics card
Asked for in `effects-2`, and tried once, for 29 seconds: the headless browser of the page tests with `--use-angle=metal` in the place of `--disable-gpu`, on an Apple M1 Max. WebGL called itself "ANGLE Metal Renderer: Apple M1 Max". Each page was opened a second time without WebGL, where `pixel` runs as JavaScript, which the tests of `effects-2` compare with the interpreter.

- `tests/pixels/shapes.mos` in three states, in a development and a release build: all seven drawings are at most 1 of 255 away from JavaScript, and that in at most 24 pixels of a drawing.
- `examples/glass.mos` at 900×620, a release build, before and after "Next song": at most 1 of 255 away, in 672 of the 32,400 pixels of the round glass or fewer, and in 27 of 558,000 of the evening or fewer.
- Stops are told in the console in the development build, with their places. Nothing else is said there, and nothing in the release build.
- The shader of the sky, for which the browser needs more than 7 minutes without a card, is no problem with one.
- Time to paint everything in `glass.mos` anew at 1920×1080, in a development build, until the second frame after it. Each shader runs twice there, because the first run looks for stops. The load average was about 70, from others.

| | least | middle | most |
|---|---|---|---|
| WebGL on the card, 200 times | 13.6 ms | 20.6 ms | 41.6 ms |
| JavaScript, 4 times | 2,008 ms | 2,031 ms | 2,046 ms |

## Done

## How it was tested

## Questions

## For others
