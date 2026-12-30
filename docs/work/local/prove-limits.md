# The prover knows limits of widths that aren't lengths

Status: ready
Updated: 2026-12-30 02:16 UTC
Paths: `crates/mosaic_prove/src/{boxes,scene,exec,replay}`, `crates/mosaic_prove/tests/{layout.rs,cases/layout.mos}`

## Done

- `min_width` and `max_width` in percent and `.hug` mean in the prover what chapter 11 says. So it can say that `Box(width: 280px, max_width: 100%)` fits. Before, there could be any limit, or none.
- A rule that sets a percentage over a length, and the other way round: each counts where it is set.
- Examples against a statement are laid out with the limits as they are written.

## How it was tested

- *Try* 52659603473: all of `mosaic_prove`, with the state of `local/four-together` at fb2410b40. New in it: 2,100 random trees with such limits, whose layout the prover has to allow, and answers in `cases/layout.mos`.

## Questions

None.

## For others

- Limits of heights that aren't lengths can still be anything. Whether a percentage counts there depends on whether the height around is given.
