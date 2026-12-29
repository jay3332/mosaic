# Finding packages by name

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_package/src/list.rs, crates/mosaic_tools/src/{packages,dependencies}.rs, crates/mosaic_cli/src/commands/dependencies.rs

By the ninth machine: row 7 of [reach.md, section 7](../../design/reach.md#7-what-a-first-release-needs).

## Done

- `mosaic search charts` finds packages in a list, and `mosaic add charts` or `charts@2` takes one from there. [tools.md](../../design/tools.md#packages-by-name) has the rules.
- The list is a repository, fetched like a package: with limits, without running anything in it, kept in the cache.
- `mosaic search` was another name for `mosaic docs` before. `mosaic find` still is.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

On GitHub, all together on `local/profile`: `mosaic_js` with a browser and Node, and `mosaic_interp` (Try 52411557751); `mosaic_cli`, `mosaic_tools`, `mosaic_live`, `mosaic_preview` and `mosaic_play` (Try 52417124090). In C, `mosaic_c`, `mosaic_rt` and `mosaic_tui` (Try 52423726002).

- By hand on Linux, with the command of Tool 52386407382 and a list in a folder: by name, by another word, by two words, a name with a letter missing, no match, `--json`, two files with mistakes, a folder that is not there. Adding a package that the list does not have names the nearest one. Not tried: a list in a repository on the internet, because there is none yet.

## Questions

- The list has to be made: a repository `jay3332/mosaic-packages` with a folder `packages`. Until then `mosaic search` says that it can't read the list, and `mosaic add` works with addresses as before. Is this the right place and name?

## For others
