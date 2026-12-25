# SQLite playground

Write a query, run it, and see what comes out. It opens files of SQLite, scripts and gists, shows the tables of a database, and shares a database with its query as a gist on GitHub.

SQLite itself is called through its interface for C, in [`src/library.mos`](src/library.mos). No program with foreign code can be built in Mosaic yet, so **this file has never run**. What was tested instead stands [below](#how-it-was-tested). Tests and pictures use a second engine, [`src/small/`](src/small), which is written in Mosaic and knows a small part of SQL.

## Where it comes from

- Original: [sqlime](https://github.com/nalgeon/sqlime), commit `45aa052` of 24 October 2026, written in JavaScript with web components and no framework.
- Copyright (c) 2021 Anton Zhiyanov
- License: MIT, see [`LICENSE`](LICENSE).

## Lines

| | Lines of code | Characters |
| --- | --: | --: |
| `js/**/*.js` | 1,170 | 31,375 |
| `css/*.css` | 532 | 8,971 |
| `*.html` | 239 | 7,884 |
| **Original together** | **1,941** | **48,230** |
| Screens, playground, gists, script of a database | 1,118 | 31,878 |
| `src/editor/`: an editor for code | 471 | 13,471 |
| `src/library.mos`, `src/bytes.mos`: calling SQLite | 242 | 8,022 |
| `src/small/`: the small engine | 1,233 | 39,961 |
| **Mosaic together** | **3,064** | **93,332** |
| Tests in Mosaic, with their stand-ins | 818 | |
| `test/*.js` | 313 | |

Counted the same way on both sides: no blank lines and no comments, and characters without indentation.

Only the first of the four parts has a counterpart in the original. The browser gives it an editor with `contenteditable`, for which it adds 70 lines. The project SQLite gives it `sqlite3.js`, which does the calls to C, and which isn't counted. Nothing there is like the small engine: its tests need a browser.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `index.js`: `ui`, `actions`, `let database` | the service `playground` in `playground.mos` | What the page shows is a state, and views read it. The original finds elements and writes into them. |
| `ui.status.info(message)` with HTML in a text | `enum Status`, `StatusLine` in `result.mos` | What is said is a value with its parts, and a view makes buttons of it. So a name of a table can't be read as HTML. |
| `actionButton`, `ActionController`, `data-action="showTable"` | `on click => playground.show_table(name)` | A button calls a function. No names in texts, so a wrong one is an error of the checker. |
| `btn.setAttribute("disabled", "")` while an action runs | `alone` in `playground.mos` | One place says that only one thing happens at a time, for buttons, shortcuts and addresses. |
| `ShortcutController` | `Frame.used` in `home.mos` | Keys go up from the view with the focus. The frame around all screens gets what is left. |
| `document.title`, and a `<title>` in each of three pages | `computed title` and `watch title` in `Frame` | The title follows from the address and the name of the database, so it is never an old one. |
| `history.pushState`, `popstate` | `router.push`, `watch router.path` | An address is a state like others. `wanted` and `place` say whether it has been followed. |
| `DatabasePath` with `type` and `value` | `enum DatabasePath` in `path.mos` | Each case has what belongs to it. `inferType` can't be asked about an `ArrayBuffer` any more. |
| `manager.init`, `create`, `fromSql`, `fromBytes` | `playground.load`, and `open` of the service `sqlite` | The playground says what a database is made from, and the engine makes it. If that fails, the one before stays. |
| `class SQLite` with `capi` and `db` | `struct Database` | It holds what is known about the database, and no handle. So it can be copied, compared and shown. |
| `db.exec` of `sqlite3.js` | `run_in`, `cell` in `library.mos` | One loop over the statements, with the functions of C that the other one also uses inside. |
| `sqlite3_deserialize` with memory that SQLite frees | `load`, `held` in `library.mos` | Mosaic can't give memory away. So the file goes into a value of a statement, is opened there, and is copied with `sqlite3_backup_*`. |
| `calcHashcode`, `hash` | `database.saved == draft` | The whole content is compared, not a number of 32 bits made from it. |
| `dumper.js` | `Item`, `script` in `dump.mos` | Pure functions make the queries and the script. Only `playground.schema` runs them. |
| `github.js` | `gists.mos` | Structs say what is sent and what is read. An answer with another shape gives `none`. |
| `printer.js`, `sanitize` | `ResultTable`, `shown` in `result.mos` | There is no HTML, so nothing has to be made harmless. The width of a column is worked out from its longest text. The library's `Table` has higher rows and a font of its own, and cuts long texts off. A `Grid` has no rows for a screen reader. |
| `<sqlime-editor contenteditable>` | `Code` in `editor/code.mos`, `CodeEditor` in `editor/editor.mos` | `TextInput` doesn't say what is selected, and Control+Enter runs just that. So the text with its selection is a value, and a `draw` paints it. |
| `css/header.css`, `toolbar.css`, `buttons.css` | the template `Plain` in `bars.mos`, the theme `Paper` in `main.mos` | Light and dark are one theme with two numbers for some of the colors. |
| `mock(app.github, "create", …)` in `test/suite.js` | `FakeGitHub` for `http` in `fakes.mos` | The fake stands in the place of the network, so the request itself is tested as well. |

## What was left out, and what is different

**The same, although one may expect something else**

- If a text has more than one statement, all are run, and the rows of the *first* one with columns are shown.
- A database with a query runs it at once. One without a query shows the first ten rows of its first table.
- The last query is kept for each *name*. Another file with the same name gets it too.
- Running a selected part makes this part the query that is kept.
- A gist has only the tables and their rows. Indexes, views and triggers aren't saved.
- In the columns of a table, only the first column of a primary key has a mark.
- Bytes are shown as numbers with commas, and `NULL` as nothing.
- "Took … ms" is the time of all statements, with reading the rows.

**Left out**

- *Running in a browser.* C can't be called there, so the targets are desktops and phones. This is where the original lives, and it is the largest loss. With `provide sqlite = SmallSqlite()` in `main.mos`, the app needs no C.
- *Files of SQLite from the web*, such as `https://…/employees.db`. `http` gives only texts. Scripts that end with `.sql` work, and so do files from the own device. The app says so. The link to such a file on the page "About" is left out as well.
- *Other files beside the page.* The original can open every file on its own server. Here only `demo.db` is there, as a script in `samples.mos`.
- *A link that opens the playground.* An app outside of a browser has no address. "Copy share link" copies the page of the gist, and "open url" opens such a page. It also takes links of the original that have a gist.
- *The name and the logo* of the original. The sign at the top is an icon of the library. The page "About" has a shorter text, without emojis and without what concerns the author and his other work.
- *The way back to the database before.* In a browser, this is the button "Back". The app follows its addresses in the same way, but a window on a desktop has no such button. "Open url" and the demo are the way there.
- *Running text that is selected outside of the editor.* The original takes what is selected anywhere on the page.
- *Control on a Mac.* The original takes Control and Command everywhere. Here it is Command on Apple's systems, and Control on others.
- *A button for stopping a query.* The original has none either, and there the whole page waits. Here the first step of each statement runs on another thread, so sorting and counting don't stop the window. Reading many rows does.

**Different on purpose**

- *Marks before messages.* The original has a ✓ and a ✕ in its CSS, under a name that its code doesn't use. They are never seen there. Here they are.
- *The result keeps all columns.* The original makes an object of each row, so of two columns with one name only the last is there, and columns called `1` and `2` come first.
- *500 rows at first*, and 500 more with each press of a button. The original puts all rows into the page.
- *A database that can't be opened* leaves the one before. In the original, nothing can be run after the first address was wrong.
- *Failed downloads* say why, for example `got 404 status code`. The original does so only for gists.
- *Looking at a table* doesn't change the query of the database. In the original it does, and renaming then keeps the wrong one.
- *A gist without a query* shows its first table, like all others. In the original it shows the greeting.
- *Renaming.* Leaving the field keeps the name as Enter does, and Escape takes it back. In the original, only Enter counts, and other names stay on the screen without being used. After a new name, "share" sends it. The original thinks that nothing has changed.
- *Names of tables* are quoted if they have spaces or quotes, begin with a digit, or are words of SQL such as `order`. The original replaces only the first quote, and doesn't quote the name in the first query.
- *A saved database can be opened again.* In the original it can't, if a table counts with `autoincrement` and its name comes after `sqlite_sequence` in the alphabet, or if such a table was dropped. Virtual tables are missing afterwards. So two lines of the script differ: it doesn't clear `sqlite_sequence`, which is empty anyway, and it ends with `writable_schema=RESET` and not with `OFF`.
- *A gist without a name* gets the name of its first table. The original takes the first letters of its id.
- *Pasted text* is text. The original pastes `a<b>c` as HTML.
- *The API token* is hidden while one types. It is kept in the same storage as there, without a secret place.
- *"1 row"* and "1 table", not "1 rows". Errors come without what `sqlite3.js` puts in front of them.
- *Wide columns* end after 60 characters, or 32 on a phone, and the text goes on in the next line. In the original, the browser decides.
- *Settings* are kept with every letter, without spaces around them. The original keeps them when one leaves the field.
- *While something runs*, the commands do nothing. In the original, only the button that was pressed is off. A download can take 30 seconds before it fails.
- *The version* at the edge of the editor is asked from the library. In the original it is written in the CSS.
- *On a phone*, the commands at the top are in a menu. The original hides them.
- *Coming back from the settings* finds the database as it was. The original loads the page again, and tables that were made are lost.
- *Asking for an address* is a dialog and not `prompt`.

**About the editor**

- The keys are those of a text field: arrows, words with Control, Home and End, Page Up and Down, Shift to select, undo and redo, copy, cut and paste. A press of the mouse places the cursor, two select a word, three a line.
- Tab writes two spaces, as in the original. After Escape, the next Tab goes to the next control, so that nobody is caught in the text. Shift+Tab goes to the one before, and writes spaces in the original.
- It grows up to 24 rows, and then the text moves inside of it. In the original, it grows without an end and the page follows the cursor. A program can't move a `Scroll` in Mosaic.
- It has no menu for the right mouse button, no handles for fingers to change a selection, and it doesn't show a word that is being composed in its place in the line. The text field in it is always empty, so screen readers get the text from the drawing, as its `label`. This hasn't been tried with a screen reader.

**The small engine** knows `create table`, `drop table`, `insert … values`, `update`, `delete`, transactions, and `select` from one table with `where`, `group by`, `order by`, `limit` and `offset`, 23 functions, and `pragma table_info`. It follows SQLite in the details: types that come from the declaration of a column, how values are compared, whole numbers that become fractions, texts of errors. It has no joins, no subqueries, no `having`, no `distinct` and no indexes. For these it answers "… is more than the small engine knows". Of the rules for columns it follows `not null` and `primary key`. It reads the others, such as `unique` and `default`, and doesn't follow them. It can't read files of SQLite.

**What to know when using it**

After a button that was pressed has gone away, nothing has the focus, for example after a press on the name of a table. The shortcuts still work, because keys then go to the outermost view. To write, press into the text.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

85 tests run, and all of them pass. 63 are about the editor's text and rows, addresses, gists, the queries and the script of a database, and the small engine. The other 22, in `screen_tests.mos`, use the screens as a person does, with the small engine and a stand-in for GitHub: running all and a part, opening, saving, renaming, errors, shortcuts, the menu on a phone and the settings. The first 13 of them have the names of the original's own tests.

*The library in C has not run from Mosaic.* `mosaic check` doesn't look into `extern` blocks, nor at the calls of what they declare. So two things were done instead, and neither is in this folder:

- A copy with Mosaic functions in the place of those in C was checked. This finds wrong types, and says nothing about what C does.
- The same calls in the same order were written as a program in C and run with SQLite 3.45.1 and a tool that finds wrong use of memory: scripts, errors in the middle, files, files with a log of writes, texts that aren't UTF-8. The results were right, and the tool found nothing.

*The small engine* was compared with SQLite 3.55.0. 573 texts of SQL ran in both, 173 written by hand and 400 random ones, and this four times with other random ones. Each time, 21 to 23 differ. These are what the engine doesn't know, `0x10`, `min` and `max` with two values, a name in double quotes that is no column and that SQLite then takes for a text, the words of some errors, and a text that isn't UTF-8, which the comparing program couldn't read. 3,600 random calculations with whole numbers at the edges of 64 bits gave the same in both. Many of the answers of SQLite are in `small/tests.mos`.

*The script of a database* was made for 14 databases and run with the same SQLite: names with quotes, words of SQL as names, counting tables, virtual tables, generated columns, `without rowid`, triggers, and what `analyze` leaves. 13 have tables, and all of them had the same rows afterwards.

*The screens* were painted and used with Mosaic's own engine, the small engine for SQL and a stand-in for GitHub, at widths from 390 to 1700 pixels, light and dark, with the mouse and with the keyboard alone: the greeting, the demo, running all and a part, errors, tables and columns, opening scripts from a file and from an address, gists that are there and that aren't, saving, saving again, renaming, settings, the page "About", the menu on a phone, 1,300 rows, long texts, Chinese and emojis, and an editor with 31 rows. The app hasn't run in a real window or on a phone, and no real gist was read or written.

To see it this way, `sqlite` and `http` have to be replaced by `SmallSqlite` and `FakeGitHub`. The app itself provides the library in C.

## Worth reading

- [`src/library.mos`](src/library.mos): declaring functions of C, handles that are closed by `defer`, and three ways around what can't be declared. `text_at` gets a text out of C that may not be UTF-8, by asking SQLite to write it as digits.
- [`src/sqlite.mos`](src/sqlite.mos): the whole of SQLite as three functions. Two engines answer to it, and nothing else in the program knows which.
- `Code` in [`src/editor/code.mos`](src/editor/code.mos): text, selection and undo of an editor as one value. Its tests press keys and compare.
