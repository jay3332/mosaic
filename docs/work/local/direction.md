# A direction for a single view
Status: working
Updated: 2026-12-25 11:30 UTC
Paths: this report; `crates/mosaic_layout`, `crates/mosaic_scene`, one pass in `crates/mosaic_ir`; the property in `crates/mosaic_abi` and `std/ui/views.mos`; what the generators and the prover need for it; chapters 10 to 13, `language.md` and `css-mapping.md`

On [the fourth machine](machine-4.md). It begins at `local/texts`. The board gave it to `texts` after a question of `pages`: a style property `direction` on any view, for what is in it. `Code` sets it.

## Done

- The layout and the scene: padding, borders, corners, scrolls, bars, icons, motions, positions of the pointer and keys go by the direction of the view, and its own place by that of what is around it.
