# A fifth machine
Status: working
Updated: 2026-12-25 18:39 UTC
Paths: docs/work/local/machine-5.md

## Handed over

This machine is off. Everything that it had is on GitHub: each branch below was compared with `git ls-remote origin` at the time above. What stands under *What runs here* is from the morning of 25 December and kept as it was.

| Branch | Last commit | State | Goes to |
| --- | --- | --- | --- |
| `seeing-2` | `7543259b5` | **working**. Being finished | The seventh, first of all |
| `editor-preview` | `e29366465` | **working**. Being finished | The seventh |
| `editor-preview-2` | `e881288ac` | **working**. Being finished | The seventh |
| `playground-2` | `c773a1d56` | **working**. Being finished | The seventh |
| `live-2` | `5237264fe` | **handed over**. Not begun here: as the eighth machine left it, with the order for joining it | The seventh |
| `look-syntax-2` | `da2cdaa44` | **working**. Being finished | The Mac |
| `desktops-2` | `00ac88caa` | **working**. Being finished | The Mac |
| `fonts` | `7238b8a83` | **ready**. The foundation, finished in itself | The Mac |
| `fonts-2` | `5b041872d` | **handed over**. What was begun for pages and native programs | The Mac |
| `race-editor-2` | `8343c559f` | **handed over**. Not begun here. Its report says what is in it, in `race-editor-2-unfinished`, `race-editor` and `race-watch`, and what collides | The cloud |
| `foreign` | `e6bcaa1e1` | **handed over**. Not begun here. All of step 4 of `cores.md` from another machine, not tested | Not said on the board; most of it is in the cloud's crates |
| `look-ir` | – | Never begun: the second look at `mono` and `opt` of `mosaic_ir` | Nobody yet |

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

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, `apt-get update` and `apt-cache policy` for the desktops, and one request to each host.

## Questions

None.

## For others

- What it does now is above, under *What runs here*.
- With 4 cores for six tasks, no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
