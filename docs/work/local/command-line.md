# Programs for the command line
Status: ready
Updated: 2026-12-28 11:33 UTC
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
- All tests of `mosaic_ir`, `mosaic_interp`, `mosaic_tui`, `mosaic_cli` and `mosaic_rt` pass, and clippy says nothing about what is new. In `mosaic_rt`, what needs Xvfb or valgrind was left out, because they weren't there.
- For Windows (`x86_64-pc-windows-gnu`) and macOS (`aarch64-apple-darwin`) the library of the runtime and `mosaic_preview` were only type-checked.

The tests ran with a limit of 4 GB of address space for each program, and some need more:

- `mosaic_check`, `mosaic_preview`, `mosaic_tools` and `mosaic_js`: some tests start threads with large stacks, and failed when they ran beside others. All of these pass with fewer threads or in a process of their own.
- "functions that call themselves" in the golden cases of `const_funcs` needs a stack of 1 GB and fails. It does so without this branch too.
- `mosaic_c`: the unit tests and `driver`, `golden` and `library` pass. **`tasks`, `blocks`, `callbacks`, `externs`, `kernels`, `later` and `std` failed and say nothing about this branch**, because the address sanitizer can't start or a thread has no room. One test of `locale` failed for the same reason. The job "Native" has to run them.
- `mosaic_c --test core` fails with gcc, which refuses `edges.c` ("might be clobbered by longjmp"). This branch doesn't change that file. With clang all 21 programs are right.

On GitHub, *Whole* (run 52283731545) found three lists that didn't know the new module: a wrong program for `app.run` and for `cli.options`, the components of the library that show nothing, and the names that only an import brings. They are corrected and pass. What else fails there fails without this branch, too: `everything_in_the_library_fits` and `edges_do_the_same`.

Not run: anything on macOS and Windows, `tools/libraries.py`, `crates/mosaic_rt/tools/notices.py --check`, and `crates/mosaic_c/runtime/tests/run.py` by itself. The specification wasn't built, because there was no Typst; its scripts for the grammar and the tables pass.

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
