# A viewer for log files

Programs write down what they do in log files, and the one line that you need is somewhere among thousands. At the end you have a program that shows such a file as a long list, with a color for errors and warnings. You filter while you type, one key goes to the next error, and all of an entry stands beside the list, or below it when the window is narrow. It runs in a window and in a terminal.

It has about 290 lines in three files, and about 50 lines of tests. Plan one to two hours. Read the first six chapters of the guide before, above all [State](../../docs/guide/03-state.md) and [Lists](../../docs/guide/06-lists.md). [Input](../../docs/guide/09-input.md) helps too.

## Turn text into entries

Make a package:

```sh
mosaic new logs
cd logs
```

This is what our program will read, from a morning in a bakery:

```text
2026-03-14 07:15:09 ERROR Order 1042 is not saved
  The disk is full: /var/shop/orders
  at save (orders.js:88)
2026-03-14 07:15:10 INFO Order 1042 is tried again
```

These are four lines, but only two things happened. So the program thinks in *entries*: an entry has a time, a level, and a text that may go on over several lines.

Beside `src/main.mos`, make `src/log.mos`. It knows nothing about disks or screens: it gets a text and gives a list. `mosaic.toml` is there already and stays as it is.

```toml mosaic.toml
name = "logs"
version = "0.1.0"
edition = "2027"
```

```mosaic src/log.mos
//! What a log file says: its text as a list of entries.

export enum Level { case error, case warning, case info, case debug }

/// One entry of a log. It can go on over several lines.
export struct Entry {
  /// The line of the file that it begins on, from 1.
  line: int
  /// `none` when the file doesn't say.
  level: Level? = none
  time: string = ""
  /// What stands after the level, with the lines below that belong to it.
  text: string

  computed title: string = text.lines().first ?? ""
  computed is_error: bool = level == .error

  /// Whether these words are in it, in large or small letters.
  func contains(words: string) -> bool = "$time $text".lower().contains(words.lower())
}

/// The level that a word stands for, such as `ERROR`, `[ERROR]` or `ERROR:`.
func level_of(word: string) -> Level? = match word.trim_prefix("[").trim_suffix(":").trim_suffix("]") {
  case "FATAL" | "CRITICAL" | "ERROR" => .error
  case "WARNING" | "WARN" => .warning
  case "INFO" | "NOTICE" => .info
  case "DEBUG" | "TRACE" => .debug
  case _ => none
}

/// Reads `2026-03-14 06:58:12 INFO Shop opened`. Gives nothing if none of the first four words is a level.
func read_entry(text: string, line: int) -> Entry? {
  let words = text.split(" ")
  let at = words.take(4).find_index(word => level_of(word) != none) else { return none }
  let time = words.take(at).join(" ")
  return Entry(line: line, level: level_of(words[at]), time: time, text: words.drop(at + 1).join(" ").trim())
}

/// The entries of a file. A line without a level belongs to the entry above it.
export func read_log(text: string) -> List<Entry> {
  var entries: List<Entry> = []
  for (i, line) in text.lines().enumerated() {
    if line.trim() == "" { continue }
    if let entry = read_entry(line, line: i + 1) {
      entries.push(entry)
    } else if let above = entries.last, above.level != none {
      entries[entries.count - 1].text += "\n$line"
    } else {
      entries.push(Entry(line: i + 1, text: line))
    }
  }
  return entries
}

test "a line without a level belongs to the entry above it" {
  let entries = read_log("07:15:09 ERROR Not saved\n  The disk is full\n07:15:10 [INFO] Tried again")
  expect entries.map(entry => entry.line) == [1, 3]
  expect entries[0] == Entry(line: 1, level: .error, time: "07:15:09", text: "Not saved\n  The disk is full")
  expect entries[1].level == .info
}
```

