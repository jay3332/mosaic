# The parts of `library-2`, and what is decided in each

For whoever goes on with [`library-2`](library-2.md). The task is cut into five parts that hardly touch each other. Each is on a branch of its own, `local/library-2-<part>`, and is joined into `local/library-2` when it is finished. What stands here are the decisions, taken from the additions and from the reports that asked for them, with what I decided where they left something open. How far each part is stands in the report.

All parts: the chapter first, then the engine, then the generators, then the library, the skills and the programs that use what changes. Every new thing works in the interpreter, in generated C, in generated JavaScript and in a terminal, or the report says where it doesn't. Tests come with it. Nobody blesses a test without having read the difference.

## `grid`: how a `Grid` lays out

Paths: `std/ui/views.mos` (only `Grid`, `column_span`, `row_span`, `align_self`), `std/core/style.mos` (only `Tracks`, `Align` and what is new beside them), `crates/mosaic_layout`, `crates/mosaic_prove/src/boxes` with its scene and replay, `crates/mosaic_js/src/css` and its tests, the places in `mosaic_abi`, `mosaic_scene`, `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_ir`, `mosaic_check`, `mosaic_bind` that carry the values, `spec/src/chapters/11-layout.typ` with `spec/model`, `docs/design/css-mapping.md`, `docs/design/language.md` where it speaks of `Grid`, `skills/`, and the programs that use what changes.

These are the decisions. Entry 16 of `docs/work/local/site.md` and questions 1 and 2 of `docs/work/local/look.md` say why .

**1. `rows`.** `Grid(rows: [.hug, 1fr, .hug])`, a new property `rows: List<Extent> = []` with the same words as in a list of `columns`: `px`, `fr`, and everything else hugs. (The additions write `[.fit, 1fr, .fit]`; the word that the language has is `.hug`.)

- There are as many rows as `rows` lists, also when they are empty, and more if the children need more. A row that isn't in the list hugs its content.
- *Heights of the content*: as the content widths of columns. Rows with a weight are 0 high at first, `G` is the sum of all rows and gaps. For each child `c` that covers rows with weights, `W_c` together, `u_c` is what it needs, less its rows and the gaps between them, divided by `max(W_c, 1)`;
  `u` is the largest, or 0. The height is `G + u W`. So `rows: [1fr, 1fr]` in a grid that hugs makes both rows as high as the higher one.
- *With a given height* `S`: `f` is `S` less the lengths, the hugging rows and the gaps, at least 0, and a row with the weight `g` is `f g / max(W, 1)` high. Rows with a weight give way to their content, as columns do: what is higher sticks out, and a `Scroll` in such a row scrolls.
- Children that cover a row with a weight never widen the rows that hug, as with columns.
- If the grid is given more height than its rows need and its `align` is `.stretch`, the rest goes in equal parts to the rows that are **not** in `rows`. What is written out counts as written. (Today all rows get a part, and without `rows` this stays.)
- In CSS: `grid-template-rows: max-content minmax(0, 1fr) max-content`, and `grid-auto-rows` as it is. Prove against Chromium that both agree, also for a grid without a given height, with percentages, limits, `aspect`, spans, baselines and nested grids.

**2. `.fill(min: 200px)` for `columns`.** As many equal columns as fit, each at least this wide, and columns in which nothing stands go away, so that a few cards take the whole line. `.fit(min:)` stays as it is and leaves room for more. In CSS it is `repeat(auto-fit, …)` where `.fit` is `repeat(auto-fill, …)`. The rule in chapter 11: count the columns as for `.fit`, fill the cells, then leave out the columns that no child covers. In both, a `column_span` above 1 covers the whole line. Its content widths are those of `.fit`.

**3. `most`.** `.fit(min: 200px, most: 3)` and `.fill(min: 200px, most: 3)`: never more columns than this. Without it there is no greatest number. In CSS: `minmax(max(min(200px, 100%), (100% - (most - 1) * gap) / most - 0.02px), 1fr)`, or whatever survives your comparison with Chromium at widths where the division doesn't come out even. The number of columns has to be the same in all engines at every width.
Values of an enum's case can't have a default yet; the task `language-3` builds that on another computer, so don't build it. Find the way that reads as above today, such as static functions of `Tracks` beside its cases, without a special rule in the checker if possible, and make sure that `.fit(min: 240px)` as it stands in all programs goes on to work, that it is still a constant for the generator of CSS, and that the messages for mistakes stay good.

