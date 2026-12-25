# A fifth machine
Status: ready
Updated: 2026-12-25 04:48 UTC
Paths: docs/work/local/machine-5.md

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

As of the time above, for whoever takes over. The report of each branch says under *To go on* what is finished, half done and next. Everything is pushed, and a script pushes again every few minutes.

| Branch | State | Nearly finished? |
| --- | --- | --- |
| `local/desktops` | Done and checked twice. It waits for a run on GitHub with GNOME 50 and KWin 6.6 | Yes |
| `local/look-package` | 55 mistakes corrected, the answers of the board built, all of it checked by somebody else | Yes |
| `local/look-syntax` | About fifty corrections, the report is being written. Nobody else has read them yet | Yes |
| `local/playground` | The page and both modules work: checker, formatter and compiler in the first, running and the generator for the web in the second | Yes |
| `local/seeing` | The stage and `mosaic tree` are finished. `run`, `render` and `try` were begun at 04:40 by three engineers who push to this branch in small steps | No |
| `local/bind` | C is done. JavaScript works for many packages and is being compared with each package in Node. The command in `mosaic_cli` is missing | No |
| `local/desktops-2` | Paused: accent color and text size on Linux only, and it doesn't compile elsewhere. Jay said yes to all of it, for programs that ask for it | No |
| `foreign` | Not begun. There is no branch | No |

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, `apt-get update` and `apt-cache policy` for the desktops, and one request to each host.

## Questions

None.

## For others

- What it does now is above, under *What runs here*.
- With 4 cores for six tasks, no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
