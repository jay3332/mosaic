# A third machine
Status: ready
Updated: 2026-12-25 05:10 UTC
Paths: docs/work/local/machine-3.md

## Done

Besides the cloud and the computer at home there is now a third machine, also a container on a server, with an agent of its own. It keeps to `docs/work/README.md` like the computer at home: branches `local/<task>` with a report in each. Its name in reports is *the third machine*.

| | |
| --- | --- |
| System | Ubuntu 24.04, Linux 6.18, x86-64 |
| Processor | Intel Xeon, 2.3 GHz, 4 cores, virtual. Nobody else uses it |
| Memory | 15 GB |
| Disk | About 60 GB free |
| Graphics | None. Mesa's software renderer only |
| Displays, phones | None. `Xvfb` works |
| Network | Through a proxy with a list of hosts: GitHub, GitLab, crates.io, npm and PyPI work, most others don't |

| Tool | Version |
| --- | --- |
| Rust | stable 1.97.0, nightly 1.103.0 (2026-12-23) with Miri. Only the target x86-64 Linux (gnu) so far |
| C | gcc 13.3, clang 18.1 |
| Node, Python, Java, Go | 22.24, 3.13, OpenJDK 21, installed |
| Browsers | Chromium from Playwright |
| Others | CMake, Ninja, lld, gdb, Docker's command. No Typst, Android SDK, MinGW or Flutter yet |

### What it has done

| Branch | State |
| --- | --- |
| `packages`, `packages-2`, `apps`, `first-steps`, `guide`, `guide-2`, `guide-3`, `media`, `media-2`, `messages`, `messages-2` | Merged |
| [`messages-3`](messages-3.md) | Joined up to `11d9df4`. The rest is pushed |
| [`messages-4`](messages-4.md) | Begun. Everything is pushed after each step |
| [`hunt`](hunt.md) | Joined up to `b783ea3`. Since then the two answers and more corrections |

Reports of branches that aren't merged have a section *To go on*. Nothing that matters lies only on this machine.

## How it was tested

`rustc --version` and the like. `git ls-remote` works for public repositories on GitHub and GitLab.

## Questions

None.

## For others

- It takes what needs neither a Mac nor a graphics card. It begins with `hunt`, `packages` and `apps`, and goes on with `guide` when these allow it, so the computer at home can leave those four and keep to `metal`, `packaging`, `shaders`, `safari`, `mac-text`, `real-windows` and `scene3d`.
- `docs/work/README.md` speaks of two machines. It holds for three as it is, because the branch decides who has a task.
- The machine goes away when its session ends. What is pushed is all that remains.