**4. `column_span: .all`.** The whole line, in every `Grid`, whatever its columns are. A number stays a number (`column_span: 2`). A type of its own with a case for the number and `.all`, converted from a written `int` as `Tracks` is. In the runtime, a number that is larger than any count of columns is enough, since a span covers at most all columns. In CSS `grid-column: 1 / -1` where that is right (not for `auto-fit`: think about which columns then count as covered: in CSS `1 / -1` covers all of them, so none goes away; the rule has to say the same). `mosaic docs` says for `column_span` that more than 1 is the whole line with `.fit` and `.fill`.

**5. What `align` means in a `Grid`.** Seven of nine screens wrote `Grid(align: .start)` as they would in a `Row`, "begin at the same height", and got cards as narrow as their words. So in a `Grid`, for `align`, and for `align_self` of a child of a `Grid`:

| | Across | Down |
| --- | --- | --- |
| `.start` | stretched | top |
| `.center` | stretched | middle |
| `.end` | stretched | bottom |
| `.baseline` | stretched | baseline |
| `.stretch` | stretched | stretched |
| `.top_start` `.top` `.top_end` `.bottom_start` `.bottom` `.bottom_end` | start, middle, end | top or bottom |

The six at the top and at the bottom are as before, and a `Box` is as before. Whoever wants a thing in the middle both ways puts it into a `Box(align: .center)`. A child with a width of its own (`120px`, `.hug`, `50%`) isn't stretched, as today, and then stands at the start.
Go through every `Grid` with `align` and every `align_self` of a child of a `Grid` in `std`, `examples`, `skills`, `site`, the guide and the tests, and keep what each of them means to look like.

**Chapter 11 and the model** (`spec/model/layout.py`, `check_layout.py`) say all of this first, precisely and shortly, then `mosaic_layout`, then `mosaic_prove` (which proves that things fit, and must know the same rules), then `css-mapping.md` and `mosaic_js`. Tests: the rules in `crates/mosaic_layout/tests/rules.rs`, random trees against the model and against Chromium (there are tools for both: `crates/mosaic_layout/examples/css_pages.rs`, `trees.rs`, `crates/mosaic_js/tests/css`), and add the new properties to what they make at random. Many thousand random pages without a difference are what "done" means here. `mosaic_layout` is measured (`examples/speed.rs`): a grid that uses none of this must not get slower.

`mosaic_layout` is also being changed by others (the rules of additions 19 about limits, by the cloud; `texts`): keep your changes in the grid's own files where you can.

## `core`: values, sets, chance, addresses and HTTP

Paths: `std/core`, and what its functions need in `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js`, `mosaic_ir`; the tables of the library in chapters 4, 15 and 19 and in `docs/design/language.md`; `skills/`; the guide where it speaks of these things.

Another computer works on `local/core-2` (JSON, files, storage, dates, numbers) and will be joined soon. Look at it with `git diff origin/claude/affectionate-sagan-mp30xe...origin/local/core-2 -- std crates` before you begin, don't build anything that is there, and put your functions where they don't collide. JSON (`rest:`, `json.decode` of a `Json`) isn't in your part.

What to build, with the numbers of `docs/design/additions.md` (19: 24, 28, 51; 20: 15, 173, 174, 176, 177, 180) and of the reports that say why:

