# Packages, the rest

Status: ready
Updated: 2026-12-24 22:16 UTC
Paths: `crates/mosaic_package`, chapter 7 of the specification, `package.*` in `crates/mosaic_check/src/codes`, new files for the commands in `crates/mosaic_cli/src` and `crates/mosaic_tools/src`

On [the third machine](machine-3.md). What came before is in [packages.md](packages.md).

## Done

**Chapter 7** has two new sections and a longer one.

- *The files of a version*: which files count, the limits (20,000 files, 256 MiB, 160 bytes for a path; they are in appendix D now), names, paths that lead out of the repository, and `file://` in packages from the network. All of them are `package.refused`.
- *The lock*: what an entry has, and what the hash is made of, exactly enough to compute it with `sha256sum`.
- *Dependencies and versions* also says which addresses are the same repository.

**`package.refused`** is the code for all of these, with a text for `mosaic explain`. They had `package.toml` or `package.version` before.

**Names with accents.** Two names that differ only in how Unicode writes an accent are refused on every system. The task proposed to compare names without their combining marks. There was a better way without a new table: `mosaic_bundle` had the whole one already, 13 kB, for the names of files in disk images. It is in `mosaic_base::decompose` now and used by both. So `é` as one sign and as two are equal, and `é` and `e` are different names, as they are on macOS.

**`mosaic add`, `remove` and `update`**

- One line for each package that changed, also for those that only other packages need: they become part of the program, so whoever adds something should see them. `--json` has the same. Both are in `docs/design/tools.md`.
- `add` names the modules that can be imported afterwards, without those that export nothing.
- `update` says when there is a version that isn't compatible, with the command that takes it.
- `--in <folder>` changes another package than the one around the current folder. For agents, which often stay in one folder.
- If another package asks for a newer version than `mosaic.toml` does, the line says which one is used.
- Mistakes in `mosaic.toml` are told as `mosaic check` does, and nothing changes. What makes no sense ends with 2, what can't be done with 3.
- `mosaic add button` says that there is no list of packages, and that what comes with Mosaic is always there. `install`, `uninstall`, `rm`, `upgrade` and `outdated` lead to the right command. Shells complete the names of dependencies.
- What they do is in `mosaic_tools::dependencies`, so the servers for editors and agents can have it, too. `mosaic_cli` has one small file for the options.

The skills say how to add a package, and to ask before adding code of somebody else. Chapter 17 of the guide has the commands.

## How it was tested

On x86-64 with Linux and four cores. Random tests were running at the same time.

- `cargo test`: `mosaic_package` 50 passed, `mosaic_base` 8, `mosaic_bundle` 37 (2 ignored, as before), `mosaic_tools` 95 of 96, `mosaic_cli` 45 of 46. The two that fail are `every_template_is_right` and `new_packages_have_no_problems`: `Router` is unknown in the templates, on the shared branch too.
- `mosaic_check --test golden` and `--test look`, and `mosaic_fuzz --test parts`, fail in the same places as on `8eddd9f` without my changes. I ran both and compared the outputs.
- `cargo fmt --check` and `clippy` with warnings as errors for these five crates, and `clippy` for `mosaic_check`: nothing.
- `make -C spec check`, `spec/diagnostics.py --check`, `skills/check.py` and `docs/guide/check.py`: no problems. I looked at the new pages of chapter 7 as pictures.
- The six tests of `mosaic_tools::dependencies` and the four of the commands use real repositories that `git` makes in a temporary folder, with tags, versions that aren't compatible, and packages that need each other.
- Nothing was tried against a real server: the network here only has `github.com` for this repository.

## Questions

None that keep this from being merged. One to decide when it suits you: a version whose tag is `v1.2.0` can say `version = "1.1.0"` in its `mosaic.toml`. The tag counts, everywhere. Should `mosaic check` in the package itself say something? I left it as it is, because only the author can see both.

## For others

- `mosaic_base::decompose` was `mosaic_bundle`'s. `mosaic_bundle` depends on `mosaic_base` now.
- `mosaic_tools` depends on `mosaic_package`. The board asked for the commands as new files in `mosaic_cli`; most of it is in `mosaic_tools/src/dependencies.rs`, for the servers that will need it.
- `crates/mosaic_fuzz/src/mistake/codes.rs` has `package.refused`, because its test wants every code.
- `docs/guide/17-packages.md`, `docs/design/tools.md` and the skill for the language have the commands.
- In `mosaic_package`, `Origin` has the version, and `NotChanged` tells mistakes in `mosaic.toml`, names, requests that make no sense and failures apart.
- An address with a space or a letter that isn't ASCII has to be written with `%20` and the like, as the specification says.
