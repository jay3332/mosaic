# The job for the list of packages

Status: working
Updated: 2026-12-30 08:58 UTC
Paths: packages-list, crates/mosaic_package/src/{web,site,list,graph}.rs, crates/mosaic_package/src/tests/served.rs, crates/mosaic_cli/tests/program/depend.rs, docs/design/tools.md, docs/guide/17-packages.md

It goes on from [package-files.md](package-files.md).

## Done

- [`packages-list/`](../../../packages-list) has all that belongs into `jay3332/mosaic-packages`, to be copied as it is. Nothing was sent there.
- **Two jobs.** `visit` runs `mosaic publish-list`. It can only read, and has no secrets. `publish` has the key of a repository for the files. A small job before them says what isn't set up yet, and then nothing else runs. All actions are named by their full commits.
- **`publish.py`** trusts nothing of the first job. It looks at the names, paths, sizes and hashes of all files again, opens each new archive, compares its `mosaic.toml` with the list and the tag, and takes only what adds something to what is there.
- `check.py` knows `[withdrawn]`, names that look alike, and that the tag and `version` have to agree.
- **Each problem with a server says what to do**: try again later, look at the address, ask for the new one, install `curl`, or get a newer `mosaic`.
- **A slow server is given up sooner.** A file may take a minute and a second more for each 50 kB of its limit, up to 15 minutes. It was 15 minutes for every file.

## How it was tested

## Questions

1. **The steps for the owner** are in `packages-list/README.md`, "Set up the files": a repository `mosaic-packages-files`, a key that works only there, an environment that gives it only to `main`, and the pages of that repository. I recommend to take them when the first package is proposed. Until then there is nothing to publish.
2. **How often.** Now once a day and after each change of the list. GitHub stops the daily run of a repository in which nothing happens for 60 days, and says so by mail.

## For others

- The commit of Mosaic that the job uses stands in `publish.yml`, as `MOSAIC`. It is built there once and kept. With the first release, its archive and hash belong there.
- If somebody takes over the first job, they can still put wrong files into a new version. Only a second visit from another place, or authors who sign, would change that.
