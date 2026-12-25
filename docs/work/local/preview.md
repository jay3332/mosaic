# Programs in a window, now

Status: ready
Updated: 2026-12-25 04:10 UTC
Paths: `crates/mosaic_preview`

## Done

`mosaic-preview <file.mos | package>` opens a window with the program, run by the interpreter. It reacts to the mouse, keys, text and scrolling, and loads the program again whenever a file is saved. It is a crate of its own, so that `mosaic run` can be made from it.

- State stays where the changed program still has a place for it. A version with a mistake is printed as `mosaic check` does, and the window goes on with the last one that worked. A program that stops is printed with the place, and starts anew with the next save.
- Shown is the `app`, or without one the component `Main` or `App`, or the first. `--component Name` chooses another. Properties that need values get made-up ones, from `mosaic_interp::tools`. A program without an `app` gets the themes of the library, light and dark.
- `--picture out.png [--size 800x600] [--dark]` shows no window, lets one second of the program pass, and writes a picture.
- HTTP goes through `curl`. Storage and files are in a folder `mosaic-preview`, apart from what a finished program has. With `--picture`, nothing is stored or changed.

Not there: notifications, sharing, foreign functions, screen readers, painting on the graphics card, more than the first window, addresses of pictures that begin with `data:`, and noticing that only a picture or another asset has changed.

Its line in the table of `architecture.md`, which I haven't changed: | `mosaic_preview` | `mosaic-preview`: a program in a window, run by the interpreter, loaded again when it is saved | tools, interp, shell |

## How it was tested

On macOS 26 with Apple silicon, on a computer that was busy with other work, on the shared branch at `c4bad279`.

- `cargo test --release -p mosaic_preview`: 11 passed. They play events of a window into the same code that the window uses: clicks, typing, scrolling, storage between two runs, loading again with the state kept, starting anew after a stop, a saved mistake that is left out. After each frame, what was painted is compared with a picture of everything.
- `cargo clippy --release -p mosaic_preview --all-targets --no-deps -- -D warnings` and `cargo fmt -p mosaic_preview --check`: nothing.
- `mosaic-preview <example> --picture` for everything in `examples`, `examples/apps` and `examples/ports`. I looked at the pictures, which show only the first screen after a second:

| | |
| --- | --- |
| Look right | `chat`, `counter`, `dashboard`, `hello`, `invite_row` (made-up person), `pomodoro`, `settings`, `sketch`, `todo`; `apps/board`, `chat`, `player`, `sheet`, `stack`; `ports/glow`, `jless`, `kilo`, `orca`, `puzzles`, `ray_weekend`, `seven_guis`, `sonner`, `syncups` |
| Run, with little to see | `album` asks `api.example.com`, which has no such thing, and says that there is no connection. `files` begins in an empty folder. `apps/commander` begins in `/home/ana`, which isn't there |
| Runs, small flaw | `apps/calendar`: some hours at the left take two lines, and touch the edge |
| Stop at the start | `checkout`: nothing provides `payments` outside of its test. `ports/sqlime`: needs SQLite, a foreign function |
| Nothing to show | `kernels` has no component |
| Errors from the checker | `mail`, `apps/notes`, `ports/compass`, `conduit`, `jetsnack`. The versions of these five on `local/join` run with this tool and look right |

`ports/ray_weekend` took 23 to 35 seconds for its picture, because it computes one. The others took about 0.1 to 0.2 seconds.

**Nobody has opened a window yet**, because somebody was working on the computer. Not tried, therefore: the window itself and its first frame, real mice, trackpads, keyboards and input methods, cursors, the clipboard, dialogs for files, the change between light and dark, how evenly frames come, whether a save wakes a window that waits, and closing. Linux and Windows haven't been tried at all.

## Questions

None.

## For others

- `crates/mosaic_preview/src/world.rs` has the same two lines for `Image::Pixels` as `local/join`, so that nothing is in conflict there.
- `examples/apps/calendar`: the names of the hours are wider than their column with `7:00 AM`.
- With an error in a program, nine warnings about `std/ui/charts.mos` are printed too, for functions that are used. `144246a9` on `local/join` seems to be about that. I haven't tried it.
