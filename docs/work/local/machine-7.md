# A seventh machine
Status: ready
Updated: 2026-12-25 21:27 UTC
Paths: docs/work/local/machine-7.md

## Done

A fifth container on a server, with an agent of its own. It keeps to `docs/work/README.md`: branches `local/<task>` with a report in each. Its name in reports is *the seventh machine*. Its main job is `whole`, with `agents-2` beside it.

**It has no graphics card**, so `real-gpu` is still waiting for a machine.

| | |
| --- | --- |
| System | Ubuntu 24.04.5, Linux 6.18, x86-64 |
| Processor | Intel Xeon, 2.1 GHz, 4 cores, virtual, with AVX-512 and AMX. Nobody else uses it |
| Memory | 15 GB, no swap |
| Disk | About 60 GB free |
| Graphics | None: no `/dev/dri`. Software renderers only |
| Displays, phones | None. `Xvfb` works |
| Network | Through a proxy with a list of hosts: GitHub, Rust's crates, npm, PyPI, Docker's packages and the cache of NixOS work. docs.rs, the servers of Playwright and `jay3332.github.io` don't, so a published site can't be looked at from here |

| Tool | Version |
| --- | --- |
| Rust | stable 1.97.0, only the target x86-64 Linux (gnu) |
| C | gcc 13.3, clang 18.1, lld, valgrind |
| Node, Python, Java, Go | 22.24, 3.13, OpenJDK 21, 1.27 |
| Browsers | Chromium 159 from Playwright. No Firefox, no WebKitGTK |
| Others | CMake, Ninja, FFmpeg, Pandoc, Nix. Docker's command without a daemon. No Swift, .NET, Flutter, Typst or Android SDK; Typst comes from PyPI |

## Last state

Stopped on 25 December 2026, with nothing left that isn't pushed. [`whole`](whole.md#to-go-on) says what to do next, and `local/whole` has two corrections that the shared branch needs. [`live-2`](live-2.md) is on its own branch, and has to be compiled first.

## How it was tested

`rustc --version` and the like, `ls /dev/dri`, and one request to each host.

## Questions

None.

## For others

- It builds and tests all the time, so no numbers about speed from here count unless the report says that nothing else was running.
- The machine goes away when its session ends. What is pushed is all that remains.
