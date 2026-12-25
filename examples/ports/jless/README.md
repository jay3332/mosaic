# jless

A viewer for JSON files. One moves through the values with the keys of vim, closes and opens objects and arrays, searches with patterns, and copies values and paths. It is made for terminals and works in a window with a mouse too.

## Where it comes from

- Original: [jless](https://github.com/PaulJuliusMartinez/jless), commit `e6cdef7` of 1 June 2024, written in Rust.
- Copyright (c) 2021 Paul Julius Martinez
- License: MIT, see [`LICENSE`](LICENSE).

## Lines

| | Lines of code | Characters |
| --- | --: | --: |
| `src/*.rs` without tests and without YAML | 5,348 | 139,360 |
| Tests in these files | 2,856 | 73,014 |
| `yamlparser.rs`, which is left out | 393 | 10,574 |
| `src/*.mos` without tests, help and sample | 2,943 | 84,802 |
| `help.mos` and `sample.mos` | 246 | 11,796 |
| Tests in `src/*.mos` | 1,808 | 64,582 |

Counted the same way on both sides: no blank lines and no comments, and characters without indentation. The text of the help is a file of its own in the original, with 259 lines, and isn't in its numbers.

In the original, 367 lines read keys from the terminal and write escape codes to it (`input.rs`, `terminal.rs`). They have no counterpart here. On the other side, 472 lines here are an engine for regular expressions (`pattern.mos`, `regex.mos`). The original takes one from a package.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `jsontokenizer.rs`, made by the package `logos` | `Lexer` in `tokens.mos` | There is no generator for lexers. The tokens are few, and one `match` reads them. |
| `jsonparser.rs`, functions that call themselves | `parse` in `parser.mos`, one loop with a list of open containers | A file with 40,000 nested arrays can't use up the stack. |
| `FlatJson(rows, pretty, max_depth)` | `FlatJson` in `flatjson.mos` | The same idea, which is the heart of the program: a flat list of rows with links to parent, siblings and the other bracket. The printed text is `Bytes`, because the rows have places in it, and places in a `string` have to be counted from its start. |
| `OptionIndex`, `Value::OpenContainer { collapsed, … }` | `int?`, and `is_collapsed` as a field of `Row` | An optional number costs nothing extra here. The field can be set in place, four structs deep. |
| `build_path_to_node`, `PathType` | `path(kind, row)` in `paths.mos` | One loop up to the root, and a `match` for the four ways to write a name. |
| `JsonViewer`, `Action`, `perform_action` | `Viewer` in `viewer.mos`, `window.mos` | Moving the focus and moving the window are two files. What an action does with the window is a property of the action (`tracking`), not a second long `match`. |
| `TruncatedStrView`, `TruncatedRange`, `RangeAdjuster`, `TruncatedStrSlice` | `Part` in `truncated.mos` | Four types that share one borrowed text became one value that has its text. |
| `LinePrinter`, which writes to a `Terminal` and returns how many cells it has used | `Line` in `line.mos`, `preview.mos`, which gives a `Strip` | Nothing is written. A `Strip` is pieces of text with a `Look`, and it knows its cells. A test compares it, also the marks. |
| `highlighting.rs`, `terminal::Style` | `Look` in `pieces.mos`, and `look.mos` | The logic says what a piece *is*, and the theme says how that looks, light and dark. |
| an iterator over the matches that is handed from line to line | `Found.first_behind` in `pieces.mos` | Each line looks for its first match by halves. So a line can be made alone. |
| `RegexBuilder` of the package `regex` | `pattern.mos`, `regex.mos` | The library has no regular expressions. |
| `SearchState`, `ImmediateSearchState` | `Search`, `Progress` in `search.mos` | Nearly the same. |
| `App`, `InputState`, `handle` of each event | `Session` in `session.mos`, `commands.mos` | All rules are one value. A key gives an `Effect` for what needs the outside, so tests press keys and need no terminal. |
| `ScreenWriter` | `lines()` and `status()` in `screen.mos`, and `view.mos` | The first two say what is shown. The views show it, and only the lines that differ are made again. |
| `readline` in the middle of an event | `Prompt`, and a `TextInput` in the last line | A program with views can't stop and wait inside of a function. |
| `less` for the help, the other screen of the terminal for `p` | `HelpPage`, `TextPage` in `pages.mos` | No second program, and it works in a window. Both are a `Scroll` with the focus, so the keys scroll it without a line of code. |

## What was left out, and what is different

The rule was: what the original does on purpose is done here too, also where it is unusual. Accidents are not.

**The same, although one may expect something else**

- The numbers of the lines are those of the file as it would be printed, not those of the file itself. In data mode some are missing, because closing brackets aren't shown.
- `w`, `b`, `<` and `>` ignore a number that was typed before them.
- A number has at most nine digits. One more digit pushes out the first.
- `^e` and the wheel scroll until only the last row is in the window. `^d` stops when the last row is in the last line.
- A click on an object or array always closes or opens it, also if it wasn't focused before.
- A `y`, `p` or `z` with an unknown second key does nothing and says nothing.
- In a search, `[`, `]`, `{` and `}` stand for themselves, and `\[a-z\]` is a class. The program calls this out in its help.
- A search looks through the file as it would be printed on one line, so `"a": 1, "b"` can be found.
- Several values one after the other are one file, as in logs with JSON in each line.

**Left out**

- YAML, with `yamlparser.rs` and keys that aren't texts.
- S-expressions (`:ws`), which the original has only behind a switch when it is built.
- The command line: the name of the file, reading from another program, and the options `--mode`, `--no-line-numbers`, `--relative-line-numbers` and `--scrolloff`. A program in Mosaic can't read its arguments yet. So the first page asks for a file, lets one choose or drop it, or shows a sample. The keys `m` and `:set` do what the options did. The distance to the edge is always 3 lines.
- Printing the file when the output isn't a terminal, `--help`, `--version`, and the message for a missing file name.
- Messages about keys that the terminal sends and nobody knows ("Unknown byte sequence").
- The sound for a key that means nothing.
- "Unable to access clipboard" and "Unable to copy": the clipboard here doesn't say whether it worked.
- In patterns: looking around, names of groups, flags such as `(?i)`, `\p{…}`, classes in classes and more than 1,000 repetitions. The program says so when one is typed. `\d` is only 0 to 9.

**Different on purpose**

- *Marks in previews.* The name in `{open: true}` has no quotes, and the original marks a match in it one letter too far to the right: a search for `e` marks the `n`. In a preview in a preview it looks for marks on the brackets at the place of the outer ones. Here both are right.
- *Marks in the first line.* The original forgets the matches in the name of the first line of the window.
- *`yv` on a closing bracket* copies the whole object or array. The original copies the bracket.
- *Messages about a broken file* have words, a line and a column. The original shows a value of its lexer.
- *Messages about a broken pattern* are one line, without the pattern and the arrow below it. `*` and `#` on a name such as `a(` show them too. The original says there that one must be on a name.
- *`$` at the top* goes to the start of the last value, also if it is collapsed. The original then has the focus on a bracket that nobody sees.
- *A collapsed object without room*, in line mode and with a comma behind it, is a `>` at the edge. The original shows only the comma.
- *The width of characters* comes from a short table in `cells.mos`. The original asks a package, and adds up the parts of an emoji, so a family is up to eight cells wide there.
- *Ignoring case* is only for letters that have the same length in both cases. The sign for kelvin isn't found with `k`.
- *Closing a container at its closing bracket* shows the opening one, also if that was above the window. The original can lose the focus there.
- *`1000000000g`* goes to the first row, since only the zeros are left. In a released build of the original, 0 − 1 becomes the largest number there is, and so the last row.
- *`:w!`* replaces the file. The original writes over its start, so the end of a longer file stays, and it can't make a new one.
- *A long value that was moved* keeps its place when the window was very narrow for a while. The original shows its start again.
- *Escape* leaves the question for a pattern or a command, as Ctrl-C does.
- *Pages for `p` and for the help* close with any key except those that scroll and those with Control or Command. In the page for `p` a part can be selected and copied. In the original the text stays in the terminal after the end.
- *A button for the help* stands at the end of the last line, because in a window nobody guesses F1.
- *Colors.* The original uses those that somebody has chosen for the terminal. Here a theme has its own, close to them, for light and for dark. The focused line also has a background.

**What to know when using it**

- The field on the first page should have the keyboard at once. It says `autofocus: true`, but the engine doesn't do that for a `TextField` yet. Until then: Tab, or a click.
- Keys with Alt or Command do nothing, so on a Mac Command-C isn't `c`.
- With a finger one can choose, close and open lines, but not scroll. A keyboard or a wheel is needed.
- In a dark terminal the colors are the light ones, because Mosaic takes the same theme for all terminals.
- `^z` suspends the program in a terminal. Mosaic's engine for terminals does that with a key that nobody has used. This was read there and not tried.
- With a large file, the first closing or opening takes longer than all others, because the list of rows is copied once.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

111 tests ran, and all of them passed. The original has 69. Of these, 61 are translated, two of them in one test, and the names are the same where that was possible. The other 8 are about YAML and S-expressions. New are those for the patterns, for keys, messages and whole windows as text (`session_tests.mos`), one that makes lines for 59 widths and looks that none is too long, one that does 20,000 random moves and looks after each that the focus is in the window, and one that presses random keys, searches and changes the size, and looks that all lines fit.

9 tests **have not run**: those that render (`view_tests.mos`), because Mosaic can't run such tests yet. `mosaic check` doesn't check the types in tests either. Written as functions, they have no errors except where they ask a fake service for its state, which the tool for it can't do.

The program was painted and used with a small program around Mosaic's own engine, at 1280, 900 and 390 px, light and dark, and as a terminal shows it, down to 25 cells: the first page, a file that is missing or broken, both modes, searching, a command, copying, the page for a value, the help, writing a file, the wheel, clicks and a window that gets smaller. That found what no test had seen: a long value that pushed the line below it out of the window and didn't scroll, a help that didn't scroll with the keys, a click below the lines after which no key did anything, and marks beside the letters that were found. It hasn't run in a real terminal.

**Speed.** Measured in the interpreter, on a machine that was busy with other work. The compiled form couldn't be measured.

| | |
| --- | --- |
| Reading a file with 1,200,002 rows, 9 MB when printed | 11 to 17 s |
| Reading one with 120,002 rows | 1 to 2 s |
| `j`, or closing one object, alone | less than 1 ms |
| A key until all 48 lines are laid out again, with 960 or with 120,002 rows | 5 to 11 ms |
| Finding 10,000 matches of a word in 0.9 MB | 10 to 30 ms |
| Finding 10,000 matches of `"id": \d+` there | 0.3 to 0.5 s |
| Copying all 120,002 rows, as 1.5 MB | about 0.3 s |
| Moving a text of 1 MB in its line | 2 s the first time, then a few ms |

So the size of the file matters when it is read and searched, and not when one moves in it.

## Worth reading

- `Row` and `FlatJson` in [`src/flatjson.mos`](src/flatjson.mos): why a list with links is better than a tree for this. Going to the next visible row is one step, also over a million hidden ones.
- `printed` in [`src/line.mos`](src/line.mos): what a line shows, with each part asking how much room is left. No view and no color is in it.
- `press` in [`src/session.mos`](src/session.mos) and `perform` in [`src/view.mos`](src/view.mos): where the rules end and the outside begins.
