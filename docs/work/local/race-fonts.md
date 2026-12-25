# The fonts of the system, found faster
Status: working
Updated: 2026-12-25 11:10 UTC
Paths: `crates/mosaic_text/src/font/system.rs`, `list` in `db.rs` beside it, one line in `outline.rs`

## Done
Every program looks for the font of the system when it starts, and for this it needs the names of all font files. With 453 of them in 73 folders this takes 1.5 ms now instead of 2.2. Until its first picture, the counter of `bench/native` needs about 6 ms of processor time in all.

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

Not tried: macOS, which takes the same way as Linux now, and Windows.

## Questions
None.

## For others
Nothing.
