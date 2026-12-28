# Two warnings for arguments without names

Status: working
Updated: 2026-12-28 07:16 UTC
Paths: `crates/mosaic_check/src/body/{unnamed,crosswise}.rs`, and calls in all `.mos` files

`save("a", true)` gives `call.unnamed`, and `area(h, w)` for `area(w:, h:)` gives `call.swapped`. The ninth machine has taken it from `docs/work/next.md`, on top of `local/joins-syntax`.
