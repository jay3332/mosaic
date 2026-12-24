# Every state of the shared branch, on a Mac
Status: working
Updated: 2026-12-24 23:43 UTC
Paths: this report

## Done
Begun, with `50199bd`.

## How it was tested
Each state gets `cargo test --workspace --no-fail-fast` and the five crates with `--release`, with the lowest priority. Left out, because somebody works on this computer: the tests of `mosaic_shell` that open windows or write the clipboard. Those run on the machines of GitHub.

## Questions
None.

## For others
Nothing yet.
