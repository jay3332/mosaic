# glow

A reader for Markdown. It lists the documents in a folder, finds one by some letters of its name, and shows it with headings, tables and code in colors, all with the keys of `less` and `vim`. It is made for terminals, and works in a window with a mouse too.

## Where it comes from

- Original: [glow](https://github.com/charmbracelet/glow), commit `6ede681` of 1 December 2026, written in Go with Bubble Tea.
- Copyright (c) 2019-2024 Charmbracelet, Inc
- License: MIT, see [`LICENSE`](LICENSE).

The original draws Markdown with packages. No code was copied from them, but some of what they do was done again here, after reading them:

- the colors and signs of the styles "dark" and "light" of [Glamour](https://github.com/charmbracelet/glamour), MIT, Copyright (c) 2019-2023 Charmbracelet, Inc
- how wide the columns of a table get, from [Lip Gloss](https://github.com/charmbracelet/lipgloss), MIT, Copyright (c) 2021-2026 Charmbracelet, Inc.
- the points for a name that fits a filter, from [fuzzy](https://github.com/sahilm/fuzzy), MIT, Copyright (c) 2017 Sahil Muthoo

No picture was copied. The word "Glow" stands in the corner as in the original.

## Lines

| | Lines of code |
| --- | --: |
| `*.go`, `ui/*.go` and `utils/*.go` without tests | 3,698 |
| of these, pictures and enlarged letters, which are left out | 668 |
| Tests of the original | 1,214 |
| `src/*.mos` without tests | 4,189 |
| of these, what the original takes from packages: Markdown, colors for code, finding by letters, `.gitignore` | 2,245 |
| Tests in `src/*.mos`, with the fake disk and web for them | 1,446 |

Counted the same way on both sides: no blank lines and no comments. So the program itself is 3,030 lines in Go and 1,944 lines here.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `model`, `stashModel`, `pagerModel` with a pointer to a `commonModel` | `Session` in `session.mos`, with a `Stash` and maybe a `Pager` | One value has everything that is on the screen. When there is no document, there is no pager, so nothing has to be unloaded. |
| `Update(msg) (Model, Cmd)` | `mutating func press(key) -> Action?` | A key changes the value and may say what is needed from the outside. There are no commands to collect. |
| `tea.Cmd`, `tea.Batch`, messages such as `fetchedMarkdownMsg` | `perform(action)` in `main.mos`, with `await` | The answer comes back to the line that asked. After it, one `if` asks whether it is still wanted. |
| `gitcha` and its channel, `findNextLocalFile` | `library.search`, which hands over what it finds, folder by folder | There is no message for each file. |
| `glamour.Render`, which gives one text with escape codes | `parse`, `laid_out`, which gives `List<Line>` | A line is pieces with a style. A test can read it, a link in it can be clicked, and light and dark are chosen when it is drawn. |
| goldmark, the parser in Glamour | `blocks.mos`, `block_starts.mos`, `inline.mos`, `marks.mos` | First the blocks and then what is in them, as the specification of CommonMark proposes. |
| chroma, which has a grammar for each language | `languages.mos` and `highlight.mos` | Lists of words and signs, and one reader for all. That is enough for colors, and a new language is a few lines. |
| `lipgloss.Style`, built again when the background is known | `Palette` in `look.mos`, a token of the theme | The logic says what a piece is (`Ink`), and the theme says how it looks. |
| `stashView`, `statusBarView`, texts put together with counted spaces | `StashView`, `StatusLine`: rows, columns and `fill` | The layout does the counting. Only the number of documents on a page is still worked out, because the keys need it. |
| `paginator.Model`, one for each section | `page` and `cursor` in `Section` | Two numbers. How many pages there are follows from the list and the height. |
| `m.viewport` | `top`, `left` and `shown` in `Pager` | Only the lines on the screen become views, so a long document costs nothing while one scrolls. |
| `fsnotify` | a loop that reads the open file once a second | The library can't say that a file has changed. |
| timers for messages, which are stopped and made again | `say` in `main.mos`: `sleep`, and a number | The number tells whether this message is still the last one. |
| `cobra`, `viper`, `validateOptions` | `command_of` and `options_in_file` in `options.mos` | One function from a line to a value. Most messages for mistakes are the same. |
| `sourceFromArg`, `findGitHubREADME`, `findGitLabREADME` | `Source` in `source.mos`, and `library.open` | What was meant is worked out without the network, so it can be tested. The two services differ in two texts. |
| `openEditor`, which starts `$EDITOR` | `EditorPage` in `pages.mos` | No other program can be started. |

## What was left out, and what is different

**The files.** What a program in Mosaic can ask about files today shapes the list more than anything else.

- The second line of a document says "2 hours ago" as in the original. Where the system doesn't tell when a file was written, it shows the first heading, or the first words.
- Folders are searched 20 levels deep, because a link to a folder further up would never end otherwise.
- Only the `.gitignore` in the folder where the search begins is read, not those further down or up, nor `.git/info/exclude`.
- In a browser, `files` is a storage of its own, and empty at first. There one opens a file with "Choose a file…", drops one onto the window, or opens an address.

**The command line.** A program in Mosaic can't read its arguments, the environment or standard input. The key `o` asks for a line instead. It takes what the original takes: a file, a folder, an address, `github://owner/name`, and the options `-w`, `-s`, `-l`, `-n`, `-a` and `-h`. Not there are:

- printing the document and ending, `-` for standard input, and `--pager` with the program in `PAGER`
- `glow config`, `glow man`, completions for shells, `--version`, `--config`, and the file with a log
- the folders for settings, and variables such as `GLOW_IMAGES`. Only a `glow.yml` in the current folder is read: `style`, `width`, `all`, `showLineNumbers` and `preserveNewLines`. Without it, the values are those of the file that the original writes at its first start: 80 cells wide, no hidden files. As in the original, `width: 0` in this file means as wide as the window, up to 120 cells, and only `-w 0` turns wrapping off.
- `--mouse`: the mouse always works. `-t` and `-m` are taken and change nothing.

**Also left out**

- Pictures. The original shows them in some terminals. Here they are a line with their name and address, as in the original without this ability. The setting `loadRemoteImages` and the note about it are gone too.
- Headings in larger letters, which few terminals can show.
- The styles ascii, dracula, notty, pink and tokyo-night, and styles in JSON files.
- `^z`, for which the program would have to be stopped by the system.
- The page for an error at the start that ends the program. There is always a list to go back to.
- Messages in the list ("stashed" and the like), which nothing in the original sends any more.
- The name of the time zone behind a date.
- The addresses of links. The original writes them behind the text in terminals that have no links. Here every link can be clicked.
- Most names of characters. The port knows 109, such as `&copy;` and `&auml;`, and HTML has more than 2,000.
- Letters with marks are found without them (`uber` finds `Über`) for 161 Latin letters. The original does it for all scripts.

**Different on purpose**

- *`auto`* follows the light or dark look of the system. The original draws Markdown in the dark style here, also in a light terminal. With `-s light` in a dark window, the document also gets a light background.
- *`d` and `u`* go half a page. In the original both the program and its pager listen to them, so they go a whole one, while the help says "½ page".
- *A file that can't be read* shows the page with the error at once. The original goes on saying "Loading document..." and shows the error only after `esc` and `!`. With a document on the screen, its status line has the reason.
- *`/` with a filter* goes on with what it has found. The original shows all documents until the text changes.
- *`F`* looks for files again, and doesn't list all of them twice. *`r`* says that it is looking. The original says "No files found." for that moment.
- *The settings at the start of a document*, between two lines `---`, stay hidden. The original shows them after the window has got another size.
- *A list item over several lines* begins each line behind its sign. The original puts the second line below the sign.
- *Quotes and code* are wrapped once, to the width that is left. The original wraps them twice, which gives short lines in between.
- *Two spaces at the end of a line*, or a backslash, begin a new line, as in every other reader.
- *Line numbers* take their 4 cells from the width of the text. In the original they cut off its end.
- *`l` and `→`* scroll sideways in long lines of code. `h` and `←` scroll back first, and then go to the list.
- *Links* can be clicked and reached with Tab. One that leads to another file opens it here, also when its name is written with `%20`. One that leads to a folder says that it is one.
- *The help* also has the key `o`. In a narrow window, the columns of the pager's help are below each other. In a very low one, the list keeps its short help, so that a document stays on the screen.
- *The editor* is a plain one: `^s` saves, and `esc` with changes has to be pressed twice. It opens at the end of the file, because a text field can't be told where its cursor is. The original opens `$EDITOR` at the line that one was reading. A file that is dropped onto the window while the editor is open is ignored, so that nothing gets lost.
- *An empty folder* says what one can do next.
- *An unknown repository* says "can't find README in GitHub repository" also when the reason is another one, such as no network.
- *A README from GitLab*: in its address, only the part `/blob/` becomes `/raw/`. The original replaces the word everywhere, also in the name of a project called "blobs".

**What to know when using it**

- In a window, the font for code joins some signs: `!=` looks like `≠`, and `--` like one line. The text is right, and `c` copies it as it is. In a terminal nothing is joined.
- The colors are those of the original. In a window, texts whose contrast was below 4.5:1 have the nearest color of the same hue that has enough: most of the gray ones, the pink ones in a light window, and many in Markdown and code. Behind "Glow", "ERROR" and messages the ground is darker instead. The dot of the current page has the color of the texts, because the others aren't as pale as they were. In a terminal, whose background nobody knows, all colors are the original's.
- While the keyboard is used, a thin ring inside the edge shows that the list or the document has the focus. The original has none.
- A letter from another font can be a bit wider or narrower than its cells in a window. The next piece of text is in the right place again.
- An app has one theme for all terminals today, whether they are dark or light. The one of this app is light, so a dark terminal would get the light colors, too. The painter can choose, and that is how the dark ones were seen.
- The sign `🠶` in front of the meaning of a word is the original's. Most fonts don't have it, and then the place is empty.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

137 tests run, and all of them pass. The original has 37. Four of them fit and are translated with their names: "glow flags", "URL parser", "new model loads document body" and "views fill screen". The others are about pictures, enlarged letters, and what is written to the terminal for them. New are those for Markdown, tables, code, filters, pages, keys, settings and `.gitignore`.

15 of them, in `view_tests.mos`, use the whole program with a disk and a web in memory: finding, filtering, opening and editing documents, links, the help, copying, a file that changes or can't be read or written, what the line for `o` takes, an empty folder, and `q`, which closes the window.

The Markdown was compared in two ways, with scripts that aren't here:

- With 25 files of expected output from the tests of Glamour. 18 are the same, all those with tables among them. Of the others, four have the addresses of links, two are wrapped twice, and one has names of emoji, which the original doesn't turn on.
- With the 652 examples in the specification of CommonMark 0.31.2, letter by letter and without spaces and signs. 625 give the same text. Of the other 27, 19 are about HTML: scripts and styles, which leave no text here, and rare or wrong forms. Seven are about rare forms of links, and one about names of characters. Two that were wrong at first are common in real files: an address of a link in the line below its name, and a tag over two lines.

The program was painted and used with a small program around Mosaic's own engine: as a terminal shows it with 80x24 and 120x40 cells, and in windows of 1280 and 390 px, light and dark, with the keyboard alone and with the mouse. Seen were the list, its pages, the filter, both kinds of help, a document, code with numbers, the line that asks, the editor, an empty folder, a folder without permission, a file without permission, a slow disk, a file that changes while it is read, 200 documents, a document of 194 KB, long names, and windows down to 20 cells. That found what no test had seen: a click after which no key did anything, in several places, a check mark that moved the text behind it, links that didn't show that they had the focus, and a help that pushed all documents out of a low window. **It hasn't run in a real terminal**, and nothing was fetched from the real web. Dropping a file onto the window couldn't be tried, because the painter has no step for it.

## Worth reading

- `press` in [`src/session.mos`](src/session.mos) and `perform` in [`src/main.mos`](src/main.mos): what became of the messages and commands. The first is all rules and no waiting, the second is all waiting and no rules.
- `laid_out` in [`src/layout.mos`](src/layout.mos): from a tree of blocks to lines of cells. Lists, quotes and code are each a few lines, because every block only knows the width that is left for it.
- `resolved` in [`src/marks.mos`](src/marks.mos): which `*` belongs to which, the hardest part of Markdown, in 30 lines.
