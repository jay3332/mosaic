# A ninth machine
Status: ready
Updated: 2026-12-25 07:36 UTC
Paths: docs/work/local/machine-9.md

## Done
A small server that keeps to [`small-machine.md`](../small-machine.md). Tokens don't have to be saved here. Its name in reports is *the ninth machine*.

| | |
| --- | --- |
| System | Debian 12, x86-64 |
| Processor | 2 virtual cores, shared with other work |
| Memory | 4 GB, of which about 1.1 GB are free |
| Disk | 17 GB free, of which it uses at most 10 |
| Graphics, displays, phones, browsers | None |

| Tool | Version |
| --- | --- |
| Rust | 1.101.0 with rustfmt, only for formatting and the small crates |
| C, Python, Git | gcc 12.2, 3.13, 2.39 |
| Node, clang, Typst | None |

It works on `test-command`, `review` and `newcomer` at the same time.

## How it was tested
- `mosaic` from run 51747595898 of `Tool` starts here. `check` of `examples/dashboard.mos` takes 0.13 s and finds nothing, and `check` of `examples/apps/board`, `docs` and `tree` work.
- `ci/small.sh` runs commands as it should.
- Nothing has been compiled here.
