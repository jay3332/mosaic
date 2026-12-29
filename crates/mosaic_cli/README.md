# mosaic_cli

The program `mosaic`. It reads commands, asks [`mosaic_tools`](../mosaic_tools) for an answer, and writes it. How every command behaves is
described in [`docs/design/tools.md`](../../docs/design/tools.md); `mosaic help` lists those that there are, each with an example.

```sh
cargo run -p mosaic_cli -- new garden
cargo run -p mosaic_cli -- check garden --watch
```

## Parts

| File | Does |
|---|---|
| `src/commands.rs` | The table of commands, with their arguments, options, help and example |
| `src/commands/` | What each command does: usually opening a package and giving an answer of `mosaic_tools` |
| `src/arguments.rs` | Reads words with that table. What isn't in it is answered with the most similar thing that is, and what people know from other tools with what to do here (`dev`, `publish`, `render`) |
| `src/output.rs` | Writes answers as text or JSON, with colors only on terminals, and stops quietly when nobody reads anymore |
| `src/progress.rs` | Shows what a command is doing while it does it, and after a build how long each step took. What is done says `mosaic_base::progress`, which the parts of the compiler tell it |
| `src/help.rs` | `help`, `--help` and `--version`, made from the table |
| `src/complete.rs`, `src/scripts/` | Completion in bash, zsh and fish. The scripts ask the program itself, so they never go out of date |

## Adding a command

1. Write what it does in `mosaic_tools`, as a function that gives a value with the trait `Answer` or a `Failure`.
2. Add an entry to `COMMANDS`, and a function that takes the `Call` and gives that value to `Output::answer`. Help, completion, suggestions for
   misspelled words, `--json`, colors and the number that the program ends with follow from that.
   A command that shows a program takes its options from `commands/seeing.rs`, where those for what is around it are defined once. `seeing::open` finds
   what is meant: something that is shown by itself, or a program that is running.
3. Test it in `tests/program/`, which runs the real program in folders of its own.
4. A command that can take longer than a moment calls `Output::show_progress` before it begins. Everything that `Output` writes takes the lines away first, and
   who writes past it calls `Output::hide_progress`.

A command that waits for something else to exist isn't in the table until it does. `MISSING` in `src/arguments.rs` says what helps until then; a test fails
when a command is in both.

## What others rely on

- The numbers at the end: 0 when nothing is wrong, 1 when the program that was looked at has a problem, 2 for wrong words, 3 when the tool itself
  couldn't do its work.
- With `--json`, exactly one JSON value on standard output, also for failures; with `--watch`, one for each check, each on its own line.
- Without it, answers are on standard output and failures on standard error.
- `lsp` and `mcp` say on standard error what they wait for if a person has started them in a terminal, and nothing otherwise.
- What is being done is only shown on standard error, and only if that is a terminal: `build`, `check`, `fix`, `test`, `prove`, `audit` and `diff` do it after
  0.3 seconds, and take it away before they write their answer. After an answer, `build` adds how long each step took. `--quiet` leaves out both.
- Nothing moves the cursor in pipes and files, with `--json`, with `TERM=dumb` and where `CI` is set. There `build` says on standard error that it still
  works, after 5 seconds in a terminal and after 20 elsewhere, but never with `--json` or `--quiet`.

## Tests

```sh
cargo test -p mosaic_cli
```

`tests/terminal` runs programs with `mosaic run` in a pseudo-terminal, whose other end is the emulator of `mosaic_tui`: every example that makes sense in
a terminal is started, looked at and ended (`everything.rs`), every component of `std/ui` is used with keys and the mouse (`gallery.rs`, with the program
`gallery.mos`), and files change while a program runs (`running.rs`). `progress.rs` looks at what commands show while they work. For looking at a program while working on it there is `stage.rs`, which plays a script and
writes pictures; how to start it is at its beginning. It also takes compiled programs.

Tests of completion run in the shells that are installed and pass without those that aren't. Tests of missing permissions pass without a check
for administrators, who may read and write everything.
