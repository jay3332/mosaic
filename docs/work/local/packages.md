# Packages from Git
Status: ready
Updated: 2026-12-24 20:37 UTC
Paths: the new crate `crates/mosaic_package`, `crates/mosaic_check/src/package`, and `Cargo.toml` of the workspace and the checker

On [the third machine](machine-3.md).

## Done
- **`crates/mosaic_package`** has everything about packages that the checker had, moved with `git mv`: `toml`, `manifest`, `version`, `resolve`, `lock`, `sha256` and the part of `load` that finds packages. What is left in `mosaic_check/src/package` makes modules out of them. `mosaic_tools` didn't change. Codes and texts of diagnostics are as before. The [README](../../../crates/mosaic_package/README.md) says how it works.
- **Nothing to do costs 0.35 ms** for five packages with 500 files, instead of about 16 ms. Files are read again only when their name, size or time differs from what was noted.
- **Several at once, and stopped at any moment.** Files are written elsewhere and moved to their place as a whole. A folder that somebody may be reading is never changed or removed. What a killed process leaves is removed by the next one.
- **Fetching** takes up to eight repositories at once, and all versions of one in a single go.
- **Hostile repositories**: limits and rules below. Links and submodules are left out, nothing in a repository runs, and `git` can't ask for a password.
- **For `mosaic add`, `remove` and `update`**: `Resolver::add`, `remove` and `update`, and `Place::parse` for what somebody writes, such as `github.com/ana/charts@2`. They change `mosaic.toml` without touching anything else in it, and only if the packages can be found afterwards. They return what changed, and which dependencies have a newer version that isn't compatible. The command only has to print it.

## How it was tested
Linux with x86-64, 4 cores, other work running at the same time.

- `cargo test -p mosaic_package`: 49 passed, in about 6 s. With real repositories in folders: hidden files, links, submodules, names that mean something else on Windows, names that differ only in case, SHA-256 repositories, tags on something else than a commit, damaged notes and files, twelve at once, a process killed at 40 moments from its start to its end, a server that never ends, hooks and filters in the settings of the user, `ssh` that wants to ask.
- The same tests in the checks of GitHub for `6a961c0`: 49 passed on Linux with x86-64 and arm64 and on macOS, 46 on Windows, where three need what only Unix has: a link to `mosaic.toml`, and scripts in place of `git`'s helpers and of `ssh`.
- 3,000 changes of `mosaic.toml` in every mixture of the ways to write three dependencies: the result says what was wanted, and every comment about something else is still there.
- Breaking five rules on purpose (hooks, the lock, the stamp, the spelling of names, `file://` from the network) made exactly the test for each fail.
- `cargo run --release -p mosaic_package --example idle <folder>`: 0.343 ms at best, 0.365 ms in the middle, for a program with five packages of 100 files each. `mosaic_check::load` of the same program, which also reads the modules: 17.9 ms before, 2.1 ms now.
- `mosaic_check`, `mosaic_tools`, `mosaic_cli`, `mosaic_lsp`: all tests pass but three: `golden` of the checker (services, a wrong name of a service that is consumed), and the template `site`, whose `Router` isn't known yet, in `mosaic_tools` and in `mosaic_cli`. The same three fail on the shared branch without this work.

## Questions
1. Do these numbers suit the specification? They are generous for source code, and small enough that a mistake or a trick can't fill a disk. Chapter 7, after *Choose versions*, or the limits in the appendix:
   - at most 20,000 files in a version, together 256 MiB, and at most 512 MiB to download for it;
   - paths of at most 160 bytes, because Windows allows 260 for all of it by default;
   - names that exist on every system: no `< > : " | ? * \` and control characters, no dot or space at the end, not `con`, `nul`, `com1` and the like, only Unicode, and no two that differ only in upper and lower case.
2. Two rules that the specification needs, because the hash in `mosaic.lock` depends on the first: links, submodules, and files and folders whose names start with a dot aren't part of a version. And a package from the network can't have a dependency with a `file://` address.
3. A version that breaks one of these is reported as `package.version` now, with the reason. May it have a code of its own, `package.refused`? "Has no tag" and "is dangerous" are different things to do for the reader.
4. `mosaic add charts@2` takes the newest version that begins with 2 and writes that one. So the least version that will do is one that was tried. `mosaic update` stays with compatible versions and names newer ones; `--newest` would take them. Is that what you want for the command?

## For others
- `.github/workflows/ci.yml` tests the crate on every system now, in a commit of its own.
- For the table in `architecture.md`: | `mosaic_package` | Packages from folders and repositories, versions, `mosaic.lock`, changes of `mosaic.toml` | base, syntax |. `mosaic_check` depends on it.
- For `mosaic_cli`: `Place::parse` reads the argument, `Resolver::{add, remove, update}` do everything else. `NotChanged::Mistakes` has diagnostics for the files given to `Sources`, `NotChanged::Because` is a sentence. A folder comes before an address, so `mosaic add charts` means `./charts` if it is there.
- Branches can't be deleted from here: the server that `git` goes through answers 403. `local/apps` and `local/machine-3` are merged and can go.
