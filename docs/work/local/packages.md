# Packages from Git
Status: working
Updated: 2026-12-24 20:23 UTC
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

