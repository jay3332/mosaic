# Kilo

A small text editor for the terminal, with colors for C and C++ and a search that follows while one types. The editor itself is here: rows, a cursor, scrolling. It doesn't use a text field for them.

## Where it comes from

- Original: [kilo](https://github.com/antirez/kilo), commit `323d93b` of 4 January 2025, written in C.
- Copyright (c) 2016, Salvatore Sanfilippo
- License: BSD with two clauses, see [`LICENSE`](LICENSE).

## Lines

| | Lines of code | Characters |
| --- | --: | --: |
| `kilo.c` | 987 | 20,640 |
| `src/*.mos` without tests | 668 | 18,853 |
| Tests in `src/*.mos` | 590 | |

Counted the same way on both sides: no blank lines and no comments, and characters without indentation. In the original, 138 lines handle the terminal: raw mode, escape sequences, the size of the window and a buffer for one write. They have no counterpart here. Another 105 lines draw, which the views do here. On the other side, 88 lines here are in `main.mos`, for an app, a theme and a question for the file, which the original gets from the command line, and 18 lines in `view.mos` are stand-ins for files and a window, which only tests use.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `enableRawMode`, `editorReadKey`, `getWindowSize`, `handleSigWinCh` | `targets { terminal }` in `main.mos`, and `on key` and `computed room` in `view.mos` | The runtime owns the terminal. The size is a value of the layout, so a new size needs no signal. |
| `struct abuf`, `editorRefreshScreen` | the views in `EditorView` | The original writes the whole screen after every key. Here the views say what is there, and the runtime draws what differs. |
| the global `E` of type `struct editorConfig` | `struct Editor` in `editor.mos`, and the states of `EditorView` | What keys change is one value without looks. A test makes one, presses keys and compares it. |
| `E.cx`, `E.rowoff + E.cy` | `cursor: Place`, `top`, `left` | The original keeps the place in the window and adds the scrolling each time. Here the cursor is a place in the text. The window follows it with one function, `follow`, and not with a case in every key. |
| `erow` with `chars`, `render`, `hl`, `hl_oc`, `idx` | `Row` with `text` and `open` | What can be worked out isn't stored, so it can't be old. `open` stays, because working it out for one row needs all rows above it. |
| `editorUpdateRow` | `cell_at` and `runs` in `screen.mos` | Tabs become spaces only for the rows in the window, when they are shown. |
| `editorUpdateSyntax` | `highlight` in `syntax.mos`, called in `computed kinds` of `Line` | A pure function from a text to its colors. A row is colored again only when it changes. |
| the call of itself at the end of `editorUpdateSyntax` | `follow_comments` in `buffer.mos` | A loop that ends where nothing changes any more. A large file can't use up the stack. |
| `HLDB`, words that end with `\|`, `editorSelectSyntaxHighlight` | `languages`, with `keywords` and `types`, and `syntax_for` | Two sets with names. Looking up a word is one step, not a loop over all words. The syntax is a value that goes with the text, not a pointer in `E`. |
| `editorSyntaxToColor` | `tint` in `view.mos`, and the theme `Phosphor` | Colors are tokens of the theme. One function makes all of them, so they are equally bright. |
| `editorOpen`, `editorRowsToString` | `Buffer.from`, `Buffer.text`, and `open` in `main.mos` | Reading the file and taking it apart are two things, so tests need no files. |
| `editorRowInsertChar`, `editorInsertChar` | `Buffer.insert` | It takes any text, also one with line breaks. So a paste is one step. |
| `editorInsertNewline`, `editorDelChar`, `editorRowAppendString`, `editorDelRow` | `Buffer.break_row`, `Buffer.remove_before` | They change the text and give the new place of the cursor. They know nothing about the window. |
| `editorMoveCursor` | `Buffer.step` | Each case is a line of a `match`. What the window does isn't mixed in. |
| `editorFind`, a loop that reads keys itself | `struct Search` and `press_in_search` | A program for a window can't stop and wait inside of a function. Searching is a state, and it holds where to go back to. |
| `saved_hl`, `FIND_RESTORE_HL` | `with_found` | Nothing is painted over, so nothing has to be put back. |
| `editorSave` | `save()` in `view.mos` | It waits without stopping the program. So it has to know which changes are in the file and which came later. |
| `E.dirty` | `buffer.changes != saved` | The same reason: a flag can't tell what was typed while the file was being written. |
| a warning, then `static int quit_times` | `warnings_left` | The same, as a state. |

## What was left out, and what is different

The rule was: what the C code does on purpose is done here too, also where it is unusual. Accidents are not.

**The same, although one may expect something else**

- Delete does what Backspace does.
- Tabs end at the cells 7, 15, 23 and so on.
- Page Down can go below the end of the file. Typing there adds the rows in between. Enter does that only in the first row below the end, and nothing further down.
- When the cursor passes a shorter row, it goes to the end of that row and stays in that column.
- Words, numbers and `//` count only behind a space or one of ``,.()+-/*=~%[];``. So `a//b` is no comment, `x>int` has no type, and in `0x1F` only the 0 is a number.
- A search goes from the first row down and round again. It finds one place in each row, and shows it in the first line of the window. With an empty query, it finds the first row.
- Every row is saved with a line break, the last one too. The `\r` of files from Windows is a character of the row and is kept.
- A message goes away with the first key after five seconds, not by itself.
- With changes, Ctrl-Q has to be pressed four times: the first three warn.

**Left out**

- The name of the file from the command line, and the hint `Usage: kilo <filename>`. A program in Mosaic can't read its arguments yet. So the editor asks for the file first, in the last line of the window.
- `HL_HIGHLIGHT_STRINGS` and `HL_HIGHLIGHT_NUMBERS`. The original sets them and never reads them.
- Inverted letters for control characters. Part of a text can't have a background here. They are shown as pictures in the color for danger, such as `␛`, and always. The original shows them only in files that have colors, and outside of comments and quotes. Elsewhere it sends them to the terminal, which obeys them.
- The colors that the user has chosen for the terminal. The original writes "cyan" and "yellow", and gets the ones that fit there. An app in Mosaic has one theme for all terminals. This one has a form for dark terminals and one for light ones, with colors of its own.
- The end of the program at a row that needs more than 4 GB.

**Different on purpose**

- *Unicode.* The original counts bytes, and in the code of a C file it shows an `é` as two wrong signs. Here the cursor goes by characters, and Chinese, Japanese, Korean and most emoji take two cells. An emoji that is made of several characters is one picture, but the cursor needs several steps to pass it.
- *The place of the cursor* is only as good as the table of widths in `screen.mos`, which is short. After a `✅` or some syllables in Hindi and Thai, the cursor stands one cell beside its place. In text that is read from the right it goes the wrong way.
- *Files that aren't UTF-8* aren't opened, and the editor says so. The original opens everything. If a file ends with a `\r` and no line break, the original drops this `\r`. Here it stays.
- *Comments over several rows* follow one rule: what is open at the end of a row is open in the next. In the original, a comment ends at a row that is empty or has only spaces, that starts with `//`, or that ends with `/*/`. Rows keep old colors there when two rows are joined, when a `//` in front hides a `/*`, and sometimes when Enter splits a row, for example `/*/` behind the first `/`. A `/*` in quotes starts a comment there, and not here.
- *The search* looks in the text. What is found is also underlined. The original looks in what is shown, where tabs are spaces. In a row with tabs, it then puts the cursor into the wrong column.
- *Keys without a letter* do nothing in a search. In the original, Tab, Home and the like find the first row when nothing was typed yet, and a key that it doesn't know, such as Insert, ends the search like Escape.
- *A paste into a search* is one line. In the original, the first line break ends the search, and the rest is typed into the text.
- *The window follows the cursor* in all cases. In the original, the cursor leaves the window with Left at the start of its first row, when two rows are joined to one that is wider than the window, and behind tabs that fill the window. After a search it can stand one cell outside. With tabs in a row that is scrolled sideways, it is drawn in the wrong cell.
- *A smaller window* scrolls to the cursor. The original moves the cursor to another place in the text.
- *Home and End* go to the start and the end of the row. The original knows the keys but has no code for them, so they type a stray byte. The same happens there with Ctrl and a letter that has no meaning. Here the runtime gets those: Ctrl-V pastes, Ctrl-Z goes back to the shell, Ctrl-L draws the window again, and most do nothing.
- *Arrows with Shift, Ctrl or Alt* do what they do alone. In the original they count as Escape.
- *A backslash at the end of a row* in quotes is one character. The original goes on reading and writes one byte behind its buffer.
- *A `//` behind tabs* colors the whole rest of the row. The original counts the tabs as one character each, so the color ends too early, and with few characters behind the tabs it writes outside of its buffer.
- *Left below the end* goes to the start of the row above. The original reads behind its list of rows when that row isn't there either.
- *Names of files* such as `foo.cpp.c` have colors too. The original compares only the first place where `.c` stands in the name.
- *The words* `deltype` and `verison` are written `decltype` and `version`.
- *Errors when opening* are shown, and one can type another name. The original ends.
- *Typing while the file is written* is possible, and stays marked as a change. A second Ctrl-S does nothing until the first has ended.
- *How a file is written* is up to the runtime. The original cuts it to the new length and writes over it, and gives new files the rights 0644.
- *In a narrow window*, the name of the file is cut and the number of the row stays. It is the other way round in the original. Below 33 columns, the original doesn't stop adding spaces in front of the greeting of an empty file. Messages can be longer than 79 characters here.
- *The mouse* gives the keyboard back to the text if it was taken away. It doesn't move the cursor. The original doesn't know the mouse.

**What to know when using it**

Ctrl-C twice within a second still closes the program, whatever has changed. That is a rule of the runtime for programs in the terminal, and there is no way to ask first.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

36 tests ran, and all of them passed. They cover everything in `buffer.mos`, `editor.mos`, `screen.mos`, `search.mos` and `syntax.mos`. One of them presses 2,000 keys and compares the comments with those of a file that is read again after each one.

10 tests **have not run**: those that render `EditorView` and `Main`, because Mosaic can't run such tests yet. `mosaic check` doesn't look into tests either. A copy of these 10, written as functions and without the lines for the clock, the files and the window, has no errors.

The editor was painted and used with a small program around Mosaic's own engine, until `mosaic run` and `mosaic render` are there, as a terminal of 160 by 50 and of 48 by 50 cells shows it, light and dark: the question for the file, a file with colors, the search, a change and the warning before closing, saving, and a new file. All of it works. It hasn't run in a real terminal.

The logic was also compared with a model of the C code, which was written in Python by reading `kilo.c`, with its accidents. The original itself was not run. The comparisons aren't in this folder:

- 6,000 random series of about 80 keys, in windows from 1 row with 5 columns to 5 rows with 40. After each key, the cursor, the part in the window, the text, the colors and whether it searches were compared, 362,887 times in all. 2,944 series are the same to the end. Each of the others was compared up to its first difference. Before each of these, one of the accidents that are listed above had happened in the original. A mistake of the port that comes after such an accident could be hidden by it. 1,800 of the series have tabs. In those, the colors and the scrolling sideways were only compared as long as no tab was in the text.
- 4,000 random rows with tabs and control characters: the same cells on the screen, and the same cell for the cursor.
- `kilo.c` itself in this editor. 13 of its 1,308 rows have tabs and were left out. Of the others, all but 3 have the same colors. Two of these have a `/*` in quotes, and the third comes right after one of them.

**Speed.** Measured in the interpreter, without layout and drawing, on a machine that was busy with other work. The large file was `kilo.c` 77 times, which is 100,716 rows. Opening it takes about 2 s. A letter takes about 0.02 ms, or 0.1 to 0.2 ms in a row with a comment. In a file with 1,308 rows it takes as long. Coloring a row again and cutting it to the window takes about 0.5 ms. A letter in a search that finds nothing takes 0.1 s in the large file.

## Worth reading

- `Editor` in [`src/editor.mos`](src/editor.mos): a whole editor as a value. The keys are `mutating` functions, and `Escape` after a search gives back exactly the value from before. The test compares them with `==`.
- `follow_comments` in [`src/buffer.mos`](src/buffer.mos): work that stops where nothing changes any more, so that a key costs the same in a large file.
- `EditorView` in [`src/view.mos`](src/view.mos): only the rows in the window are views, with `key i`, and each is a component with small properties. So a key colors one row and not all.
