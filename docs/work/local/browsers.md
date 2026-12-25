# Every example in Firefox and Safari
Status: working
Updated: 2026-12-25 15:32 UTC
Paths: this report; `crates/mosaic_js/tests` where they start a browser; small corrections in `crates/mosaic_js/src/css` and `crates/mosaic_js/runtime`; `docs/design/css-mapping.md`; a job in `.github/workflows/whole.yml`

On [the fourth machine](machine-4.md). It begins at `local/direction`, which corrects some places in the same files.

## Done

- `MOSAIC_ENGINE=firefox`, `webkit` or `safari` runs the tests that need a browser there, with WebDriver in place of Playwright. So real Safari can do the same steps, and each engine says itself which role and label something has.