- `level: Level?` is a level or nothing. Some files have no levels, and we want to show those too.
- `level_of` compares whole words in capital letters, because "error" is also a word in many harmless sentences. For the same reason `read_entry` looks only at the first four words. `|` between two patterns means "or", and `case _` is for all other words.
- `find_index` gives the position of the first word that is a level. If there is none, `else { return none }` leaves the function ([Maybe](../../docs/guide/04-values.md#maybe)).
- `read_log` goes through the lines once. `continue` leaves out an empty line and goes on with the next. A line without a level is added to the entry above, after `\n`, the sign for a new line. If that entry has no level either, the line becomes an entry of its own.
- `contains` is for the filter later.

The test at the end needs no screen, only a string. `expect` says what must be true, and `mosaic test` tries it ([Tests](../../docs/guide/14-tests.md)).

## Show them in a long list

Now somebody should see the entries. A third file, `src/viewer.mos`, says how they look:

```mosaic src/viewer.mos
//! What one sees of a log: its entries, and all of the chosen one.

import log.{Entry, Level}
import std.ui.{Badge, Heading}

/// The entries of a log.
export component Viewer {
  property name: string
  property entries: List<Entry>

  Column(width: .fill, height: .fill) {
    Row(pad: space.sm, border_bottom: color.line) {
      Heading(name, level: 1, font: font.heading, overflow: .ellipsis)
    }
    Scroll(fill: true) {
      Column(lazy: true, label: "Entries") {
        for entry in entries key entry.line { EntryRow(entry: entry) }
      }
    }
  }
}

component EntryRow {
  property entry: Entry

  Row(height: control.small, pad_x: space.md, gap: space.md, font: font.code) {
    Text(entry.time, overflow: .ellipsis)
    Box(width: 80px, align: .start) { LevelMark(level: entry.level) }
    Text(entry.title, overflow: .ellipsis, fill: true)
  }
}

/// The name of a level, colored when it asks for attention.
component LevelMark {
  property level: Level?
  match level {
    case .error => Badge("Error", tone: .danger)
    case .warning => Badge("Warning", tone: .warning)
    case _ => Text((level?.name ?? "").capitalized(), pad_x: space.sm, font: font.caption)
  }
}
```

`src/main.mos` gives the viewer something to show. Until we open real files, the same morning happens 400 times, which makes 2,000 entries. Replace what is in the file:

```mosaic src/main.mos
//! A viewer for log files.

import log.{read_log}
import viewer.{Viewer}

/// A morning in a bakery, until the program can open files.
const sample = """
  2026-03-14 06:58:12 INFO Shop opened on port 8080
  2026-03-14 07:02:41 WARN Only 3 rye breads left
  2026-03-14 07:15:09 ERROR Order 1042 is not saved
    The disk is full: /var/shop/orders
    at save (orders.js:88)
  2026-03-14 07:15:10 INFO Order 1042 is tried again
  2026-03-14 07:15:11 DEBUG Saved in 12 ms
  """

export component App {
  state entries = read_log(sample.repeated(400))
  Viewer(name: "sample.log", entries: entries)
}
```

Start it with `mosaic run`, and scroll through the list.

- `import log.{Entry, Level}` takes two things out of `src/log.mos`. They need `export` in front of them there ([Several files](../../docs/guide/17-packages.md#several-files)).
- Three quotes hold a text of several lines. The two spaces that all of them begin with don't belong to it.
- `Column(lazy: true)` in a `Scroll` only makes the rows near the visible part. So a long file needs no more views than a short one ([Long lists](../../docs/guide/06-lists.md#long-lists)).
- `key entry.line` says which entry a row belongs to. No two entries begin on the same line.
- `overflow: .ellipsis` cuts a text that is too long and ends it with "…". So each row stays one line high, and we will need that. All letters of `font.code` have the same width.
- `LevelMark` gives a color to errors and warnings only. If each level had one, none would stand out. The word is always there as well, for people who can't tell the colors apart. `level?.name` is the name of the case, such as `info`.

## Filter while typing

The filter is one string of state, and the list follows from it. In `Viewer`, below the properties:

```mos
  state query = ""
  computed shown = entries.filter(entry => entry.contains(query))
```

The row at the top gets a field, the list shows `shown`, and there is a new row at the bottom. This is everything in the outer `Column`. The editor or `mosaic fix` writes the `import` for what is new in it, here and in the next steps:

```mos
    Row(pad: space.sm, gap: space.sm, border_bottom: color.line) {
      Heading(name, level: 1, font: font.heading, overflow: .ellipsis, fill: 1fr)
      SearchField(label: "Filter", value: bind query, autofocus: true, fill: 2fr)
    }
    if entries.is_empty {
      EmptyState(title: "This file is empty", icon: .file, fill: true)
    } else if shown.is_empty {
      EmptyState(title: "No entry has “$query”", icon: .search, fill: true) {
        Button(on click => query = "") { "Show all" }
      }
    } else {
      Scroll(fill: true) {
        Column(lazy: true, label: "Entries") {
          for entry in shown key entry.line { EntryRow(entry: entry) }
        }
      }
    }
    Row(pad_x: space.md, font: font.small, color: color.text_muted, border_top: color.line) {
      Text("${shown.count} of ${entries.count} entries", live: .polite)
    }
```

- `shown` is `computed`, so no code has to remember to filter again ([What follows from it](../../docs/guide/03-state.md#what-follows-from-it)).
- `1fr` and `2fr` are shares of the room that is left: the field gets twice as much as the name.
- An empty list says why it is empty, and if the filter is the reason, a button takes it away.
- `live: .polite` has the count read aloud when it changes, for people who don't see the list ([For everybody](../../docs/guide/09-input.md#for-everybody)).

Type "disk". The errors stay, although no row has this word in it: `contains` looks at all lines of an entry, and a row shows only the first.

## Choose an entry, and show all of it

The other lines have no place in the list. So one entry is chosen, and all of it stands beside the list. The viewer remembers which one:

```mos
  /// The line of the chosen entry. Its position would change with the filter.
  state chosen = 1
  computed shown = entries.filter(entry => entry.contains(query))
  /// Where the chosen entry is in `shown`, or the next one if the filter hides it.
  computed at = shown.find_index(entry => entry.line >= chosen) ?? max(shown.count - 1, 0)
```

The third entry of all isn't the third one of a filtered list. But a line of the file always means the same entry.

The keyboard moves the choice. Here is the whole program so far, with `log.mos` and `main.mos` as they were:

```toml mosaic.toml
name = "logs"
version = "0.1.0"
edition = "2027"
```

```mosaic src/log.mos
//! What a log file says: its text as a list of entries.

export enum Level { case error, case warning, case info, case debug }

/// One entry of a log. It can go on over several lines.
export struct Entry {
  /// The line of the file that it begins on, from 1.
  line: int
  /// `none` when the file doesn't say.
  level: Level? = none
  time: string = ""
  /// What stands after the level, with the lines below that belong to it.
  text: string

  computed title: string = text.lines().first ?? ""
  computed is_error: bool = level == .error

  /// Whether these words are in it, in large or small letters.
  func contains(words: string) -> bool = "$time $text".lower().contains(words.lower())
}

/// The level that a word stands for, such as `ERROR`, `[ERROR]` or `ERROR:`.
func level_of(word: string) -> Level? = match word.trim_prefix("[").trim_suffix(":").trim_suffix("]") {
  case "FATAL" | "CRITICAL" | "ERROR" => .error
  case "WARNING" | "WARN" => .warning
  case "INFO" | "NOTICE" => .info
  case "DEBUG" | "TRACE" => .debug
  case _ => none
}

/// Reads `2026-03-14 06:58:12 INFO Shop opened`. Gives nothing if none of the first four words is a level.
func read_entry(text: string, line: int) -> Entry? {
  let words = text.split(" ")
  let at = words.take(4).find_index(word => level_of(word) != none) else { return none }
  let time = words.take(at).join(" ")
  return Entry(line: line, level: level_of(words[at]), time: time, text: words.drop(at + 1).join(" ").trim())
}

/// The entries of a file. A line without a level belongs to the entry above it.
export func read_log(text: string) -> List<Entry> {
  var entries: List<Entry> = []
  for (i, line) in text.lines().enumerated() {
    if line.trim() == "" { continue }
    if let entry = read_entry(line, line: i + 1) {
      entries.push(entry)
    } else if let above = entries.last, above.level != none {
      entries[entries.count - 1].text += "\n$line"
    } else {
      entries.push(Entry(line: i + 1, text: line))
    }
  }
  return entries
}

test "a line without a level belongs to the entry above it" {
  let entries = read_log("07:15:09 ERROR Not saved\n  The disk is full\n07:15:10 [INFO] Tried again")
  expect entries.map(entry => entry.line) == [1, 3]
  expect entries[0] == Entry(line: 1, level: .error, time: "07:15:09", text: "Not saved\n  The disk is full")
  expect entries[1].level == .info
}
```

```mosaic src/viewer.mos
//! What one sees of a log: its entries, and all of the chosen one.

import log.{Entry, Level}
import std.input.{Key}
import std.ui.{Badge, Button, EmptyState, Heading, SearchField}

/// The entries of a log, with a filter, and keys to move among them.
export component Viewer {
  property name: string
  property entries: List<Entry>
  consume focus
  state query = ""
  /// The line of the chosen entry. Its position would change with the filter.
  state chosen = 1
  computed shown = entries.filter(entry => entry.contains(query))
  /// Where the chosen entry is in `shown`, or the next one if the filter hides it.
  computed at = shown.find_index(entry => entry.line >= chosen) ?? max(shown.count - 1, 0)
  computed is_wide = self.width >= 800px

  /// Chooses the entry at a position. The keyboard goes back to the filter, also after a click.
  func go(to: int) {
    if let entry = shown.get(to.clamp(0, max(shown.count - 1, 0))) { chosen = entry.line }
    focus.to("filter")
  }

  /// Filters by these words. Without any, all entries are back, and the one that was found stays chosen.
  func search(words: string) {
    if words == "" { go(at) }
    query = words
  }

  func pressed(k: Key) -> bool {
    match k.named {
      case up => go(at - 1)
      case down => go(at + 1)
      case page_up => go(at - 10)
      case page_down => go(at + 10)
      case home => go(0)
      case end => go(shown.count - 1)
      case escape if query != "" => search("")
      case _ => return false
    }
    return true
  }

  Column(width: .fill, height: .fill, on key(k) => pressed(k)) {
    Row(pad: space.sm, gap: space.sm, border_bottom: color.line) {
      Heading(name, level: 1, font: font.heading, overflow: .ellipsis, fill: 1fr)
      SearchField(
        id: "filter",
        label: "Filter",
        value: query,
        autofocus: true,
        fill: 2fr,
        on change(words) => search(words),
      )
    }
    if let entry = shown.get(at) {
      Row(fill: true, align: .stretch) {
        Scroll(fill: true) {
          Column(lazy: true, role: .list_box, label: "Entries", focus_group: .vertical) {
            for (i, entry) in shown.enumerated() key entry.line {
              EntryRow(entry: entry, chosen: i == at, on click => go(i))
            }
          }
        }
        if is_wide {
          Details(entry: entry, width: 320px, border_start: color.line)
        }
      }
      if !is_wide {
        Details(entry: entry, height: 160px, border_top: color.line)
      }
    } else if entries.is_empty {
      EmptyState(title: "This file is empty", icon: .file, fill: true)
    } else {
      EmptyState(title: "No entry has “$query”", icon: .search, fill: true) {
        Button(on click => search("")) { "Show all" }
      }
    }
    Flow(
      pad_x: space.md,
      pad_y: space.xs,
      gap: space.md,
      justify: .between,
      font: font.small,
      color: color.text_muted,
      border_top: color.line,
    ) {
      Text("${shown.count} of ${entries.count} entries", live: .polite)
      Text("↑↓ choose   Esc show all")
    }
  }
}

component EntryRow {
  property entry: Entry
  property chosen: bool

  Row(
    height: control.small,
    pad_x: space.md,
    gap: space.md,
    font: font.code,
    role: .option,
    selected: chosen,
    when selected { set background = color.accent_soft; set color = color.on_accent_soft },
  ) {
    Text(entry.time, overflow: .ellipsis)
    Box(width: 80px, align: .start) { LevelMark(level: entry.level) }
    Text(entry.title, overflow: .ellipsis, fill: true)
  }
}

/// The name of a level, colored when it asks for attention.
component LevelMark {
  property level: Level?
  match level {
    case .error => Badge("Error", tone: .danger)
    case .warning => Badge("Warning", tone: .warning)
    case _ => Text((level?.name ?? "").capitalized(), pad_x: space.sm, font: font.caption)
  }
}

/// Everything that one entry says.
component Details {
  property entry: Entry
  Scroll(role: .region, label: "Details", background: color.surface_sunken) {
    Column(pad: space.lg, gap: space.sm, live: .polite) {
      Flow(gap: space.sm, font: font.small, color: color.text_muted) {
        Text("Line ${entry.line}")
        LevelMark(level: entry.level)
        Text(entry.time)
      }
      Text(entry.text, font: font.code, selectable: true)
    }
  }
}
```

```mosaic src/main.mos
//! A viewer for log files.

import log.{read_log}
import viewer.{Viewer}

/// A morning in a bakery, until the program can open files.
const sample = """
  2026-03-14 06:58:12 INFO Shop opened on port 8080
  2026-03-14 07:02:41 WARN Only 3 rye breads left
  2026-03-14 07:15:09 ERROR Order 1042 is not saved
    The disk is full: /var/shop/orders
    at save (orders.js:88)
  2026-03-14 07:15:10 INFO Order 1042 is tried again
  2026-03-14 07:15:11 DEBUG Saved in 12 ms
  """

export component App {
  state entries = read_log(sample.repeated(400))
  Viewer(name: "sample.log", entries: entries)
}
```

The keys first:

- The field for the filter has the focus from the start. `on key` is on the outermost `Column`, and a key comes by there before it is typed. So the arrow keys move the choice while you go on typing.
- `k.named` is the key. `pressed` gives `true` for the keys that it has used, and `false` for all others, which then reach the field ([Keyboard](../../docs/guide/09-input.md#keyboard)).
- `go` accepts any number and stays within the list. Home and End now go to the first and the last entry, and don't move the cursor in the field.
- A click on a row would take the focus away from the filter. `focus.to("filter")` brings it back to the view with this `id`. `focus` is a service, something from outside, and `consume` says that we use it.
- `search` takes the place of `bind`. Find something, then take the filter away: with Escape, with the cross in the field, or letter by letter. The entry is still chosen, now with everything around it.

Then the layout:

- `is_wide` asks for the width of the viewer. With 800 pixels or more, `Details` is in the row beside the list, otherwise below it ([Another screen, another layout](../../docs/guide/07-layout.md#another-screen-another-layout)).
- The list is written only once, outside of both `if`s. So it stays the same view, and keeps its place, when the window becomes narrower.
- `selected: chosen` tells also those who don't see the screen which row it is, and `when selected` gives it a color ([Under the pointer](../../docs/guide/08-look.md#under-the-pointer)).
- `focus_group: .vertical` makes all rows together one stop for Tab.

Make the window narrow and wide again, and watch the details move.

## Jump to the next error

In `Viewer`, count the errors that the filter leaves, and look for the next one:

```mos
  computed errors = shown.count_where(entry => entry.is_error)
```

```mos
  /// Goes to the next error below, and from the last one to the first.
  func next_error() {
    let others = shown.drop(at + 1).concat(shown.take(at))
    if let error = others.find(entry => entry.is_error) { chosen = error.line }
  }
```

`others` is the list as one sees it from the chosen entry: first all below, then all above. The first error in it is the next one.

A key and a button call it. The key goes into `pressed`, the button beside the filter:

```mos
      case f8 => next_error()
```

```mos
      Button(icon: .arrow_down, disabled: errors == 0, on click => next_error()) { "Next error" }
```

Why F8, and not a letter such as N? `pressed` gets each key before the field does. With N, nobody could look for "never" anymore.

The two texts at the bottom name the errors and the key:

```mos
      Text("${shown.count} of ${entries.count} entries, $errors with errors", live: .polite)
      Text("↑↓ choose   F8 next error   Esc show all")
```

Press F8 a few times. The details change, but soon the chosen row is somewhere below the edge.

## Keep the chosen entry in sight

A `Scroll` can't be told where to go yet, and the row of a far entry doesn't even exist. So we decide ourselves which rows there are. We can, because all of them have the same height. Put this below `Viewer`:

```mos
/// As many entries as there is room for. It follows the chosen one.
component EntryList {
  property entries: List<Entry>
  /// The position of the chosen one.
  property at: int
  event choose(at: int)
  /// How far the list is scrolled.
  state offset = 0px
  computed rows = max((self.height / control.small).floor(), 1)
  computed top = (offset / control.small).floor()

  func scroll(to: px) {
    offset = to.clamp(0px, control.small * max(entries.count - rows, 0))
  }

  /// Stays where it is while the chosen one is in sight, or else puts it in the middle.
  func follow() {
    scroll(if at in top..<top + rows { offset } else { control.small * (at - rows / 2) })
  }

  mount { follow() }
  watch (at, entries.count, rows) { follow() }

  // Nothing scrolls by itself here. But only a `Scroll` can become lower than what is in it.
  Scroll(height: .fill, on wheel(w) => scroll(offset + w.delta.y)) {
    Column(role: .list_box, label: "Entries", focus_group: .vertical) {
      for (i, entry) in entries.slice(top, top + rows).enumerated() key entry.line {
        EntryRow(entry: entry, chosen: top + i == at, on click => choose(top + i))
      }
    }
  }
}
```

In `Viewer`, one line takes the place of the `Scroll` with everything in it:

```mos
        EntryList(entries: shown, at: at, fill: true, on choose(to) => go(to))
```

- `rows` is how many rows fit, and `top` is the first of them. `slice` takes this part of the list, and only this part gets views.
- `on wheel` tells how far somebody has turned the wheel, and `clamp` stops at both ends of the list.
- `follow` leaves the list alone while the chosen entry is in sight, because a list that moves with each key is hard to read. If it has to move, the chosen entry comes to the middle, so you see what happened before and after it.
- `watch` calls `follow` when one of the three values has changed, also when the window gets another height. `mount` does it once at the beginning, for a list that comes back after a filter found nothing.
- Usually a `computed` is better than a `watch` that sets state. Here it can't be one, because where the list goes depends on where it was.

This has a price: the list has no scroll bar anymore, and a finger can't move it.

## Open a file

The viewer is ready for real files. It needs a way back, an event and a button at the end of the first row:

```mos
  event close()
```

```mos
      IconButton(icon: .folder_open, label: "Open another file", on click => close())
```

A button with only an icon needs a `label`, or the program isn't built.

In `main.mos`, the sample goes away. There is a log or nothing, and so the program shows one of two screens. The first import becomes `import log.{Entry, read_log}`, and below the imports comes this:

```mos
struct Log { name: string, entries: List<Entry> }

export component App {
  state log: Log? = none

  if let open = log {
    Viewer(name: open.name, entries: open.entries, on close => log = none)
  } else {
    Start(on open(name, text) => log = Log(name, entries: read_log(text)))
  }
}

/// Asks for a file, and reads it.
component Start {
  event open(name: string, text: string)
  consume files
  state path = ""
  state problem = ""

  async func read() {
    match await files.read(path.trim()) {
      case ok(text) => open(path.trim(), text)
      case error(e) =>
        problem = if e is .not_found { "There is no such file" } else { "This file can't be read" }
    }
  }

  async func choose() {
    let file = (await files.choose()).first else { return }
    match await files.read(file.path) {
      case ok(text) => open(file.name, text)
      case error(_) => problem = "${file.name} can't be read as a text"
    }
  }

  Box(width: .fill, height: .fill, pad: space.xl, align: .center) {
    Column(width: 100%, max_width: 440px, gap: space.lg) {
      Heading("Open a log", level: 1)
      TextField(label: "Path", value: bind path, error: problem, autofocus: true, on submit => read())
      Row(gap: space.sm, justify: .end) {
        Button(on click => choose()) { "Choose a file" }
        Button(use Primary, disabled: path.trim() == "", on click => read()) { "Open" }
      }
    }
  }
}
```

- `files` is a service like `focus` ([Services that come with Mosaic](../../docs/guide/10-shared-state.md#services-that-come-with-mosaic)).
- Reading takes time and can go wrong. So there is an `await`, and a `match` with both cases ([Ask a server](../../docs/guide/11-async.md#ask-a-server)). What went wrong stands below the field, and the path is still in it.
- `files.choose` opens the dialog of the system. It gives a list of `File`s with a `name` and a `path`, and nothing is read yet. People may also choose a picture. `files.read` gives an error then, because that isn't a text.

Now try it with a log of your own. Write its whole path, without `~` for your home folder. On a Mac there is `/var/log/install.log`, and on many Linux systems `/var/log/dpkg.log`. Their lines usually have no levels, so each is an entry of its own. To see an error, save the four lines from the beginning in a file.

## Be at home in a window and in a terminal

Start the same program twice:

```sh
mosaic run
mosaic run --target terminal
```

Most of what is needed is there already:

- **Sizes.** In a terminal, eight pixels are one column and sixteen are one line. Our rows have the height `control.small`. A terminal has a theme of its own, `TerminalTheme`, and there this token is one line. `EntryList` divides by the same token, so it counts correctly in both.
- **Width.** A terminal with 80 columns is 640 pixels wide. That is less than 800, so the details are below the list. Nobody had to ask whether this is a terminal.
- **Keys.** The row at the bottom names them, and Tab reaches the buttons. Nothing needs a mouse.

One thing is different: a terminal has no dialog for choosing a file, so the button for it would do nothing there. In `Start`, ask for the system, and show the button only where it works:

```mos
  consume files, system
  /// Only in a window, the system can show its files.
  state can_choose = system.platform() != "terminal"
```

```mos
        if can_choose {
          Button(on click => choose()) { "Choose a file" }
        }
```

The first value of a `state` may ask the system. The views themselves may not.

Above `Log`, describe the program as a whole:

```mos
theme Console {
  look { hue = 220.0, accent_hue = 200.0, roundness = 0.6, density = 0.85 }
}

app Logs {
  id = "com.example.logs"
  title = "Logs"
  theme = Console
  targets { terminal, macos, windows, linux }
  window Main(title: "Logs", width: 1000px, height: 680px, min_width: 480px) { App() }
}
```

`density = 0.85` leaves less room around things, so more entries fit. All our colors are tokens such as `color.text_muted`. So the new hues are everywhere in the window at once, and dark mode needs nothing from us ([Your own theme](../../docs/guide/08-look.md#your-own-theme)). The terminal keeps `TerminalTheme`, unless you give it another one with `terminal_theme`. `targets` doesn't have `web`, because a web page can't read the files of a computer by their path.

## Test it with files of its own

In a test, `files` is empty, so nothing depends on what is on your disk. To open something, a test brings files of its own. This is the finished program:

```toml mosaic.toml
name = "logs"
version = "0.1.0"
edition = "2027"
```

```mosaic src/log.mos
//! What a log file says: its text as a list of entries.

export enum Level { case error, case warning, case info, case debug }

/// One entry of a log. It can go on over several lines.
export struct Entry {
  /// The line of the file that it begins on, from 1.
  line: int
  /// `none` when the file doesn't say.
  level: Level? = none
  time: string = ""
  /// What stands after the level, with the lines below that belong to it.
  text: string

  computed title: string = text.lines().first ?? ""
  computed is_error: bool = level == .error

  /// Whether these words are in it, in large or small letters.
  func contains(words: string) -> bool = "$time $text".lower().contains(words.lower())
}

/// The level that a word stands for, such as `ERROR`, `[ERROR]` or `ERROR:`.
func level_of(word: string) -> Level? = match word.trim_prefix("[").trim_suffix(":").trim_suffix("]") {
  case "FATAL" | "CRITICAL" | "ERROR" => .error
  case "WARNING" | "WARN" => .warning
  case "INFO" | "NOTICE" => .info
  case "DEBUG" | "TRACE" => .debug
  case _ => none
}

/// Reads `2026-03-14 06:58:12 INFO Shop opened`. Gives nothing if none of the first four words is a level.
func read_entry(text: string, line: int) -> Entry? {
  let words = text.split(" ")
  let at = words.take(4).find_index(word => level_of(word) != none) else { return none }
  let time = words.take(at).join(" ")
  return Entry(line: line, level: level_of(words[at]), time: time, text: words.drop(at + 1).join(" ").trim())
}

/// The entries of a file. A line without a level belongs to the entry above it.
export func read_log(text: string) -> List<Entry> {
  var entries: List<Entry> = []
  for (i, line) in text.lines().enumerated() {
    if line.trim() == "" { continue }
    if let entry = read_entry(line, line: i + 1) {
      entries.push(entry)
    } else if let above = entries.last, above.level != none {
      entries[entries.count - 1].text += "\n$line"
    } else {
      entries.push(Entry(line: i + 1, text: line))
    }
  }
  return entries
}

test "a line without a level belongs to the entry above it" {
  let entries = read_log("07:15:09 ERROR Not saved\n  The disk is full\n07:15:10 [INFO] Tried again")
  expect entries.map(entry => entry.line) == [1, 3]
  expect entries[0] == Entry(line: 1, level: .error, time: "07:15:09", text: "Not saved\n  The disk is full")
  expect entries[1].level == .info
}
```

```mosaic src/viewer.mos
//! What one sees of a log: its entries, and all of the chosen one.

import log.{Entry, Level, read_log}
import std.input.{Key}
import std.ui.{Badge, Button, EmptyState, Heading, IconButton, SearchField}

/// The entries of a log, with a filter, and keys to move among them.
export component Viewer {
  property name: string
  property entries: List<Entry>
  event close()
  consume focus
  state query = ""
  /// The line of the chosen entry. Its position would change with the filter.
  state chosen = 1
  computed shown = entries.filter(entry => entry.contains(query))
  computed errors = shown.count_where(entry => entry.is_error)
  /// Where the chosen entry is in `shown`, or the next one if the filter hides it.
  computed at = shown.find_index(entry => entry.line >= chosen) ?? max(shown.count - 1, 0)
  computed is_wide = self.width >= 800px

  /// Chooses the entry at a position. The keyboard goes back to the filter, also after a click.
  func go(to: int) {
    if let entry = shown.get(to.clamp(0, max(shown.count - 1, 0))) { chosen = entry.line }
    focus.to("filter")
  }

  /// Goes to the next error below, and from the last one to the first.
  func next_error() {
    let others = shown.drop(at + 1).concat(shown.take(at))
    if let error = others.find(entry => entry.is_error) { chosen = error.line }
  }

  /// Filters by these words. Without any, all entries are back, and the one that was found stays chosen.
  func search(words: string) {
    if words == "" { go(at) }
    query = words
  }

  func pressed(k: Key) -> bool {
    match k.named {
      case up => go(at - 1)
      case down => go(at + 1)
      case page_up => go(at - 10)
      case page_down => go(at + 10)
      case home => go(0)
      case end => go(shown.count - 1)
      case f8 => next_error()
      case escape if query != "" => search("")
      case _ => return false
    }
    return true
  }

  Column(width: .fill, height: .fill, on key(k) => pressed(k)) {
    Row(pad: space.sm, gap: space.sm, border_bottom: color.line) {
      Heading(name, level: 1, font: font.heading, overflow: .ellipsis, fill: 1fr)
      SearchField(
        id: "filter",
        label: "Filter",
        value: query,
        autofocus: true,
        fill: 2fr,
        on change(words) => search(words),
      )
      Button(icon: .arrow_down, disabled: errors == 0, on click => next_error()) { "Next error" }
      IconButton(icon: .folder_open, label: "Open another file", on click => close())
    }
    if let entry = shown.get(at) {
      Row(fill: true, align: .stretch) {
        EntryList(entries: shown, at: at, fill: true, on choose(to) => go(to))
        if is_wide {
          Details(entry: entry, width: 320px, border_start: color.line)
        }
      }
      if !is_wide {
        Details(entry: entry, height: 160px, border_top: color.line)
      }
    } else if entries.is_empty {
      EmptyState(title: "This file is empty", icon: .file, fill: true)
    } else {
      EmptyState(title: "No entry has “$query”", icon: .search, fill: true) {
        Button(on click => search("")) { "Show all" }
      }
    }
    Flow(
      pad_x: space.md,
      pad_y: space.xs,
      gap: space.md,
      justify: .between,
      font: font.small,
      color: color.text_muted,
      border_top: color.line,
    ) {
      Text("${shown.count} of ${entries.count} entries, $errors with errors", live: .polite)
      Text("↑↓ choose   F8 next error   Esc show all")
    }
  }
}

/// As many entries as there is room for. It follows the chosen one.
component EntryList {
  property entries: List<Entry>
  /// The position of the chosen one.
  property at: int
  event choose(at: int)
  /// How far the list is scrolled.
  state offset = 0px
  computed rows = max((self.height / control.small).floor(), 1)
  computed top = (offset / control.small).floor()

  func scroll(to: px) {
    offset = to.clamp(0px, control.small * max(entries.count - rows, 0))
  }

  /// Stays where it is while the chosen one is in sight, or else puts it in the middle.
  func follow() {
    scroll(if at in top..<top + rows { offset } else { control.small * (at - rows / 2) })
  }

  mount { follow() }
  watch (at, entries.count, rows) { follow() }

  // Nothing scrolls by itself here. But only a `Scroll` can become lower than what is in it.
  Scroll(height: .fill, on wheel(w) => scroll(offset + w.delta.y)) {
    Column(role: .list_box, label: "Entries", focus_group: .vertical) {
      for (i, entry) in entries.slice(top, top + rows).enumerated() key entry.line {
        EntryRow(entry: entry, chosen: top + i == at, on click => choose(top + i))
      }
    }
  }
}

component EntryRow {
  property entry: Entry
  property chosen: bool

  Row(
    height: control.small,
    pad_x: space.md,
    gap: space.md,
    font: font.code,
    role: .option,
    selected: chosen,
    when selected { set background = color.accent_soft; set color = color.on_accent_soft },
  ) {
    Text(entry.time, overflow: .ellipsis)
    Box(width: 80px, align: .start) { LevelMark(level: entry.level) }
    Text(entry.title, overflow: .ellipsis, fill: true)
  }
}

/// The name of a level, colored when it asks for attention.
component LevelMark {
  property level: Level?
  match level {
    case .error => Badge("Error", tone: .danger)
    case .warning => Badge("Warning", tone: .warning)
    case _ => Text((level?.name ?? "").capitalized(), pad_x: space.sm, font: font.caption)
  }
}

/// Everything that one entry says.
component Details {
  property entry: Entry
  Scroll(role: .region, label: "Details", background: color.surface_sunken) {
    Column(pad: space.lg, gap: space.sm, live: .polite) {
      Flow(gap: space.sm, font: font.small, color: color.text_muted) {
        Text("Line ${entry.line}")
        LevelMark(level: entry.level)
        Text(entry.time)
      }
      Text(entry.text, font: font.code, selectable: true)
    }
  }
}

const morning = """
  06:58:12 INFO Shop opened
  07:15:09 ERROR Order 1042 is not saved
    The disk is full: /var/shop/orders
  07:15:10 INFO Order 1042 is tried again
  """

test "goes to the error, and shows all of it" {
  let view = render Viewer(name: "shop.log", entries: read_log(morning))
  view.press(.f8)
  expect view.find(.region, "Details").text.contains("The disk is full")
}

test "stays with what was found when the filter is cleared" {
  let view = render Viewer(name: "shop.log", entries: read_log(morning))
  view.type("again")
  expect view.find_all(.option).count == 1
  view.press(.escape)
  expect view.find_all(.option).count == 3
  expect view.find(.region, "Details").text.contains("Line 4")
}

test "makes only the rows that can be seen, and the chosen one is among them" {
  let entries = (1..10_000).map(n => Entry(line: n, text: "Message $n"))
  let view = render Viewer(name: "long.log", entries: entries) at (1000px, 600px)
  view.press(.end)
  let rows = view.find_all(.option)
  expect rows.count < 40
  expect rows.any(row => row.selected && row.text.contains("Message 10000"))
}
```

```mosaic src/main.mos
//! A viewer for log files.

import log.{Entry, read_log}
import std.test.{TestFiles}
import std.ui.{Base, Button, Heading, TextField}
import viewer.{Viewer}

theme Console: Base {
  look { hue = 220.0, accent_hue = 200.0, roundness = 0.6, density = 0.85 }
}

app Logs {
  id = "com.example.logs"
  title = "Logs"
  theme = Console
  targets { terminal, macos, windows, linux }
  window Main(title: "Logs", width: 1000px, height: 680px, min_width: 480px) { App() }
}

struct Log { name: string, entries: List<Entry> }

export component App {
  state log: Log? = none

  if let open = log {
    Viewer(name: open.name, entries: open.entries, on close => log = none)
  } else {
    Start(on open(name, text) => log = Log(name, entries: read_log(text)))
  }
}

/// Asks for a file, and reads it.
component Start {
  event open(name: string, text: string)
  consume files, system
  /// Only in a window, the system can show its files.
  state can_choose = system.platform() != "terminal"
  state path = ""
  state problem = ""

  async func read() {
    match await files.read(path.trim()) {
      case ok(text) => open(path.trim(), text)
      case error(e) =>
        problem = if e is .not_found { "There is no such file" } else { "This file can't be read" }
    }
  }

  async func choose() {
    let file = (await files.choose()).first else { return }
    match await files.read(file.path) {
      case ok(text) => open(file.name, text)
      case error(_) => problem = "${file.name} can't be read as a text"
    }
  }

  Box(width: .fill, height: .fill, pad: space.xl, align: .center) {
    Column(width: 100%, max_width: 440px, gap: space.lg) {
      Heading("Open a log", level: 1)
      TextField(label: "Path", value: bind path, error: problem, autofocus: true, on submit => read())
      Row(gap: space.sm, justify: .end) {
        if can_choose {
          Button(on click => choose()) { "Choose a file" }
        }
        Button(use Primary, disabled: path.trim() == "", on click => read()) { "Open" }
      }
    }
  }
}

test "opens a file" {
  let files = TestFiles(["/shop.log": "06:58:12 INFO Shop opened".to_bytes()])
  let view = render App() with { files }
  view.find(.text_field, "Path").type("/shop.log")
  view.press(.enter)
  expect view.text.contains("Shop opened")
}

test "says when there is no such file" {
  let view = render App()
  view.find(.text_field, "Path").type("/shop.log")
  view.press(.enter)
  expect view.text.contains("There is no such file")
}
```

- `TestFiles` can do what the real `files` can, with files from a map. `with { files }` puts it in the place of the real one for this test ([Without a network](../../docs/guide/14-tests.md#without-a-network)).
- The tests of the viewer need no files, because `Viewer` never asks for any. They need `read_log`, which is new in the import. They press keys and look for what people see.
- The last one of them opens 10,000 entries, goes to the end, and counts the rows. If `EntryList` ever makes all of them, or loses the chosen one, this test says so.

## Go on

1. **Back to the error before,** with Shift+F8. `k.modifiers.shift` tells whether Shift is held, and `reversed()` turns a list around. Which entry has to come first in `others` now, and which last? In `pressed`, the new case has a condition, like the one for Escape, and stands above `case f8`.
2. **Open what was open last time.** Keep the path in `storage` after a file was read, and put it into the field at the start, as in [Keep it for the next time](../../docs/guide/10-shared-state.md#keep-it-for-the-next-time).
3. **Follow a file that grows.** Read it again every second with `clock.sleep`, as in [Wait a moment](../../docs/guide/11-async.md#wait-a-moment). If the last entry was chosen, choose the new last one. If not, somebody is reading, and nothing should move.
