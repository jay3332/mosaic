# The first picture of 1,000 rows

Status: working
Updated: 2026-12-25 12:35 UTC
Paths: `crates/mosaic_text`, `crates/mosaic_layout`, `crates/mosaic_scene` where it makes rows

On [the third machine](machine-3.md), a container with 4 cores where other tests run. So this counts instructions with valgrind, and measures times only beside each other.

## Done

Nothing yet: it measures first.

## How it was tested

## Questions

None.

## For others

## To go on

Count what 1,000 new rows cost, with `cargo run --release -p mosaic_scene --example bench` and callgrind.
