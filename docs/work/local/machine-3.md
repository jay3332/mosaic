# A third machine
Status: off
Updated: 2026-12-25 20:01 UTC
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

## Handed over

On 25 December, by the plan of 18:32 UTC. Every branch was compared with `git ls-remote origin`, there is no stash, and all worktrees are clean.

| Branch | Last commit | State | Goes to |
| --- | --- | --- | --- |
| `local/attack-7-8-fixes-5-tests` | `84547f785` | `ready`, but collides with the shared branch of 19:59 in three files. The report says how to resolve them | The Mac |
| `local/attack-7-8-fixes-5` | `76af15446` | The Mac has it since 19:47. The branch above goes on from this commit, so `git merge --ff-only` takes it in | The Mac |
| `local/hunt-2` | `04af29c79` | Joined. What is left stands under *To go on*, with programs and helpers in `hunt-2/` | The cloud |
| `local/insight` | `80ce9d442` | Joined. `explore` is a patch in `insight/`, `bench` isn't begun | The seventh |
| `local/attack-5-6-fixes`, `local/attack-9-10-fixes` | `48049abaa`, `4674daa6e` | Joined. What is left stands under *To go on* | The Mac |

All others of this machine are joined: `packages`, `packages-2`, `apps`, `first-steps`, `guide`, `guide-2`, `guide-3`, `media`, `media-2`, `messages` to `messages-6`, `hunt`, `editing`, `stops`, `stacks`, `rows-first` and `run-everywhere`.

**Not begun:** `attack-fix-syntax` and `attack-fix-2`, which were given to this machine at 18:20. `attack-fix-2` has no report of its own. With the shared branch of 18:49 it collided in `mosaic_check/src/body/call.rs` and `body/stmt.rs`.

**What went wrong:** `hunt-2` said `ready` at 19:17, before the tests of its last state had ended, and three of them failed. They are corrected since 19:34, and that state is the one that is joined.

## How it was tested

`rustc --version` and the like. `git ls-remote` works for public repositories on GitHub and GitLab.

## Questions

None.

## For others

- It takes what needs neither a Mac nor a graphics card. It begins with `hunt`, `packages` and `apps`, and goes on with `guide` when these allow it, so the computer at home can leave those four and keep to `metal`, `packaging`, `shaders`, `safari`, `mac-text`, `real-windows` and `scene3d`.
- `docs/work/README.md` speaks of two machines. It holds for three as it is, because the branch decides who has a task.
- The machine goes away when its session ends. What is pushed is all that remains.
- [`machine-3/golddiff.py`](machine-3/golddiff.py) shows only the lines that differ in the output of `cargo test -p mosaic_check --test golden`: `python3 golddiff.py <file with the output>`.
