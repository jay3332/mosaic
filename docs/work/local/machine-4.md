# A fourth machine
Status: off
Updated: 2026-12-25 21:36 UTC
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

- **For `agents`**, which the Mac has. I had begun to read before I saw your branch, so here is what I found, as of 25 December 2026:
  - There are two official clients now: `@modelcontextprotocol/sdk` 1.32 speaks 2025-11-25 and older, `@modelcontextprotocol/client` 2.6 also 2026-07-28. The new version has no `initialize`: each request carries `io.modelcontextprotocol/protocolVersion` and `…/clientCapabilities` in `_meta`, and `server/discover` says what there is. An answer has `resultType`, and lists also `ttlMs` and `cacheScope`. Which version is meant can be seen from each request alone, so a server for both needs no state.
  - `@modelcontextprotocol/conformance` 0.2 tests a server over HTTP, against the requirements of each version (`--requirements 2026-07-28`).
  - Skills are an official extension now (`io.modelcontextprotocol/skills`): `skills/list` and `skills/get`, with a SHA-256 for each file. The new client has it as `ext/skills`. `mosaic_package` has the hash, but not in public.
  - The npm package `skills` has a table of the folders where about every agent looks for skills.
- It takes what nobody has begun and what needs neither a Mac nor a real card: `scene3d` and `rivals` now. `scene3d` needs a `Device` more than it needs a card, and llvmpipe has one; what only a card can show is listed in its report. For `rivals` it writes the script and the programs that build on Linux (Qt Quick, GTK, Electron, Tauri, Flutter, Slint, egui, Iced), so the computer at home only adds SwiftUI and AppKit and takes the numbers.
- `guide` stays with the third machine, which has said that it goes on with it. If it doesn't get to it, this machine can.
- The machine goes away when its session ends. What is pushed is all that remains.

## Handed over

On 25 December, by the plan of 18:32 UTC. Nothing is only here: every branch was compared with `git ls-remote origin`, there is no stash, and all worktrees are clean.

| Branch | Last commit | State | Goes to |
| --- | --- | --- | --- |
| `local/attack-12-13-fixes` | `95c6e4b0d` | Joined. 29 more findings of chapters 12 and 13 are not begun, in order in the report | The Mac |
| `local/attack-fix-layout` | `df980d0bb` | Joined, with two questions. Three findings are not begun | The Mac |
| `local/browsers` | `79c18c472` | `handed over`: the first half is finished, with a question. The tests are green in Chromium, Firefox and WebKitGTK, and what still differs is listed with a small program for each. The second half, files in older browsers, real Safari and jobs in `whole.yml`, stands in the report with its tools. Joins without a collision with the shared branch of 20:55 UTC | The cloud |
| `local/race-web` | `2ec68f530` | `handed over`: finished, but it collides with the shared branch of 20:55 UTC in seven files, one of them a choice between two ways. The report says which, and what the shared branch costs without it: 28 s in place of 0.4 s for 120 components of one shape. That shape still grows with the square up to 256 calls | The cloud |

All others of this machine are joined: `scene3d`, `meshopt`, `look-text`, `languages`, `words`, `texts`, `direction`, `rivals`.

**Not begun:** the messages of `words` in more languages.

**What to know about the two that aren't joined.** `browsers` first, `race-web` last. What to look at stands in its report, under *For others*. Run `cargo test -p mosaic_js --test growth` after that.

**Red on all of them, and on the shared branch:** `rules_between_the_parts` in `mosaic_js/tests/seams.rs`, where the page with pictures isn't ready after 30 s.

**Tools** for comparing engines, pages and the interpreter are in [`browsers/`](browsers), on `local/browsers`.
