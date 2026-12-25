# `mosaic prove`
Status: working
Updated: 2026-12-25 07:54 UTC
Paths: crates/mosaic_cli, crates/mosaic_tools/src/prove, docs/design/tools.md

## Done
`mosaic prove [path]` with `--watch` and `--json`, on top of `local/test-command`: for each component with a `spec` and each kernel, how many statements are proved, tested, refuted, unknown or about nothing. What isn't proved is shown as `check` shows problems, and the exit code is 1 then, also for unknown.

## How it was tested
Run 51750588424 (`Try`, `mosaic_cli` and `mosaic_tools`, commit `c7439847`): 250 tests pass and 3 fail, the same three as in [`test-command`](test-command.md), which the shared branch has without this work. No run is green until that is. By hand on all 40 programs in `examples` with the build of `c2f6281c`: 0.2 to 4.1 s each.

## For others
Specs in `examples` that aren't proved, so that `mosaic prove` ends with 1 there:

| Program | Answer | Why |
| --- | --- | --- |
| `ports/compass`, `home.mos:190` | refuted | At 320 px the button's edge is at 321 px when a month has no name |
| `invite_row.mos:22` | unknown | `string.split` and a loop |
| `apps/commander`, `panel.mos:152` | unknown | Rounding of `float` |
| `apps/player`, `library.mos:197` | unknown | How many lines the line breaks in a text make |
| `apps/stack`, `main.mos:254` | unknown | Takes too long, 4 s |
| `ports/syncups`, 3 statements | unknown | Contrast of colors that aren't constant, line breaks |
