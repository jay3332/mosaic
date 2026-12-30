# A list of packages as files

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 08:46 UTC
Paths: crates/mosaic_package/src/{archive,web,site,publish,list,store}.rs, crates/mosaic_tools/src/publish.rs, crates/mosaic_cli/src/commands/dependencies.rs, docs/design/tools.md

The first two steps of [For 1.0: a list and packages from a domain of Mosaic](../../design/tools.md#for-10-a-list-and-packages-from-a-domain-of-mosaic).

## Done

- `mosaic publish-list <list> <files>` reads a list, visits its repositories, checks each new version with `mosaic check`, and writes `state.json`, `list.json`, `charts/versions.json` and `charts/2.1.0.tar.gz`. It isn't in the help. It is in the command and not in `tools/`, because it uses the same code for repositories, limits, hashes and checks as a build.
- `MOSAIC_PACKAGES` can name such files, by the address of a server or as a folder. `mosaic search` and `add` find packages there, and a build and `update` get versions from there. Without it, all is as before: the list on GitHub, and packages from their repositories.
- `mosaic.toml` and `mosaic.lock` don't change. A build finds a package in the list by the address of its repository, and gets the same commit and hash. If the list doesn't have a version, or something in it is wrong, the repository is asked. If both fail, the message has both reasons.
- A list can withdraw a version, with the reason.
- [tools.md](../../design/tools.md#the-files-of-a-list) has the rules, and what strangers could try.
- Left out: the signature, `format = 2`, `charts = "2.1"`, packages in a folder of a repository, and everything that needs a domain, a key or an account. Nothing was sent to `mosaic-packages`.

## How it was tested

Tool 52711044797 built commit 11d4de4e9 without a warning. After it, only a file of tests and this report changed. With that command, on Linux, by hand:

- A list with a package of two versions and one with a wrong name in its code: the two versions were taken, the third was refused with the file and the line. Python's `tarfile` and `tar` read the archives.
- `search`, `add` and `check` from a server on 127.0.0.1 and from a folder, with the package's repository moved away. With an empty cache, `mosaic.lock` was enough.
- A second run of the job, with nothing new: every file has the same bytes as before.
- Half an archive, the archive of another version, and a changed `versions.json`: refused, with both reasons if the repository is gone too. With the repository there, the package came from it instead of the wrong archive.
- A server that isn't there, and a repository that isn't `https`: a message that says so.
- `curl` 7.88.1 with the same arguments against a server that leads elsewhere, stops after half a file, sends too much, or answers 404 and 500: refused each time.

Not compiled yet: the Rust tests, `crates/mosaic_package/src/tests/{archives,served}.rs` and `a_list_as_files` in `crates/mosaic_cli/tests/program/depend.rs`. They have the archives and servers of the table in tools.md. Not tried: a server at an `https://` address, Windows, macOS, and a list with many packages.

## Questions

1. **The list on GitHub** is there: `jay3332/mosaic-packages`, with a README, a check for pull requests and an empty folder `packages`. I first wrote here that it had to be made, which was wrong. Until somebody proposes a package, `mosaic search` answers that the list has no packages.
2. **Where the job runs.** I recommend a workflow in `mosaic-packages`, once a day and after each merge. The job that visits strangers' repositories gets no secrets; a second one puts the finished files into a repository of their own, so that every change can be seen.
3. **Where the files are until there is a domain.** I recommend the pages of that repository. They give out files over `https`, which is all that is needed. 1,000 packages with 10 versions of 100 kB are 1 GB, so later it needs a place for files behind the domain.
4. **The domain.** I recommend to buy it before the first release that uses the files by default, because the address stands in every `mosaic` that is given out.
5. **The key.** It has to be there before the files become the default: until then, whoever has the server decides what a program gets that has no `mosaic.lock` yet. I recommend that you make both keys yourself, and that the second one is never on a computer with a network.
6. **The version in `mosaic.toml` has to be that of the tag**, otherwise the version isn't taken. An address with Git doesn't ask for this today. I recommend to keep it in the list, because two numbers for one version confuse everybody. **Decided:** it stays.
7. **Names that look alike**: without `_`, with `0` as `o` and `1` as `l`. The design only had `_`. I recommend to keep all three. **Decided:** they stay.

## For others

- `Store` and `Loader` have a new field, `files`. `None` is the behavior from before.
- `mosaic_package` depends on `miniz_oxide` now, which `mosaic_bundle` already used.
- `check.py` of `mosaic-packages` doesn't know `[withdrawn]` and names that look alike yet. `local/package-job` has a newer one.
- A version that isn't taken is checked again in each run. With many of them, the job takes longer than it has to.
