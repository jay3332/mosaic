# Hunting, second part: programs with views on the web

Status: working
Updated: 2026-12-25 13:13 UTC
Paths: `crates/mosaic_fuzz`, this report

On [the third machine](machine-3.md). Built on `local/hunt` and the shared branch of 12:53.

## Done

- **`page` and `page-dev`**, two more parts of `mosaic-fuzz` with the feature `js`: random programs with views as pages, for release and for development. The generator makes a page of their own tests, and Node plays them with the small stand-in for a browser that `mosaic_js/runtime/dom` has since today. What they print, and how they end, is compared with the model of turns and with the interpreter.

## How it was tested

## Questions

None.

## For others

## To go on

`CARGO_PROFILE_RELEASE_PANIC=unwind cargo build --release -p mosaic_fuzz --features js`, then `mosaic-fuzz run ui --from 2310000 --count 64 --parts interp,page`. Make each finding small with `mosaic-fuzz shrink ui <seed> --parts interp,page`.
