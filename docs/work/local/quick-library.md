# A library that is built quickly

Status: working
Updated: 2026-12-30 03:42 UTC
Paths: crates/mosaic_rt/tools/build.py, crates/mosaic_c/src/whole/library.rs, docs/guide/19-shipping.md

The owner found native builds slow. Nearly all of the time is the first build, which compiles Mosaic's own library, `mosaic_rt`. `--develop` built it in the same way as for a finished program: all of it optimized at once, on one thread, with the standard library of Rust.

## What is there

`mosaic build --develop` takes a level of its own now, `develop` of `tools/build.py`: 16 parts at a time, no optimization across crates, the finished standard library, and what was compiled before is kept. Layout, painting and text are still optimized, so that programs don't feel slow. Everything without `--develop` is built as before, and so are pages and tests.

## Measured

With 4 threads, on Linux:

| | Before | With `develop` |
| --- | --: | --: |
| The library alone, the first time | 110 s | 39.5 s |
| The library after a change in `mosaic_layout` | not measured | 1.2 s |
| `mosaic build` of a box for Linux, terminals and the web, the first time | 103 s without `--develop` | 58 s |
| The same again | | 1.3 s |
| Size of the program for Linux | 3.0 MB | 23.9 MB |

One run each, and other programs were being compiled beside some of them.

## Open

- macOS and Windows: only the way of building is the same there. Nobody has measured it.
- The first build of a finished program takes as long as before. A finished library that comes with `mosaic` would save it, which `docs/work/local/machine-code.md` has as a question for the owner.
