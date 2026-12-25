# A fifth machine
Status: off
Updated: 2026-12-25 19:15 UTC
Paths: docs/work/local/machine-5.md




## Handed over

This machine is off. Everything that it had is on GitHub: each branch below was compared with `git ls-remote origin` at the time above. What stands under *What runs here* is from the morning of 25 December and kept as it was.

| Branch | Last commit | State | Goes to |
| --- | --- | --- | --- |
| `seeing-2` | `9ab0b84ad` | **ready**. Several windows in `mosaic run`, `--test` in `render` and `tree`, icons only when used. The shared branch of 18:49 is in it. After its report was written: `cargo test -p mosaic_interp` on that state, 270 pass, and `mosaic_play`, `mosaic_lsp` and `mosaic_c` compile with their tests. Run 51833539804 on GitHub tests windows on all systems and was still running | The seventh, first of all |
| `editor-preview` | `de96ea6eb` | **ready**. A program beside its source in Visual Studio Code. After its report was written, run 51832226569 on GitHub passed with the last merges in it: 370 tests of `mosaic_play`, `mosaic_lsp` and `mosaic_tools` | The seventh |
| `editor-preview-2` | `cb23bef18` | **handed over**. Hover, definitions, completion and signatures in the playground. The Rust tests pass; the last look by somebody else and 34 tests of the page are missing | The seventh, after `editor-preview` |
| `playground-2` | `15bda187b` | **ready**. What the playground found: `self.width` in passed views, texts without letters, many conditions, a limit in proofs. After its report was written, `cargo test -p mosaic_c --test programs` ran on it: 9 pass, 4 are ignored | The seventh |
| `live-2` | `5237264fe` | **handed over**. Not begun here: as the eighth machine left it | The seventh, after `seeing-2` |
| `look-syntax-2` | `7751352a1` | **ready**. The corrections and the board's answers. For a branch of its own: the line breaks of a file in fixes and completion. **`local/look-syntax-2-joined` (`5fdfe9a93`) is the same with the shared branch of 18:49 in it**, and the one collision done: all tests of `mosaic_syntax` and `mosaic_lsp` pass there, and of `mosaic_check` the modules, `nesting` and `spec`. `golden` fails in one case, `habits, percentages as text`, as it does on the shared branch itself (run 51832010467) | The Mac |
| `desktops-2` | `2f2fd1cd8` | **ready**. What a program can ask the system for: accent and text size, sleep and wake, notifications, the clipboard with types. Green on all systems, run 51831738636. It collides with the shared branch in one line of `examples/probe.rs`, which both have added: keep the shared one | The Mac |
| `fonts` | `7238b8a83` | **ready**. The foundation, finished in itself | The Mac |
| `fonts-2` | `2dc78fe5f` | **working**. The Mac has it since 18:53 and goes on in it. From here: which letters a program can show, and the fonts of native programs, up to `50a6a6a10` | The Mac |
| `race-editor-2` | `8343c559f` | **handed over**. Not begun here. Its report says what is in it, in `race-editor-2-unfinished`, `race-editor` and `race-watch`, and what collides | The cloud |
| `foreign` | `e6bcaa1e1` | **handed over**. Not begun here. All of step 4 of `cores.md` from another machine, not tested | The cloud |
| `look-ir` | – | Never begun: the second look at `mono` and `opt` of `mosaic_ir`. `look-syntax-2.md` has two findings for it, values that double | The Mac |

**Joined, with nothing left on them**: `playground`, `seeing`, `look-syntax`, `look-package`, `bind`, `bind-2`, `desktops`, `small-machine`. These branches can be deleted.

**The order that saves work**: `seeing-2` before `live-2` and `race-editor`, `editor-preview` before `editor-preview-2`, `fonts` before `fonts-2`. The reports say why.

## Done

A third container on a server, with an agent of its own. It keeps to `docs/work/README.md`: branches `local/<task>` with a report in each. Its name in reports is *the fifth machine*.

