# Two more templates for `mosaic new`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_tools/templates, crates/mosaic_tools/src/new.rs

By the ninth machine, on top of `local/both`. **Taken from the design:** [reach.md 7](../../design/reach.md#7-what-a-first-release-needs), line 11.

## Done

- `mosaic new x --template phone`: signing in with a service that keeps who it was, a wrong password, three places at the bottom, and a list with marks. Its "server" is one function to replace.
- `mosaic new x --template dashboard`: numbers, a chart, and a table to sort and filter, on pages with addresses. All of it is computed from one list.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Here, with the command of Tool 52300847440 (`local/audit`): their four tests pass, `mosaic fmt --check` and `mosaic check` have nothing to say, `mosaic audit` finds nothing broken, pictures were looked at, and the phone program was built for the web. **Not yet:** the tests of `mosaic_tools` and `mosaic_cli`.

## Questions

None.

## For others

Missing of line 11: a command-line tool, which needs `local/command-line`, and a game, which needs the package `game` to be found by `mosaic add`.
