# `mosaic build`: the web

Status: ready
Updated: 2026-12-25 09:08 UTC
Paths: `crates/mosaic_tools/src/build/`, `crates/mosaic_cli/src/commands/build.rs`

## Done
The first step of `build`: `mosaic build [path] --target web --optimize … --out … --develop --json`.

- Without `--target`, it builds what the `app` names and can be built, and says what it left out. Targets that can't be built aren't among the choices yet.
- The result is in `dist/web` of the package, for a single file in `dist/<name>/web`: page, script, style sheet, files of the program, and scripts of the package that `extern js "./…"` names.
- It is made beside its place and takes it at the end, so a build that fails or is stopped changes nothing. What somebody else put there stays, and a folder without anything of ours is refused. A second build into the same folder at the same time is told so.
- At the end it says where the result is, the size of each file, and the time.

## How it was tested
- `mosaic_cli` `program` 57 of 57, five of them new, and six new tests in `mosaic_tools`. Clippy says nothing. On macOS only.
- All 40 examples: 27 are built. Each of them was opened in Chromium without a window, and 26 start without an error.

| Not built | Why |
|---|---|
| `uptime`, `drawing_board`, `syncups` | `mosaic_js/src/css/selector.rs:265` stops: "a condition that no selector can say" |
| `puzzles` | `mosaic_ir/src/uses/last.rs:111` stops: index 2 of an empty list |
| `compass`, `jetsnack` | `canvas.clip_rect` isn't there for the web |
| `commander`, `files`, `kilo`, `sqlime` | not made for the web |
| `checkout`, `invite_row`, `kernels` | nothing that could be shown |

- `ray_weekend` is built and stays empty: "Cannot read properties of undefined (reading 'Ra')". With `--develop` it isn't built, for the reason of the first row.
- **Fails here:** in `mosaic_cli`, `terminal` (`every_example_runs`, `gallery::sizes`), on a Mac with a load average of 70. Mostly the last output of a program is missing after it has ended. I think that macOS drops what nobody has read when the owner of a terminal ends, but haven't shown it. This branch changes nothing in what they test. GitHub's Mac should decide.

## Questions
1. Programs with addresses expect to be at the top of a site. Shall there be `--base /shop/` for others? `mosaic_js` has the option.
2. Packages of npm: they are refused, with a proposal to name an address or a file. Shall the build find them in `node_modules`?

## To go on
- `local/build-2`: programs for the system that it runs on, then packages for it.
- Not in this step: `--explain-size`, notices of licenses beside the result, sizes after compression, `mosaic run --target web`, names of pictures by content, a cache.
- `glow` takes 28 s with a tool built without optimizing; the others take less than 6. Look where, with a finished tool.

## For others
- `crates/mosaic_cli/tests/terminal/play.rs`: a program could end between looking at it and typing Ctrl+C. Thirteen of fifteen failures on a busy Mac came from that.
- The table above is for the engineers of `mosaic_js`.
