# Typing

Typing into views of one's own, and shortcuts of the window. It answers [additions](additions.md) 17, "To be designed" 1 and 3, and there under "What is still missing" the numbers 9, 15 and 18, and of 22 `History<T>` and pasting files. The reports that asked for it are [`ports.md`](../work/local/ports.md) (21, 38), [`ports-2.md`](../work/local/ports-2.md), [`ports-3.md`](../work/local/ports-3.md) and the programs `kilo`, `sqlime`, `sheet`, `seven_guis`, `drawing_board` and `piano_roll`.

**Everything here is designed, and only steps 1, 2a, 2b, 3 and 6 are built.** Until a step is built, [`language.md`](language.md) and the specification say what holds. Whoever builds one changes both in the same commit.

"Checked" means: the code ran in today's `mosaic check`, with stand-ins for `Key` and `graphemes`, which it doesn't have for constants. "Tried" means: a page that does it by hand ran in Chromium without a window, with composing played through its debugging protocol. Safari, Firefox, a real phone, a real input method and a real screen reader weren't there.

| | What | [Step](#16-in-which-order-it-is-built) |
| --- | --- | --- |
| [2](#2-text-for-a-view) | `on text(more)`: typed, pasted or finished text for any view. `caret`, `input: .code` and `.keys` | 3, 4 |
| [3](#3-a-caret-in-texts) | `selection: bind s` and `on text(more, over)`: a caret and a selection in the `Text`s of a view, so an editor is a loop over texts | 7, 8 |
| [4](#4-copying-and-pasting) | `copy: value`, `on cut`, `on paste(more)`, `on paste(items: List<DropItem>)` | 5, 9 |
| [5](#5-the-selection-of-a-textinput) | `selection: bind s` for `TextInput` and the fields of the library, `Layer(anchor: .caret)` | 6 |
| [6](#6-commands-and-shortcuts) | `Shortcut` and `Command`, written once. `command: save` on a button, `commands: [save]` on a view | 2 |
| [7](#7-undo-that-belongs-to-the-program) | `TextRange`, `EditedText`, `History<T>` | 1 |

The new words are few: the events `text`, `paste` and `cut`, the arguments `selection`, `copy`, `caret`, `command`, `commands`, and `from` of a `Text`.

The smallest editor, with input methods, words, lines, double clicks, the handles of phones, cut and paste, and a screen reader that can read it:

```mosaic
import std.input.{EditedText}

component Note {
  state note = EditedText("Hello")
  Text(
    note.text,
    label: "Note",
    selection: bind note.selection,
    on text(more, over) => note.write(more, over),
  )
}
```

## 1 Five programs

These are written first. The rules come from them.

### A code editor

Colors, line numbers, undo, and proposals at the caret, also without a mouse.

```mosaic
import std.input.{Command, EditedText, History, Shortcut, TextRange}
import std.ui.{Base}

component CodeEditor {
  property name: string
  state history = History(EditedText())
  /// Which proposal Enter takes.
  state at = 0
  /// Escape was pressed: no proposals, and Tab leaves the editor. Until something is written.
  state is_quiet = false

  computed lines = lines_of(history.value.text)
  computed proposals = if is_quiet { [] } else { proposals_for(history.value) }
  computed undo = Command("Undo", keys: Shortcut("z"), disabled: !history.can_undo, run: () => history.undo())
  computed redo = Command(
    "Redo",
    keys: Shortcut("z", shift: true),
    more_keys: [Shortcut("y")],
    disabled: !history.can_redo,
    run: () => history.redo(),
  )

  func write(more: string, over: TextRange) {
    history.step(more, over)
    history.value.write(more, over)
    at = 0
    is_quiet = false
  }

  Scroll(axis: .both, width: .fill, height: .fill, font: font.code) {
    Column(
      lazy: true,
      label: name,
      input: .code,
      autofocus: true,
      commands: [undo, redo],
      selection: bind history.value.selection,
      copy: history.value.selected,
      on text(more, over) => write(more, over),
      on key(k) if k.is(.up) && !proposals.is_empty => at = max(at - 1, 0),
      on key(k) if k.is(.down) && !proposals.is_empty => at = min(at + 1, proposals.count - 1),
      on key(k) if k.is(.enter), let one = proposals.get(at) => write(one.word, over: one.over),
      on key(k) if k.is(.escape) && !is_quiet => is_quiet = true,
      on key(k) if k.is(.tab) && !k.modifiers.shift && !is_quiet => write("  ", over: history.value.selection),
    ) {
      for line in lines key line.number {
        Row {
          Text("${line.number}", width: 48px, color: color.text_muted, hidden: true)
          Text(selectable: true, from: line.start) {
            for part in line.parts { Span(part.text, color: tint(part.kind)) }
          }
        }
      }
      if !proposals.is_empty {
        Layer(anchor: .caret) {
          Column(role: .list_box, label: "Proposals", background: color.surface_raised) {
            for (i, one) in proposals.enumerated() {
              Row(role: .option, selected: i == at, on click => write(one.word, over: one.over)) { Text(one.word) }
            }
          }
        }
      }
    }
  }
}
```

- Nothing here says what Backspace does, or Option with Left, or a double click. `on text` gets a text and the characters that it is written over. Deleting a word is an empty text over that word.
- `lazy` makes only the lines that are near. So each `Text` says with which character of the whole text it begins: `from: line.start`.
- For files of many megabytes, keep a list of lines and write into those that `over` touches. The view stays as it is.
- The line numbers aren't `selectable`, so the caret never goes there and they aren't copied.
- Whoever uses Tab for spaces needs a way out for people without a mouse. Here it is Escape, and Shift+Tab always works.
- A click on a proposal leaves the focus in the editor ([5](#5-the-selection-of-a-textinput)). A screen reader says which one is `selected`, as it does for `Combobox`.

`sqlime` needs about 380 lines of code for this today, without the tests, and an input method doesn't work in it.

### A rich text editor

One string, and marks that say from where to where something is bold. `Story` is ordinary code, and stands [below](#7-undo-that-belongs-to-the-program).

```mosaic
import std.input.{Command, History, Shortcut, TextRange}
import std.ui.{Base}

component StoryEditor {
  state story = History(Story())
  computed body = story.value.body
  computed bold = Command(
    "Bold",
    icon: .letter_b,
    keys: Shortcut("b"),
    disabled: body.selection.is_empty,
    run: () => mark(.bold),
  )
  computed undo =
    Command("Undo", icon: .undo, keys: Shortcut("z"), disabled: !story.can_undo, run: () => story.undo())

  func mark(look: Look) {
    story.step()
    story.value.toggle(look)
  }

  func write(more: string, over: TextRange) {
    story.step(more, over)
    story.value.write(more, over)
  }

  Column(gap: space.md) {
    Row(role: .toolbar, label: "Format") {
      IconButton(command: bold)
      IconButton(command: undo)
    }
    Column(
      label: "Story",
      gap: space.md,
      selection: bind story.value.body.selection,
      on text(more, over) => write(more, over),
    ) {
      for p in story.value.paragraphs {
        Text(selectable: true) {
          for run in p.runs {
            Span(run.text, font: if run.looks.contains(.bold) { font.body.bold } else { font.body })
          }
        }
      }
    }
  }
}
```

- The paragraphs aren't `lazy`, so they need no `from`: the first begins at 0, and each other one behind the one before and a line break.
- `IconButton(command: bold)` has the icon, the name, the keys in its tooltip, and hears ⌘B or Ctrl+B in the whole window. A press on it leaves the focus in the text, so one can go on typing.

### A terminal emulator

There is no text to have a caret in, only cells. So the program draws, says where the cursor is, and gets what is typed.

```mosaic
import std.ui.{Base}

component Terminal {
  consume shell

  Box(
    label: "Terminal",
    value_text: shell.screen.line_at_cursor,
    width: .fill,
    height: .fill,
    font: font.code,
    align: .top_start,
    autofocus: true,
    input: .code,
    copy: shell.screen.selected,
    on key(k) if let bytes = bytes_of(k) => shell.send(bytes),
    on text(more) => shell.send(more),
    on paste(more) => shell.send(if shell.screen.marks_pastes { "\u{1b}[200~$more\u{1b}[201~" } else { more }),
    on resize(size) => shell.fit(size),
  ) {
    Cells(shell.screen)
    Box(
      caret: true,
      offset_x: cell.width * shell.screen.column,
      offset_y: cell.height * shell.screen.row,
      width: cell.width,
      height: cell.height,
      background: color.text.faded(50%),
    )
  }
}
```

- `bytes_of(k)` gives `none` for keys that type something, and for ⌘ and Ctrl+Shift with C and V. Those keys go on: what they type arrives as `text`, and the others copy and paste. For Ctrl+C alone it gives `"\u{3}"`, so that stops a program, as everywhere in terminals.
- `日本` arrives as `日本` and not letter by letter. Until it is finished, the runtime shows it at the `caret`.
- `input: .code` turns corrections, capital letters and suggestions off.

### A sheet

Typing on a chosen cell begins to edit it. This is `CellGrid` of `examples/apps/sheet`; the rest of it stays.

```mosaic
  Scroll(
    axis: .both,
    role: .table,
    label: "Cells",
    tab_index: -1,
    copy: sheet.text(area),
    on key(k) if typing == none, let (x, y) = way(k) => go(area.to.moved(x, y), keep: k.modifiers.shift),
    on key(k) if typing == none && k.is(.enter) => typing = sheet.cells[area.from]?.text ?? "",
    on key(k) if typing == none && (k.is(.delete) || k.is(.backspace)) => sheet.clear(area),
    on text(more) => typing = more,
    on cut => sheet.clear(area),
    on paste(more) => sheet.paste(more, at: area.from),
  ) {
    // … rows and cells as today. The chosen cell has the focus, and in it is, while somebody types:
    if place == area.from, let text = typing {
      TextInput(
        label: "Contents of ${place.name}",
        value: text,
        autofocus: true,
        on change(v) => typing = v,
        on submit => finish(text),
      )
    }
  }
```

- Today the grid reads `k.text`, so an input method, a dead key or the keyboard of a phone can't begin a cell. Now the cell with the focus shows what is being composed, and what is finished opens the field. The next letter goes into the field, however fast it comes (rule 6 in [2](#2-text-for-a-view)).
- A view that takes text can have the focus itself. Here the cells have it, so `tab_index: -1` keeps the grid from being one more stop for Tab.
- The keys ask whether somebody is typing, because Enter, Backspace and the arrows of a field are heard around it first ([additions 1](additions.md#1-keys)). Letters aren't. `text`, `cut` and `paste` needn't ask: a field in between keeps them.
- Copy, cut and paste need no keys: `copy` is what Copy takes, and `on cut` what Cut does after it.

### A drawing board with texts

A text on a board is a real `TextInput` that lies where the text will be. It needs no caret of its own.

```mosaic
import std.drawing.{Point}
import std.input.{Command, History, Shortcut}

component Board {
  state board = History(Drawing())
  state chosen: string? = none
  state writing: string? = none

  computed undo = Command("Undo", keys: Shortcut("z"), disabled: !board.can_undo, run: () => take_back())
  computed bigger = Command("Larger text", keys: Shortcut(">"), disabled: chosen == none, run: () => grow(2.0))

  func take_back() {
    writing = none
    board.undo()
  }

  /// One step for all that is written into a shape in one go.
  func write(id: string, text: string) {
    if writing != id { board.step() }
    writing = id
    board.value.words[id] = text
  }

  func add(at: Point) {
    board.step()
    writing = board.value.add(at)
  }

  Box(
    label: "Drawing",
    width: .fill,
    height: .fill,
    align: .top_start,
    commands: [undo, bigger],
    copy: board.value.words[chosen ?? ""],
    on key(k) if writing == none && k.is(.delete), let id = chosen => remove(id),
    on text(more) => if let id = chosen { write(id, more) },
    on cut => if let id = chosen { remove(id) },
    on paste(items: List<DropItem>) => place(items),
    on drop(items: List<DropItem>) => place(items),
    on double_click(p) => add(p.position),
  ) {
    Picture(board.value, chosen: chosen)
    if let id = writing, let shape = board.value.shapes[id] {
      TextInput(
        label: "Text of the shape",
        value: board.value.words[id] ?? "",
        multiline: true,
        autofocus: true,
        offset_x: shape.x,
        offset_y: shape.y,
        width: shape.width,
        text_align: .center,
        on change(text) => write(id, text),
        on blur => writing = none,
      )
    }
  }
}
```

- Typing on a chosen shape opens its field with the first letter.
- A picture from the clipboard arrives like a file that is dropped.
- `drawing_board` has 60 commands in one list, with their keys, for its menus, its help and its keyboard. That list becomes a `List<Command>`, and its own code for comparing and writing keys goes away.

## 2 Text for a view

**What for.** `on key` knows keys, and text isn't made by keys alone. か is typed with K and A, é with a dead key, a word with one tap on a phone, a sentence by speaking. `kilo` and `sqlime` hide an empty `TextInput` where the caret is. With an input method, か then arrives as `k` and `か`.

```mosaic
component Greeting {
  state name = ""
  Box(label: "Name", on text(more) => name += more) { "Hello $name" }
}
```

**Rules.**

1. `on text(more)` is an event of every view. The view *takes text*. It can have the focus, as with `on click`. Its role is `.text_field`, if it has no other.
2. `more` is a `string`: typed, pasted, dictated, chosen on a panel, or finished by an input method. Each line break in it is one `\n`. Other control characters are left out, except tabs. It is never empty here.
3. Text goes the way of keys: to the innermost view around the focus that takes text. A control in between, which has `on click`, `command` or `href`, or is a `TextInput`, keeps it, and then nothing is typed.
4. **Text is told once.** A key that types goes to the handlers for `key` first, up to and with the view that takes text. If none has used it, `text` follows. Handlers further out don't hear of it. So a shortcut `n` of the page doesn't eat an n.
5. Keys that type nothing stay keys: Backspace, Delete, Enter, Tab, the arrows. The keyboards of phones send them too.
6. A text may come in pieces: `日本` can be one `text` or two. **What a turn does to the focus is done before the next key or text is handed out.** So `on text(more) => typing = more` is enough to open a field: the second piece goes into it.

**Composing.** An input method shows text that isn't final. The program hears nothing of it until it is finished.

7. The runtime shows it, underlined, over everything in the view, in the `font` and `color` at the caret, on the background that is there. The part that is being converted has a thicker line. If it doesn't fit to the end of the view, it moves back.
8. If something else happens, composing is finished first, and `text` is told: a press, a command, the loss of the focus, `focus.to`, the end of the window. So nothing that a person sees is lost by pressing "Save".
9. If it is cancelled, nothing is told.

**Where the caret is.**

10. `caret: true` marks a view inside. The windows of input methods, the panels of the system and the terminal's own cursor go there, also when it moves. Text that is being composed begins at its start edge.
11. It says only where. Painting it, blinking and hiding it are up to the program, because the block of a terminal and the cell of a sheet look different: `if self.focused { … }`.
12. Without one, the caret is the view with the focus. So the cell of a sheet needs nothing. If there are several, the first in the tree counts.
13. When a keyboard on the screen comes, or takes more room, the caret is scrolled into sight.

**What kind of text.** `input:` exists for `TextInput`. It holds for every view that takes text, with two new kinds, which `TextInput` gets too.

| `input` | Means |
| --- | --- |
| `.text` and the others | As for a `TextInput` |
| `.code` | No language: no corrections, no capital letters, no suggestions, no curly quotes. For code, commands, names of users |
| `.keys` | Only what keys type, letter by letter. No keyboard on the screen, and no input method. For the normal mode of vim, and for a field beside a number pad of one's own |

```mosaic
component Vim {
  state inserting = false
  Box(
    label: "Text",
    input: if inserting { .code } else { .keys },
    on key(k) if !inserting && k.types("i") => inserting = true,
    on key(k) if k.is(.escape) => inserting = false,
    on text(more) => if inserting { insert(more) },
  ) { … }
}
```

**The keyboard on the screen.** A `TextInput` and a view with a caret in its texts ([3](#3-a-caret-in-texts)) bring it with the focus. A view with `text` alone brings it only **when it has the focus already and is asked for again**, by a tap or by `focus.to`. So a tap on a cell of a sheet chooses the cell, and a second tap writes. With `.keys` it never comes. `focus.clear()` hides it.

**Screen readers.** `label` says what the view is, and `value_text` what the caret stands in, such as the row of a terminal. It is read when it changes. For output that comes by itself there is `live: .polite`.

**Why this way.** Others give the program the interface of the system: `NSTextInputClient` as such in GPUI, `TextInputClient` with a list of deltas in Flutter, `EditContext` in browsers. Then every editor answers about ten questions about ranges, rectangles and marked text. Here the runtime has asked them all already, for `TextInput`. A program without texts can't answer them anyway, so it gets only the result, which is all that a terminal emulator wants.

**Rejected.**

- A second argument that says how a text came. Only pasting matters, and it has its own event ([4](#4-copying-and-pasting)).
- An event for what is being composed. Whoever draws letters alone gets it shown in rule 7, and whoever has texts gets it in the line ([3](#3-a-caret-in-texts)). It can be added without changing anything here.
- `caret: Rect` as a number: it is wrong as soon as something scrolls. A view is always where the layout puts it.
- Text for the program to give around the caret, for suggestions. A view that wants them shows its words as texts, and the runtime reads them there.

## 3 A caret in texts

**What for.** Code editors, rich text, mentions in color, comments beside a text. All of them need what only the layout knows: which letter is under the pointer, where Down leads, where a line begins, in Arabic too. `sqlime` counts cells of 9px, which is wrong for `漢`, for emojis and for every font that people like to read.

The runtime can do all this already, for `TextInput` and for `Text(selectable: true)`, from one text to the next. So: **the runtime says where, and the program says what.**

```mosaic
Column(label: "Letter", selection: bind letter.selection, on text(more, over) => letter.write(more, over)) {
  for line in letter.text.split("\n") { Text(line, selectable: true) }
}
```

**Places.** The texts of a view are read as if they were one, in the order of the tree.

1. They are all `Text`s inside that have `selectable: true`, not in a `Layer`. If the view with `selection` is itself a `Text`, it is the only one.
2. A place is a number of characters from the start, as `slice` counts. It is always between two clusters: a cluster is what people see as one letter, such as `é` or an emoji of three people.
3. The first text begins at 0, and each other one at the end of the one before plus 1, for the line break. `Text(from: n)` says it instead. In a `lazy` column each text must have it, because the others aren't there.
4. Texts may leave room between them. A picture that counts as one character has a `from` after it that is one higher. Arrows go over the room. A selection covers it.
5. If the end of one text is the start of the next, as in a line that is made of two `Text`s, the place belongs to the next one.

`TextRange(start, end, caret_first: false)` is what is selected. If both are the same, it is a caret, such as `TextRange.at(3)`. `start` is never behind `end`: `caret_first` says that somebody selected backward. Two ranges are only equal if this is the same too, so compare and keep `range.plain`, which leaves it out.

**Selecting.**

6. `selection: s` shows a caret or a selection, exactly there. `on selection_change(s)` says where a person or the system wants it: with pointer, fingers, keys, the space bar of a phone, a screen reader. `selection: bind s` is both, by the rule for `bind` that is there already. It isn't told when the program changes `selection`, and not for writing.
7. If a program doesn't take it, the old selection stays, as with `value`.
8. The view has the focus itself. The caret is shown while it has it, and blinks as in a `TextInput`. Handles, the magnifier and the menu of a phone are those of a `TextInput`. `caret_color` and `selection_color` hold here too.
9. **Without the focus there is no caret, but a selection stays painted**, with half of its color. Setting `selection` never moves the focus. So what a search has found is seen while the focus is in the search field.
10. Keys, presses, two and three presses do what chapter 12 says for a `TextInput` with `multiline`. At the end of a text, Right goes to the start of the next one. Up and Down go to the nearest line on the screen, also in another column.
11. The caret comes into sight after each key, each `text`, and each change of `selection`, while the view has the focus. If its line isn't made because the column is `lazy`, it is made. The items with both ends of the selection stay made, like an item with the focus. From elsewhere, `Scroll(position: .item(…))` of [additions 9](additions.md#9-scrolling-to-a-place) brings a line into sight.
12. The start and the end of everything, for Control Home, Control End and "select all", are in the first and the last item. A `lazy` column makes those two for it.

```mosaic
import std.input.{Command, EditedText, ScrollPosition, Shortcut}
import std.ui.{SearchField}

/// Goes through what is found, while the focus stays where it is.
component Finder {
  state content = EditedText("one\ntwo")
  state query = ""
  state position: ScrollPosition = .start
  computed places = places_of(query, content.text)
  computed next = Command("Next", keys: Shortcut.key(.f3), disabled: places.is_empty, run: () => go())

  func go() {
    let place = places.find(p => p.start >= content.selection.end) ?? places.first else { return }
    content.selection = place
    position = .item(content.text.slice(0, place.start).split("\n").count)
  }

  Column {
    Row {
      SearchField(label: "Find", value: bind query, on submit => go())
      Button(command: next)
    }
    Scroll(position: bind position, fill: true) {
      Column(lazy: true, label: "Text", selection: bind content.selection, copy: content.selected) {
        for line in lines_of(content.text) key line.number {
          Text(line.text, selectable: true, from: line.start)
        }
      }
    }
  }
}
```

**Writing.**

13. Everything that changes a `TextInput` arrives as **one event: `text(more, over)`**. Write `more` over the characters `over`.

| A person | `more` | `over` |
| --- | --- | --- |
| types `a` | `"a"` | what is selected, or the caret |
| Backspace, with a caret | `""` | the cluster before it |
| Option Backspace, Control Delete, … | `""` | the word, or the line |
| Backspace at the start of a text | `""` | the one character before it, mostly the line break |
| Enter | `"\n"` | what is selected, or the caret |
| pastes, dictates, takes an emoji from a panel | the text | what is selected, or the caret |
| cuts, or drags the selection away | `""` | what is selected, or was dragged |
| lets text go over it | the text | the place under the pointer |
| takes a correction or an accent | the new word | the old word, wherever it is |
| finishes composing | what is new on the screen | what it replaced |

14. Here an empty `more` is told, but never an empty `more` over nothing.
15. **The program says where the caret is afterwards**, because only it knows what it wrote. `over.after(more)` is behind the new text, and `EditedText.write` does both. A program that writes `()` for `(` or four spaces after Enter sets something else.
16. If the text has changed and `selection` points behind its end, it is shown at the end.
17. Undo and redo aren't handled here. Those keys go on to the program ([7](#7-undo-that-belongs-to-the-program)).

**Composing** stands in the line, as in a `TextInput`: the runtime puts it into the `Text`, and the rest of the line moves. What is selected is hidden meanwhile. Nothing is told until it ends. Then the runtime compares what is on the screen with what was there before, and tells the difference, in one `text`:

| Before | Then | `text` |
| --- | --- | --- |
| a caret in `on` | 日本 is composed | `"日本"`, over nothing |
| `two` is selected | 日本 is composed | `"日本"`, over `two` |
| a caret behind `hel` | the phone takes the word in, and it becomes `hello` | `"lo"`, over nothing |
| a caret behind `teh` | the phone takes it in, and it becomes `the` | `"he"`, over `eh` |
| a caret behind `hel` | the phone takes it in, and it is deleted with Backspace | `""`, over `hel` |
| a caret behind `hel` | the phone takes it in, and leaves it | nothing |
| `two` is selected | it is cancelled | nothing. `two` is selected again |

Exactly: what is the same at the start is left out, up to the start of what was selected before. Then what is the same at the end is left out, down to the end of that. The rest is `more` and `over`. If something was selected and nothing stands in its place, it was cancelled.

Keyboards of Android take a word in whenever the caret touches one. If that were told as a word that goes away and comes back, all marks beside the text would lose it.

What the program changes in these texts meanwhile may be shown only afterwards. If it moves `selection` meanwhile, because somebody else wrote above, `over` moves by as much.

**Without `on text`** the selection is only told, for "Comment on this" or "Quote". The view can then have no caret, and gets no focus by it. The `Finder` above is such a view.

**Colored parts in a field** are the same thing. A `TextInput` gets none: a field with colors is a `Text` with `Span`s in a view with `selection`. `Span` gets `background: Color = .clear`, for what was found, for marks and for differences. It changes no widths.

```mosaic
/// One line, in which @names are blue.
Text(
  label: "Message",
  selection: bind message.selection,
  on text(more, over) => message.write(more.replace("\n", with: " "), over),
  on key(k) if k.is(.enter) => send(),
) {
  for part in parts_of(message.text) {
    Span(part.text, color: if part.is_name { color.text_accent } else { color.text })
  }
}
```

**Why this way.**

- In browsers, editors such as ProseMirror, Lexical and CodeMirror have the same division: the program has the document, the page shows it, and the browser is asked where the caret goes. They fight with the page, which changes itself. Here a change only ever comes from the program.
- `EditContext` has the same event, `textupdate`, with a text and two numbers. It leaves the caret, the selection, the words and the lines to the page.
- SwiftUI and Compose have an editor with a styled string. It is one block: line numbers, a checkbox or a picture between two paragraphs don't fit into it. A loop over texts has room for all of them.
- Numbers through all texts, and not the name of a text with a number in it: then `start < end` always holds, a selection fits `slice`, and `TextInput` and marks have the same type.

**Rejected.** Events for each kind of edit (`delete_word`, `break_line`): 15 of them, and a program that forgets one has a key that does nothing. A key that says what it means for editing (`k.edit`): programs would still have to find the word and the line. `TextRange` as a type with an anchor and a caret: every program then writes `min` and `max`, and `sqlime` did.

## 4 Copying and pasting

```mosaic
Row(copy: "${contact.name}\t${contact.mail}", focusable: true, label: contact.name) { … }
```

**Copying.**

1. `copy: value` is an argument of every view: what Copy puts on the clipboard while the focus is in it, a `string?`. `none` and `""` mean nothing now. It has to be pure, like every argument, and is **worked out only when somebody copies**. So `sheet.text(area)` costs nothing while one selects.
2. Copy asks from the focus outward and takes the first view that has something. What is selected in a `TextInput`, and in texts that people see as selected, comes before.
3. A view with `selection` copies what is selected in its texts by itself, with a line break where there is room between them. `copy` replaces this. In a `lazy` column it is needed.
4. Copy is ⌘C, or Ctrl+C and Ctrl+Insert. Where the innermost view with `copy` has no `selection`, Ctrl+Shift+C copies too, because the program may need Ctrl+C for itself, as a terminal does. Its handler comes first, as with every key.
5. Cut copies first. In a view with `selection` it then writes `""` over the selection. Everywhere else `on cut` says what goes away. Without this handler, or with nothing to copy, Cut does nothing. A `TextInput` in between keeps Cut also if nothing is selected in it, or else Cut in a cell would clear the cell.

**Pasting.**

6. Pasted text arrives as `text`, or in `on paste(more)`, in a view with `selection` `on paste(more, over)`, if there is one. A terminal needs this, a sheet that splits columns, and an editor that indents only what is typed.
7. `on paste(items: List<DropItem>)` gets files and pictures too, like `on drop(items: List<DropItem>)` in [additions 12](additions.md#12-carrying-views). It may stand on any view that can have the focus, and around a field. A condition decides who takes it:

```mosaic
TextField(
  label: "Message",
  value: bind text,
  on paste(items: List<DropItem>) if items.any(i => i is .file) => attach(items),
)
```

8. **Files first, then text, then pictures.** If there are files on the clipboard, or a picture and no text, the first `on paste(items)` that fits is asked, from the focus outward, also around a field. If there is none, or only text is there, the innermost view takes it that is a `TextInput` or has one of the three handlers. On one view, `on paste(items)` comes before `on paste(more)`, and this before `text`. So a text always goes into the field that one writes in, and cells of a spreadsheet, which bring a picture of themselves, arrive as text.
9. Where the system has a second clipboard for what is selected (X11, Wayland), a view with `selection` fills it like a `TextInput`, and a view with `copy` when a press in it ends. The middle button pastes it.
10. Text that is dropped arrives as `text` only in a view with `selection`. Everywhere else `on drop` is needed, because only the program knows what lies under the pointer.

`on paste(items)` is there already, without a condition, and a picture arrives as `.picture(data)`: [pictures first](asks-the-system.md#pictures-first).

`clipboard.read_text()` stays for a button "Paste". Browsers ask the person then. With `on paste` they don't.

**Why.** Browsers and Flutter have events `copy` and `cut` into which a program puts its data. Our events have no result ([additions 6](additions.md#6-events-that-are-passed-on)). A value also tells a menu whether there is something to copy.

## 5 The selection of a TextInput

`TextInput`, `TextField`, `TextArea` and `SearchField` get `selection: TextRange? = none` and `on selection_change(selection)`. A chat in which one can name somebody:

```mosaic
import std.input.{TextRange}

component Compose {
  property people: List<Person>
  event send(text: string)
  state text = ""
  state selection = TextRange()
  state at = 0
  computed name = name_before(text, selection)       // `TextRange?`, such as "@an"
  computed found = if let range = name { people_like(text.slice(range.start + 1, range.end), people) } else { [] }

  func finish(person: Person, over: TextRange) {
    let more = "@${person.name} "
    text = "${text.slice(0, over.start)}$more${text.slice(over.end)}"
    selection = over.after(more)
    at = 0
  }

  Box {
    TextArea(
      label: "Message",
      value: bind text,
      selection: bind selection,
      enter_submits: true,
      on submit {
        send(text)
        text = ""
      },
      on key(k) if k.is(.up) && !found.is_empty => at = max(at - 1, 0),
      on key(k) if k.is(.down) && !found.is_empty => at = min(at + 1, found.count - 1),
      on key(k) if k.is(.enter), let person = found.get(at), let range = name => finish(person, over: range),
    )
    if let range = name {
      Layer(anchor: .caret) {
        Column(role: .list_box, label: "People") {
          for (i, person) in found.enumerated() key person.id {
            Row(role: .option, selected: i == at, on click => finish(person, over: range)) { Text(person.name) }
          }
        }
      }
    }
  }
}
```

1. `selection` and `selection_change` mean the same as in [3](#3-a-caret-in-texts), with places in `value`. With `none`, the field keeps it itself, as today. A field without the focus shows no selection.
2. Typing changes both, in **one turn**: `selection_change` runs first and then `change`. So a handler for `change` that wants the caret elsewhere sets it, and wins.
3. With `selection`, the caret is always where it says, or at the end if the text is shorter. A program that changes the text in `change`, as with spaces in a number, sets `selection` too if its length changes. Without `selection`, the caret stays as far from the end as it was, as chapter 12 says.
4. If the program doesn't take the text, the place before it is told again, before anything is shown. So a field that refuses letters needs no code for its caret.
5. While something is composed, `selection` is where the composed text ends. What the program sets then is applied at the end.
6. A `TextInput` that gets the focus from code has its caret at the end, or its `selection`. Its caret is always in sight (`ports-3.md`).
7. Undo, redo and copy are own keys of a `TextInput` only if there is something to undo, to redo or to copy. Otherwise they go on to the handlers around it, to `copy` and to the commands. Cut stays in the field.
8. **`Layer(anchor: .caret)`** stands under the line with the caret, above it if there is no room. The caret is that of the view with the focus, in the view that the layer is written in: of a `TextInput`, of texts, or a view with `caret`. If there is none, it is `.below`. The focus stays where it is, also when somebody presses something in the layer. So Up, Down and Enter come to handlers of the field.
9. `enter_submits` becomes an argument of `TextInput` with `multiline`: Enter is then its own key for `submit`, and Shift+Enter begins a new line. Phones show "Send" on that key. Today a handler inside of `TextArea` does it, which comes before those of the call, so Enter would send the message and not choose the name.

With `secure`, places count the dots, and `selection` tells nothing about the text.

## 6 Commands and shortcuts

**What for.** A shortcut stands in three places today: a handler for `key`, `keys: "⌘S"` in a menu, and `keys: "⌘S"` in a tooltip. They can contradict each other. `drawing_board` writes them for each system by hand, and `notes` shows ⌘ on Windows too. And no handler hears every key of a window (21).

```mosaic
import std.input.{Command, Shortcut}
import std.markdown.{Document}

component Page {
  state doc = Document()
  computed save =
    Command("Save", icon: .save, keys: Shortcut("s"), disabled: !doc.changed, run: () => doc.write())
  computed find = Command("Find", icon: .search, keys: Shortcut("f"), run: () => focus.to("find"))
  consume focus

  Column(commands: [find]) {
    Row {
      IconButton(command: save)
      MenuButton(label: "More") { MenuItem(command: find) }
    }
    …
  }
}
```

**`Shortcut`** is a value.

| Written | Pressed on Apple's systems | Elsewhere |
| --- | --- | --- |
| `Shortcut("s")` | ⌘S | Ctrl+S |
| `Shortcut("z", shift: true)` | ⇧⌘Z | Ctrl+Shift+Z |
| `Shortcut.types("n")`, `Shortcut.types("?")` | N, ? | N, ? |
| `Shortcut.key(.f5)`, `Shortcut.key(.enter, command: true)` | F5, ⌘↩ | F5, Ctrl+Enter |

- For a letter and for a named key, Shift has to be as it is written. For a sign it doesn't matter, because on many keyboards one needs Shift to type `?`.
- `shortcut.fits(k)` asks it. `k.shortcut("z", shift: true)` and `k.types("n")` of [additions 1](additions.md#1-keys) are short for it.
- `shortcut.label()` gives the text in the way of the system, such as `⇧⌘Z` or `Ctrl+Shift+Z`. `Keys(shortcut: save.keys)` shows it as a key, and nothing for `none`. `label` is written in Mosaic and asks `system.platform()`, so every target has it, and code that shows a shortcut can be tested as on any system with a `system` of its own. In a browser the platform is `web`, which doesn't say whose keyboard it is, so a page asks the browser for that. `Keys("Esc")` stays for other texts.

**`Command`** exists in `std/ui/pickers.mos`. It moves to `std/core`, and gets `disabled`, `more_keys` and a `Shortcut` in place of the text.

**`command: c`** is an argument of every view, a `Command?`. It makes the view the control for that command:

1. A click runs it, and then `on click`, if there is one. The view is `disabled` while the command is.
2. Its keys are heard, as with `commands: [c]`. **So a button that is on the screen hears its own shortcut**, and most programs need no `commands`.
3. A press on it leaves the focus where it is, if that is in a view that takes text. So "Bold" makes the chosen words bold, and one goes on typing. Tab still reaches it.
4. Assistive technology says its keys.

`Button`, `IconButton` and `MenuItem` have `property command: Command? = none`, give it to their view, and take from it what isn't given: the text or the `label`, the icon (not `Button`) and the keys to show. `none` is as if it weren't written.

**`commands: list`** is an argument of every view, for commands without a button on the screen: those in a closed menu or in the palette.

**Where they are heard.**

5. While the view is there, in the whole window, wherever the focus is, and also if nothing has it. There is one exception. **If the view is inside of another one that can have the focus, such as a row that one can click, the command belongs to that one, and is heard only while the focus is in it.**
6. They come after everything that somebody has meant for a key. The order for a key is: the input method; what a field with the focus types; handlers, from the focus outward; the table of chapter 13 down to `increment` and `decrement`; **commands**; then scrolling, and what the system or the browser does. So a letter that is typed never runs a command, and neither does Escape while a layer can close.
7. Views behind a modal layer, that are `disabled` or `inert`, or that are leaving, aren't asked. Those in the modal layer and in front of it are.
8. **If several fit, the nearest one counts**: go from the focus outward, and take the first view that has one, on itself or inside. Inside, the first in the order of the tree counts, and in one list the first.
9. If the one that is found is `disabled`, nothing happens. The next one isn't asked, and the browser doesn't open its own window for Ctrl+S.
10. A key that is held repeats the command, except plain Enter and Space.
11. `run` may start something that waits.
12. If a text field has the focus and it, or something around it, has a handler for `blur`, those hear `blur` and then `focus` before the command runs, and the command is looked for again. Otherwise "Save" would store what a `TimeField` had before. The focus never leaves the field.

```mosaic
import std.input.{Command, Shortcut}

component Inbox {
  property mails: List<Mail>
  event archive(mail: Mail)
  Column(focus_group: .vertical) {
    for mail in mails key mail.id {
      Row(label: mail.subject, on click => router.push("/mail/${mail.id}")) {
        Text(mail.subject, fill: true)
        IconButton(command: Command(
          "Archive",
          icon: .archive,
          keys: Shortcut.types("e"),
          run: () => archive(mail),
        ))
      }
    }
  }
}
```

E archives the mail with the focus. While the focus is in no mail, E does nothing, though there are twenty such buttons on the screen. After a click on a mail, the focus is there. When it is archived, the program says with `focus.to` which one is next.

`Tooltip(text, keys: Shortcut?)`, `MenuItem(keys: Shortcut?)` and `CommandPalette(commands:)` show the same value. The menu bar of macOS comes later and reads the same list; it needs nothing new in programs.

**Why this way.** SwiftUI has `.keyboardShortcut` on the button, which hears it in the whole window, and also takes the first one in the order of the tree. That is right, but the button doesn't show it, and with twenty equal buttons the first mail goes. VS Code has a table of keys and conditions apart from the program: conditions are what `if`, `disabled` and the place in the tree are here. In Qt, if two actions have the same keys, neither runs.

**Rejected.** `on shortcut("s") => save()`: the menu would need the text again. A service `shortcuts.add(…)`: somebody has to take it away again. Commands that come before the fields: then `Shortcut.types("n")` eats letters.

## 7 Undo that belongs to the program

Six programs have written a history: `sheet`, `sketch`, `orca`, `sqlime`, `piano_roll`, `drawing_board`. It belongs into the library, with the two other types that every editor needs.

- `step()` remembers what is there now. Changes that follow belong to this step. Moving a caret needs no `step`, and doesn't end what can be redone.
- `step(more, over)` is for typing. Letters one behind the other are one step for each word, also if the first one replaced a selection. Letters that are deleted one behind the other are one step, so a held Backspace doesn't fill the history.
- A value in Mosaic is never changed by others, so remembering one is cheap. A large list is copied once at the first change after a `step` (105 in `ports-2.md`).
- What has to be saved, too, compares: `doc.value != saved`.

This is all of `std/core/editing.mos`, except `Shortcut.label`, which is intrinsic, because only the runtime knows the system. It is checked, with 40 questions. The rule of `moved` was compared with a model for 200,000 random edits.

```mosaic
import std.input.{Key, NamedKey}
import std.style.{IconData}

/// Characters of a text: from `start` up to `end`, which isn't one of them. If both are the same, it is a caret.
export struct TextRange {
  start: int = 0
  end: int = 0
  /// The caret is at `start`, because somebody selected backward.
  caret_first: bool = false

  computed count: int = end - start
  computed is_empty: bool = start == end
  computed caret: int = if caret_first { start } else { end }
  /// The same characters, whichever way they were selected. For comparing, and for what is kept.
  computed plain: TextRange = TextRange(start, end)

  static func at(place: int) -> TextRange = TextRange(place, place)

  func contains(other: TextRange) -> bool = start <= other.start && end >= other.end

  /// The caret behind `more`, once it is written over these characters.
  func after(more: string) -> TextRange = TextRange.at(start + more.count)

  /// Where these characters are once `more` is written over `over`. It is empty if all of them are gone.
  func moved(more: string, over: TextRange) -> TextRange {
    let by = more.count - over.count
    let from = if start >= over.end {
      start + by
    } else if start <= over.start {
      start
    } else {
      over.start + more.count
    }
    let to = if end >= over.end { end + by } else { min(end, over.start) }
    return TextRange(from, max(from, to), caret_first: caret_first)
  }
}

/// A text, and what is selected in it.
export struct EditedText {
  text: string = ""
  selection: TextRange = TextRange()

  computed selected: string = text.slice(selection.start, selection.end)

  /// Writes `more` over some characters, and puts the caret behind it.
  mutating func write(more: string, over: TextRange) {
    text = "${text.slice(0, over.start)}$more${text.slice(over.end)}"
    selection = over.after(more)
  }
}

/// A value that can go back to what it was. Call `step` before each change that a person may want to undo.
export struct History<T> {
  value: T
  past: List<T> = []
  future: List<T> = []
  /// Where the last letter was typed or deleted.
  place: int? = none
  was_space: bool = false
  was_deleting: bool = false

  computed can_undo: bool = !past.is_empty
  computed can_redo: bool = !future.is_empty

  /// Remembers what is there now. For typing, tell it what is written over what: then a word is one step, and so are letters
  /// that are deleted one behind the other.
  mutating func step(more: string = "", over: TextRange = TextRange()) {
    let deletes = more == "" && !over.is_empty
    let is_letter = more != "\n" && more.graphemes().count == 1
    let goes_on = if deletes {
      was_deleting && (place == over.end || place == over.start)
    } else {
      is_letter && over.is_empty && !was_deleting && place == over.start && (more == " " || !was_space)
    }
    if !goes_on {
      past.push(value)
      if past.count > 200 { past = past.drop(1) }
    }
    future = []
    place = if deletes || is_letter { over.start + more.count } else { none }
    was_space = more == " "
    was_deleting = deletes
  }

  mutating func undo() {
    let last = past.pop() else { return }
    future.push(value)
    value = last
    place = none
  }

  mutating func redo() {
    let next = future.pop() else { return }
    past.push(value)
    value = next
    place = none
  }
}

/// Keys that do something. Written once, it hears them and shows them.
export struct Shortcut {
  /// A letter, a digit or a sign.
  text: string = ""
  /// Command on Apple's systems, Control elsewhere.
  command: bool = true
  shift: bool = false
  alt: bool = false
  /// A key that types nothing, such as `.f5`.
  named: NamedKey = .character

  /// A letter or sign alone, such as `Shortcut.types("?")`.
  static func types(text: string) -> Shortcut = Shortcut(text, command: false)
  static func key(
    named: NamedKey,
    command: bool = false,
    shift: bool = false,
    alt: bool = false,
  ) -> Shortcut = Shortcut(command: command, shift: shift, alt: alt, named: named)

  /// Whether a key is this one.
  func fits(k: Key) -> bool {
    let held = k.modifiers
    // Control on Apple's systems, and the Windows key elsewhere, belong to other shortcuts.
    let others = if command { held.control && held.meta } else { held.control || held.meta }
    if k.command != command || k.named != named || others { return false }
    // A sign, whatever has to be held to type it.
    if named == .character && k.base != text { return k.text == text }
    return held.shift == shift && held.alt == alt
  }

  /// As the system writes it: `⇧⌘Z`, or `Ctrl+Shift+Z`.
  intrinsic func label() -> string
}

/// Something that a program can do: for buttons, menus, the palette and keys.
export struct Command {
  title: string
  /// Shown, and heard.
  keys: Shortcut? = none
  /// Heard, but not shown.
  more_keys: List<Shortcut> = []
  icon: IconData? = none
  /// Commands with the same group are shown together.
  group: string = ""
  /// More words to find it by.
  words: string = ""
  disabled: bool = false
  run: () -> void

  func fits(k: Key) -> bool = (keys?.fits(k) ?? false) || more_keys.any(s => s.fits(k))
}
```

`moved` is for everything that is remembered beside a text: marks, comments, mistakes that a compiler found, places of other people. What is written right behind a range belongs to it, so typing after a bold word stays bold. What is written in front of it doesn't.

This is the `Story` of the rich text editor, checked too:

```mosaic
import std.input.{EditedText, TextRange}

export enum Look {
  case bold
  case italic
}
export struct Mark { range: TextRange, look: Look }
export struct Run { text: string, looks: List<Look> }
export struct Paragraph { start: int, runs: List<Run> }

export struct Story {
  body: EditedText = EditedText()
  marks: List<Mark> = []

  mutating func write(more: string, over: TextRange) {
    body.write(more, over)
    marks = marks.map(m => m.with(range: m.range.moved(more, over))).filter(m => !m.range.is_empty)
  }

  /// Takes a look away if all that is selected has it, and gives it otherwise.
  mutating func toggle(look: Look) {
    let at = body.selection.plain
    let had = marks.any(m => m.look == look && m.range.contains(at))
    marks = marks.flat_map(m => {
      if m.look != look { return [m] }
      let before = TextRange(m.range.start, min(m.range.end, at.start))
      let behind = TextRange(max(m.range.start, at.end), m.range.end)
      return [before, behind].filter(r => r.count > 0).map(r => Mark(r, look))
    })
    if !had { marks.push(Mark(at, look)) }
  }

  computed paragraphs: List<Paragraph> = run(() => {
    var out: List<Paragraph> = []
    var start = 0
    for line in body.text.split("\n") {
      out.push(Paragraph(start, runs_of(start, line.count)))
      start += line.count + 1
    }
    return out
  })

  func runs_of(start: int, count: int) -> List<Run> {
    let ends = marks.flat_map(m => [m.range.start, m.range.end])
    let cuts = ends.filter(i => i > start && i < start + count).unique().sorted()
    return [start]
      .concat(cuts)
      .zip(cuts.concat([start + count]))
      .map(
        part => Run(
          body.text.slice(part.0, part.1),
          marks.filter(m => m.range.start <= part.0 && m.range.end >= part.1).map(m => m.look),
        ),
      )
  }
}
```

`TextInput` keeps its own history. A view with `selection` has none.

## 8 Grammar and types

The grammar gets one thing: the condition of a handler, which `key`, `wheel` and `drop` have by [additions 1](additions.md#1-keys), also for `paste`. All else are arguments and events of views.

**Arguments of every view**

| Name | Type | Needs |
| --- | --- | --- |
| `selection` | `TextRange` | a `Text` with `selectable` inside, or the view is a `Text` |
| `copy` | `string?` | nothing |
| `caret` | `bool` | a view that takes text around it |
| `command` | `Command?` | nothing |
| `commands` | `List<Command>` | nothing |
| `input` | `InputKind` | the view takes text |
| `caret_color`, `selection_color` | `Color` | `selection` |

`Text` gets `from: int`, `Span` gets `background: Color`, `TextInput` gets `selection: TextRange?` and `enter_submits: bool`, `Anchor` gets `caret`, `InputKind` gets `code` and `keys`. A component that declares a property with one of these names has its own, as today: `Button(command:)`, `CommandPalette(commands:)`, `TextInput(input:)`.

**Events of every view**

| Event | Parameters |
| --- | --- |
| `text(more: string)`, with `selection` `text(more: string, over: TextRange)` | with `selection`, `over` can't be left out. Who doesn't need it writes `_` |
| `paste(more: string)`, with `selection` `paste(more: string, over: TextRange)` | as above |
| `paste(items: List<DropItem>)` | the type is written, as for `drop` |
| `cut()` | |
| `selection_change(selection: TextRange)` | also of `TextInput` |

- Whether a view has `selection` is known when it is compiled. `over` is an ordinary parameter, and the type of the event follows from the arguments of the call. Only `text` and `paste` depend on an argument in this way.
- `on text` on a component goes to its root view, like other events of views.
- `copy: e` and `commands: e` are compiled as functions without parameters, not as values that are kept. `e` may read whatever an argument may read. That it is worked out later can't be seen, because it is pure.
- `Command` has a function in it, so it isn't `Equatable`. Nobody compares it. A `computed` that gives one runs when something in it changes, as today.

## 9 At the edges

| What happens | Then |
| --- | --- |
| Cut, copy or paste of text in a field that stands in a view with `copy`, `on cut` or `on paste` | the field cuts and pastes itself. It copies itself if something is selected in it, or else `copy` around it is asked |
| Two handlers for `text` around each other | the inner one, alone |
| `on text` and `on click` on one view | Space and letters type. A press clicks. Enter clicks where there is no `selection` |
| Text arrives and nothing has the focus | with keys: as for keys, from where the focus was. With an input method: it isn't on |
| A `text` opens a field, and the next key was pressed before anything was painted | the key goes to the field, behind what it holds |
| The view goes away, or is `disabled`, while something is composed | it is finished before the turn that takes the view away, if a person caused the turn. If the program did it by itself, it is cancelled |
| `input` changes while something is composed | it is finished first |
| The program changes the text while something is composed, and doesn't move `selection` | `over` counts as before. If it is behind the end, it is cut there |
| `text` changes `selection`, `focus` or the views | as in every turn. The keyboard sees the state after the turn |
| Several `text` in one moment, as with a correction and a space | one turn for each, in order. The second one's `over` counts in the text after the first |
| The program shortens the text, and `selection` is behind its end | it is shown at the end, and `over` counts from there. The program isn't told |
| The program sets a place inside a cluster | shown before it. The end of a selection is shown behind it |
| `from` goes down from one text to the next, or two texts overlap | the first one that fits counts. In development the scene reports it ([10](#10-messages)) |
| A `Text` with `max_lines` or `.ellipsis` | places that aren't shown have the caret at the end of what is |
| An empty `Text` | is one line high, and has one place |
| `selection` in `selection` | the inner one has its texts for itself |
| A button or a checkbox between the texts | works as always. While it has the focus, nothing is typed |
| A press with a pointer on empty room in the view | the nearest place, as today for `selectable` |
| The program refuses `text` | nothing changes on the screen. In a browser too: every change of the page is prevented or taken back |
| A press on a view with `command` while something is composed | it is finished, then the command runs. The focus stays |
| `command: none` on a view | only `on click` counts. Without one, the view is `disabled` |
| `command` changes to another one during a press | the one that is there when the press ends runs |
| Nothing has had the focus yet | commands inside of a view that can have it aren't heard. A board with its tools inside needs `autofocus`, as for its keys |
| Two views with the same command, such as a button and an entry of a menu | one runs, once |
| A command whose view is made or goes in the same turn | the next key sees it |
| Clipboard without text, with `on paste(more)` alone | nothing |
| Two windows (later) | each hears its own |

## 10 Messages

Errors, unless it says warning. `mosaic fix` makes those marked *certain*.

| Code | Text | Fix |
| --- | --- | --- |
| `text.over` | "`text` writes over a part of the text here, because the view has a `selection`. To delete is to write `""` over it." | `on text(more, over) => note.write(more, over)`, if `selection` is that of an `EditedText`. *Certain*, if the handler only did `note.text += more`. Else the help says `on text(more, over)` |
| `text.no_over` | "There is no `over` here: the view doesn't say what is selected." | `selection: bind …`, if a `TextRange` or an `EditedText` is in sight, or else leave it out |
| `name.unused` (warning, there today) | for `over`: "Nothing uses `over`. So Backspace does nothing here, and what is selected isn't replaced." | `_`, if it is meant so. Not *certain* here, or `mosaic fix` would hide the mistake |
| `text.field` | "A `TextInput` writes by itself. `change` gives its whole text." | `on change(text)` |
| `key.text` (warning) | "`k.text` is what one key types. か, é and what a phone suggests are typed by no key. Take the text with `on text(more) => …`." It comes when `k.text` is added to a string, assigned or passed on, not when it is compared | moves the branch to `on text` where the condition is only about `.character` |
| `text.no_label` (warning) | "This takes text, and nobody who can't see it knows what it is. Give it a `label`." | `label: ""` |
| `text.inside` (warning) | "This takes text only while it has the focus itself, because it has a `selection`. The `Box` inside takes the focus." For a view with `focusable` or `tab_index` that isn't a control | leave out `focusable` |
| `selection.nothing` | "Nothing in here can be selected. Say which texts: `Text(line, selectable: true)`." | *certain*, if there is one `Text` in the block |
| `selection.from` | "A `lazy` column has only the texts that are near, so each has to say where it begins: `from: line.start`." | |
| `selection.copy` (warning) | "Only the lines that are near can be copied. Say what is copied: `copy: …`." For `lazy` without `copy` | `copy: code.selected`, for an `EditedText` |
| `command.run` (warning) | "Give the view the command itself. Then it hears the keys, is `disabled` with it, and leaves the focus in the text that somebody writes." For `on click => bold.run()` | *likely*: `command: bold` |
| `caret.text` (warning) | "Nothing around this takes text, so nobody asks for the caret." If the component isn't exported | |
| `caret.selection` | "The caret stands in the texts here, where `selection` says." | leave out `caret` |
| `shortcut.text` | "A shortcut has one small letter, digit or sign: `Shortcut("s")`." For constants like `"⌘S"`, `"Ctrl+S"`, `"F5"`, `"S"` | *certain*: what it says, `Shortcut("s")`, `Shortcut.key(.f5)` |
| `shortcut.twice` | "“Save” has these keys already, and comes first." In one list | |
| `shortcut.browser` (warning) | "In a browser, Ctrl+W closes the tab before the program hears it." For the `keys` that browsers keep, such as W, T and N with the shortcut key, if the program has the target `web`. On a Mac Q, H and M are said in the same way. Those in `more_keys` don't count, so the keys of another system can be there | |
| `command.unheard` (warning) | "“Find” is only in a menu, so its keys do nothing while that is closed. Add `commands: [find]` to the view around." | *likely*, on the root view of the component |
| `type.mismatch` | for `keys: "⌘S"`: "`Shortcut("s")` is shown as ⌘S or Ctrl+S, …". For a text that is none, such as `"Ctrl+Click"`: "other texts at the end of a `MenuItem` are its `detail`" | *certain*: `Shortcut("s")` |
| `event.guard` | its text gets `paste` as the third event | |

`event.unknown` knows these names: `input`, `type`, `typed`, `beforeinput`, `textInput`, `compositionend`, `insertText` lead to `text`. `copy` leads to the argument `copy`, `select` and `selectionchange` to `selection_change`, `shortcut` to `command`.

While a program is developed, the scene reports with its other problems (`ProblemKind`):

- `Places`: "The `Text` “fn main” begins at 12, and the one before it ends at 15."
- `Caret`: "“h” was written at 3, and the caret still stands in front of it. Set the selection too: `selection = over.after(more)`." When the text before the caret has grown in a turn of `text`, and `selection` hasn't changed. This is the mistake that everybody makes once: `hello` comes out as `olleh`.
- `Shortcut`: "“Save” and “Send” both have ⌘S here, and the one that comes first counts." When a key fits both at the same distance, and their titles are different.

## 11 Targets

### What the systems ask, and what is there

| System | Asks through | There today, for `TextInput` | To add |
| --- | --- | --- | --- |
| macOS | `NSTextInputClient` | all of it; the rectangle is that of the caret | nothing. Accents by holding a key come only with `selection`; elsewhere the key repeats |
| iOS | `UITextInput` on a hidden view | all of it, but the rectangles of a selection are empty | `Purpose::Code`: no capital letters, corrections, spelling, curly quotes and dashes |
| Android | `InputConnection` | commit, compose, delete around, select. A word that is composed again stays until something else is there | `Purpose::Code`: `TYPE_TEXT_FLAG_NO_SUGGESTIONS` with `TYPE_TEXT_VARIATION_VISIBLE_PASSWORD`, as terminals there do it, so that keyboards send letters one by one |
| Windows | IMM32 | composing, place of the window | later: `WM_IME_REQUEST`, so that a finished word can be converted again and suggestions see the words around |
| Wayland | `zwp_text_input_v3`, for ibus and fcitx | words around, kind, place, composing, deleting | purpose `terminal` for `Purpose::Code` |
| X11 | XIM, for ibus and fcitx | composing in place, place of the window | nothing. XIM isn't told the words around |
| Terminal | the terminal does it | its cursor goes to the caret, bracketed paste, keys of kitty | nothing |

**IMM32 and not TSF.** Input methods for TSF work with IMM32 through a layer in Windows. TSF wants a document that it can lock and read at any time: about 2,000 lines, for reconversion, which `WM_IME_REQUEST` gives too. Whether speaking (Windows H) corrects itself has to be tried on a real computer first.

**The shell.** `Ime::Preedit` gets `replace: Option<Range<usize>>`: the part of the text that is composed again. `mark` in `field.rs` sends it, in place of the `Commit` with an empty text that it sends today. `TextInput` gets `enter_submits`, and a wish for the keyboard on the screen (`keyboard: bool`, see 2). `set_text_input` gets:

- with `selection`: the text in which the caret is, the selection in it, and the rectangle of the caret. If the selection goes over several texts, their joined text, up to 4,000 bytes around the caret.
- without: an empty text and the rectangle of the `caret`. So the system has nothing to correct or to replace.
- with `.keys`: nothing. Then `text` comes from the `text` of keys, which works without a field.

### The scene (interpreter, C, terminal, WebAssembly)

- `Scene::text_input()` finds the field for the focus: a `TextInput`, a view with `selection` and `text`, or the innermost view around with `text`. `Input::{Text, Paste, Compose, Select}` go there. `Input::Compose` gets `over: Option<(u32, u32)>`, from `replace`. `Ime::Commit { replace }` becomes `Input::Replace { from, to, text }`, one `text` and no `selection_change`, in place of `Select` and `Text` today.
- **Focus before the next key** (rule 6 in 2). `handle` in `input/mod.rs` asks for `Key`, `Text`, `Paste`, `Compose` and `Select` first whether a focus is wanted (`focus.to`, `autofocus`, a layer that has come). If so, it runs what a frame does up to and with `settle_focus`, and paints nothing. In a terminal this matters most: all keys of one read arrive before a frame (`run.rs`).
- With `selection`: a new `edit/places.rs` (from a number to a text and a place in it, and back) and `edit/writing.rs` (from a command of `edit/keys.rs` to `over`). `edit/texts.rs` has the selection across texts, the search for the nearest text and `Marked`. It learns to have a caret, and its two ends come from the numbers. Composed text becomes a span of the `Text` in which the caret is, as `change.rs` does it for a field. `caret.rs`, `handles.rs`, `paint.rs` and `pointer.rs` take a `Text` too.
- What a finished composition tells is one function with a table as its test, which the browser reads too: `told(before, after, selected) -> Option<(over, more)>`, with the rule in 3.
- Without `selection`: the composed text is painted by a new `edit/composed.rs` over the view, with the style at the `caret`.
- A field with `selection` sends `change` with an `Edited { text, selection }`: one event, one turn. If `value` is the old one afterwards, and `selection` is the new one, it sends `selection_change` with the old one, before layout.
- `lazy`: `Host::items` takes several ranges already. It is asked for both ends of the selection, and for the first or the last item for rule 12.
- `input/keys.rs`: `plain_key` is split. Between `increment`/`decrement` and scrolling it asks for commands: a list of nodes that listen for `EventId::Shortcut`, kept when nodes listen, in the order of rule 8 in 6. An own key of undo, redo and copy goes on when it has nothing to do. `shortcut()` in `edit/keys.rs` takes Ctrl+Shift+C by rule 4 in 4.
- `focus_pressed` in `input/press.rs` leaves the focus where it is for a view with `CommandKeys` and in a layer at the caret.
- `Ask::Copy` gets its text from `Host::copied(node) -> Option<Str>`.
- Accessibility: with `selection`, the view is a multi-line text field whose text runs are those of all its texts, with `SetTextSelection` and `ReplaceSelectedText` as for a field. Without, a text field with `value_text` as its value. `access/around.rs` finds the option that is `selected` in the layer at the caret, as it does for `Combobox`.

In the terminal, everything comes from the scene. A finished `日本` arrives as two letters there, so as two `text` (rule 6). Terminals without the keys of kitty can't tell Ctrl+Shift+S from Ctrl+S and Ctrl+I from Tab: the command without Shift runs, and Tab stays Tab.

### The web

**A view with `selection` and `text`** is edited by the browser, which then gives words, lines, both directions, handles, the magnifier, the menu of a phone, spelling and the screen reader. (Tried: typing, clusters, words, Enter, a selection over several texts, copying, pasting, leaving in the middle, a program that refuses everything, and all of the table for composing in 3, also over a colored part, over three texts, and while the program writes above.)

```html
<div class="a" contenteditable="true" role="textbox" aria-multiline="true" aria-label="Letter">
  <p class="b">let <span class="c">x</span> = 1</p>
  <p class="b"><br></p>
</div>
```

- The elements of the texts stay as they are. An empty one gets a `<br>`, or no caret goes there. Texts that aren't `selectable`, controls and pictures get `contenteditable="false"`.
- `.code` gives `spellcheck="false" autocapitalize="none" autocorrect="off" autocomplete="off"`. `.keys` gives `inputmode="none"`.
- `beforeinput` is **always** prevented if it can be. Its `inputType` and `getTargetRanges()` give `more` and `over`:

| `inputType` | Becomes |
| --- | --- |
| `insertText`, `insertReplacementText`, `insertFromDrop`, `insertFromYank`, … | `text(data, range)`. The text is in `data` or in `dataTransfer` |
| `insertParagraph`, `insertLineBreak` | `text("\n", range)` |
| `insertFromPaste` | `paste`, or else `text`. For files and pictures the event `paste` of the page is asked before |
| `delete…` | `text("", range)`. For a single step the range is made one whole cluster, because Chromium takes only the accent from some |
| `historyUndo`, `historyRedo` | the key for it, which finds the command |
| `format…` | nothing |

- **What can't be prevented happens, is read, and is taken back.** That is all composing, and some deleting on Android. At its start, `compositionstart` or a `beforeinput` that isn't `cancelable`, the runtime notes the characters of all texts and starts a `MutationObserver`. At its end, `compositionend` or `input`, it reads the characters again, takes back every change of the page, last first, and runs one `text` with the difference, by the rule in 3. Then the program's own change is shown. No frame lies between.
- So the page is asked, and not the events. They differ between browsers, and on Android, Chrome [sends no `beforeinput` for spoken text](https://github.com/w3c/editing/issues/511) and [doesn't let some deleting be prevented](https://github.com/facebook/lexical/pull/5644). This also holds when the browser joins three paragraphs for it: those that it threw away count as gone, with the room before them, and the page is the same afterwards, element for element.
- Updates of the texts wait until then. A press on a view with `command` prevents `mousedown`, so the focus stays, and ends composing with `blur()` and `focus()`. (Tried.)
- `selectionchange` gives `selection_change`. After a turn, `getSelection().setBaseAndExtent(…)` shows the program's selection if it is another one, but **only while the view has the focus**: it takes the focus otherwise, and what is typed into a search field lands in the text (tried). Without the focus, the selection is a range in `CSS.highlights`, with `::highlight(mos) { background-color: … }`. Chromium, Safari and since 2025 Firefox [have it](https://developer.mozilla.org/en-US/docs/Web/API/CSS_Custom_Highlight_API); in older ones nothing is painted. If an end is in a line that isn't made, the browser gets the nearest place, and `over` still comes from the numbers.
- `copy` and `cut` of the document fill the clipboard from the numbers, because the browser puts two line breaks between paragraphs.
- The code is `runtime/src/write.js`, only in programs with `selection` and `text`. What was tried has 2 kB, compressed. The rest of the rules may double it.

**A view with `text` alone** gets a hidden field, as xterm.js has it, once for the whole page:

```html
<div class="cell" role="cell" tabindex="0" aria-label="B4, 120">120
  <textarea class="type" rows="1" aria-label="B4, 120" spellcheck="false" autocapitalize="none" inputmode="none"></textarea>
</div>
```
```css
.type { position: absolute; width: 1px; opacity: 0; pointer-events: none; resize: none; border: 0; padding: 0; }
```

- `giveFocus` puts it into the view that gets the focus, and gives it the browser's focus. The runtime counts the view as focused, for `on focus`, `focused` and the ring. Before something is composed it is moved to the `caret`. (Tried in a grid of cells: the size of the cells doesn't change, and the arrows go on to the next cell.)
- It has `inputmode="none"` until the view is asked for again. Then the runtime takes that away and calls `blur()` and `focus()` in the same press, so that the keyboard comes. (Not tried on a phone.)
- It holds `value_text`, so that a screen reader has a line to read, or else one invisible character, because some keyboards send no Backspace in an empty field. Everything is prevented in `beforeinput`, or taken back; deletes arrive as keys, as `mosaic.js` does it already.
- What is composed is shown by an element beside it, with the font and the color at the `caret`, underlined.
- With `.keys` the view has the focus itself, and the field is away.
- `runtime/src/type.js`, probably 0.5 kB.

**`TextInput`**: `setSelectionRange` and `selectionchange`. `input` gives the text and the selection in one turn. For `Layer(anchor: .caret)` a copy of the field that nobody sees measures where the caret is; it is in the program only with this anchor. The field gets `aria-activedescendant` by the rule of `access/around.rs`, which `Combobox` needs too and doesn't have on the web today. `enter_submits` gives `enterkeyhint="send"`.

Whether a field has something to undo is asked in `keydown`: `document.queryCommandEnabled("undo")`. It is wrong after the program has set `value` (tried: it says yes, and nothing happens). So a field counts as "nothing to undo" from then until the next `input`.

**Commands**: `n0._commands = () => [save]`, and a set of the elements that have one, sorted with `compareDocumentPosition` when a key comes. `onKeyDown` asks after `defaultKey`, and prevents what the browser does. A view with `command` gets `aria-keyshortcuts="Control+S"`, or `Meta+S` on Apple's systems. Probably 0.3 kB. `Shortcut.label` depends on the visitor, so a page that is made while building leaves it out, as [`websites.md`](websites.md) says for all such values.

**What a browser can't do.** Pages can't switch an input method off, so with `.keys` in a view with `selection` it still composes, and finished text arrives. Chrome on Android composes every word, also with `.code`: letters are seen at once and told at the end of the word. Ctrl+W, T and N stay with the browser.

**Why not `EditContext`.** It is made for this: with it, the browser writes nothing into the page. But only Chromium has it, since version 121. Two ways would have to be right instead of one. When Safari and Firefox have it, both files can use it, without a change in any program.

### C

```c
typedef struct mos_text_range { int32_t start, end; bool caret_first; } mos_text_range;
typedef struct mos_typed { mos_str text; int32_t start, end; } mos_typed;             // text, paste. start is -1 without a selection
typedef struct mos_edited { mos_str text; mos_text_range selection; } mos_edited;     // change, of a field with a selection
typedef struct mos_shortcut { mos_key key; int32_t number; bool run, disabled; mos_str title; } mos_shortcut;
```

- `mos_handler.call` gets `mos_typed` for `text` and `paste`, `mos_drop_items` for `paste` with items, `mos_text_range` for `selection_change`, `mos_edited` for `change` with a selection, and for `copy` a `mos_str *` that it fills. True means that a `paste` was taken, or that there is something to copy.
- For `shortcut` it is called twice. With `run` false it looks for the first command that fits `key`, fills `number`, `disabled` and `title`, and gives true if there is one. With `run` true it runs the command `number`. So the scene can compare several views before one runs.
- The selection is set with `mos_set_i32` and `mos_set_bool`. `MOS_INTERFACE` goes up by one with each step that changes this.
- Programs in C, Rust or Swift that use a component see nothing of this. `copy`, `commands` and `text` are arguments like others in what `bind` makes.

### IR

- `view.rs`: `HandlerEvent::Scene` with the new events. `text` and `paste` carry one or three values: the string, `start`, `end`. The generated wrapper makes the `TextRange`. The wrapper of `change` with a selection runs both handlers.
- `copy: e` is a `Handler` for `EventId::Copy` whose function gives a `string?`. Like every handler it isn't run again when what it reads changes, so it costs nothing until somebody copies.
- `commands: e` is a `Handler` for `EventId::Shortcut` with two functions: `(k: Key) -> (int, string, bool)?`, which gives the first `c` in `e` with `c.fits(k)`, and `(number: int)`, which runs it. If `e` is a list written there, and its parts are names of `computed`, `const` or calls of `Command`, both are written out, and `run` is a known function. This is for the prover and for size.
- `command: c` becomes `commands: [c]`, `on click => { c.run(); … }`, `disabled: … || c.disabled` and the property `CommandKeys`.
- `KeyEdge` of additions 1 is set as for a `TextInput`: on the root view of the component that writes the view with `text` and `selection`. Without `selection`, the edge is the view itself.

## 12 What is appended to the ABI

| Kind | New |
| --- | --- |
| `PropId` | `SelectionStart`, `SelectionEnd` (I32), `CaretFirst` (Bool), `TextFrom` (I32), `Caret` (Bool), `EnterSubmits` (Bool), `CommandKeys` (Str: what assistive technology says, `""` for a command without keys; not set without `command`), all Meaning. `Input` can stand on every view. `Background` can stand on a `Span` |
| `EventId` | `Text`, `Paste`, `PasteItems`, `Cut`, `SelectionChange`, `Copy`, `Shortcut`. The last two can't be written with `on` |
| `InputKind` | `Code`, `Keys` |
| `Anchor` | `Caret` |
| `ProblemKind` | `Places`, `Caret`, `Shortcut` |
| `EventData` | `Typed { text, over: Option<(u32, u32)> }`, `Range { start, end, caret_first }`, `Edited { text, start, end, caret_first }`, `Command(u32)` |
| `Input` of the scene | `Replace { from, to, text }`; `over` in `Compose` |
| `Host` | `copied(node) -> Option<Str>`, `command_for(node, &Key) -> Option<CommandFound { number, title, disabled }>` |
| `mosaic_shell` | `Purpose::Code`; `replace` in `Ime::Preedit`; `enter_submits` and `keyboard` in `TextInput` |

There is no new `ValueKind` and no new `NodeKind`.

## 13 The prover

- `text` can happen when the view is there, isn't `disabled`, isn't behind a modal layer, and something in it can have the focus. `more` is any string, not empty without `over`. For `over`: `0 <= start <= end`, and `end` is at most the end of the last text, if the prover knows its number, or else any number. `slice` cuts at the end, so `EditedText.write` has no case that stops.
- `selection_change`: the same, for any range. `change` of a field with `selection` is one step with both.
- `paste`: any text. With items: any list with at least one.
- `cut`: as a click.
- `command`: as a click, and as below. `commands`: each command that isn't `disabled` can run whenever its view is there and not behind a modal layer. So "nobody can lose the draft without being asked" finds Ctrl+Q too. That another view uses the key first, or that the focus is elsewhere, isn't considered, so such a step is possible and not *certain*. A list that isn't known when it is compiled makes the graph open.
- `copy` changes nothing, so it is nothing.
- What is composed, the caret and `input` are looks. No fact follows from them.
- For `stage.rs`: `text` is played with `Input::Replace`, `commands` with the key.
- Worth proving in the library: for `EditedText` and all `more` and `over` in the text, `selection` is in the text after `write`; for `moved`, `0 <= start <= end`; `undo` after `step` and any change gives the old value; `redo` after `undo` the new one.

## 14 Tests

New in `std/core/test.mos`, on `TestView`, for whatever has the focus:

| | |
| --- | --- |
| `type(text)` | as today: for each letter the key, then the text |
| `compose(text)`, `compose(text, over: …)`, `finish(text)`, `finish()`, `cancel()` | shows it as an input method does, also for a word that is there already; finishes it with another text or as it is; cancels it |
| `paste(text)`, `paste(items: …)`, `copy() -> string?`, `cut() -> string?` | |
| `select(start, end)`, `correct(start, end, text)` | what the system does |
| `Found.selection`, `Found.composed` | |

```mosaic
test "a word is finished in the middle of a line" {
  let view = render Note()
  view.find(.text_field).focus()
  view.press(.home)
  view.compose("に")
  expect view.find(.text_field).value == "Hello"
  view.finish("日本")
  expect view.find(.text_field).value == "日本Hello"
}
```

**Tests that would find real mistakes**

1. *The same as a field.* Random edits, 100,000: letters, clusters of every kind, words, lines, Enter, selecting with keys and pointer, composing, taking words in, corrections, pasting. Once on `TextInput(multiline: true)`, once on a loop over `Text`s with `EditedText`. Text and selection have to be the same after each. In between, a second writer puts text above and moves the selection. In the scene, and in the browser.
2. *`over` tells the truth.* For each `text`: the old text with `more` written over `over` is what a `TextInput` shows. And the table for composing in 3, line by line, on every target.
3. *Marks stay.* The words of a text are bold, italic or plain. A phone takes each of them in, and changes a letter or nothing. Each still has its look.
4. *The page is what the program says.* After each turn in the browser, the text of the page is the program's, element for element, also if the program refuses, changes other lines, or removes the line in which something is composed.
5. *Numbers and places.* `lazy` with 1,000,000 lines, both ends of a selection far away, copy, delete, Control End, and back.
6. *Nothing is typed twice or lost.* Every order of key, text, composing and leaving, for each system: the shells play them in `mosaic_shell/tests` with ibus on X11, the protocol on sway, and the Japanese input methods of Windows and macOS. In a sheet, `日`, `本` and Enter come without a frame between them. A new example `examples/typing.mos` has all four kinds of views and prints what arrives.
7. *Keys find their owner.* For each of 60 keys, each kind of focus, with and without a layer: who hears it, by the order in [6](#6-commands-and-shortcuts). One table that the scene and the browser both read. E in the `Inbox`: with the focus on the second mail, on nothing, and on a button beside the list.
8. *The focus stays.* "Bold", an entry of a layer at the caret, "Next" of the `Finder`: click, and go on typing. Also while something is composed.
9. *The five programs.* `kilo`, `sqlime`, `sheet`, `cells` and `drawing_board` are changed, and their tests stay the same.
10. *Languages.* か, 한 (three steps, each replaces the last), `^` and `e`, Thai, Arabic between English, an emoji of three people, a flag, an accent of its own.

**What a person has to try**, with `examples/typing.mos`: Safari and Firefox with a Japanese input method; an iPhone with Chinese, dictation, a correction, the space bar as a pointer; an Android phone with two keyboards, and "Bold" in the middle of a word; the keyboard at the second tap on a cell; accents by holding a key on a Mac; the emoji panels of Windows and macOS; speaking on Windows; NVDA, VoiceOver and TalkBack reading a line, a letter and a proposal; ibus and fcitx in GNOME and KDE.

## 15 Not added

No program has asked for these, or something else does it.

- **An event for what is being composed.** It would be `on compose(text, selection)`, and rule 7 in 2 would end for views that have it.
- **Colored parts in a `TextInput`**, and marks for spelling. `Text` with `Span`s does it. Browsers don't let a page color a part of a `<textarea>`: `OpaqueRange` is being tried for this in Chromium. A colored copy behind the field breaks lines elsewhere.
- **A switch for the history of a `TextInput`.** With "nothing to undo goes on" the programs have what they need.
- **Formatted text on the clipboard** (HTML), and dragging a part of a text to another program. With the clipboard with types.
- **Shortcuts of two keys** (⌘K, then S), and shortcuts of the whole system (packages, as additions say). Keys that people choose themselves are possible already: `Shortcut` is a value that `storage` keeps. Names such as `Strg` belong to the task `words`.
- **Several carets.** The program can paint more of them. `TextRange` stays one range.
- **Pictures that flow in a line of text.** A picture between paragraphs works with `from`.
- **`mosaic_c` without a scene**: nothing here needs it.

## 16 In which order it is built

Each step leaves everything working, with its tests, its messages and its words in `mosaic explain`, `language.md` 7 and 9, chapters 12 and 13 of the specification, and the skill. The size is in lines without tests.

| Step | What | Crates and folders | Size | After |
| --- | --- | --- | --- | --- |
| 1 | `TextRange`, `EditedText`, `History` in `std/core/editing.mos`, with the 40 questions as tests. `sheet`, `sketch`, `orca`, `sqlime`, `piano_roll` and `drawing_board` use `History` | `std`, `examples` | 150 | |
| 2a | `Shortcut` and `Command` as values: `label`, `Keys(shortcut:)`, `Tooltip`, `MenuItem`, `CommandPalette`. `MenuItem` gets `detail: string` for texts such as the numbers in `uptime`. The fix changes the 45 places with `keys: "…"` | `std`, `mosaic_check`, `mosaic_interp`, `mosaic_rt`, `mosaic_js` (`label`), `examples`, `skills`, `site` | 300 | additions 1 |
| 2b | `command` and `commands`: who hears a key, the focus that stays, what assistive technology says. Then `Button`, `IconButton`, `MenuItem` | `mosaic_abi`, `mosaic_check`, `mosaic_ir`, `mosaic_scene` (`input`, `access`), `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js`, `mosaic_prove`, `std` | 900, of them 120 in JavaScript | 2a, additions 1 and 19 |
| 3 | What arrives: `replace` in `Preedit`, `over` in `Compose`, `Input::Replace`, `told` with its table; the focus before the next key. Programs see one thing: no key is lost after `autofocus` | `mosaic_shell`, `mosaic_rt`, `mosaic_scene` (`edit/change.rs`, `input`), `mosaic_tui` | 250 | |
| 4 | `on text(more)`, `caret`, `input: .code` and `.keys`, painting what is composed, the hidden field, the keyboard at the second tap. Then `kilo`, and `examples/typing.mos` | those of 2b, `mosaic_shell`, `mosaic_tui` | 900, of them 120 in JavaScript | 3, additions 1 |
| 5 | `copy`, `on cut`, `on paste` with a text. Then `sheet` and `cells` | those of 2b, `mosaic_syntax` and `editors` (`on paste(…) if`) | 400 | 4 |
| 6 | `selection` and `enter_submits` for `TextInput` and the fields of the library, `Edited`, `Layer(anchor: .caret)`, undo and copy that go on, `aria-activedescendant` | those of 2b, `mosaic_shell` | 700, of them 100 in JavaScript | 1, 3 |
| 7 | `selection` in texts, `text` with `over`, `from`, `Span(background:)`, in the scene, so in the interpreter, natively and in the terminal, with tests 1 to 3 and 5. On the web, a program with it gets the error "`selection` in texts isn't there in browsers yet" | those of 2b | 2,000 | 1, 4, 5, [struct states](additions.md#17-what-five-translated-programs-asked-for) |
| 8 | The same in the browser. The error goes. Then `sqlime` | `mosaic_js` | 350 in JavaScript | 7 |
| 9 | `on paste(items)`. Then `drawing_board` | those of 2b, `mosaic_shell` | 200 | 5, the clipboard with types (`desktops`), additions 12 |
| 10 | `WM_IME_REQUEST` on Windows, rectangles of a word on iOS, and what people find | `mosaic_shell` | 200 | 7 |

**Side by side.** 1, 2a and 3 touch different things and can begin at once. 2b and 4 both change `input/keys.rs`, `focus.js` and the end of the lists in `mosaic_abi`, so one person does one after the other, or two agree on `plain_key` first. 6 can go beside 4 and 5. Step 7 and 8 need different people, and 8 can be tried long before 7 is finished: **take the page that was tried to Safari, Firefox and an Android phone before anybody writes 7.** The order of keys, `beforeinput` and `compositionend` isn't the same in all browsers, and this is the part that depends most on others. If a browser can't do it, it gets the hidden field, and only `mosaic_js` changes.

**What has to be there from others.** Conditions, own keys and edges of [additions 1](additions.md#1-keys), before 2b and 4. Keys without a focus begin where it was last, and `self.focused` ([additions 19](additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for)), before 2b and 4. A field of a struct in a state is a dependency of its own (additions 17, "To be designed" 5), before 7: without it everything is right, but each movement of the caret computes again whatever reads the text. `Scroll(position:)` ([additions 9](additions.md#9-scrolling-to-a-place)) is only for programs like the `Finder`.

## 17 Decisions to look at

1. **Deleting is `text("", over)`.** One function is a whole editor, and nobody can forget a key. The price is a surprise at first: `on text` runs for Backspace. *Recommended*: without it, every program needs 15 events. The errors `text.over` and `name.unused` explain it where it matters.
2. **The program sets the caret after `text`.** If the runtime did it, history would remember the wrong place, and `()` or spaces after Enter would need an exception. *Recommended*, with `EditedText.write`, and the report `Caret` for those who forget.
3. **Browsers edit the texts themselves (`contenteditable`), and every change is prevented or taken back.** The other way is a hidden field for everything, as Monaco has it: safer with input methods, but without handles, spelling and a real text for screen readers. *Recommended*, but only after the page has run in Safari, Firefox and on an Android phone.
4. **Places are numbers through all texts**, not a name and a number. *Recommended*: `slice`, marks, history and `TextInput` have one type. The price is that whoever writes one string for each paragraph has to add up.
5. **A command is heard in the whole window, but inside of a row only while the focus is in the row.** So Archive in a list never takes the first mail by surprise. *Recommended*. Say it in the guide with the `Inbox`.
6. **`command:` is more than a short form of `on click`**: the view hears the keys, and a press leaves the focus in the text. A button with `on click` takes the focus, as today. *Recommended*: the other rule, that no button ever takes the focus out of a field, is that of macOS, but forms that save `on blur` would change.
7. **Commands come after everything else**, so a view that uses Ctrl+B for itself wins over the window. *Recommended*: additions 17 decided it. Scrolling is the one exception, or else Space would play a video only if the page happens to fit.
8. **Composing that is cancelled brings back what was selected.** Browsers leave it deleted. *Recommended*: nothing is lost, and `TextInput` does it already.
9. **On a phone, a view with `text` alone brings the keyboard only when it is tapped again.** *Recommended*: a sheet can't be read with a keyboard over half of it. In a terminal the first tap costs one more, unless it has the focus from the start.
10. **In a browser on Android, a word arrives when it is finished.** A `TextInput` tells each letter. *Recommended*: a terminal can't take back what it has sent. A counter of letters under a text of one's own is late by a word.
11. **The names** `over`, `from`, `EditedText`, `step`, `caret: true`, `command`. Read the code editor aloud. *Recommended*; `History.step` could also be `remember`.
