# Packages from Git
Status: question
Updated: 2026-12-24 19:42 UTC
Paths: as on the board: the new crate `crates/mosaic_package`, and `Cargo.lock` as a consequence

On [the third machine](machine-3.md).

## Done
Reading. The board says that nothing fetches packages yet, but `crates/mosaic_check/src/package` does: it reads `mosaic.toml` and `mosaic.lock`, chooses versions, runs `git`, keeps files in a cache and reports the three codes, with tests against real repositories. It is good, and I don't want to write a second one next to it.

What it lacks, compared with the task:

- Nothing to do isn't free: `Store::get` reads and hashes every file of every version each time.
- Two processes at once: a checkout whose files were changed is removed and put back while another process may be reading it.
- A process that is killed leaves its folder in `work/` forever.
- Repositories that mean harm: no limit for the size or the number of files, names that differ only in upper and lower case, names that Windows understands in another way (`con`, `a:b`, a dot at the end).
- Versions are fetched one after the other, with six runs of `git` for each.
- Nothing to build `mosaic add`, `remove` and `update` on: the versions that a repository has, and changing `mosaic.toml` without disturbing the rest of it.

## How it was tested
## Questions
1. May `mosaic_package` take over `toml`, `manifest`, `version`, `resolve`, `git`, `lock` and `sha256` from `mosaic_check/src/package`? The checker would keep `load.rs` and `files.rs`, which make a `Project` out of the packages, and depend on the new crate, which itself needs only `mosaic_base`. Meanwhile I build the crate this way, with the same names, and leave `mosaic_check` as it is. When the crate is done, the change in the checker is one commit that removes files and changes imports. Who makes it: you, or I at a moment that suits whoever works there?

## For others
Nothing yet.
