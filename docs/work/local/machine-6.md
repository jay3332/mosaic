# A sixth machine
Status: off
Updated: 2026-12-25 20:40 UTC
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

- Programs in SwiftUI and Flutter can be read here but not run, so translations of them are compared with their source, tests and published pictures, and the reports say so.
- With 4 cores for two tasks, no numbers about speed from here count unless the report says that nothing else was running.

## Handed over

At the end of 25 December, by [the rules of the board](../board.md#how-to-hand-over). `library-4` came first and is `ready`. Everything is pushed.

| Branch | Last commit | State | Goes on |
| --- | --- | --- | --- |
| `local/library-4` | `626663d96` | `ready`. `Site` passes, and what is red in `CI` and in `Whole` is red on the shared branch too | The cloud joins it, or better the next one |
| `local/library-4-joined` | `1e483e21f` | `handed over`: finished, to be joined. **The same with the shared branch of 20:20 (`004da028f`) taken in**, so that nobody else has to: 34 files collided. [Its report](library-4.md) on that branch says how each was decided, and which two tests are red only in the joined state | The cloud, in place of `library-4` |
| `local/pages-2` | `f59c95500` | `handed over`: finished but for four steps, on top of `library-4-joined`. All jobs of `Whole` ran twice, and what was ours is corrected. The last run, [51844074794](https://github.com/jay3332/mosaic/actions/runs/51844074794), was still going when all work was stopped: look at its `Native`, which nobody has seen pass since the shared branch of 20:00 | The seventh, who has it as it was at 20:13 in `local/pages-2-join` |
| `local/pages-contents`, `local/pages-files`, `local/pages-paths` | `cce6125a2`, `fe35a5261`, `cce5459f5` | All of it is in `pages-2`, with the second look at each | Nobody |
| `local/library-2-*`, `local/pages-code`, `local/pages-markdown`, `local/lib4-trial` | | Earlier states of parts. What they had is in `library-4` and in `pages-2`, in a later form | Nobody |
| `local/*-whole` of `lib4`, `library-3` and `pages` | | Only for a run of all tests. Nothing in them is missing elsewhere | Nobody |
| `site`, `ports` to `ports-4`, `library-2`, `library-3`, `look`, `system-look`, `pages` | | Joined | |

Open work that has no branch yet:

- **The pictures of the site** with charts are painted again when `library-4` is joined, since the colors of charts are others: [its report](library-4.md#to-go-on) says how. For the seventh.
- **An argument that is the same constant in every call** goes into the function. Nothing is written yet, and the same report has the plan. For whoever has `mosaic_ir`.
- **Four steps for `pages-2`** stand in [its report](pages-2.md#to-go-on), the 10 million steps first, where two answers of the board meet.

[`machine-6/`](machine-6) has the small programs that I worked with, and what each is for.

**For whoever joins `library-4` or `pages-2` now.** `local/library-4-joined` and `local/pages-2` have three corrections that came after 20:13, for collisions that only tests show:

- **Why all of `Native` fails with `'mosaic/program.h' file not found`:** runs that start without a saved cache pass, and runs with one fail. The step that saves the cache takes old files out of `target/tmp` and leaves the folder of the C runtime there, and `unpack` in `crates/mosaic_c/src/driver/core.rs` only asked whether the folder is there. The same happens to everybody whose system tidies up caches, and no build works there until somebody empties the cache. It asks for each file now and puts back what is gone, with the test `files_that_are_gone_from_the_cache_come_back`. Until it is joined, deleting the caches of `Native` on GitHub helps as well.
- **Icons:** `seeing-2` thins out each file in `std/icons`, and `library-4` has the list of all icons in `std/icons/all.mos`. `has_icons` in `mosaic_check/src/project.rs` means only `lucide.mos` now, and a program with `import std.icons.all` keeps them all. Before, two tests in `icons.rs` failed.
- **The language server** watches files with two patterns now, and `files_that_a_program_reads_are_watched` took them for those of `asset`. It asks by the name of the watcher.

**What I know that stands nowhere else:**

- A failure of `Whole` says nothing until it is compared with a run of the state of the shared branch that is in the branch, not with the newest one. Much that looked new was older and came from there.
- Whoever tests an app without `window`, or a service that only the app uses, should do it through `check_for`, as `mosaic run` does. The other tests check the whole library, and see no mistake in what counts as used.
- `UPDATE=1` of the test `golden` also writes down what is wrong on the shared branch at that time. Look at each case first.
- A second person who hadn't built a part found mistakes in every one of them, after all tests had passed. For the last two of `pages-2` that was about 20 commits.

Nothing runs on this machine any more, and it has no agents and no timers.

Status: off
