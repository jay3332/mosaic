# Handover of the eighth machine

Status: stopped
Updated: 2026-12-30 06:48 UTC
Paths: none

The eighth machine has stopped for good, and nothing of it is left on that computer. Everything is on GitHub. This says how another one goes on. The ninth machine works on: read `docs/work/local/both.md` on `local/both-next` before you take a task, and write what you take into [joined.md](joined.md).

## Branches

| Branch | State |
| --- | --- |
| `local/menus` | **The newest common state.** It has `local/joined`, the ninth's `local/all-together`, and `local/iphone`. When *Whole* and *Build* are good on it, `local/joined` moves up to it |
| `local/sound` | Sound and microphone, finished but for the last tests. `MOS_INTERFACE` 57. [Report](https://github.com/jay3332/mosaic/blob/local/sound/docs/work/local/sound.md) |
| `local/settings-window` | Windows of an `app` that open later, step 4 of [menus](../../design/menus.md). Nearly finished. 58 |
| `local/video` | Video pictures and the camera, on top of `local/sound`. Designed and begun, doesn't have to compile. 59 |
| `local/scene-lines` | `Line` in scenes, step 7 of [space](../../design/space.md). Its own tests pass. 60 |
| `local/saved-tools` | Scripts and design drafts that were never in the repository, in `docs/work/saved-tools`. The scripts expect folders of the old machine: read them as notes |
| `local/saved-*` (all others) | What lay in working folders since 25 December and was never committed, or merges that were only for tests. Nobody has compiled it. Most of it was done again elsewhere since: compare before you use it. `saved-space` is a merge with conflicts left in it |

Each open report has a section *Where it stopped*. Of `docs/work/stopped.md`, scenes, `large-builds`, `file-watch`, `card-corrections`, machine code and `live-2` are done or taken over; that file doesn't say so everywhere yet.

## Next steps, in this order

1. **Two tests of `mosaic_scene` fail on `local/menus`**: `tests::kit::iphones_hear_what_they_have_words_for` (no Button "Daily") and `iphones_hear_where_things_are` (20 in place of 36), both as if `access.uikit` did nothing. They came with `local/iphone`. Found by *Whole* 52694416513, not looked at yet.
2. **Programs with only a command line don't compile natively** (*Build* 52694420516, examples on Ubuntu, `command_line-pick`): `cannot find function mos_window_closed in module crate::core` in `mosaic_rt`, with the features that such a program gets. That set of features belongs into `p20.sh` too, which compiles the others. The messages about `web` and `terminal` in the same log are meant.
3. Read what was still running: *Whole* 52694416513 (Native), *Build* 52694420516 (macOS, Windows, iOS, Guide into apple), *Try* on macOS 52690014207, *Windows and input* 52692974779 (iPad). In the last one, `notifications_have_numbers` failed on the Mac because the test waited for a notification that never came. It failed in 52690270292 too, where a message of the system lay over ours. All other 19 tests passed.
4. Then set these reports to `ready`: lent-arguments, leave-works, map-pieces, kernel-pieces, card-kernels, kernel-rows, card-lists, device, socket, page-kernels, device-run, scenes (steps 1 to 6), quick-library, menus, iphone, joined.
5. Merge `local/sound`, then `local/settings-window`, then `local/scene-lines`, then `local/video`. Compile after the last merge and before the push, every time. Each changes `MOS_INTERFACE`: the merged state takes the highest number.
6. **Show the owner how menus and settings are written**, and ask for a look at the menu bar on a Mac. This was promised.
7. After that: the open points of [menus](../../design/menus.md) (commands behind a dialog can still be chosen in the bar of macOS; F10 and Alt), land and `surface` for scenes, 3D on the web, steps 8 to 12 of [gpu](../../design/gpu.md), [low-level](../../design/low-level.md) 10, 13, 14, [cores](../../design/cores.md) 10 and 16, a native child view (`embed.md` 5), Linux without a desktop (`reach.md` 4).

## Questions for the owner

- Phones ([iphone.md](iphone.md)): should text follow the size of the system without a setting (recommended: yes, with a way off)? `Select` as a sheet from the bottom (yes)? Swipe from the edge to go back (yes)? The look of the system for buttons (no)?
- Sound: is it right that recordings are WAV with 24 kHz? Somebody has to listen once on each real system.
- Programs with `impl gpu`: may they take 100 MB more memory once the card is open? May the optimizer drop service functions that nobody calls?
- Machine code without C: is 6.5 MB more for `--quick` fine, and should a linker and the finished `mosaic_rt` come with it? Rust 1.97 for `mosaic_cranelift`, while the workspace says 1.90?
- Should `mosaic run` always note events? Is Shift+Escape right? Exit code 1 or 70 after a panic? Short options such as `-n`?
- A program without `targets` that shows a scene fails in `mosaic build`, because it is built for the web too. Leave such targets out with a note?
- Should `max_script` count `work.js`? May a work that stops take its time twice?
- GitHub should also run the tests of pages (`run.mjs`), library tests, `mosaic_space` and `mosaic_cranelift`. Our token can't change workflows.

Decided without the owner, and open for changes: curves that turn back take less time, as in CSS; `Tabs`, `PhotoViewer`, `Walk` and others may stick out (`STICKS_OUT` in `mosaic_prove/tests/library.rs`); arrow keys go in the order of the tree; styles that no selector can say refuse the web build; `heights` takes a list; a damaged mesh of a model isn't found by `read`; pictures from a card are read back and not shared.

## Good to know

- Commits: author `jay3332 <40323796+jay3332@users.noreply.github.com>`, no other names, one plain sentence, ` [skip ci]` unless GitHub should test. Never rebase, force-push, or push to `main` and `claude/affectionate-sagan-mp30xe`. After `ready`, nothing goes to a branch until somebody has answered.
- At most two *Whole* runs at once, of all machines. `gh workflow run try.yml --ref local/<x> -f crates='…' [-f system=macos-latest]`, `whole.yml`, `shell.yml -f part=apple`, `build.yml -f only=all`. In *Try*, 8 tests of `mosaic_gpu --test vulkan` fail because there is no Mesa.
- What compiles for other systems without a Mac or the NDK, each with its own target folder: `mosaic_shell` for `aarch64-apple-darwin` and `aarch64-apple-ios`, and `mosaic_rt` for `aarch64-apple-ios` and `aarch64-linux-android`. See `p20.sh` and `ios.sh` in `local/saved-tools`.
- Golden files: `UPDATE=1 cargo test -p mosaic_check --test golden golden -- --exact --test-threads 1` (`CASES=…` for some), `MOSAIC_BLESS=1 cargo test -p mosaic_c --test golden -- --test-threads 1`, `UPDATE=1` for `mosaic_js`. Some tests need features: `mosaic_interp --features check`, `mosaic_prove --features check`, `mosaic_cli --features quick`.
- Graphics cards: with NVIDIA's driver 580.159.04, don't start programs that open the card in a loop. Many starts belong on GitHub, with Mesa.
- Random programs (`mosaic-fuzz run …`), next free numbers: ui native 84580, ui pages 83500, nested 975200, pure 975160. Try again: pure 951541 and 971362. Open: 300116, 80889, 200722, 200163, 200565, and torture 1440, 1560, 4639, 5481.
- Known and left: a warning about `is_rtl`, an unneeded `mut` in `mosaic_tools/src/why/mod.rs`, an unused dependency on `mosaic_tui` in `mosaic_tools`.
