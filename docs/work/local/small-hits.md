# What is too small to hit in space

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 08:11 UTC
Paths: `crates/mosaic_scene/src/dump/{controls,problems}.rs`, `crates/mosaic_interp/tests/space.rs`

## Done

- `mosaic render`, `mosaic audit` and tests said of each `Mesh` that can be pressed that it is "0x0px, too small to hit", because things have no box in the window. Now what counts is the box around its picture, which is also where assistive technology finds it. One that can't be seen says nothing.
- A thing that really is small gets words of its own: how large it is in the picture, and that it, the scene or the zoom can be larger. `pad` and `min_width` are nothing for a thing.

## How it was tested

A test for it is `only_small_things_are_too_small_to_hit` in `mosaic_interp --test space`. Nothing of this was compiled or run yet.

## Questions

None.

## For others

None.