1. **Rounding (28).** `Duration`, `px` and `deg` have `floor()`, `ceil()` and `rounded(to:)`: `left.floor(1s)`? The additions say "`floor`, `ceil` and `rounded(to:)`". Choose one shape that is the same for the three types and reads well: `left.floor(to: 1s)`, `left.ceil(to: 1s)`, `left.rounded(to: 100ms)`, `width.floor(to: 8px)`, with the unit (`1s`, `1px`, `1deg`) as the default, and halves as `float.round` does them. `px.rounded()` is there already and stays. `clock_text()` says in its description that it rounds down.
2. **Sets (173).** `minus`, `filter`, `any`, `all`, `map`. If `intersection` and `union` or words like them are missing too, say so in the report and don't add them.
3. **Lists, maps, bytes (177).** `List.find_last`, `Map.from(pairs)`, `Bytes.base64()` and `Bytes.hex()` with their way back (`Bytes.from_base64(text)`, `Bytes.from_hex(text)`, both `Bytes?`; standard base64 with padding, and reading also takes the one for addresses and without padding). RFC 4648 has test values.
4. **An optional's `map` with a function that gives an optional** gives no optional of an optional (20, "The library"): `words.get(1).map(parsed)` is an `int?`. There is no type `int??`. If this needs the checker, build it there as small as possible.
5. **`Random(seed: 1)` (174)**, a struct with the members of `random`, by the algorithm of chapter 19, the same numbers in all three runtimes. **`TestRandom` (51)** has all members of `random`.
6. **`Url` (177)**: a struct with `Url.parse(text) -> Url?`, its parts (`scheme`, `host`, `port`, `path`, `query` as pairs that can be asked by name, `fragment`), `with` for changing them, and `text()`. **`url.encode(text)` (24)** and its way back. Follow the URL standard as browsers have it for what programs meet: percent-encoding of UTF-8, `+` in queries when reading, IPv6 hosts, default ports, `..` in paths, upper case in schemes and hosts. Names in other scripts (IDNA) aren't converted: say so. Test it against a list of cases worked out by hand, and against `URL` in Node with random texts: differences are either corrected or written down as intended.
7. **HTTP (24, 176).** `http.get(url, query: ["name": name])` and the same for the other functions that take an address; `http` takes a `Url` wherever it takes a text, if the language can say that without a rule of its own, otherwise `url.text()` is how one does it: decide and say so. `Method.options`, `Request(redirects:)` (whether redirects are followed) and `Response.url` (the address that answered). Look at what the native runtime, the interpreter's client and the browser's `fetch` can do, and build it in all of them, with tests against a small server of your own on `localhost`.
8. **What `mosaic docs` says (177, 180)**: for `Map` that the order doesn't count for `==`, and for `fill_rect` that edges between pixels are blended, so tiles are rounded to whole pixels.

After it, go through the chapters and `language.md`, so that every table of the library has what is new, and through `skills/` so that somebody who writes programs finds it (`skills/check.py` checks the programs there and needs `--mosaic`).

## `platform`: measuring texts, services that answer, and tests

Paths: `std/core/services.mos`, `std/core/test.mos`, `std/core/input.mos`, `std/core/style.mos` (only `Font` and `TextSize`), and what they need in `mosaic_abi`, `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js`, `mosaic_scene`, `mosaic_text`, `mosaic_shell`; chapters 12, 13, 15, 19, 20 and `language.md` where they have tables of these things; `skills/`; the programs that repaired it themselves.

Another computer works on `local/core-2` (JSON, files, storage, dates, numbers) and will be joined soon. Look at it with `git diff origin/claude/affectionate-sagan-mp30xe...origin/local/core-2 -- std crates` before you begin, and put your functions where they don't collide. The numbers below are those of `docs/design/additions.md` sections 19 and 20 and of the reports `docs/work/local/site.md` and `docs/work/local/ports-4.md`, which say why.