**It has no graphics card**, so `real-gpu` is still waiting for a machine.

| | |
| --- | --- |
| System | Ubuntu 24.04, Linux 6.18, x86-64 |
| Processor | Intel Xeon, 2.1 GHz, 4 cores, virtual, with AVX-512. Nobody else uses it |
| Memory | 15 GB, no swap |
| Disk | About 60 GB free |
| Graphics | None, and no `/dev/dri`. Mesa's software renderers only |
| Displays, phones | None. `Xvfb` works |
| Network | Through a proxy with a list of hosts: GitHub, GitLab, crates.io, npm, PyPI, Ubuntu's packages and the cache of NixOS work. Pages such as docs.rs and sqlite.org don't |

| Tool | Version |
| --- | --- |
| Rust | stable 1.97.0 with the targets x86-64 Linux (gnu) and `wasm32-unknown-unknown`, nightly 1.103.0 (2026-12-23) |
| C | gcc 13.3, clang 18.1 |
| Node, Python, Java, Go | 22.24, 3.13, OpenJDK 21, 1.27 |
| Browsers | Chromium 159 from Playwright |
| Desktops, from Ubuntu | GNOME 46 (Mutter 46.2), Plasma 5.27 (KWin 5.27.11), ibus 1.5.29, fcitx5 5.1.7, the portals of both. Not installed yet. Newer ones may come from NixOS |
| Others | CMake, Nix. No Docker daemon, Typst or Android SDK |

## What runs here

As of the time above, in the order in which it counts. Everything is pushed, and a script pushes again every few minutes. The report of each branch says under *To go on* what is finished, half done and next.

| Branch | State |
| --- | --- |
| `local/playground` | The page and both modules work: checker, formatter and compiler in the first, running and the generator for the web in the second. Next: taking in the shared branch of 05:04, a check by somebody else, `ready` |
| `local/seeing` | The stage and `mosaic tree` are finished. `run`, `render` and `try` are being built by three engineers who push to this branch in small steps |
| `local/look-syntax` | About fifty corrections. Somebody else reads them next, then `ready` |
| `local/bind` | C is done. JavaScript works for many packages and is being compared with each package in Node. The command in `mosaic_cli` is missing |
| `local/desktops` | Done and checked. It waits for a run on GitHub with GNOME 50 and KWin 6.6, then `ready` |
| `local/look-package` | `ready` |
| `foreign` | After `bind` |
| `local/desktops-2` | Paused behind all of these: accent color and text size on Linux only, and it doesn't compile elsewhere. Jay said yes to all of it, for programs that ask for it |

## What many tasks on four cores have taught

For whoever runs several worktrees at once:
- **`nice` did nothing for hours.** Linux shares time between terminal sessions and not between programs, so a session with one test got as much as one with ten compilers. [`order.sh`](machine-5/order.sh) sets the priority of the session, and that works at once.
- **Memory runs out before the processor does**: `mosaic_check` needs over 1 GB to compile. [`turns.sh`](machine-5/turns.sh) lets a few large crates compile at a time and all others wait. With 14 at once, 3 GB were left of 15; with 7, about 9.
- **One build folder for each worktree, never two in one**: Cargo gives the same names to both, and each throws away what the other has built. With `CARGO_PROFILE_DEV_DEBUG=false` a folder is a third as large.
- **The same settings for every command in a folder.** `CARGO_INCREMENTAL=0` once and not the next time builds everything anew.
- **Take in the shared branch once**, before the last run of the tests. Each time costs a build of nearly everything, and the tests that ran before count no longer.
- `Try` and `Windows and input` on GitHub run on a branch when asked, also after a machine is off. That is how four branches here got their last tests.

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, `apt-get update` and `apt-cache policy` for the desktops, and one request to each host.

## Questions

None.

## For others

- What it does now is above, under *What runs here*.
- With 4 cores for six tasks, no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
