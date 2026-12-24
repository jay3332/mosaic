# Frames with Metal that don't wait
Status: ready
Updated: 2026-12-24 22:34 UTC
Paths: `crates/mosaic_gpu/src/window/metal.rs`. It comes after `local/metal-2` and contains it

## Done
Found with [`real-windows`](../board.md#real-windows), and wrong since `local/metal`. A layer of Metal has three pictures. If a program that animates once fell behind, all three were in use, and stayed so: with every picture of the display, one was freed and one was painted. Then

- the main thread did nothing but wait, 8.3 of 8.3 ms with 120 Hz;
- the main queue stood still for up to six seconds. Input still came through, but everything that the system or a library sends there didn't;
- everything was seen a picture or two later than it could be.

Now one frame is left out when a picture took more than 2 ms to get, at most every half second. That makes room for good. If it doesn't, painting is too slow, and waiting is right.

| Display | Seen after the frame began | Latest block of the main queue |
| --- | --- | --- |
| Built-in, 120 Hz | 40 ms before, 25 to 29 now | 999 ms before, 10 now |
| 4K, 60 Hz | 66 ms before, 33 now | 5 ms or less before and now |
| 144 Hz | 21 to 24 ms before, 19 to 26 now | 45 ms before, 51 now |

Each number is from one run of 8 seconds of the probe with `PROBE_ANIMATE=1`, on an M1 Max with other work running.

## How it was tested
- When each picture was really shown, asked from the system (`presentedTime`): as many as before, and none is dropped after the start. This mattered. The first attempt left out frames while two pictures were on their way. It looked perfect from inside, and showed 40 pictures a second instead of 60.
- `one_frame_is_left_out_after_waiting` tests the rule. All tests of `mosaic_gpu` for release and with the checks of Metal, and clippy for it and `mosaic_shell`.

Not tested: iOS, where it compiles; a program that is really too slow for its display, apart from the rule.

## Questions
None.

## For others
Nothing.
