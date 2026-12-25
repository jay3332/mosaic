# mosaic_tools

What the program `mosaic` does, as a library. The [program](../mosaic_cli), the language server and the server for agents use the same
functions, so they always agree. The contract is [`docs/design/tools.md`](../../docs/design/tools.md).

```rust
use mosaic_tools::{Answer, Style, View, Workspace};

let workspace = Workspace::open("examples/mail".as_ref())?;
let report = workspace.report(View::default());
print!("{}", report.text(Style::default())); // for people
println!("{}", report.json());               // for programs
std::process::exit(report.exit().code().into());
```

## Parts

| Module | Has |
|---|---|
| `answer` | `Answer`: data with a text, a JSON value and the number that a program ends with. `Failure`: why there is none, and what to do |
| `workspace` | `Workspace`: a package that is open and checked in memory, with the changes of editors that aren't saved |
| `report` | `Report`: problems with their places in the source, reasons and fixes |
| `position` | Places as lines and columns: characters for people, UTF-16 for editors |
| `style` | Colors and widths of terminals, wrapping, tables |
| `files` | Finding modules, writing files in one step without losing links or permissions |
| `watch` | Waiting for changes |
| `stage` | `Stage`: a component or a whole app that runs without a window, and what `tree`, `render`, `try` and `state` say about one or about a program that is running |
| `live` | What a program that the interpreter runs answers to tools, and finding the program that somebody means |
| `why` | What decides how a view looks, how the layout comes to a size, and what makes views update |
| `diff` | What behaves differently than in a commit of Git, by running both versions |
| `test` | Running the `test` blocks of a package, and saying what a failed one has seen |
| `prove` | What `spec` blocks and kernels say, and whether that is so |
| `fix` | Making the fixes that are certain, until none is left |
| `format` | Formatting files and texts |
| `declarations` | What a file declares, with signatures and doc comments |
| `outline` | A package in as few words as possible |
| `docs` | Searching and showing documentation |
| `icons` | Finding icons by meaning |
| `explain` | What codes of messages mean |
| `doctor` | What is installed, and how to get what is missing |
| `new` | Making packages, from `templates/`. Names for imports and components come from the name of the folder, and never collide with a name that the template uses |
| `run` | What a program has while somebody writes it; the command itself is [`mosaic_preview`](../mosaic_preview). `run/system/` has the services of the system for a program that isn't compiled, `run/page/` shows one in a browser, and `run/watchdog.rs` stops one that never ends: after so much time of its own, where the system says how long it has computed, so that a busy machine isn't taken for an endless program |

## How it works

**Checking.** A `Workspace` checks when somebody asks and something has changed since. The files of the standard library are part of the
program and are parsed when they are needed; files that didn't change aren't parsed again.

**Fixing** happens in rounds: errors first, and warnings only in files without errors, because what looks unused may be needed by a line that
isn't right yet. Fixes that overlap wait for the next round. A fix is taken back when a file could be parsed before and can't be after it.
Files of packages from repositories are never changed. `FixReport::limit` says how many are listed; the rest is counted.

**Watching** compares times and sizes of files a few times per second. That works on every system, in containers and on network folders. A
change counts when nothing else has changed for a moment, so saving many files at once gives one answer.

**Running.** `mosaic_preview` shows a program in a terminal with `mosaic_tui`: its `terminal_theme`, or `terminal_dark_theme` in a dark terminal, and the color of its
surface behind everything. When a file changes and the program can still be checked, it goes on with the state that it has. Otherwise it stays as it
is, under a sheet with the first problem, which Escape closes. What a program prints is shown after it has ended, since the screen is in use. Its data
is in a folder of its own, or in that of `MOSAIC_DATA`.

**Docs.** Examples come from the programs in `examples/`, then from the package that is open, then from the library itself. Components have
theirs in `src/docs/gallery.mos`, which a test checks. Add one there for each new component: another test fails without it. An example shows the thing itself: a method is looked for as `.name(`, and a field
as an argument of its own type or after a value, because a word alone also stands for other things.

**Showing.** `stage::open` finds what is meant, `Surroundings` say what is around it, and a `Stage` runs it. Only the part of the library is
checked that the program uses. The workspace keeps the checked program, so another component, size or theme takes only what it takes to start.
Files with errors are left out if nothing that is shown needs them. Clocks, chance and made-up values are the same every time, and nothing
reaches the network or files.

**One interface.** Everything that looks at a program or uses it asks a `mosaic_live::Program`: a `Stage` here, or a connection to a program that is
running. The program finds views by their names and gives them numbers, and says what is on the window at one moment. Which view is meant, why
something can't be done and what is different is found out here, so it is the same for both. In the tests of the stage, a program is asked through
the words as they are sent too, which shows that nothing gets lost.

**Trees** say of the library's components only what people can read or use: a text field is one line, not the five views that it is made of. The
same views in a row are one line too. What the program makes itself is always there.

**Reasons** come from three places, which have to agree. The scene knows which of the values that a view was given count now, but not where they
are from. The program knows the calls and layers behind them, but no longer what something stronger always hides. The source has all of it, with
places. So `why/said.rs` reads the call in the source, `why/chain.rs` lays that beside the program and the scene, and a test compares both for
every view of all examples. `why/sizes.rs` names a rule of the layout only if that gives the size that the view really has.

**Differences** are found by running both versions next to each other: `diff/commit.rs` takes the older one out of Git, `diff/things.rs` pairs what
is declared, `diff/walk.rs` brings both to the same states, and `diff/look.rs` compares what they show there. `diff/align.rs` finds out which view
is which, because nothing in a program says that. Everything is bounded by numbers and not by time, so the answer is the same on every machine.

**States** come from `mosaic_prove`, which finds them in the code. `states.rs` puts ways with the same cause together, and says what isn't known.

**Texts** contain names from files and folders. `style::printable` keeps characters that would change a terminal out of them.

## Tests

```sh
cargo test -p mosaic_tools
```
