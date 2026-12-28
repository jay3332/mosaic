# The fonts of the system, found faster
Status: ready
Updated: 2026-12-25 13:12 UTC
Paths: `crates/mosaic_text/src/font/system.rs`, `list` in `db.rs` beside it, one line in `outline.rs`

## Done
Every program looks for the font of the system when it starts, and for this it needs the names of all font files. With 453 of them in 73 folders this takes 1.5 ms now instead of 2.2, when it is done again and again.

In a real program, the counter of `bench/native`, the processor time until the first picture goes from 6.2 to 5.6 ms. The picture doesn't come earlier: 17.6 ms after the start, before and now. A program in C that only opens a window and paints it once needs 15 ms there too, and 1 ms of processor time.

- `walk` asks the system once about each folder. `canonicalize` asked about each part of its path.
- The names of files are compared with a family without making a string for each.
- Paths aren't copied to find out which ones were there before, since there are none the first time.
- One line in `outline.rs` is written as clippy of Rust 1.101 wants it. It has nothing to do with the rest.

On Windows, `canonicalize` stays: without it, the standard library has no way to say which folder it is.

## How it was tested
On Linux, with an Intel Xeon w5-2465X and Rust 1.101:

- `cargo test -p mosaic_text`: all 115 pass. Among them is one with links that lead back to their own folder, `directories_that_contain_themselves`.
- `cargo clippy -p mosaic_text --all-targets -- -D warnings` finds nothing.
- The time is from a small program that calls `FontDb::system()` and `find` 300 times, built with `--release`. Before and after in turns, five times each, the medians were 2.09 to 2.31 ms before and 1.45 to 1.59 ms after. `strace -c` counts 987 calls of the system for each search before, and 665 after.
- The counter was made with `mosaic build` at the level `balanced`, once with this library and once with that of `local/race-frames`, which has the old way to the fonts and only differs in what comes after the first picture. Both were started on a virtual display with the probe of `bench/native`. In each of 100 rounds, both programs and a copy of each were started in turns. The new way takes 0.46 ms less in the middle, and less in 79 of the 100 rounds. A program and its own copy differ by 0.02 ms. For the time to the first picture, the new way was earlier in 48 of the 100, so there is no difference. 6 of 32 threads were for this alone.
- The workflow `try.yml` with `mosaic_text`: the tests pass on Linux (run 51782119635, and 51790284590 with the shared branch of 13:10 UTC), macOS (51782122498) and Windows (51782125192).

Not tried: how long it takes on macOS, which goes the same way as Linux now.

## Questions
None.

## For others
Nothing.
