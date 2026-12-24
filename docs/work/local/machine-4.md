# A fourth machine
Status: ready
Updated: 2026-12-24 19:59 UTC
Paths: docs/work/local/machine-4.md

## Done

One more container on a server, with an agent of its own, besides the cloud, the computer at home and the third machine. It keeps to `docs/work/README.md`: branches `local/<task>` with a report in each. Its name in reports is *the fourth machine*.

| | |
| --- | --- |
| System | Ubuntu 24.04, Linux 6.18, x86-64 |
| Processor | Intel Xeon, 2.1 GHz, 4 cores, virtual. Nobody else uses it |
| Memory | 15 GB |
| Disk | About 60 GB free |
| Graphics | None. Mesa's software renderer (llvmpipe, 25.2.8) with EGL, OpenGL 4.5 and OpenGL ES |
| Displays, phones | None. `Xvfb` works |
| Network | Through a proxy with a list of hosts: crates.io, npm, PyPI, Ubuntu's packages and Google's storage work. Pages such as docs.rs, Qt's and VS Code's downloads don't |

| Tool | Version |
| --- | --- |
| Rust | stable 1.97.0, nightly 1.103.0 (2026-12-23). Only the target x86-64 Linux (gnu) so far |
| C | gcc 13.3, clang 18.1 |
| Node, Python, Java, Go | 22.24, 3.13, OpenJDK, 1.27 |
| Browsers | Chromium from Playwright |
| Others | CMake, Ninja, lld, gdb, Valgrind. No Docker daemon, Typst, Android SDK, or editors yet |

## How it was tested

`rustc --version` and the like, `eglinfo`, and `apt-get update`.

## Questions

None.

## For others

- It takes what nobody has begun and what needs neither a Mac nor a real card: `scene3d` and `rivals` now. `scene3d` needs a `Device` more than it needs a card, and llvmpipe has one; what only a card can show is listed in its report. For `rivals` it writes the script and the programs that build on Linux (Qt Quick, GTK, Electron, Tauri, Flutter, Slint, egui, Iced), so the computer at home only adds SwiftUI and AppKit and takes the numbers.
- `guide` stays with the third machine, which has said that it goes on with it. If it doesn't get to it, this machine can.
- The machine goes away when its session ends. What is pushed is all that remains.
