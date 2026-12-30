# What didn't work on Windows and macOS
Status: ready
Updated: 2026-12-30 01:46 UTC
Paths: `crates/mosaic_preview/src/line.rs`, `crates/mosaic_interp/src/runtime/frames.rs`, `crates/mosaic_c/src/driver/device.rs`, `crates/mosaic_cli/src/{commands.rs,scripts/mosaic.bash}`, `crates/mosaic_cli/tests/program/{command_line,shells}.rs`, `crates/mosaic_tools/src/workspace/tests.rs`

Two runs of *Try* on commit `a187d21d6` had failures in `mosaic_tools`, `mosaic_cli`, `mosaic_mcp` and `mosaic_preview`. That commit didn't have the work of [file-watch](file-watch.md) yet, which had repaired groups 1 to 3 in `mosaic_tools` meanwhile. No run has had both that work and the tests of the other three crates.

## Each group

**1. Windows, `mosaic diff`.** Repaired by file-watch (`536acccaa`, `f161d2e49`): the folder of the repository goes through `one_path`, as packages do. The cause was the form `\\?\C:\…`, which the old code kept for that folder only. Read again here: the comparisons that would fail silently (`strip_prefix` for the packages, `starts_with(within)`) get both sides in the same form, also from the MCP server. New: a test that a folder has one path in each spelling, which also runs on Linux.
- Proven: all tests of `mosaic_tools` pass on Windows (run 52639174641).
- Open until a run: 4 tests of `mosaic_cli`, 2 of `mosaic_mcp`.

**2. Windows, programs for devices.** Linking with clang and the linker of Visual Studio was repaired by file-watch too. New: `linking` chooses by the compiler and not only by the system, because on Windows gcc of MinGW and zig are taken as well, and they don't understand `/OPT:REF`. The C of the played board was read for Windows: it uses no POSIX calls, writes files as bytes, and has a binary standard output while somebody uses it.
- Proven: the words for each linker by a test; the 10 tests of `build::device` on Windows by the same run.
- Open until a run: `build::makes_files_for_a_device`, `render::on_a_small_device`, and 2 of `mosaic_preview`, which are the only ones that use a device live.
- Nobody has tried MinGW or zig, and no run does.

**3. Windows, `fonts/math- 1-2.ttf`.** Only the test was wrong. It writes `math: 1.woff2`, and Windows allows no `:` in a name: what is behind it names a second stream of the file `math`. File-watch leaves the test out on Windows. Nothing to do here.

**4. Windows, `sockets::runs`.** A real mistake, on all systems. `mosaic run` of a program for the command line gave it the answers that had come (a line of the input, a message, a file) before it moved the clock of the program on. So after an `await`, `clock.now()` was the time before the wait, against [runtime.md](../../design/runtime.md), and `clock.sleep` right after an answer was too short by as long as the wait had been. In this test the 100,000 messages took "0 ms", and their time was counted into the pause after them. Now each answer has the time at which it is given. Built programs and windows did it right already.
- Proven on Linux, with the same program and 100,000 messages: 0 ms and a pause of 2,128 ms before, 1,115 ms and 1,299 ms after. The new case `rest` in `command_line.rs` failed before and passes now, and gets its line 500 ms late, so it needs no slow computer to notice.
- Not proven: that this was the whole cause on Windows. It fits the log: the pause can't be too short, as its timer begins after its start, and the program had 8 s in all while four tests ran at once. If the line is `false` again, breaking off or connecting takes long in WinHTTP, and the first thing to do is to print the pause.
- The limits of the test are as they were.

**5. macOS, `shells::in_bash`.** A real mistake: `source <(…)` reads nothing in bash 3.2, and that is what we told people to write. The help and the script say `eval "$(mosaic completions bash)"` now, which works in both. A second one: bash 3.2 has no `compopt`, so `a b.mos` was written without `\` before its space. There the whole completion counts as file names now.
- Proven with bash 3.2.57, built from its source on Linux: the old line gives `_mosaic: command not found`, the test passes now, and in a terminal the name gets its `\`. All else in the script works there.

**6. macOS, `shells::in_zsh`.** Only the test was wrong. The prompt has the name of the computer, which is so long there that the line breaks after `mosaic explain t`. The test has a short prompt now.
- Proven with zsh 5.8.1 on Linux: with a computer name of that length and without `TERM`, the old script gives the same torn text, and the test passes now.

## How it was tested
On Linux: of `mosaic_cli` the tests about command lines, shells, sockets, `diff`, `live`, `running`, `usage` and devices; of `mosaic_tools` those of `workspace`, `diff`, `build::device` and `build::native_fonts`; `driver` of `mosaic_c`; `outside` and `seeing` of `mosaic_mcp`; `runtime` of `mosaic_interp`; all of `mosaic_preview`, each test in a process of its own, because together they need more memory than one program was allowed. `cargo check --workspace --tests` has no errors, and `mosaic_cli`, `mosaic_tools`, `mosaic_preview` and `mosaic_c` with their tests also pass `cargo check` for `x86_64-pc-windows-gnu`. Clippy complains about three places in `mosaic_c` and `mosaic_tools` that this didn't touch.

## Open
- The runs: `mosaic_cli mosaic_mcp mosaic_preview` on Windows, `mosaic_cli` on macOS. The new test about paths in `mosaic_tools` hasn't run on Windows.
- In a window, `mosaic run` gives all answers of one turn of its loop the same time. That is only seen if so many come at once that they take long.
- `docs::tests::every_component_can_be_shown` is repaired elsewhere.
