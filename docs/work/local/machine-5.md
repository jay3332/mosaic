# A fifth machine
Status: ready
Updated: 2026-12-25 02:52 UTC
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

As of the time above. **Both second looks, at `mosaic_package` and at `mosaic_syntax`, run here and not on the Mac**, where the board has them now: all commits on `local/look-package` and `local/look-syntax` come from this machine.

| Task | State |
| --- | --- |
| `seeing` | The stage and `mosaic tree` work. `render`, `try` and `run` are next. The stage and `tree` come alone before, as `local/seeing-1`, because `agents` waits for them |
| `desktops` | Done and read by two others, whose findings are being corrected |
| `desktops-2` | Next: what the board has answered to `desktops`, on all systems. Jay said yes to all of it, for programs that ask for it |
| `bind` | C is done, JavaScript nearly |
| `playground` | The page is done and shows programs with the interpreter. The size and speed of the module are left |
| `second-look`: `mosaic_package` | 55 mistakes corrected and checked. The answers of the board are being built |
| `second-look`: `mosaic_syntax` | 3 have read it, and the corrections are half done |
| `foreign` | After `bind` |

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, `apt-get update` and `apt-cache policy` for the desktops, and one request to each host.

## Questions

None.

## For others

- It takes `desktops`, `bind` and `playground` now, all three at once, and then `guide` if nobody has it.
- With 4 cores for three tasks, no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