1. **`measure` of a `Font` (165), the most wanted thing of all.** Every editor needs to know how large a text is before anything is painted. The additions write `font.measure(text, width: 200px)`; since `font` is the group of tokens, it is a function of a `Font`: `font.body.measure("Rounded words", width: 200px)`, also with `max_lines` if a `Text` has it. It gives a `TextSize` with `width`, `height` and `lines` (their number), in the same way as a `Text` with this font breaks the text, to the pixel, in every runtime: the native scene, the interpreter, a terminal (cells), and the browser (where the same browser that will lay the text out has to measure it: think about `canvas.measureText` against an element, about letter spacing, and about breaking at a width; an element that isn't shown and keeps its answers is slow but right).
   It is *pure*: it can stand in a `computed`, a view, an `init` and a function without effects. When a font arrives or the fonts of the theme change, whatever depends on it is worked out again: find out how `computed` learns of such things today (`dark`, `reduced_motion`, the size of the window) and do it in the same way. It keeps its answers, because programs ask the same again and again: say how many, and measure how fast it is for 10,000 different words and for the same word 10,000 times. In a test and in a constant it works too, or the checker says why not.
   `Canvas.measure` stays and gives the same. `Font` says in its description that widths don't grow evenly with the size.
   Then use it where programs have built something themselves: the ruler in `examples/ports/drawing_board` (`src/ui/ruler.mos`) becomes a call, if its tests and pictures agree.
2. **`storage.problem` and `clipboard.write_text` (168).** `storage.problem` says `.full` or `.refused` until a write works again (an optional enum that views can read), and the runtime writes a line about it in every build, not only while developing. `clipboard.write_text` is `async` and says whether it worked (`-> bool`). A call without `await` in a handler has to go on to work or get a good message: look at how the checker treats async calls whose result nobody uses, and choose. In browsers, writing works only right after a press: make sure that awaiting something before doesn't lose that without a word. The stand-ins in tests have both.
3. **`notifications.ask()` (27).** Asks for permission, right after a press, and says whether it was given; `show` does what it did. On systems that don't ask, it gives `true` at once. A stand-in for tests that can refuse.
4. **`PointerKind.keyboard` and `.assistive` (45)**, for clicks that aren't presses: Enter and Space on a view with `on click` give `.keyboard`, and a click by assistive technology `.assistive`, in the scene, the terminal and the browser. Append them. See that nothing that asked for `.mouse` or `.touch` goes wrong (a `match` over `PointerKind` in the library and the examples).
5. **Tests (51, 72)**: `TestClock.skip(1h)` passes time in one step, as after the computer has slept: what was due comes once, not sixty times (look at what `every` and `sleep` say about it in chapter 14 or 15), and `view.restart()` closes the program and opens it again with the same storage, the same services and a new state. Both in the interpreter and in generated tests in C and JavaScript.

After it, go through the chapters and `language.md`, so that every table of the library has what is new, and through `skills/` so that somebody who writes programs finds it (`skills/check.py` checks the programs there and needs `--mosaic`).

## `asset`: files of one's own package, all icons, colors of charts

Paths: a module of its own in `crates/mosaic_check` for `asset.text` and `asset.names`, and what they need in `mosaic_ir`, `mosaic_bundle`, `mosaic_interp`, `mosaic_c`, `mosaic_js`; `std/icons`; `std/ui/theme.mos` (only the colors of charts and their test) and `std/ui/charts.mos` only if the order of colors is there; chapters and `language.md` where they speak of `asset`.

1. **`asset.text(path)` and `asset.names(folder)` (25 in `docs/work/local/site.md`, `docs/design/additions.md` 19, "The library").** A program reads a file of its own package: `asset.text("invite.mos")` is a `string`, and `asset.names("chapters")` a `List<string>` with the names of the files in a folder, sorted by code points, without folders and without files that begin with a point. Both are read when the program is compiled, as `asset` for a picture is (see part 15 of the additions, "`asset(path)` is a constant", and how the shared branch does it today): the path is a constant from the folder of `mosaic.toml`, the text is part of the program, and nothing is read while it runs. Look first at how much of `asset` for pictures is there (branches `local/pictures` and what was joined), and build on the same table and the same messages:
   - `asset.missing` with files of similar names; `asset.constant` for a path that isn't constant; a file that isn't UTF-8 is an error that says so; a path that leads out of the package (`../`, absolute, or through a symbolic link) is an error. For a program in one file without a package, the folder of that file counts, if `asset` does it so.
   - A file that is read counts as part of the program: whoever watches files (`mosaic dev`, the preview, the language server, caches of the checker) has to notice when it changes. Look at how `asset` does that, and do the same.
   - Large texts: at most 1 MB for one file, with a message. The same file twice is in the program once, if constants are shared anyway.
   - `asset` is a function and now also has members: choose the smallest way that reads as above, and say in the report how it is built. All tools that show names (`mosaic docs`, completion in the language server) know both.
2. **`std/icons/all` (29).** A module that only those import who show all icons: `import std.icons.all.{icons}` or whatever fits the way in which `std/icons` is made, with every icon's name and data, so that a picker can list and search them. A program that doesn't import it must not get larger: prove it with a generated program. `tools/icons.py` makes `std/icons`; let it make this too, or make it without a second copy of the data. The search over names is up to the program.
3. **Colors of charts (21).** `std/ui/theme.mos` calls the data colors "distinguishable next to each other". For people with the common kinds of color blindness, the second and the third are nearly the same, and the fourth and the sixth. Choose them again with a small program of your own (in Python; the method goes into a comment in one or two sentences) that simulates protan, deutan and tritan vision (Machado, Oliveira and Fernandes 2009, severity 1) and compares in OKLab: neighbors in the order of the theme (first and second, second and third, …) differ by at least 8 (times 100) for every kind and by at least 15 for full vision, in light and in dark; each has a contrast of at least 3 to 1 against the surface on which charts stand; and they stay close to the character of the colors that are there now (look at them: open `std/ui/theme.mos`, and paint a chart before and after). Also keep every pair of the first four apart, since a small chart uses these. Write a test in Mosaic beside the theme that works this out and fails if somebody changes a color for the worse. A program that sets its own colors isn't concerned.
   `crates/mosaic_check/tests/cases` and other tests may have the colors written out: look at the difference before you bless.

To paint a program into a picture there is `site/shots/painter` (its README says how).

## `ui`: the components

Paths: `std/ui`, and what its parts need in `mosaic_scene`, `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js`, `mosaic_shell`, `mosaic_tui`; `std/core/style.mos` and `std/core/drawing.mos` only for `Cursor` and `Stroke`; chapters 9, 11, 13, 17 and `language.md` where they have tables of these things; `skills/`.
Not in this part: `Grid`, `column_span` and `align_self` in `std/ui/views.mos`, the data colors in `std/ui/theme.mos`, `clipboard`, `storage`, `notifications` and `measure`: other parts have them.

The numbers are those of `docs/work/local/site.md` (1 to 79), `docs/work/local/look.md` (L 1 to L 63) and `docs/work/local/ports-4.md` (146 to 180), which say why. The decisions are in `docs/design/additions.md` 19 and 20.

1. **`Image(align:)` (26)**: which part of a picture stays when `fit: .cover` cuts, and where one stands that doesn't fill its box: the nine places, `.center` by default. In CSS it is `object-position`, from right to left mirrored for the places at the start and the end.
2. **`Stroke(join: .round)` (L 18) and `Stroke(dash_offset: 4px)` (177)**: `join` with `.miter` (as today, with the limit that is there), `.round` and `.bevel`, in the scene, on a graphics card, in a terminal and in the browser's canvas. Then `Chart` draws its lines with one path instead of a new one at each sharp turn.
3. **`Cursor.resize_diagonal_up` and `.resize_diagonal_down` (177)**: appended to the enum, on all systems (`nesw-resize` and `nwse-resize` in CSS).
4. **`MenuItem(checked:)` (9, L 26)**: an entry with `checked` is one that can be checked, for screen readers too, on the web (`menuitemcheckbox`, `menuitemradio` if the entries exclude each other and somebody can say so) and on the desktops.
5. **`SplitPane(keep: .first)`, `.second` or `.share` (175)**: what stays when the window changes. `.first` is what it does today.
6. **A `Menu` is as high as its entries if there is room, and `max_height` counts (177).**
7. **Entries 1 to 32 of `docs/work/local/site.md`**: go through all of them, one by one, with the components as they are now. For each, make a small program (most are written out there), run it, paint it in light and in dark, wide and narrow, click and type in it, and say in one or two sentences what is true now. What isn't right yet, you correct, if it is the library's. For what others have (`Grid` 16, `asset.text` 25, `query` 24, rounding 28, icons 29, colors 21, `ask` 27: built right now in other worktrees; formulas and links in a text 15 and 30: `language-3` and `texts`), say who has it.
   Do the same with L 2 to L 63 of `docs/work/local/look.md` where they are about the library and not about the checker or the tools.
   Don't take away the repairs of L 4 to L 6 yet: the rules that replace them (layers with a distance to the edges, looks of the window in a layer, `Scroll(position:)`) are being built by somebody else. Look whether they are there; if not, leave them.

**What it must look like.** The library has just got a new look (`docs/work/local/look.md`, `skills/mosaic/references/looks.md` if it is there). Whatever you change has to look as good: paint it, look at the picture, and do it again until it is excellent, in light and dark, in a phone's width, with long words, from right to left, and in a terminal.

To paint a program and to click and type in it there is `site/shots/painter` (its README and the first lines of `src/steps.rs` say how), ; it reads the library with `--library <folder of std>`.
