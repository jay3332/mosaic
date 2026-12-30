# What failed after the menus

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 07:20 UTC
Paths: `crates/mosaic_scene/src/access/kit.rs`, `crates/mosaic_rt/src/core.rs`, `crates/mosaic_rt/src/services/http/apple.rs`, `crates/mosaic_interp/src/runtime/{tasks,open}.rs`, `crates/mosaic_tools/src/build/uses.rs`, `crates/mosaic_c/src/whole/library.rs`, `crates/mosaic_c/tests/programs/bodies.rs`, `crates/mosaic_cli/tests/examples/run.py`, `crates/mosaic_shell/tests/macos.rs`

The first steps of [the handover](handover.md), and the failures of Build 52694420516 and *Try* 52690014207. It begins at `1f57d9feb` of `local/six-together`.

## Done

- **`iphones_hear_what_they_have_words_for` and `iphones_hear_where_things_are`**: `accesskit_tree` begins with a new state and takes over what has to stay, but not `uikit`. Both sides of a merge were right by themselves. On iPhones nothing was wrong, because `uikit` is set there for each update.
- **Programs with `cli.show` compile natively again.** Their features are `images,terminal,command-line`, and `mos_window_closed` was only declared with windows, tests or `embed`. Programs that show nothing (`command-line`) had no fault.
- **A test for the features**: `it_compiles_for_every_front` in `mosaic_c` asks `features`, as `mosaic build` does, and has cargo check `mosaic_rt` with seven sets: the command line, with `cli.show`, terminals, windows without and with everything, and libraries without and with windows.
- **Build, on all three systems**: `command_line-later`, `-pick` and `-tally` counted as wrong on `web` and `terminal`, where they aren't meant to be built. `run.py` knows that message now. On Windows it also stopped at a letter that the old encoding doesn't have, before it had said everything.
- **HTTP on macOS**: an answer that leads to a file has the same message as on other systems. The system refuses it before it asks us. The servers in the tests of `mosaic_c` send a `Content-Type`. The rest, in `mosaic_rt`, is in [parts-on-apple.md](parts-on-apple.md).
- **`notifications_have_numbers`**: the test waited on the screen for a notification that the system hadn't put there, where two of its own were. It looks into the list now, as it did for the later ones already.

From *Whole* 52699416154 of `a9bbbee71`:

- **`many_tasks_that_are_cancelled`** stopped with `TooDeep`: `cancel` called itself for each call inside, and the limit of 1 MiB for the stack left about 350 bytes for each of the 3000 levels. The stop came when `run_defers` was added, which the compiler can put into `cancel`, so that each level needs more. `cancel` has a list of its own now and doesn't call itself, so the depth no longer matters there. A program in `mosaic run` or a test could have stopped because of it.
  - Natively it can't happen: `mos_task_cancel` goes from call to call in a loop.
  - On a page, `cancel` ends the outermost generator, and the browser ends those inside. That goes as deep as the calls did when they began, and nothing of ours was added for each level.
- **`what_stays_open_is_not_waited_for`**: `location.follow` was in the list of what lasts, but only as `follow`. A function of a service is called `location.follow` there.
- **`only_who_asks_needs_a_reason`**: a component that consumes `location` has all functions of the service in the program, also if it calls them only on other systems. Now only a service that code of the program calls on the target needs a reason and a permission, as the specification says.

## How it was tested

No run yet. Nothing here was compiled, only formatted and read, and `run.py` was only parsed.

Of the failures in *Try* 52690014207, two were repaired before this branch, and no run on macOS has shown it since: seven tests in `under_way.rs` (`545f3c1c0`) and `places_from_outside` (`32e4eac60`).

## Not confirmed

- Why `cancel` needed more of the stack was found by reading. It wasn't measured.
- That the list shows the text of a notification in the same words as the screen.

## Questions

None.

## For others

- `testDialogs` on the iPad simulator failed in `shell.yml` 52692974779: after *Save*, no answer of the dialog came. It passed in 52692641861, so nothing was changed.
- `p20.sh` in `local/saved-tools` still lacks `images,terminal,command-line`.
