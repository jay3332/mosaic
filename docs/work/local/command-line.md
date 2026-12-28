# Programs for the command line
Status: working
Updated: 2026-12-28 10:39 UTC
Paths: std/core/cli.mos, std/core/cli_options.mos, `run` in `app` (mosaic_check, mosaic_ir, mosaic_interp, mosaic_c, mosaic_rt, mosaic_preview, mosaic_tools, mosaic_cli), examples/command_line, docs/guide/21-command-line.md, the chapter on apps in `spec`

The first step of the section on the command line in [reach.md](../../design/reach.md): `app Names { run = main }` with `main(args: List<string>) -> int`, and `std.cli` with typed arguments and a service to print, complain and read. Views below the prompt (`cli.show`) are the second step and not a part of this branch.

## Done

- `run = main` takes a function or a lambda, `async` or not. The checker says `app.run` for another function, a window beside it or a target without a command line, and `cli.options` for a type that arguments can't be read into.
- `cli.parse<T>` reads a struct or an enum: arguments by position, options, lists, optional ones, subcommands, `--help` from the comments, and the nearest name after a mistake.
- `cli` prints, complains, reads lines or everything, and colors only where somebody sees it. `TestCli` stands for it in tests.
- Exit codes: what `main` gives, 1 for what isn't from 0 to 255, 130, 143 and 129 after signals, 141 when nobody reads the output. `defer` runs before, for a second at most.
- `mosaic run file.mos -- words`, and `mosaic build` for linux, macos and windows. `files` begins in the current folder, `print` and `log` go to the standard error.
- Two examples, a chapter of the guide, sections in the specification.

## How it was tested

On Linux x86-64 only.

- `crates/mosaic_cli/tests/program/command_line.rs` runs one program with `mosaic run` and the same one built, and expects the same output, complaints and codes: options, subcommands, input, two readers, files, three signals, a closed pipe. The test of the built one is ignored by default, as others that build. All 4 passed.
- By hand, both ways alike too: a second signal, a loop that never waits, a full disk, input that isn't UTF-8, `in_background`.
- Built programs have 460 to 630 kB (the goal is 1 MB) and start in 0.6 ms (the goal is 10 ms).
- The golden cases of the checker, the examples and the guide pass, except for "functions that call themselves" in `const_funcs`. It needs a thread with a stack of 1 GB, which the limit on memory where this was tested doesn't allow, and fails there without this branch too.

Not run: macOS, Windows, and the sanitizers. The specification wasn't built, because there was no Typst; its scripts for the grammar and the tables pass.

## Questions

- Short options such as `-n 5` aren't in the design, so there are none. Should there be, and who chooses the letter?
- After a panic, a program ends with 1 in `mosaic run` and with 70 when it is built. This is so for all programs, but matters more here. Should both be 70?
- An installation needs a third library, `libmosaic_rt_line.a`, which `tools/libraries.py` makes. The alternative is to build such programs with the library for windows, which is larger.

## For others

- `MOS_INTERFACE` is 22 here. A branch that also raises it has to take another number.
- `crates/mosaic_c/src/code/platform.rs` has five more lines in `NOW` and `LATER`, all beginning with `cli.`.
- Generic functions of services can't be compiled ("Nothing says what T is here"). That is why `parse` is a function beside the service.

## Left

The views below the prompt, and the three tools of the proof: the one that picks from a list needs them.
