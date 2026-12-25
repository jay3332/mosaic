# The site
Status: ready
Updated: 2026-12-25 06:51 UTC
Paths: as on the board: `site/` and `.github/workflows/pages.yml`

On [the sixth machine](machine-6.md).

## Done

**The design.** There were three directions, each a finished landing page and a page of the guide, in light and dark and for phones: A, a drawing with its own dimensions; B, everything laid from the pieces of the logo, with a joint between them; C, the page as one Mosaic program with the text as its comments. I took B, and the board agrees. Nobody could mistake it for the site of something else, it carries a whole site and not only a first page, it is flat color without shadows and so light to load, and Mosaic can draw all of it.

**The pages.** `node site/build.mjs` makes 1,210 pages in ten seconds, without installed packages. It needs the `mosaic` command and Typst.

- The first page. Its programs are files that the check accepts, and the messages on it are what the command says while the site is built.
- The guide from `docs/guide`, and five tutorials in `site/tutorials`: a timer, the weather, the game Snake, stars for a rating, and a viewer for log files.
- A reference: a page for each component, type and function from `mosaic docs --json`, the chapters of `docs/design/language.md`, the command, a page for each message with its programs, and all icons with a search.
- The specification from `spec/`, with formulas, rules, terms and codes that lead to each other. The chapters are translated by Typst itself, with another notation in `site/spec`.
- The examples and the translated programs with all their files, the skills for agents, and where things stand, from the README. A program with more than 2,000 lines has a page for each of its files, because all 7,677 lines of `puzzles` on one page weighed 115 kB.
- Everything also as Markdown beside each page, with `llms.txt` as the list. A search without a server, light and dark, a page for wrong addresses.
- `.github/workflows/pages.yml` builds and tests on every branch and publishes only from `main`.

**The pictures.** Every component, example, port and tutorial is shown as Mosaic's own engine paints it, light and dark, wide and on a phone: 82 previews and 51 programs, all painted again with the new look of the library. The tool is in `site/shots/painter`: a program around the interpreter that compiles a program, paints it, and can click, type, wait and drag. It uses the checker's own crate now, so themes, templates and gestures are those of the language and no longer its own repairs (entry 33). It also lists what people would have trouble with: contrast, cut off words, rings that disappear, targets that are too small. `site/shots/paint.py` paints what `shots.json` lists, and `site/previews` has a program for each component. When `mosaic render` can click and type, it can replace the tool.

**The site in Mosaic.** `site/src`, 35 files with 3,700 lines, shows all pages of the site from the data that `node site/build.mjs --data` writes beside the HTML: 11 tests, no problems from the check. I laid its pictures beside those of Chromium, at 390, 768 and 1280 px, light and dark. The lines break at the same words nearly everywhere. On the pages of components and the guide that I compared, no tile is further than 6 px from its place, and on the page of an app 12 px. In the specification, formulas move a tile by up to 96 px on a wide window and up to 415 px on a phone. It can't replace the HTML yet, because nothing generates web pages from Mosaic so far, and because of 61 below.

## To go on

For whoever takes this over. What is on the branch is whole: every page is built, checked and tested. Nothing is half done.

