# Builds for the web that grow with the size of the project
Status: working
Updated: 2026-12-25 13:55 UTC
Paths: `crates/mosaic_js/src/css`

## Done
Nothing yet. `mosaic build --target web --develop` grows with the square of the project. With the projects of `bench/large` (branch `local/race`), rough times while other work ran on the same computer:

| components | time | processor time | memory |
|---|---|---|---|
| 100 | 0.4 s | 0.2 s | 70 MB |
| 300 | 1.1 s | 0.8 s | 92 MB |
| 1,000 | 13.8 s | 7.8 s | 169 MB |
| 2,000 | 50.6 s | 30.9 s | 283 MB |

## How it was tested
Not yet.

## Questions
None.

## For others
Nothing.
