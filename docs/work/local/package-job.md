# The job for the list of packages

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 13:47 UTC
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

- **Try 52741638803** on f48a4dc93, `mosaic_package` and `mosaic_cli`: one test failed, and Clippy had one complaint, both in tests. `every_fault_says_what_to_do` expected another message for an archive that is announced as too long: the list says its size, so the answer is "sends more than" and not "can't be read". Both are repaired. The repair is tested with `local/all-next`.
- That test stopped there, so I tried the cases behind it by hand, with the command of Tool 52721748265: answers that are too long, 500, 403 and 404 for each of the four files, and a connection that breaks. Each message says what to do.
- `test_publish.py` has 8 tests for what `publish.py` must not take: paths that lead elsewhere, links, damaged and too large archives, wrong hashes, sizes, tags and names, and changes of what is there. They pass.
- **Both jobs by hand** with the same command: a first run, one with nothing new, and one with a new and a withdrawn version. `publish.py` took the same files that `mosaic publish-list` had made.
- Never run: `publish.yml` itself, a server at an `https://` address, Windows and macOS.

**1,000 packages with 10 versions**, on a runner of GitHub, with the server on the same computer. So the times have no network in them, and none of the start of the command:

| | Time | Loaded |
| --- | --- | --- |
| The first search | 26 ms | 317 kB, 2 files |
| The next one, within ten minutes | 4 ms | Nothing |
| `add` without a search before | 83 ms | 324 kB, 7 files |
| `add` after a search | 60 ms | 8 kB, 5 files |
| The first search in a repository, as today | 192 ms | Not measured. All of it is 94 kB, packed |
| The next one | 13 ms | Nothing |

The packages in this test are tiny, so `add` loads as much more as the package has. The files aren't sent compressed, which would make the 317 kB smaller. How long the job takes for so many packages wasn't measured.

## Questions

1. **The steps for the owner** are in `packages-list/README.md`, "Set up the files": a repository `mosaic-packages-files`, a key that works only there, an environment that gives it only to `main`, and the pages of that repository. I recommend to take them when the first package is proposed. Until then there is nothing to publish.
2. **How often.** Now once a day and after each change of the list. GitHub stops the daily run of a repository in which nothing happens for 60 days, and says so by mail.

## For others

- **Do the pages of GitHub compress the files?** They do if they are asked: `https://pages.github.com/versions.json` has 1,287 bytes, and 517 for a request with `Accept-Encoding: gzip`. The documentation of GitHub doesn't say so, as far as I found. **Done in [site-packages.md](site-packages.md).** Before, `mosaic` called `curl` without `--compressed`, so it didn't ask, and got 317 kB for the first search among 1,000 packages. Asking would be a change in `crates/mosaic_package/src/web.rs`. It needs care, because not every `curl` can do it, and because the limits for the size of a file have to count for what is unpacked, too.
- The commit of Mosaic that the job uses stands in `publish.yml`, as `MOSAIC`. It is built there once and kept. With the first release, its archive and hash belong there.
- If somebody takes over the first job, they can still put wrong files into a new version. Only a second visit from another place, or authors who sign, would change that.
