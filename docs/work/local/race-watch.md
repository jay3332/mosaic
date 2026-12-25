# The system tells when a file changes
Status: working
Updated: 2026-12-25 13:55 UTC
Paths: `crates/mosaic_watch` (new), `crates/mosaic_tools/src/watch.rs`, `Orders` in `crates/mosaic_preview/src/source.rs`

`mosaic run` and `mosaic check --watch` look at all files again and again, with a pause that is 50 times as long as a look. So they begin up to half a second after a file was saved with 1,000 files, and up to 6 seconds with 5,000, and they use the processor while nothing happens. Point 2 of [the report of `race`](https://github.com/jay3332/mosaic/blob/local/race/docs/work/local/race.md#for-others).

## Done
Nothing yet. The plan: a small crate that calls inotify, FSEvents and `ReadDirectoryChangesW`, and says where something may have happened. The looks stay as they are, and where the system can't tell everything, as on network disks, looking again and again goes on.

## How it was tested
## Questions
None yet.

## For others
