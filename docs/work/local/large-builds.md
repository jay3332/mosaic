# Large builds for the web in today's state
Status: ready
Updated: 2026-12-29 23:20 UTC
Paths: `crates/mosaic_js/src/css`, `crates/mosaic_js/src/code`, `crates/mosaic_js/src/small`, `crates/mosaic_js/src/first`, `crates/mosaic_js/src/js`, `crates/mosaic_js/tests/growth.rs`, `crates/mosaic_ir/src/uses`, `crates/mosaic_check/src/comps/rules`

By the eighth machine. Brings the faster builds of 25 December ([`race-web.md`](race-web.md), `hard.patch` in [`stopped.md`](../stopped.md)) into `local/joined`.

## In short

`mosaic build --target web` with the projects of `bench/large`, processor time of a release build of the command, with the same bytes as before:

| components | `--develop` before | now | release before | now |
| --- | --- | --- | --- | --- |
| 100 | 0.20 s | 0.18 s | 0.22 s | 0.21 s |
| 1,000 | 3.57 s | 0.60 s | 3.52 s | 0.86 s |
| 5,000 | 87.5 s | 3.0 s | 84.5 s | 5.1 s |

Intel Xeon w5-2465X, Linux, one run each. Other runs differed by up to a factor of two, in the same direction for both: 94 and 160 s before, 4.1 and 6.6 s now. Memory is the same, 760 MB with 5,000. *Before* is `local/joined` at 1f4d36d15, *now* is this branch with 021bce222 in it.

## What was still slow

The joined state had become faster since 25 December by itself (179 s then), but was still quadratic. Callgrind, `--develop`, from 250 to 1,000 components: 11.9 times as many steps. `Web::asks_height` was 89 % of all steps with 1,000, and grew 19.5 times: it went through everything below each scroll again. Now four times as many components take 2.4 times as many steps, and five times as many after that 4.3 times.

## What was brought over

All of it. The code had changed less than expected: `hard.patch` became a commit on 1f80cd5ba with `race-web` as its second parent, so that git could join both histories. Ten files collided, each in a few lines:

- `code/view/facts.rs`: who uses `focus.to` also asks for `focus.back` and for components that are used. This was a loop through all uses until nothing changed; it goes from each component to its users now. Names that a pattern gives are left out as in the joined state.
- `css/mod.rs`: `ways` of the joined state, found in the table `places`.
- `small/inline.rs`: constants go in on one way, and `h < 20` becomes `false` on that way too.
- The others keep both sides.

New here, because the profile with 5,000 components showed them: each place of a source map looked through all files, and what a program needs its script for looked through all functions for each state, through all components, and through all that was found. These are tables now: 5.0 to 4.1 s with `--develop`, 9.2 to 6.6 s for a release.

## How it was tested

The bytes of all files, what is printed and the exit codes, against a command of `local/joined` built in the same way. First with 1f4d36d15, then all of it again after taking in 021bce222, except the projects with 1,000 and 5,000 components:

- **All of `examples/`, with `ports` and `apps`, and all programs in `crates/mosaic_js/tests`**, and the project with 100 components, `--develop` and release: 164 builds, no difference. 120 of them write something. The others say the same as before: most have no `app`, and a few are only for terminals.
- The projects of `bench/large` with 100, 1,000 and 5,000 components, `--develop` and release: no difference.
- Random programs and small shapes with many of something, 2,550 comparisons in four runs, with many programs in several of them: 2,482 the same, 61 refused by both in the same way, and one program that differs, in each of its three runs, which is explained under *Decisions*. Four builds, of two programs, took too long with both commands to be compared.

Tests, on Linux, after taking in 021bce222:

- `mosaic_js`: all green, with golden, `growth.rs`, and the ones in Chromium. Those that are marked as ignored didn't run.
- `mosaic_ir`: all green.
- `mosaic_check`: all green but two cases of `golden`, *std_modules, the library as a module* and *a module with another name*. They don't expect the new module `std.scene3d` in a list. Both fail in `local/joined` at 021bce222 too.
- `cargo fmt --all --check`, `cargo check --workspace --tests`, and `cargo clippy --all-targets -- -D warnings` for the three crates: no error, no remark.

Not run: the tests of the other crates, macOS and Windows, and other browsers.

## Decisions

- **One program builds that was refused.** `c5037`, a random one, with `--develop`: before, "a style with so many conditions for the size of one view". Views around that differ only in their name count as one now, so it stays below the limit of 1,500 sets. To see that the sheet is right, both commands were built with a limit of 60,000: they write the same bytes. And the page of the usual limit has the same places and computed styles as that one for all elements after each of 80 clicks and moves of the pointer in Chromium, in 24 different states; the same script finds a sheet that was damaged on purpose. As a release both build it, with the same bytes.
- **`growth.rs` measures `filled` only for development now.** On 25 December a release also named at most 256 calls in a condition. By now it is 4,096, because a release has to be right, and up to there the work grows with the square: 60 more calls cost 2.8 million allocations, and twice as many 7.0. A release refuses this shape from about 120 calls, before and now, so the test measured a page that nobody gets.

## What is left

- **`ports/drawing_board` with `--develop` takes 100 s**, before and now, and 2 s as a release. It isn't about size: `meet` in `css/when.rs` tries ways for conditions that are in each other, up to 90 levels deep, for `sets_to_see`, which `Web::can` and `Cascade::sets_of` ask. Its answers are kept already. This is the slowest build of all examples. Two random programs (`w5101`, `w5141`) take more than 50 s as a release with both commands; the reason wasn't looked for.
- **A view with a slot that more than about 100 calls fill with something that asks for its size** can't be a release (`filled` with 120: "so many conditions for the size of one view"). The way is in `race-web.md`: a call only has to know of the views that it puts there itself. It would change what is written, so it isn't in here.

## For others

- `crates/mosaic_check/tests/cases/std_modules.txt`: two cases need `std.scene3d` in the list of modules, see above.
- `docs/work/stopped.md` can lose its row `hard.patch`, and `unfinished/hard.patch` can go, once this is in.
- Test programs of two worktrees with the same `CARGO_TARGET_DIR` have the same names and replace each other. Whoever compares two states copies them first.
