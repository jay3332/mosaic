# Two warnings for arguments without names

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `crates/mosaic_check/src/body/{unnamed,crosswise}.rs`, and calls in all `.mos` files

`save("a", true)` gives `call.unnamed`, and `area(h, w)` for `area(w:, h:)` gives `call.swapped`. The ninth machine has taken it from `docs/work/next.md`, on top of `local/joins-syntax`.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.
