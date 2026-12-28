# Progress and times of commands
Status: ready
Updated: 2026-12-28 18:45 UTC
Paths: crates/mosaic_base/src/progress.rs, crates/mosaic_cli, crates/mosaic_tools, crates/mosaic_c/src/driver, crates/mosaic_c/src/whole, crates/mosaic_bundle, crates/mosaic_package/src/graph.rs, docs/design/tools.md

`mosaic build` shows in a terminal what it is doing, and says afterwards how long each step took. Other commands that can take long show the same while they work.

## Done

While it works, on standard error, redrawn in place ten times a second and only after 0.3 seconds:

```
  checking  0.31 s  214 files, 61,240 lines, 200,000 lines a second
  web       0.34 s  optimizing 0.21 s, generating 0.12 s
  linux      2.1 s  ━━━━━━━━━───────  compiling C, 31 of 52 files
  terminal          waiting
```

After the answer, which is the same as before, a build adds this on standard error. This one was built for the first time, with 4 threads:

```
  checking      0.12 s  61 files, 31,391 lines, 270,000 lines a second
  web           0.31 s  optimizing 0.04 s, generating 0.27 s
  linux     1 min 09 s  optimizing 0.03 s, generating 0.04 s, compiling the runtime 1 min 06 s,
                        compiling C 1.96 s (17 files), linking 0.09 s, packing 0.93 s (1 package)
```

- `mosaic_base::progress` knows the steps. The parts of the compiler say `begin(What::Linking)`, and what they return ends the step when it is dropped. It belongs to a thread, so no signature between the command and the C compiler had to change, and tests that build at the same time don't see each other. If nobody follows, no clock is asked.
- `crates/mosaic_cli/src/progress.rs` shows them, with pure functions from the steps and the size of the window to lines.
- `build`, `check`, `fix`, `test`, `prove`, `audit` and `diff` have it. `tests`, `parts`, `states` and `declarations` are counted there.
- `--quiet`, or `-q`, is one of the options that every command has, as `--json` and `--color` are. It leaves out the lines, the times of the steps and the sentence "Still building".
- `mosaic build --json` has `steps`, with the same numbers. No field has changed.
- What `mosaic_bundle` wrote straight to standard error, such as "Gets the start of an AppImage from …", now goes above the lines, or where it went before if there are none.

## Decisions

- **No percentage of the whole and no time that is left.** Nothing is known that they could be based on. There is a bar only where units are counted: C files, tests, statements, states, declarations.
- **The speed is only said for checking in a build.** There, the library is checked like the program, so its lines count, and it is said for all of them. `mosaic check` leaves out what the program doesn't use, so there would be no right number.
- **The cursor stays visible, below the lines, and no mode of the terminal changes.** So there is nothing to restore after Ctrl+C or `kill -9`, and no signal is handled. After Ctrl+C, the last lines stay.
- **Nothing is redrawn** in pipes, with `--json`, with `TERM=dumb`, in consoles of Windows that don't say that they know the codes (the rule for colors), and where `CI` is set. "Still building" comes there as before: after 5 seconds in a terminal, after 20 elsewhere.
- **`run`, `tree`, `render`, `try`, `why` and `states` don't have it.** With the examples they needed 0.06 to 0.21 seconds, so nobody would ever see it, and `run` gives the terminal to the program.
- When a window becomes narrower, most terminals break the lines, and xterm and GNU screen cut them. Which one it is decides how many rows are taken away, and it is known from `XTERM_VERSION` and `STY`.
- No new dependency.

## How it was tested

On Linux x86-64 only, with 4 threads.

RESULTS

## Open

- Nobody has tried it on macOS or Windows.
- Whoever presses Enter while it works, or stops it with Ctrl+Z and goes on, moves the lines, and a copy of one can stay above. Preventing that needs another mode of the terminal, which would then have to be restored.
- While the runtime is compiled for the first time, there is only the time: `build.py` and cargo don't say how far they are.
