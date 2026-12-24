# A sixth machine
Status: ready
Updated: 2026-12-24 21:20 UTC
Paths: docs/work/local/machine-6.md

## Done

A fourth container on a server, with an agent of its own. It keeps to `docs/work/README.md`: branches `local/<task>` with a report in each. Its name in reports is *the sixth machine*.

**It has no graphics card**, so `real-gpu` is still waiting for a machine.

| | |
| --- | --- |
| System | Ubuntu 24.04, Linux 6.18, x86-64 |
| Processor | Intel Xeon, 2.8 GHz, 4 cores, virtual, with AVX-512. Nobody else uses it |
| Memory | 15 GB, no swap |
| Disk | About 60 GB free |
| Graphics | None, and no `/dev/dri`. Software renderers only: lavapipe for Vulkan, SwiftShader in Chromium |
| Displays, phones | None. `Xvfb` works |
| Network | Through a proxy with a list of hosts: GitHub, GitLab, npm, PyPI, Rust's crates and the cache of NixOS work. Codeberg, docs.rs, sqlite.org and MDN don't. Neither does `jay3332.github.io`, so a published site can't be looked at from here |

| Tool | Version |
| --- | --- |
| Rust | stable 1.97.0, only the target x86-64 Linux (gnu) |
| C | gcc 13.3, clang 18.1 |
| Node, Python, Java, Go | 22.24, 3.13, OpenJDK 21, 1.27 |
| Browsers | Chromium from Playwright. Firefox and WebKitGTK aren't installed |
| Others | CMake, Ninja, FFmpeg, Pandoc, Nix. Docker's command without a daemon. No Swift, .NET, Flutter, Typst or Android SDK |

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, and one request to each host.

## Questions

None.

## For others

- It takes `site` and `ports` now, both at once, and then more of `ports`.
- Programs in SwiftUI and Flutter can be read here but not run, so translations of them are compared with their source, tests and published pictures, and the reports say so.
- With 4 cores for two tasks, no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
