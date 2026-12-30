# Where the Mac has stopped
Status: ready
Updated: 2026-12-25 22:05 UTC
Paths: this file

[`stopped.md`](../stopped.md) says that all machines stop, so the Mac has begun nothing new since 21:05 UTC, brought its open branches to an end and pushed them. **No work lies on the Mac alone.** This page replaces the lines about its branches there.

## Done

`fonts-2`, `mac-green`, `attack-16-17-fixes`, `attack-shader` and `look-syntax-3` are joined. The branches below wait. Joined in this order, they collide as the table says, with the shared branch of `bf016b058`. Nobody has compiled them all together.

| | Branch | Status | Collides in |
| --- | --- | --- | --- |
| 1 | `attack-3d` | ready | |
| 2 | `asks-the-system`: a design, no code | ready | |
| 3 | `attack-2-3-check`: files that ended the checker | ready | |
| 4 | `attack-fix-syntax` | ready | `language.md` |
| 5 | `attack-7-8-fixes-5`, which has all of `-tests` | ready | `body/stmt.rs`, `checker.rs`, `primitives.rs`, `05-expressions.typ` |
| 6 | `attack-9-10-fixes-2` | handed over; what is in works | |
| 7 | `attack-12-13-fixes-2` | ready | |
| 8 | `constants-4` | handed over; whole, but not all tests were run again | |
| 9 | `space`: step 1 of `Scene3D` | ready | `body/mod.rs`, `consts.rs`, `services/mod.rs`, `tests/large.rs`, `mosaic_lsp/tests/session/actions.rs` |
| 10 | `attack-fix-2` (its report is `attack-fix.md`), which has all of `attack-fix` | ready | `mosaic_check/src/body/text.rs`, `mosaic_check/src/body/type_call.rs`, `mosaic_check/src/body/view/block.rs`, `mosaic_interp/tests/library.rs`, `std/core/collections.mos` |
| 11 | `background-3` | ready | 11 files of the runtimes: numbers of `MOS_INTERFACE`, and names |
| 12 | `moments-2` (its report is `moments.md`) | ready since 15:05 | 19 files, half of them generated |
| 13 | `multiply-add` | handed over: `fma` in C isn't tested | `mosaic.h`, `numbers.mos`, `intrinsics.rs` |
| | `space-3d`: step 2 | handed over | After 9 |
| | `attack-2-3-check-rest` | a draft that was never compiled | After 3 |

- **`chunked` is corrected twice**, in 8 and in 10. Take that of `constants-4`, and leave out the test `pieces_of_nothing` of the other one.
- **`MOS_INTERFACE`**: 11, 12 and 13 each want a number. Whoever joins them gives them out in the order in which they go in.

## To go on

- **The limit for the memory of layers on cards** (`attack-gpu-2`) isn't begun. The plan: divide the layers that are painted on the picture into turns, in the order of its batches. Begin a new turn when the layers of one have about four times as many pixels as the picture, and use the same sheets again for each.
- `look-ir` isn't begun: a pure function without parameters is computed once for a constant, and a value has a limit of its size, not only of calls.
- Of the findings: 9-10.2 on pages and in C, 9-10.15, and what each report has under *To go on*.
- What `attack-fix-layout` left: 11.20, 9-10.42, and 12-13.36. Limits that aren't lengths are built by [size-limits](size-limits.md).

## How it was tested

The collisions with `git merge-tree`, one branch after the other. Each branch by itself, as its report says.

## Questions

None.

## For others

- **On macOS, a link with `-fsanitize=address` by the `clang` of Homebrew can hang in the system**, and then every further one does, and `ps` and `top` too, until the computer restarts. Apple's `clang` first in `PATH` helps.
- The Mac's disk and its build folders are cleared. The worktrees stay.
