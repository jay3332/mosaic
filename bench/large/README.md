# Large projects

How the tools of Mosaic and Slint do when a project is large. The other comparisons here are about small programs, for which every tool is fast. Here a program writes the same interface in both languages, with 100, 1,000 or 5,000 components in as many files, and another one measures what somebody who works on it waits for: the preview, the editor, and builds.

```sh
node generate.mjs 1000 /tmp/large                          # writes /tmp/large/mosaic, /tmp/large/slint and /tmp/large/plan.json
node measure.mjs /tmp/large preview editor check           # some of it, ten rounds
node measure.mjs /tmp/large build release --rounds 3       # builds take much longer
node measure.mjs /tmp/large preview --only mosaic,slint --rounds 1 --pictures /tmp --out preview.json
node measure.mjs /tmp/large editor --rounds 3 --add --out large.json --note "Mosaic 1a2b3c4d"
```

`--add` puts more rounds to those that are in the file, if they were taken with the same programs on as many threads. `mosaic` doesn't say from which commit it is, so `--note` does.

**The numbers are in [bench/native/RESULTS.md](../native/RESULTS.md#large-projects)**, beside those of small programs. What has to be beside a table is printed with it: the processor and how many of its threads could be used, the versions, the date and the command.

`measure.mjs` changes files in the folder and puts them back, also when it is stopped. So only one of it can work there at a time.

It runs on Linux, with Node 20 or newer, `xauth` and `dbus-daemon`, and with these programs, which it finds in the path or where a variable says:

| Variable | Program |
|---|---|
| `MOSAIC` | `mosaic`: `cargo build --release -p mosaic_cli`. It needs clang for [builds](#builds) |
| `SLINT_VIEWER`, `SLINT_LSP`, `SLINT_COMPILER` | `slint-viewer`, `slint-lsp` and `slint-compiler` 1.19.1, from [its releases](https://github.com/slint-ui/slint/releases) |
| `XVFB` | `Xvfb` |

## The program

An office keeps invoices, tickets, shipments and so on. Each of these features has 8 to 13 components: a tag for the status, a row, a list with a filter and a search, a summary, actions, details, a screen that has the state, and some of a form, a history, a chart, a note and a legend. Up to 8 features are an area with tabs, and the window has all areas at its side. Below them are a theme and 24 small components, such as buttons, pills and panels, which are written by hand in both languages (`shared/`). Two thirds of the features also show something of the one before them, so a change goes further than its folder.

The same number gives the same files, and both versions show the same: the same texts, colors and sizes, the same states, and the same things happen after a click. Slint's has about 1.4 times as many lines, because each property of an element has a line of its own, as in Slint's guide, and `mosaic fmt` puts a view with a few properties into one. Neither `mosaic check` nor Slint's compiler has a remark.

What is different:

- The search field and the bars at the side of what scrolls are those of each library. Slint shows the hint in its field larger in the preview than in a built program, although both are told the same size.
- Slint's software renderer fades each part of a button that is off, and so its text more than the others do.
- Buttons and rows are the project's own. In Mosaic they can be used with the keyboard. In Slint each would need a `FocusScope` for that, and it was left out.
- Mosaic can translate every text. In Slint each would need `@tr("…")`, which was left out too.

## What is measured

Each tool has one turn in every round, in another order each time. The turn before the first round only fills the caches of the system, and looks whether everything works. The tables have the middle, and the lowest and highest in brackets, in milliseconds and MB.

### Preview

`mosaic run .` and `slint-viewer --auto-reload .`, which are the ways of both to see a program from a terminal while writing it. Slint also has a preview in editors, the first one that its guide names: it follows every key, also before somebody saves, and is about as fast after a key as the viewer after saving. Mosaic has none yet, so it isn't in the table. Slint is there twice, because it paints with OpenGL if nobody says anything else. On a display without a graphics card that is software, and its own software renderer may be faster. `mosaic run` paints with the processor.

Neither has to say when it is done. The window is as large as a private display, `Xvfb`, which keeps its pixels in a file, and `measure.mjs` compares this file with the one before it every millisecond. A picture counts as complete when at least 99 % of the pixels that change in the end are there, and it is the end when nothing changes for a second. If nothing changes for two minutes, the tool is given up, and the numbers that it has by then stay in the table.

- **From the start** of the program to the first pixels, and to the complete picture.
- **From saving** a file to the complete picture: a new sentence in a screen, which only its area uses, and another color of the small print, which nearly everything uses. The file is written in place, as VS Code does it. Then the change is taken back, which counts as well, and the picture has to be the first one again. Each change comes when the program has had nothing to do for a second. Slint's viewer looks at all files of the project again for each one that its compiler opens, so with 1,000 components a save takes it about twice as long as the start. If a finished file takes the place of the old one, as some editors do it, it can even compile twice there.
- **Memory** of all processes of the program (PSS), when nothing is left to do after the start and after these four changes.

### Editor

`mosaic lsp` and `slint-lsp` over standard input and output, with the messages that an editor sends. A time ends when the answer has arrived. The next question comes when the server has had nothing to do for half a second, so that none waits for the one before.

- **After opening the project**: until the first question for a definition gets the right answer, and until a mistake is reported that is in a file which nobody has opened.
- **A definition** in another file.
- **A key** that makes a mistake, until it is reported, and one that corrects it, until it is gone: in a screen, in the small print, and in the small print while the mistake is in another file that uses it.
- **Completion** after the dot behind a value with fields. The fields have to be in the list.
- **Renaming** the title of a panel, which many files set. The table also says how many files and places it changes, which has to be the same number for both.
- **Memory** at the end of all this.

### Compilers

`check` has each compiler alone, without anything that makes a program of what it writes. Two only look for mistakes: `mosaic check` and `slint-viewer --check`. Two also write code: `mosaic build --target web` a page that is finished, and `slint-compiler` C++, which still has to be compiled.

### Builds

`mosaic build` checks the program, translates it to C, calls clang, and links with the library that all programs share. It runs with `--offline`, so that it doesn't download what it needs to make an AppImage as well, because nothing makes a package of Slint's program here. Slint's program is an ordinary one for Cargo, with `slint-build` in its build script, and its users wait for rustc too.

- `build`: for development, with the information for debuggers that both have by themselves. From nothing but the libraries, then after the two changes of the preview. Slint is there a second time in the way that its guide recommends while somebody works on a program, with the feature `live-preview`: then the interpreter is in the program, and there is less for rustc to do. Nobody has to build it again after such a change, because the program that runs reads the files again. So for this one it is the time from saving to the new picture, taken as in the preview.
- `release`: the same from nothing for release, and the size of the program. Mosaic is there as `balanced`, which people get if they say nothing. Slint is there twice: with the profile of [its template](https://github.com/slint-ui/slint-rust-template) (link-time optimization and one codegen unit) and all features that are on by themselves, and as small as it gets. That is the way of [the small programs](../native) that gives the smallest one: the software renderer, only X11, no support for screen readers, `opt-level = "z"`, no symbols and no tables for unwinding.
- `libraries`: from nothing at all, for development. Mosaic's library comes with `mosaic`: name it in `MOSAIC_LIBRARY`. Where it isn't, it is built from its source once, and that is in the time.

In the first turn each program is started in the private display. It has to show something, and something else after each change.

## Files

```
generate.mjs        writes the two programs
parts/              what differs between features: words, the generated components in both languages, and the changes that are measured
shared/             the components that are written by hand, in both languages
measure.mjs         measures the preview and the editor, and prints the tables
lib/screen.mjs      the private display
lib/client.mjs      an editor, for a language server
lib/changes.mjs     changes the files, and takes that back
lib/builds.mjs      compilers and builds
lib/numbers.mjs     the middle, the spread and the tables
```