- **How to build it**: `cargo build --release -p mosaic_cli`, then `node site/build.mjs --mosaic target/release/mosaic` (Typst has to be in the path, or `--typst`), `node site/check.mjs`, `cd site && npm ci && npm test`. `node site/serve.mjs` shows it at `http://localhost:4000/mosaic/`. `site/shots/README.md` says how the pictures are painted.
- **When a component, an example or a port is new**, the build says which program or picture is missing: a small program in `site/previews/src` or an entry in `site/shots/shots.json`. A new file of the library or a new chapter of the rules doesn't stop the build. It gets a name from itself, and the build says where a better one belongs. Paint again after each change of the look: `site/shots/paint.py`, about ten minutes with four cores.
- **What comes next**: Pages has to be switched on once the branch is on `main`, and somebody should look at the site from its address then. After that, step 8 of [`websites.md`](../../design/websites.md): pages made of files, which replace the generator in `site/lib` by the program in `site/src`. The page of the [`playground`](../board.md#playground) is to become a part of the site: a link in the head and the button "Try it" on each example wait for it.
- **What didn't work**: the whole source of a large program on one page (115 kB), a search list with every file of every program (it doubled), and pictures in PNG (four times as large). Measuring the speed while other work runs gives wrong numbers: Lighthouse then finds 80 points where 100 are.

## How it was tested

- `node site/check.mjs`: 284,000 links and their places, the structure of the HTML, one title and description each, nothing from other servers, the budgets.
- `npm test` in `site`: 30 pages of all kinds at 320, 390, 768, 1280 and 1920 px in light and dark, axe on all of them, the search, the theme, without JavaScript, layout shift, and Lighthouse on four pages. On GitHub in Chromium, Firefox and WebKit, with `c871bedc`: none failed. Some don't apply everywhere, because only Chromium measures layout shift, and Safari reaches links with another key. Here only in Chromium: everything but the three or four measurements of speed passes. Those need a computer on which nothing else runs, and GitHub's is one. The two pages of large programs are new in it, and found two mistakes that are corrected: names of files that ran into their numbers and out of the page at 1920 px, and an empty heading in a table.
- Every single page at 320 and 1920 px, whether something sticks out: nine kinds of long names, paths and examples did, and are corrected. New content brings new ones, so this is a test now, `site/test/widths.test.mjs`. It takes half a minute, and finds both of the last two mistakes when their correction is taken out.
- I looked at 24 kinds of pages at all five widths, at some in light and at the others in dark. The last time, that showed tables that were hard to read on a phone, and a row of four things that stood three and one.
- The workflow also checks the tutorials, the previews and the site in Mosaic with the command.
- The site in Mosaic was only painted by the interpreter. It hasn't run in a browser.

What it weighs as it is sent: the first page 14 kB with style and script, a page in the middle 12 kB, the style 5 kB, the fonts 24 kB, and 22 kB more for formulas in the specification. On GitHub, Lighthouse gave 100 points in all four categories on all four pages. On its simulated phone, the largest text of the first page is there after 0.6 s, that of a page of the guide or the reference after 0.8 s, and that of the longest kind, a chapter of the specification, after 1.2 s.

## Questions

None open. The board has answered both: sites made of files are wanted, and the generator stays until then; `site/src` stays where it is.

## For others

- **Whoever owns the repository**: Pages has to be turned on in its settings, with "GitHub Actions" as the source. Without that, the last step of the workflow fails on `main`.
- **Outside of my paths**, each in a commit of its own: corrections in `examples/` and `examples/apps/`, where the pictures showed mistakes (cut words, a week with one day, a chat that forgot, a phone without buttons).
- **`seeing`**: the tool in `site/shots/painter` can be a beginning. Its steps (`click button:Save; key tab; wait 1s`) and its list of problems were worth the most.
- **Whoever works on the checker**: 47 and 48 first. Both lose what somebody wrote, and nobody is told.
- What is true now about entries 1 to 32 will stand in the report of `library-2`. The sentences below are as they were when I found them.

## Findings

The ten that hurt most:

- **47.** What the checker doesn't know yet is accepted, and then dropped without a word: `use`, themes, `theme:`, `app`, tests and specs.
- **48.** `mosaic fix --all` turns `names += ["Ana"]` into a line that does nothing.
- **58.** One group of tokens called `size` in a theme breaks files of the library.
- **59.** A view as wide as `self.width` keeps its component from getting narrower. A week shows only its Monday.
- **60.** `min_height` in a `Scroll` can hide the end of a page, and nobody can get there.
- **61.** A web site has no words for pages that are made in advance, so the generator in JavaScript has to stay.
- **34.** Until something has the focus, no key is heard. In a program where nothing can have it, never.
- **35.** A finger that starts on a `Slider` never scrolls the page. (Read, not tried.)
- **1.** The numbers and names of a `Chart` don't stand where their values are.
- **2.** `Combobox` loses what was typed.

These come from making the site: previews of 77 components, five tutorials, pictures of all example programs, the design in HTML and CSS, and the same site as a program in Mosaic. More than 200 notes became this list, put together where several met the same. What was only a mistake of a program isn't here, because it is corrected there.

*Run* means that a command, or a small program around the interpreter that clicks and types, showed it again when this list was written. *Painted* means that a picture or the boxes in it showed it. *Read* means that only the source, the specification or an earlier run says it. Numbers about the site itself, such as how many components need something, come from the notes. All of it is about the command built from `2f2b684`. "ports 3" is number 3 in [the report about translated programs](ports.md), "apps 3" is number 3 in [the report about eight new programs](apps.md), and "additions 3" is part 3 of [the plan for additions](../../design/additions.md).

### Library

**1. `Chart`: the numbers and names don't stand where their values are.**

```mosaic
export component Preview {
  Chart(
    label: "Rain",
    kind: .bars,
    names: ["Mon", "Tue"],
    plot_height: 100px,
    series: [Series("Rain", values: [3.0, 5.0])],
  )
}
```

The lines are at 0, 33, 67 and 100px. The middles of `6`, `4`, `2` and `0` are at 0, 28, 56 and 84px, so "0" stands 16px above the zero line. The names below have the same mistake: with ten months, "Sep" stands at the end, under the value of October, and with the pointer on June the name below is "May". Both are spread with `justify: .between` in `std/ui/charts.mos`. Two smaller ones are in the same place. The topmost number begins 8px above the chart, so a window or a `clip` cuts it. And with the pointer in the left half, the box with the values covers the end of the lines. Each number belongs in the middle of its line, each name under its value, and all of it inside of the chart. (previews, example `dashboard`. Painted.)

**2. `Combobox` loses what was typed, and its list stays open.**

```mosaic
export component Preview {
  state begin: string? = "9:00"
  state name = ""
  Column(gap: space.md, pad: space.lg) {
    Combobox(label: "From", options: ["9:00", "19:30", "19:45"], name: s => s, value: bind begin)
    TextField(label: "Name", value: bind name)
    Text("From ${begin ?? "none"}")
  }
}
```

Click into "From", select all, type "19:30". After a click into "Name", "From" is 9:00 again. With Tab it is worse: the focus goes to the entry in the list, the field says 19:30, and the value is still 9:00. Each option is a stop of its own, so with many hits Tab goes through all of them, and then to the field under the list, which stays open on top of it. The options should be no stops. When the focus leaves, the entry that fits exactly should be taken, and the list should close. (previews, example `calendar`. Run.)

**3. A `Dialog` without `actions` can't be closed with the mouse, and its fields look empty.**

```mosaic
export component Preview {
  state open = false
  state title = "Dinner at eight"
  Column {
    Button(on click => open = true) { "New" }
    if open {
      Dialog(title: "New event", cancel: "Close", on close => open = false) {
        TextField(label: "Title", value: bind title)
      }
    }
  }
}
```

There is no button "Close": `Dialog` in `std/ui/overlays.mos` shows the one from `cancel` only beside `actions`. Escape and a press outside work, and nothing says so. "Dinner at eight" is as gray as a placeholder, because a `Dialog` gives its contents `color.text_muted` and `TextField` sets no color of its own. `Select` and `DateField` beside it are black.

If there is only a text in it, the dialog itself has the focus. After opening it with the keyboard there is a square ring around the round corners, and in a terminal all of the dialog turns blue. The button should always be there, `TextField` and `TextArea` need `color: color.text`, and the layers of `Dialog`, `Sheet` and `Menu` need `focus_ring: .clear`. (examples `calendar` and `commander`. Painted.)

**4. Controls that are disabled look as if they could be used.** `TextArea`, `Select`, `NumberField`, `Slider`, `RadioGroup` and `Segments` are painted in full strength with `disabled: true`, and don't react. `TextField` has `when disabled { set opacity = 55% }`, and they need it too. `Button`, `IconButton` and `MenuItem` are paler, but still get darker under the pointer. Either `when hovered` isn't true for a disabled view, or these three set the background back. (previews, tutorials. Painted.)

**5. `Table`: `on select` without `selectable: true` is never called.**

```mosaic
export component Preview {
  state chosen = "nothing"
  Column {
    Table(
      label: "Roads",
      rows: ["Gravel", "Paved"],
      key: r => r,
      columns: [TableColumn("Road", text: r => r)],
      on select(r) => chosen = r,
    )
    Text("You chose $chosen")
  }
}
```

`no problems in table, 1 file`. A click on "Paved" does nothing. With `selectable: true` it says "You chose Paved". Every row is a stop of the keyboard all the same, and Enter does nothing there. The rows are stops because `TableLine` always has an `on click`, which makes a view focusable. Whoever handles `select` wants rows that can be pressed. Rows that can't be pressed shouldn't be stops, and the others should be one stop with arrow keys inside. (previews. Run.)

**6. In the dark, colors change in the wrong direction under the pointer.**

```mosaic
export component Preview {
  Column(gap: space.md, pad: space.md) {
    Button(use Primary, on click {}) { "Save" }
    Button(on click {}) { "Cancel" }
    Button(use Danger, on click {}) { "Delete" }
  }
}
```

In the dark, the white words of "Save" and "Delete" turn black under the pointer. `accent_strong` and `danger_strong` are a little lighter there, and that is just enough for `readable()` in `std/ui/theme.mos` to choose the other color. In light they stay white. "Cancel" loses its border in the dark, because its background becomes as bright as `color.line`.

`IconButton(active: true)` has the same kind of mistake in light and dark: a song that was just liked looks as if it wasn't, until the pointer goes away. `when hovered` stands behind `when active` in `std/ui/buttons.mos` and replaces its background and color. (design, previews, example `player`. Painted.)

**7. The ring of the focus is cut off in five components, and a program can't help.**

```mosaic
component App {
  property roads: List<string> = ["Gravel", "Paved"]
  RowList(items: roads, key: r => r, row: r => ListRow(title: r, on click => print(r)))
}
```

After Tab, one blue line is left between the two rows. It is the same in `Table`, `Tabs`, `SidebarLayout` and `NumberField`. The `Scroll` or the `clip` that cuts is in the library, so nobody can give it the `pad` that the list of problems asks for. For `RowList` this list says nothing at all. CSS has `outline-offset: -2px`, and `focus_ring` here is only a color. The ring should move inside where there is no room for it. Tiles without a space between them need that too. (previews, tutorials, design, site. Painted.)

**8. A click on the label doesn't put the cursor into the field.**

```mosaic
export component Preview {
  state room = ""
  TextField(label: "Room", value: bind room)
}
```

A click on "Room" does nothing, and one into the box works. `Field` shows the label as a plain `Text`, so it is the same in `TextArea`, `Select` and the others. `<label>` does it on every web page. (previews. Run.)

**9. What people who listen don't hear.** (previews. Run.)

- `Field(label: "Size of the bed") { … }` with two fields of one's own: the label is hidden, because `TextField` names its input itself. Nobody hears it. `Field` should be a group with this name, unless its only control has the same.
- `MenuItem("Library", checked: true)`: the check is only painted. `Row(role: .menu_item, checked: on)` has it for screen readers. An item that can't be checked must stay without a state, so the property may have to be a `bool?`.
- `Sparkline([1.0, 2.0, 1.5])` isn't there at all, and with a `label` it is a group without a value. The first lines of `std/ui/charts.mos` promise more.
- The `label` of a `Chart` isn't shown. So there is a `Heading` with the same words above it, and one hears both.
- A picture and lines that load need two `Skeleton`s, and one hears "Loading" twice.

**10. Numbers from outside stop the program.**

```mosaic
struct Daily { low: List<float> }

test "gap" {
  let read: Result<Daily, JsonError> = json.decode("{\"low\": [null, 2.0]}")
  match read {
    case ok(day) {
      print("${day.low[0]}")
      print("${day.low[0].round()}")
    }
    case error(e) => print("no")
  }
}
```

`json.decode` takes the `null` for a number that isn't one. Much later, `round()` stops everything: "float.to_int: `round` of NaN isn't an `int`". Only the table for JSON in the specification says so. `List<float?>` is the way out, but nobody knows that a service sends a gap until it does. It should be an `.error` right where it is read.

`round()` also stops for large numbers. In the example `sheet`, a price of 200000 for 118 loaves was enough, because it counts in cents, and 2,360,000,000 isn't an `int`. Every number that a person types can do this. The guide should warn of it, and a `round()` that gives an `int64` or a text would help. (tutorials, example `sheet`. Run.)

**11. `Switch` can't stand at the end of a `ListRow`.**

```mosaic
export component Preview {
  state heated = true
  ListRow(title: "Living room", text: "21° until 22:00", lead: Icon(.sofa)) {
    Switch(label: "Living room", value: bind heated)
  }
}
```

"Living room" stands there twice. `TextField` has `hide_label`, and `Switch` and `Slider` don't. The settings of every phone look like this row. (previews. Painted.)

**12. `RowList` takes only data, and nothing can be chosen in it.** `RowList { ListRow(…) ListRow(…) }` gives three errors, of which the first is that nothing says what `T` is. But the pages of a profile or of settings are lists without data. What is left is a `Column` with a `Divider()` between each two rows, without the surface, the border and the roles of a list. And there is no `on choose(item)`, although `Table` has `select`. So each program gives its rows `on click`, a cursor and a color for the pointer. (previews, tutorials. Run.)

**13. `Badge`, `Keys`, `Code` and `Link` become as wide as what is around them.**

```mosaic
export component Preview {
  Column(gap: space.sm) {
    Badge("New")
    Keys("⌘K")
    Code("mosaic check")
    Link("Open", to: "/open")
  }
}
```

In a window of 354px, each is 354px wide: a gray bar instead of a badge, and a link that can be pressed far away from its word. In a `TableColumn` with a `view`, a `Badge` fills its cell, and `align: .end` does nothing. A badge is the first thing that people put into a cell. These four should be as wide as their text, and a cell should put its `view` where `align` says. (previews, tutorials, example `dashboard`. Painted.)

**14. `SplitPane` doesn't cut off its first part.** Eight lines of text in a first part of 120px go on under the second one, and a person gets there by dragging. Both parts need `clip: true`. The line between them has 9px of the layout and paints 1, so 4px on both sides belong to nobody, and no background reaches the line. It should have 1px in the layout and a wider area for the pointer on top. (previews. Painted.)

**15. A link in a sentence can't be seen, and its line can't be changed.**

```mosaic
export component Preview {
  Text {
    "You can "
    Span("renew your books", href: "/loans")
    " from home."
  }
}
```

"renew your books" looks like the words around it, and the checker says nothing. It should have `text_accent` and an underline unless something else is said. The color alone isn't enough: `text_accent` against `text` is 2.7 to 1 in light and 1.8 to 1 in dark, and 3 to 1 is the least for that. `underline` is only a `bool`, so a pale line, a thin one, or one that is further away from the word isn't possible. A program in which every name of a component is a link looks crossed out with lines in the color of the letters, so the site in Mosaic has none there, and nobody sees that they are links. `Code` says of itself "Code inside a sentence", and can't stand in a `Text` (`text.children`). (previews, design, site. Painted.)

**16. What a `Grid` can't say.**

```mosaic
export component App {
  Grid(columns: [40px, 1fr], align: .center, width: 200px) {
    Box(size: 40px, background: color.accent)
    Text("Name")
  }
}
```

- `align: .center` also moves "Name" to the middle of its column. Most grids with a small thing beside words want the middle of the line and the start of the column. It could take the nine places of a `Box`, such as `.center_start`.
- Nothing says how high rows are. "`Grid` has no property `rows`", and spare height goes to all rows in equal parts. A page with a head, a text that fills and a foot needs `rows: [.fit, 1fr, .fit]`.
- `columns: .fit(min: 200px)` leaves columns empty: three cards fill three of four columns, and there is a hole at the end. CSS has a word for each of the two (`auto-fill`, `auto-fit`). Two of our examples met it.
- With `.fit`, `column_span: 2` is the whole line. `language.md` says so and why. `mosaic docs Grid`, `mosaic docs View` and the skill don't. `column_span: .all` would say what happens.

(site, previews, examples `dashboard` and `settings`. Painted.)

**17. The title of a `Disclosure` can't have two lines.**

```mosaic
export component A {
  Column(width: 140px) {
    Disclosure(title: "If you come from somewhere else and stay") { "one" }
    Disclosure(title: "Make it good") { "two" }
  }
}
```

The words are 60px high in a row of 44px. They begin 8px above it and end in the next title. The row has a `height` where it needs a `min_height`. (site. Painted.)

**18. A popover and the command palette touch the edge of the window.** The calendar of a `DateField` at the end of a row of 354px goes from 40 to 354px, further right than its field. "Least space to the edges of the window" is what the documentation says about `gap`, but the last step of `place_layer` in `crates/mosaic_layout/src/layer.rs` uses 0. On a phone, `CommandPalette` goes from 0 to 354px, with its round corners at the edge. Both need `space.sm` at each side. (previews. Painted.)

**19. `DropZone` lights up under every mouse.** It looks like "let go now" as soon as the pointer is over it, also when nobody drags anything. `on hover` in `std/ui/panes.mos` doesn't ask, and no event says that files are held over a view. (previews. Painted.)

**20. `Pagination` moves its arrow away from under the pointer.** With 18 pages, "Next page" is at 190px on page 1, at 228 on page 2, at 266 on page 3, and at 304 from page 4 on. Who clicks twice at the same place hits "18". It should always have as many places as in the middle. Page 160 of 1240 is 11px too wide for a window of 320px. (previews. Run.)

**21. Two pairs of data colors look the same to some people.** `std/ui/theme.mos` calls them "distinguishable next to each other". A calculation for the common kinds of color blindness says otherwise. The second and the third, which touch in a `Donut`, are nearly the same for people who don't see red (4 of the 8 that are the usual least, and 27 for everybody else), and the fourth and the sixth for those who don't see green (1.5). They need more than two steps of lightness, and a test. (previews. Calculated from the theme.)

**22. What is too faint, or too small.** (previews, tutorials, site. Painted.)

- The stars of a `Rating` have a contrast of 1.74 to 1 in light, and so has a yellow `Dot`. 3 to 1 is the least. A `Rating` also takes only an `int`, and `read_only: true` is mostly for averages such as 3.6.
- What is left of a `Progress` in a `Card` has 1.10 to 1 in light and 1.14 to 1 in dark.
- A neutral `Badge` has the color of `surface_sunken`. So the number of a `NavItem` in a `SidebarLayout` has no pill around it.
- `Heading(level: 3)` has 14px, and the text below it 16px.
- `Button` and `IconButton` are 36px high. For a finger, the list of problems asks for 44px. `Button` has `use Large`, `IconButton` has only `Small`.

**23. `Page` has no place for the way back.** It has `actions` at the right and nothing at the left of its title, where people look for the arrow. `examples/mail` builds its own head from a `Row` for this, with other distances than `Page`. `Page(title: …, on back => router.back())` would do it. (example `mail`. Run.)

**24. Nothing puts a text into a web address.** `?name=São Paulo&count=5` needs "%C3%A3" and "%20", and `mosaic docs url encode` finds nothing for it. The tutorial about the weather has to write that function itself, and most people won't know that they need it. `http.get(address, query: ["name": name])` would be best. (tutorials. Run.)

**25. A program can't read a file of its own.** The first page of the site shows a program, and beside it what the program does. It has to be there twice, and its text comes from the server after the page is open. `asset` is for pictures and isn't there yet (apps 26). `asset.text("invite.mos")`, read when the program is built, would do it. (site. Run.)

**26. An `Image` shows only its middle.** `fit: .cover` cuts at all sides, and there is no `align`. A screenshot that is cut off in its middle has neither its title nor its first line. The site paints such pictures with a `draw`, which loses the label. In a page that is made in advance, it is also the script that chooses the picture for the dark or for a phone, so the largest one comes last. `<source media>` does that while the page is read. (site. Run, the second part is read.)

**27. What a program can't know before.** `notifications` has only `show`, which asks for permission when the message is due. Browsers want that after a press, so the first message of a timer is lost. `notifications.ask()` would help, and additions has only `at:` and `to:`. In a terminal, `files.choose` gives an empty list, the same as when a person cancels, so a button for it does nothing. (tutorials. Read.)

**28. `Duration` and `px` can't be rounded.** `left.rounded()` and `left.floor()` are unknown. A clock that counts down needs whole seconds, and cells need whole pixels. What works is `1s * (left / 1s).ceil()`. Also, `clock_text()` rounds down and doesn't say so. (tutorials. Run.)

**29. A program can't list the icons.** `IconData.all` and `IconData.named(name)` don't exist. That is right for most programs, which would carry 2,212 icons otherwise. But an icon picker, or the page of the site with all icons, needs 565 kB of data beside it. A module `std/icons/all`, only for those who import it, would do. (design, site. Run.)

**30. Formulas can't be set, and their parts can't be built.** `Span("31", offset_y: -6px)` gives "`offset_y` does nothing for a `Span`". So there are no raised words, and with them no footnotes, units and ordinals. 21 pages of the specification need formulas, and the generator gives them to the browser as MathML. A formula with a place of its own can be built from views: the site has 110 lines for indices, powers, fractions and equations, and they look nearly like those of the browser. Roots and growing parentheses are missing, and what a screen reader says has to be put together by hand. One inside of a sentence can't be built, because a `Span` has no place of its own. First `raise:` for a `Span`, then a font with the signs, then a view for formulas. (site. Run.)

**31. In a terminal, the words of a button in a dialog stand at the top of two lines.** `TerminalTheme` leaves these buttons 32px high, and one line can't be in the middle of two. (example `commander`. Painted.)

**32. Small things in the library.** (previews, tutorials. Painted or run.)

- Holding the "+" of a `NumberField` counts one and not on. It has no `hint` and no `error`. Typing is planned (additions 13).
- The button in a `Callout` and an `ErrorNote` is 4px below the text, and seems to stick to it.
- On a phone, the footer of a `SidebarLayout` stands right below the last place, with half of the sheet empty under it. Its picture begins 4px further in than the icons above it.
- With 612px, the numbers of a `Donut` are 350px away from their names.
- There is `color.text_danger` and no `color.text_warning`. For the second the checker proposes `on_warning`, which is meant for another background.
- In the dark, a chosen option of a `RadioGroup` has a dark middle, like a hole. `RadioGroup` can't explain its options, although the skill says to use it "when they need explaining".
- The cross of a `SearchField` ends 17px before the edge, the arrows of a `Select` 13px. The cross of a `Sheet` ends 9px before the edge of the fields under it.
- The bars of a `Chart` are round at the zero line too. In a `DropZone`, `text` has the color of `title`.
- "What a person presses" isn't in a `Command`: `keys: "⌘N"` is only a text there. Known: "What is still missing" in additions, 15.

### Runtime and engine

**33. The interpreter alone knows less than the pictures show.** Whoever runs a program with `mosaic_interp` gets no values of themes, no templates, no `theme:` and no gestures, because the checker gives it none (47). A token without a value stops the program with "the theme has no value for", and `use Primary` or `use Swipe(…)` does nothing. All pictures here come from a program that adds this itself, except `theme:` and gestures. So an `app` without a theme should be the first case that works without help. (design, examples `stack` and `sketch`. Read.)

**34. Until something has the focus, no key is heard.**

```mosaic
export component App {
  state count = 0
  Column(
    on key(k) {
      if !k.shortcut("n") { return false }
      count += 1
      return true
    },
  ) {
    Text("Count $count")
    Button(on click => count = 0) { "Again" }
  }
}
```

Control+N right after the start: "Count 0". After one Tab: "Count 1". So Control+K opens no command palette in an app that was just opened, and in a program where nothing can have the focus, no key is ever heard. That hits programs for the terminal worst, such as `commander` and `files`. Chapter 13 says that the key goes "to the outermost view of the window". `key_layer` in `crates/mosaic_scene/src/input/keys.rs` takes the root of the scene, which is a column that the engine puts around that view, and `keys_without_a_focus` tests exactly this. In the browser, `focus.js` begins with the first view of the program, so the two differ. (previews, tutorials, site, examples `commander` and `files`. Run, the browser is read.)

**35. A finger that starts on a `Slider` never scrolls the page.**

```mosaic
component App {
  state volume = 40.0
  Scroll(height: 300px, label: "Settings") {
    Slider(label: "Volume", value: bind volume)
    for n in 0..<20 key n { Text("Line $n") }
  }
}
```

By chapter 13, the innermost view with `drag` claims the press, in whichever direction the finger goes. So who scrolls through settings and happens to touch the slider changes the volume, and the page stays. In the browser, `.drag { touch-action: none; }` has the same effect. A `Rating` of one's own, a carousel, and a row that can be swiped away have it too. `drag` needs an axis, and should claim only along it. (tutorials. Read.)

**36. What gets the focus is scrolled under a sticky heading.** In a list of rows with a heading that has `sticky: .top`, go down to row 12 and then up with the arrow key. "Row 6" has the focus, and the heading covers it. The part of a `Scroll` that sticky views cover shouldn't count as visible. Additions 9 has this rule for `position`, and the focus needs it as well. In `sheet`, every step upwards at the edge puts the cell under the names of the columns. (example `sheet`. Run.)

**37. A sticky heading is covered by the rows that scroll under it.**

```mosaic
export component App {
  Scroll(height: 80px, label: "Lines") {
    Text("Heading", sticky: .top, background: color.accent_soft)
    for n in 1..9 { Text("Line $n", background: color.warning_soft) }
  }
}
```

After some scrolling, "Line 1" lies on top of "Heading". It needs `z: 1`, which neither `mosaic docs View` nor the skill says: "`sticky: .top` keeps a heading visible inside its `Scroll`". A view that sticks should lie above its siblings. The table in chapter 11 is silent about it. (previews. Painted.)

**38. A press that has become a drag still looks pressed.** `CardButton(on click => …, on drag(d) => by = d.offset.x, offset_x: by)` stays gray and flat while it is carried. Chapter 13 ends `pressed` when *another* view claims the press, and here it is the same one. No click will follow, so nothing is pressed any more. `board` has a rule of its own against it. (example `board`. Painted.)

**39. Going to a heading leaves it at the bottom of the window.** `focus.to("part")` scrolls until the heading can be seen, and stops. So the text that one came for is still below the edge. In a browser, `#part` goes to the top, `scroll-margin-top` leaves some room, and going back finds the old place. The site puts an invisible box as high as the window in front of each heading. Additions 9 has `.item("part", align: .start)` for a `Scroll`. An address with `#part` should do it by itself. (site. Run.)

**40. A line can't break before a word that begins with a dot.**

```mosaic
export component App {
  Column(width: 160px, align: .start) {
    Text("Files such as .app, .dmg, .exe, .msi, .deb and .apk")
    Text("Files such as a.app, b.dmg, c.exe, d.msi, e.deb and f.apk")
  }
}
```

The first text is 223px wide in a column of 160px. The second one breaks as it should. The rule comes from Unicode (LB13), and browsers have an exception for it, because file names and `.5` begin like this. Chromium breaks the first text. The site puts an invisible character in front of each such word. (site. Painted.)

**41. The text of a high `TextInput` stays at its top.**

```mosaic
export component App {
  state name = "Ada"
  TextInput(label: "Name", value: bind name, height: 72px)
}
```

"Ada" and the caret stand at the upper edge. A browser puts the line in the middle. With `pad_y` in place of the height it looks right, and then the height depends on the font. (site. Painted.)

**42. An `Image` of an SVG file stays empty, and nothing says why.** `Image(image.bytes(data), …)` with a square of one color shows nothing. The same as PNG is there. `mosaic docs image.bytes` names SVG. `svg` is a feature of `mosaic_image` that `mosaic_interp` doesn't ask for. Bytes that aren't a picture should also give a warning. (previews. Painted.)

**43. Spaces alone have no width.** `Row { Text("    ") Text("x") }` puts "x" at 0. So an indent, or a space between two texts, can't be a text of its own. (site. Painted.)

**44. A `gap` below 0 counts as 0, and nothing says so.** People write `gap: -12px` for avatars that overlap. The checker proposes `raw -12px`, and then the second avatar is where it was. Either it should work, or be an error that names another way. (previews. Painted.)

**45. Enter looks like a click of the mouse.** After Tab and Enter, `on click(p)` has the middle of the view in `p.position` and `.mouse` in `p.kind`. A rating of one's own that asks where it was pressed gives 2.5 stars for every Enter. There should be a `PointerKind` for the keyboard and for screen readers. (tutorials. Run.)

**46. A line with words in two fonts is higher than the others.** Code in a sentence, with a font of the same line height and another baseline, makes a paragraph of three lines 73px high in place of 72. So lines get uneven by a pixel. In CSS, `line-height: 1.6` hides it. The `Text` around a `Span` should say how high its lines are. (site. Painted.)

### Checker

**47. What the checker doesn't know yet is accepted, and then dropped without a word.**

```mosaic
theme Site: Bass {
  color { surface = tonee(0.5) }
  space { tile: px = if window.width >= 768px { 20px } else { 18px } }
}

app Demo {
  title = 3
  theme = Nowhere
  provide something = Anything()
  route "/" => Nonsense(1)
  window Main { AlsoNonsense(to: "/") }
}

component Tile {
  property title: string
  Button(use Nonsense, on click {}) { title }

  spec {
    given titel != ""
    assert self.widht > 0px
  }
}

test "a tile" {
  let view = render Tyle(titel: "a")
  expect view.nothing() == 4
}
```

`no problems in dropped, 1 file`. There are more than a dozen mistakes in it. That tests, themes, `app`, specs and `use` aren't checked yet is known (apps 1). This is what it has cost so far:

- In the site, a component that wasn't imported, in a `route`. Only a picture told.
- `theme: Night` on a part of a window does nothing, and nobody hears of it. `theme_prop` in `crates/mosaic_interp/src/plan/views.rs` waits for a property that isn't there yet. The dark tiles of the first page and the choice between light and dark in `examples/settings.mos` can't be shown.
- `window.width` in a theme, and a `context` in a template without a `consume`, look as if they were allowed. By chapter 10 the first isn't. The chapter doesn't say whether the second is.
- One test or one `use` in a file ends all warnings about unused names in this file. Two imports were left over in `stack` and `commander`.

Until it is done, the last line should say "not checked yet: 1 test, 1 theme, 1 app", and `theme:` on a part should be an error. (design, tutorials, site. Run and painted.)

**48. The fix for `+=` with a list makes a program that does nothing.**

```mosaic
component A {
  state names: List<string> = []
  Button(on click => names += ["Ana"]) { "${names.count}" }
}
```

```
error[type.operator]: `+` doesn't work on a `List<string>`
 --> plus.mos:3:22
3 |   Button(on click => names += ["Ana"]) { "${names.count}" }
  |                      ^^^^^^^^^^^^^^^^
maybe: use `concat`
3 +   Button(on click => names.concat(["Ana"])) { "${names.count}" }
```

`mosaic fix --all` writes this. The assignment is gone, and what is left is a warning that nothing uses the value. It should be `names = names.concat(["Ana"])`, or `+=` should work: it is what everybody writes first. (previews. Run.)

**49. What the list of problems knows, and the check doesn't.** The program that paints also lists what people would have trouble with. Its messages are very good, but one has to paint first.

```mosaic
component App {
  state count = 0
  Column(gap: space.md) {
    Button(height: 16px, on click => count += 1) { "Save" }
    Box(focusable: true, focus_ring: .clear, role: .group, label: "Field", size: 40px)
    Box(role: .image, label: "A picture") {
      Button(on click => count += 1) { "Play $count" }
    }
    Row {
      Text("Soup")
      Divider()
      Text("Bread")
    }
    Text("Can you read this?", color: raw #dddddd, background: raw #ffffff)
  }
}
```

`no problems in quiet, 1 file`. The list of problems says that "Save" is too low to hit, that nothing shows when "Field" has the focus, and that the last text has a contrast of 1.35 to 1. Nobody says that a screen reader takes the button for a part of the picture, or that "SoupBread" has a divider of 0px in it.

The first one is remarkable: `mosaic explain access.small_target` has `Button(height: 16px, …)` as its wrong example, and the check accepts it. All five can be seen in the text of the program, as can the colors of a theme that belong together. (tutorials, previews, site. Run and painted.)

**50. Two fixes lead in a circle.**

```mosaic
struct Dice {
  last: int = 1
  mutating func roll() { last = random.int(1, 6) }
}
```

```
error[context.not_consumed]: the service `random` is used, but nothing here says that it is needed
  = `needs` tells callers and tests what a function depends on
fix: add `random` to `needs`
3 +   mutating func roll() needs { random } { last = random.int(1, 6) }
```

`mosaic fix` does it by itself, and then:

```
error[function.modifier]: a `mutating` function only changes its value, so it can't have `needs`
maybe: remove `needs`
3 +   mutating func roll() { last = random.int(1, 6) }
```

The way out is to give the number to the function: `mutating func roll(luck: float)`. The first message should say that where a function is `mutating`, and have no fix. (tutorials. Run.)

**51. `TestRandom` has no members.**

```mosaic
func roll() -> float {
  let random = TestRandom(seed: 7)
  return random.float()
}
```

```
error[type.unknown_member]: `TestRandom as random` has no member `float`
  = `TestRandom as random` has no members
```

`mosaic docs TestRandom` shows `func float() -> float`. So a test of a function with luck in it can't be written without a view. The example in the tutorial about the snake waits for this. It also isn't said how the numbers come about. Chapter 19 does: SplitMix64. (tutorials. Run.)

**52. A short name gets a type from nowhere.** For `[(.wifi, "Wifi"), (.coffee, "Café")]` with icons, the message is "nothing here says which type `.wifi` belongs to", "write the type before it: `Direction.wifi`". `Direction` has no `wifi`, and for `.coffee` it says `Direction` too. It should name a type that has this name. (previews. Run.)

**53. A wrong name of an icon gets the first twelve icons of the alphabet.** `Icon(.bike, label: "Bikes")` says "some of what it has: `.a_arrow_down`, `.a_arrow_up`, `.a_large_small` …". `mosaic icons bike` knows the answer: `.person_cycling`, "formerly bike". The message should have the same words, or name this command. (previews. Run.)

**54. `for i in things.indices` needs a key, `for i in 0..<things.count` doesn't.** With a `Checkbox` inside, the first is an error with the fix `key i`, and the second has no problems. Both are the same numbers, and for `bind things[i].done` the first one is what one writes. (previews. Run.)

**55. Explanations break at 100 columns, also in a narrow terminal.** In a terminal of 50 columns, a line such as "it has `children`, and the arguments that every view takes, such as `width` and `pad`" is broken by the terminal, in the middle of a word. The command should ask how wide it is. (design. Run.)

**56. Small things in messages.** (tutorials, site. Run.)

- `mosaic check 1.mos` is an error (`module.name`), though a file that is given alone is no module for anybody. Numbered files are usual when one tries things.
- `assert 1 == 1` in a test gives "expected an operator or a new line" and proposes `assert; 1 == 1`. It could say `expect`.
- `layout.cyclic` proposes `width: .fill`, which leads into 59.

**57. The prover, where the tutorials met it.** `Column(align: .start) { Text(label, min_width: 0px) }` with `fits(self)` is refuted, and the proposal is the `min_width: 0px` that is already there. A `Flow` with a text from `float.fixed` is "unknown", because the length of the text is, and nothing is proposed although `min_width: 0px` helps. And the examples come from an imagined font, so nobody can see them. It should try the real fonts first, and say when only another one breaks the promise. (tutorials. Read.)

### Language

**58. One group in a theme with a common name breaks the library.**

```mosaic
theme Site {
  size { title: px = 44px }
}

component App {
  Text("State", font: font.title.with(size: size.title))
}
```

```
error[name.not_a_value]: `size` is a group of tokens, not a value
  --> std/ui/panes.mos:15:15
15 |   state now = size
   |               ^^^^
fix: use the member with this name: `self.size`
15 +   state now = self.size

error[name.not_a_value]: `size` is a group of tokens, not a value
  --> std/ui/panes.mos:16:18
16 |   state before = size
   |                  ^^^^
fix: use the member with this name: `self.size`
16 +   state before = self.size
```

`size` is the first group that a site wants beside colors. The errors are in a file of the library, and the fix would change it. Chapter 10 wants it so: "a group everywhere in the program". Then every property and state of every package is a name that no theme of another package may use, and a new property can break those who use the package. A group should be visible only in the package of its theme and in those that import it. (site. Run.)

**59. A view as wide as `self.width` keeps its component from getting narrower.**

```mosaic
component Day {
  Box(width: .fill, height: 40px) {
    Text("Event", width: self.width, background: color.accent_soft)
  }
}

export component App {
  Row {
    for _ in 0..<3 { Day() }
  }
}
```

`no problems in width, 1 file`. In a window of 400px, each `Day` is 400px wide, and two of them lie outside. Before the first layout, `self.width` is the width of the window. So the text is 400px wide, the row makes no child narrower than what is in it, and that confirms the wrong number. In `calendar`, the week showed Monday alone, and the test for this view passed. `min_width: 0px` on the `Box` corrects it, and so does `width: 100%`. `layout.cyclic` is there for this, but doesn't see that the least width in a row does depend on the content. Lengths made from `self.width` shouldn't count for the least width, or the message should come here too. (example `calendar`. Painted.)

**60. `min_height` in a `Scroll` can hide the end of a page.**

```mosaic
export component App {
  Scroll {
    Column(min_height: 100px) {
      Column(fill: true) {
        for i in 0..<10 { Text("Line $i") }
      }
      Text("The end")
    }
  }
}
```

`no problems in least, 1 file`. This is the oldest layout of the web: a foot that stays at the bottom of a short page. The column is 100px high, "The end" begins at 240px, and the `Scroll` has nothing to scroll. By chapter 11, a child that fills makes the column a weight, and `min_height` takes the place of its least height. With `height: .hug` beside it all is well, and nobody finds that. For everybody, `min_height` means "at least". It should be the larger one of it and what the children need. (site. Painted.)

**61. What a web site needs has no words yet.** `web.md` makes a file for each route without a parameter. The site has 648 pages, and a Mosaic program can't say:

1. which pages there are behind `route "/guide/*rest"`. The program knows the list. Something like `route "/guide/*rest" for page in pages() => …`, evaluated while building.
2. what is on them. The text comes over `http`, "what depends on the network is decided in the browser", and so it isn't in the file: nothing to read without a script, and nothing for a search engine. The build has the files, and could answer `http` itself.
3. what stands in the head: a description, the canonical address, a picture for previews. Additions has "facts of a page for search engines" under what can wait.
4. files beside the pages, such as `sitemap.xml` and `404.html`, which follow from the routes.
5. that the site begins at `/mosaic/` and not at `/`.

As long as 1 to 3 are missing, the generator in `site/lib` has to stay, whatever the pages look like. (site. Read.)

**62. Sizes can't follow the width of the window.** In CSS, six breakpoints change eight variables, in nine lines, and no rule knows about windows. In Mosaic, a theme can't use `window.width` (chapter 10). A theme for each of six widths, light and dark, is one for each combination. So the site has a `struct` and a context with 70 lines, 25 components have to `consume sizes`, and `Button`, `Heading` and `Sheet` don't grow with the page, because they read tokens. `when window.width >= 768px { space { tile = 20px } }` in a theme would be `:root` in a media query on the web, and cost nothing. (site. Run.)

**63. A theme for a part of a page can't be written well, once it works.** (site, tutorials, examples. Run and read.)

Today the checker reads `theme:` on a view and forgets it (47), so nobody can see one. The first page of the site says "Another look is one line", with the same form in four themes. In Mosaic these are four pictures, each painted by a run of its own. What will be missing after that:

- It is a whole theme, and forgets what the one around it had changed. A dark tile on a page needs `Ink` and `InkDark`, and loses the sizes of the page. CSS changes six variables and leaves the others. A theme without a base, that changes only what is in force, would do it.
- It doesn't follow light and dark, though the theme of the app does. So each program writes `if dark { MeadowDark } else { Meadow }`.
- There is no name for "the theme around this". For a choice of "Same as device", "Light" and "Dark", `theme: match choice { case 1 => Day  case 2 => Night  case _ => theme }` gives "there is no name `theme` here". By chapter 10, `none` means it, and neither the message nor the guide says so.
- `when late { set theme = Night }` is refused, since `theme` "can't depend on a condition". `theme: if late { Night } else { Day }` is accepted, and depends on one.

**64. What is inside can't follow the pointer over what is around it.** `.card:hover small { color: white }` is one line of CSS. Here `hovered` is only about the view itself, and `set theme` isn't allowed there. So a menu entry with a second line in `text_muted` keeps that color on the accent, with a contrast of 1.26 to 1. What works is a state, `on hover(now) => inside = now` and an `if inside` for each color: ten lines, a turn of the program for each move, and a script on the web. `when parent.hovered`, or a theme in a rule, would do it. (site. Painted.)

**65. A component can't pass on the parts of a text.**

```mosaic
component Paragraph {
  property children: View
  Text(color: color.text_muted) { children }
}

component Main {
  Paragraph {
    "Read the "
    Span("guide", href: "/guide")
  }
}
```

```
error[text.children]: a value of the type `View` can't stand in a `Text`, which holds only strings and `Span`s
  = a `Row` or `Flow` puts views next to a text

error[text.children]: a `Span` is a part of a `Text`, and there is none around it
maybe: show it as a text of its own
9 +     Text("guide", href: "/guide")
```

A paragraph with a look of its own is the first component that everybody writes for a site. The proposal for the second error leads back to the first. A template is enough for looks, but not where the paragraph also has a mark or an anchor. `property children: Text.Part` would say it. (site. Run.)

**66. Nothing says whether there is a pointer that can hover.** A button that appears when the pointer is over a program to copy it can't be found with a finger. CSS has `@media (hover: none)`. There should be a condition beside `dark` and `reduced_motion`. (site. Run.)

**67. What a text can't do.** Each is one line of CSS. (site, design, example `calendar`. Painted or run.)

| Wanted | In CSS | Here |
| --- | --- | --- |
| A title whose lines are equally long | `text-wrap: balance` | A `max_width` that fits today's words |
| The rest of a line of code begins further in | `text-indent: -4ch` | A `Row` of two texts for each line |
| Words that stay whole | the usual one | "Swimming lesson" in 48px is "Swim", "ming", "lesso", "n", and `.ellipsis` with two lines breaks it too |
| A few words that stay on one line, such as a command in a table | `white-space: nowrap` | Spaces of U+00A0. Whoever copies the command gets them, too, and the shell takes them for a part of the name |
| A long name says where it may break | `<wbr>` | An invisible character, which somebody copies with the name, and which a test has to look for |

**68. A table of one's own can't be made well.** `Table` is for data. A table in a text shares its width by how wide each cell wants to be and how narrow it can be. A `layout` has `child.natural_width`, and "`Child` has no member `least_width`", though the engine knows it. All cells have to be children of one `layout`, so there are either shared columns or rows, and a screen reader can't say "row 3". CSS has `subgrid` and `display: contents`: a view that is there only for its role and its children. The site gets the columns of the browser by a detour of 60 lines: it guesses the longest word of each column by counting letters, and gives it to the layout as one more child, which is measured and never placed. That works for texts only. (site. Run.)

**69. `system.platform()` isn't allowed where the documentation shows it.**

```mosaic
component App {
  consume system
  if system.platform() == "web" { Text("web") }
}
```

```
error[effect.not_pure]: `system.platform` has effects, so it can't be called in pure code
  = views are made again whenever something changes; do this in a handler, `watch` or `mount`
```

This is the form in the skill (`targets.md`), and chapter 18 of the guide has `match system.platform() { … }`. `language.md` says that it "is known when compiling", so views could read it. What works is a `state` that begins with it. (tutorials. Run.)

**70. A value in an enum can't have a default.** `case heading(words: string, number: string = "")` gives "`=` doesn't belong here". Structs, functions and components have them, and `json.decode` uses those of a struct. The message could say `string?`. (site. Run.)

**71. A component around a column has to repeat `gap`, `align` and `justify`.** `Tile(pad: space.md)` reaches the outermost view, and `Tile(gap: space.sm)` is "no property `gap`". `Card` is the first example: it always has 12px between its children, a title and its line belong closer together, and so many cards have a column in a column. (site, previews, tutorials. Run.)

**72. Smaller gaps.** (design, site, tutorials. Run, the last three are read.)

- There are `border_top`, `border_bottom`, `border_start` and `border_end`, but no `border_x`, though there is `pad_x`.
- `max_width: 100%` is a mismatch, and `self.natural_width` exists only in `spec` and for a child of a `layout`. So "as wide as it is, and at most as wide as its place" can't be said for a picture.
- A list can't run in columns from top to bottom, as `columns: 9.6em` does it. A `Grid` reads sideways.
- A component is one view. A heading and its text as two tiles of a grid can't come from one component.
- In a spec, a view with `drag` and the role `.slider` isn't in `self.controls`.
- `TestClock.advance` runs each timer exactly when it is due. So what a program does after a computer has slept can't be tested.
- Two `render`s in one test share the default services. So "close it and open it again" needs a way to start afresh.

### Documentation and tools

**73. `mosaic docs` shows examples of something else with the same name.** `mosaic docs Row` ends with `Row("")`, a line of text in `kilo`. `mosaic docs Grid` has `Grid(w: 4, h: 3)`, which is a struct of a game. In a package of one's own it goes the other way: `struct Card` gets the `Card { … }` of the library from `seven_guis`, and the `App` that `mosaic new` makes gets the one of `dashboard`. An example should be taken only if its name means the same declaration. (design. Run.)

**74. What `mosaic docs` leaves out.** (tutorials, previews, site. Run.)

- `focusable`, `autofocus`, `value_now` and `increment` lead to `View`, where they stand without a word. `mosaic docs disabled` shows the one of the tests. `role`, `live` and `Align` list their cases, and none is explained. `align_self: .start` in a `Box` is the middle of the left edge, and nobody would guess it.
- `Load` has no `.value` and no `.reload()`, and `async computed` is hard to use without them.
- `min_width: px = 0px`: for a text, writing 0px isn't the same as leaving it out. Chapter 11 says so.
- `Card` takes "everything that all views take", and refuses `align` and `gap`.
- The example of `Combobox` has `value: city, on change(c) => city = c`, and `value: bind city` is the same.
- `mosaic docs font file` finds nothing, and neither do the guide and the specification say how a font gets into a package. The message `asset.font` says to put it there.

**75. `mosaic check --strict` doesn't exist.** Chapters 15 and 19 of the guide, `language.md` and `tools.md` use it. The command says that it has no such option. The guide should say that it is planned. (tutorials. Run.)

**76. What the guide doesn't say.** (tutorials. The chapters were read, the programs were run or painted.)

- Chapter 7: a page in the middle of the window needs `Scroll(height: .fill) { Box(fill: true, align: .center) { … } }`. With the `Box` alone, a low window hides the end, and nobody can scroll. A list that counts its rows from `self.height` never gets smaller again, unless it is in a `Scroll`: `commander` had this mistake. And `fill: true` doesn't make a column narrower than its longest word, so a long name pushes the button beside it out of the window. `min_width: 0px` does.
- Chapter 9: a button that turns itself off with its own press loses the focus. When the view with the focus goes away, all views around it get `blur`, so a game that pauses `on blur` pauses when its own "Play" button disappears. A handler around a field gets a key before it is typed (additions 1 changes it). `pointer_move`, `increment` and `decrement` aren't in the table of events.
- Chapter 11: `await clock.sleep(300ms)` at the start of the function behind an `async computed` is all that a search needs. The chapter shows only the longer way with `watch`.
- Chapter 14: how a test fills the storage before `render`.
- Chapter 4: `.name` of an enum. Almost every program that shows one needs it.
- Chapter 8 or 18: a terminal has a theme of its own, `terminal_theme`. Who sets `theme` wonders why nothing changes there.
- The table of arguments in `language.md` lacks `value_now`, `value_min`, `value_max` and `href`.

**77. Mistakes in the specification.** (specification. Read.)

- Chapter 5, "Other operators": `raw` is explained with the literals of chapter 10, not with the arguments of chapter 9.
- Appendix C.2 lists `color.surface`, `main.mos`, `public.folder` and `public.item` as codes, which they aren't. 13 real ones have no meaning beside them, such as `files.failed`, `storage.full` and `test.slow`. Both come from `spec/diagnostics.py`.
- Chapter 13 gives a `TextInput` always the role `.text_field`. Chapter 19 has `.search_field` for `input: .search`.
- Chapter 3 and appendix A are both called "Grammar".
- In print: `10 000` can break between its parts (chapters 2, 17 and 19), "one two " gets an opening quote at its end (chapter 12), and three rules in chapters 5, 6 and 15 have uneven spaces.

**78. The program that paints for the site.** (previews. Run.)

- `fit` measures before the steps, and doesn't count layers. A button that opens four lines gives a picture of 36px. So previews with something open have a height by hand.
- A program that loads something over `http` stops with "needs the network". A request that nobody answers should wait, because loading is what one wants to see.
- `Skeleton` is always at its faintest, 45%, since motion takes no time.

**79. `docs/guide/check.py`** wants the block `mosaic.toml` again for each program of a chapter, and can't check a package that depends on the one before. So the end of the tutorial about the stars is unchecked. (tutorials. Read.)

### More on findings of the ports

- **7** (`Paper.dark`): the cause is `extend Theme` in `std/core/style.mos`, which has no `export`. The members are there.
- **9** (argument order): `Progress(40%, label: "Bread")` gets a *certain* fix, `Progress("${40%}", label: "Bread")`, because `label` comes first. `mosaic fix` makes it worse by itself.
- **15** (`x ?? none`): met with a list from a service, `low.get(i) ?? none` for a `List<float?>`. `(low.get(i)?)?` works in a function that gives an optional. A `flatten()` would be clearer.
- **27** (tokens of two libraries): a package can't give its own token a default either. Whoever uses a component that reads `color.star` has to add it to the theme.
- **37** (`Menu` and the focus): a menu that was opened with Enter leaves the focus on its button. The down arrow does nothing, and only Tab goes into the menu.
- **39** (no list to choose from): `SplitPane` is mostly for a list and its details, and more than half of its preview is such a list by hand. The page with all icons of the site has one, too.
- **41** (`Toasts` cut): at 354px "Try again" breaks into two lines and is higher than its button, and the toast touches both edges of the window. It needs 16px at each side.
- **54** (other bases): the tutorial needs base 16 only because of 24 here.
- **65** (menus as wide as the window): `MenuButton` has no way to give its menu a width. A `Popover` with a field in it has the same mistake: 900px wide around a `NumberField`.
- **66** (`focus.to` and components): the browser finds the field inside, so programs work there and not elsewhere. An `id` that stands in another component isn't found either, and nothing says so. In `sheet`, nothing had the focus after Enter, and the next number was lost. The warning is in additions 2 (`focus.no_view`).
- **69** (`Segments` in a `Flow`): it also takes all the room there is, 650px for two short words in the bar of an app. Each word gets the same share, so "In progress" is cut to "In p…" while "Next" beside it has room to spare. On a phone, "Write", "Read" and "Both" were three dots. Four examples now give it a width.
- **70** (the end of a `ListRow`): in a `TextField` with something at its end, the typed text has 14px and "cm" behind it has 16px.

And on **apps 10** (`Router()` isn't known): what works until then is a frame with `children`, and `window Main { Frame { Router() } }`.

### What was good

- **Pictures are almost the same as in the browser.** On pages laid beside those of Chromium, nearly all lines break at the same words, and tiles begin within a pixel or two. Tables have the same columns, too, by a detour (68).
- **`draw`, and one `gap` for all joints.** Every shape of the design is a list of points and a color, and its joints keep their 2px at each size.
- **`async computed`** loads a page when the address changes, and forgets the answer of the one before. The script does that by hand.
- **Tests beside functions.** The search is the one of the script: 28 questions give the same pages in the same order, checked in 7ms.
- **The checker as a teacher.** It found a button without a label, a list without a key and a height that depends on itself, each with a fix that was right. `mosaic docs` and `mosaic icons` answered most questions at once.
- **2,212 icons in a grid with a search field** are 82 lines with their test, and painted in about a second.
