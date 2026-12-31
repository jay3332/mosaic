# 9 Input

People use programs with a mouse, a finger, a keyboard, their voice, or a device that reads the screen to them. If you use the components of the library, all of that works. This chapter is about forms, keys, and what to think of when you make something of your own.

## A form

```mosaic
import std.ui.{Button, Checkbox, NumberField, Select, TextField}

struct Draft {
  title: string = ""
  author: string = ""
  pages: int = 200
  genre: string? = none
  is_owned: bool = true
}

export component App {
  state draft = Draft()
  state tried = false
  computed title_error = if draft.title.trim() == "" { "Every book has a title" } else { "" }

  func save() {
    tried = true
    if title_error != "" { return }
    print("Saved ${draft.title}")
  }

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    TextField(
      label: "Title",
      value: bind draft.title,
      error: if tried { title_error } else { "" },
      on submit => save(),
    )
    TextField(label: "Author", value: bind draft.author, hint: "First name first", on submit => save())
    NumberField(label: "Pages", value: bind draft.pages, low: 1, high: 5000)
    Select(
      label: "Genre",
      options: ["Novel", "Essay", "Poetry"],
      name: genre => genre,
      value: bind draft.genre,
    )
    Checkbox(label: "I have it at home", value: bind draft.is_owned)
    Row(justify: .end) {
      Button(use Primary, on click => save()) { "Save" }
    }
  }
}
```

![A form with the fields title, author, pages and genre, a box to check, and a blue button](book-form.png)

- One `struct` holds all of the form. `bind draft.title` changes only this part of it.
- The error is `computed`, so it is always up to date. It is shown only after the first try, because nobody likes to be corrected before they have begun.
- A label stands above its field and stays. A `placeholder` goes away as soon as somebody types, so it can't replace the label.
- `print` writes something for you to read, where you started the program.
- A `Select` opens its list below the field. For a finger on a phone the list comes from the bottom of the screen instead, with larger entries, by itself.
- What is valid can be a type. With `type Email = string where self.contains("@")`, `Email.from(draft.mail)` gives an `Email?`, which is `none` for all else. A function that takes an `Email` then has nothing left to check.

## Pointer

`on click` works on every view. There are more events:

| Event | Happens |
|---|---|
| `click`, `double_click`, `long_press` | The view is pressed: once, twice, for half a second |
| `context_menu` | With the right button, or a long press |
| `hover(inside)` | The pointer comes or goes |
| `drag(d)` | The view is pressed, and the pointer moves |
| `pointer_down(p)`, `pointer_move(p)`, `pointer_up(p)` | The pointer goes down, moves (pressed or not), goes up |
| `wheel(w)` | The wheel or a trackpad moves over it |
| `drop(items: List<DropItem>)` | Files or text are dropped on it. The type has to be there: `on drop(task: Task)` takes a view that carries a `Task` |
| `paste(items)` | Ctrl+V or Command+V, while the focus is in it or nowhere: files, a picture, or text that isn't for a field |
| `increment`, `decrement` | One step more or less is wanted, by an arrow key or a screen reader |
| `focus`, `blur` | The keyboard comes to it or to something inside, or leaves |
| `appear`, `disappear` | It is on the screen for the first time, or is taken away |
| `resize(size)` | It has another size, also the first time |

What is in parentheses comes with the event. Leave it out when you don't need it.

If views stand in each other, only the innermost one with an `on click` is clicked. Most events work like that. `hover`, `focus`, `blur` and those that begin with `pointer_` go to all of them.

A `drag` begins with the press, and tells where the pointer is, also as a part of the view. That is enough for a slider of your own:

```mosaic
import std.ui.{Base}

component PageSlider {
  property page: int
  property pages: int
  event page_change(page: int)
  computed part = Ratio.of(page, pages)

  func go(to: int) { page_change(to.clamp(1, pages)) }

  Box(
    role: .slider,
    label: "Page",
    value_text: "$page of $pages",
    height: 32px,
    align: .start,
    focusable: true,
    cursor: .pointer,
    on drag(d) => go((float(pages) * d.x_ratio).round()),
    on increment => go(page + 1),
    on decrement => go(page - 1),
  ) {
    Box(width: 100%, height: 8px, radius: radius.full, background: color.surface_sunken)
    Box(width: part, height: 8px, radius: radius.full, background: color.accent)
  }
}

export component App {
  state page = 80
  Column(pad: space.xl, gap: space.md, max_width: 480px) {
    Text("Page $page", font: font.heading.numeric)
    PageSlider(page: bind page, pages: 612)
  }
}
```

![The words "Page 80" above a bar that is a little filled](page-slider.png)

`d.x_ratio` is 0 at the start of the view and 1 at its end. The rest is for people without a mouse. `focusable: true` lets the slider have the keyboard: then the keys Up and Right are an `increment`, Down and Left a `decrement`. Where lines begin on the right, Left is the one for more. A screen reader says `role`, `label` and `value_text`.

## A tap that is felt

A phone can give a finger a short tap. Say what has happened, and the phone knows how that feels:

```mosaic
import std.haptics.{haptics}
import std.test.{TestHaptics}
import std.ui.{Button}

component Stars {
  consume haptics
  state count = 3
  func choose(stars: int) {
    count = stars
    haptics.tap(.selection)
  }
  Row(gap: space.sm) {
    for n in 1..5 key n { Button("$n", on click => choose(n)) }
    Text("$count stars")
  }
}

test "each star is felt" {
  let haptics = TestHaptics()
  let view = render Stars() with { haptics }
  view.find(.button, "4").click()
  expect haptics.taps == [.selection]
}
```

- `.selection` is for each step of a choice, `.impact` for something that snaps into place or is at its end, and `.success`, `.warning` and `.error` for how something went.
- Phones have it, a Mac while a finger is on its trackpad, and browsers on Android. Nobody is asked, and elsewhere nothing happens, without a word. So whatever a tap says has to be on the screen, too.
- Leave it for moments that matter. A phone that taps at everything says nothing.

Four controls of the library do it by themselves, as those of the phones do: a `Switch` that is turned, a `Slider` that is brought to one of its ends, and a `PullToRefresh` or a `SwipeRow` that is so far from its place that letting go does something. Only a finger feels it, never somebody with a mouse or a keyboard, and only in programs for phones, not on pages. `provide control_taps = false` in the `app` leaves them all out, or around some views only for these. With `import std.ui.{control_taps}`, that is all.

A thing with `carry` taps as well when a finger has rested on it until it comes loose. There it is as in the rest of the phone, and `control_taps` doesn't change it.

## Carrying things

Cards go to another column, songs into a list, rows up and down. For this you need no `drag`. One view says what it carries, another says what it takes, and Mosaic does what is between:

```mosaic
import std.ui.{Grip}

struct Song { id: int, title: string }

export component Queue {
  state songs = [Song(1, "Blue Train"), Song(2, "So What"), Song(3, "Naima")]
  Column(
    gap: space.xs,
    pad: space.sm,
    radius: radius.md,
    role: .group,
    label: "Next songs",
    when targeted { set background = color.accent_soft },
    on drop(song: Song, before: Song?) if songs.contains(song) =>
      songs.place(song, before: before, by: s => s.id),
  ) {
    for song in songs key song.id {
      Row(carry: song, gap: space.sm, when carried { set shadow = shadow.lg }) {
        Grip(label: "Move ${song.title}")
        song.title
      }
    }
  }
}
```

- `carry: song` makes the row something that can be picked up. With `none` it stays where it is.
- `on drop(song: Song, before: Song?)` takes a `Song` at a place between the others. `before` is the one that it was put in front of, and `none` is the end. The types have to be there, because they decide what fits: a `Task` can't go here. Without `before`, the view takes the song as a whole, as a bin does.
- `songs.place` puts it there, and takes it away from its old place. `by` says what makes two songs the same one.
- `when carried` is the look of what is on its way, `when targeted` that of the view it would go to.
- With `if`, it takes something only while the condition holds. Here it is there for a page with two queues: a song of the other one would be in both. When all lists are in one service, or the parent has them, nothing can be there twice, and you can leave it out.

The others make room, a long list scrolls when you come near its edge, and what is let go in the wrong place goes back. A finger holds the row for half a second, or moves the `Grip` at once. With the keyboard, Enter on the `Grip` picks it up, or Alt with Up or Down in a row. Then the arrow keys look for a place, Enter puts it down, and Escape takes it back. A screen reader says where it is.

A `Tree` and a `Table` do this by themselves as soon as they have an `on move`.

## Keyboard

One view has the **focus**, and gets what is typed. Tab goes to the next one, in the order of your program. Everything with an `on click` can have the focus, and reacts to Enter and Space. A link reacts to Enter only, as in a browser, where Space scrolls the page. In `on click(p)`, `p.kind` says what pressed: `.mouse`, `.touch`, `.pen`, `.keyboard`, or `.assistive` for a screen reader.

`on key(k)` gets each key. `k.is(.right)` asks for a key by its name, and `k.shortcut("s")` for Command+S on a Mac and Control+S elsewhere. With Shift it is another shortcut: `k.shortcut("z", shift: true)`. For the arrow to the next thing in a line, ask `k.leads_on(direction)`: where lines begin on the right, as in Arabic, that is Left. The handler of the view with the focus is asked first, then those of the views around it. The first one that gives `true` has used the key. Only if none has does the key do what it usually does: press the button, go to the next field, scroll.

Letters are different while somebody writes. A letter that is typed into a text field goes to that field, and no view around it hears of it. So a page can use `k.types("n")` for "new", and people can still write an "n" in its search field. If the field itself should treat a character in its own way, give it the handler: `TextField("Tag", value: bind tag, on key(k) if k.types(",") => add())` adds a tag at each comma. Enter, Escape, Tab, Backspace, the arrows and shortcuts still go to the views around first, because a list below a field is moved with them.

Mostly a handler is for some keys only. Then say which with `if`, as many times as you like. If the condition holds, the key is used, and there is no `true` to forget. If it doesn't, the next handler is asked:

```mosaic
import std.input.{Key}

export component Counter {
  state at = 0
  Box(focusable: true, on key(k) if k.is(.escape) => at = 0, on key(k) if let step = way(k) => at += step) {
    "$at"
  }
  func way(k: Key) -> int? = if k.is(.up) { 1 } else if k.is(.down) { -1 } else { none }
}
```

A key that is held repeats. If something should go on for as long as a key is down, begin it in `on key` and end it in `on key_up`. The view that used the key gets `key_up` when the key is let go, and also when the window or the view loses the keyboard before that, so nothing goes on forever:

```mosaic
import std.input.{Key}

export component Horn {
  state is_loud = false
  Column(focusable: true, on key(k) => blow(k), on key_up(_) => is_loud = false) {
    if is_loud { "Toot!" } else { "Hold Space" }
  }
  func blow(k: Key) -> bool {
    if !k.is(.space) { return false }
    is_loud = true
    return true
  }
}
```

A game should also pause when nobody plays it. `window.active` says whether the window has the keyboard, and `window.visible` whether it can be seen: it isn't minimized, and not in a tab or an app in the background. Both work wherever `self.width` does, and in services:

```mosaic
import std.ui.{Button}

export component Game {
  state is_paused = false
  watch window.active {
    if !window.active { is_paused = true }
  }
  Column(gap: space.md) {
    Text(if is_paused { "Paused" } else { "Run!" })
    if is_paused {
      Button(on click => is_paused = false) { "Go on" }
    }
  }
}
```

On a phone, `window.visible` becomes false before the system stops your app. So a `watch` is the place to put into `storage` what shouldn't be lost. In a test, `view.hide()` and `view.show()` do what a person does who goes to another app and comes back.

A game or a film also wants the whole screen, and a film that the screen doesn't go dark while nobody touches anything:

```mosaic
import std.ui.{Button}

export component Film {
  consume window
  state is_playing = false
  Column(gap: space.md) {
    Button(on click => is_playing = !is_playing) {
      if is_playing { "Pause" } else { "Play" }
    }
    Button(on click => window.set_full_screen(!window.full_screen)) {
      if window.full_screen { "Leave full screen" } else { "Full screen" }
    }
    if is_playing { Awake() }
  }
}

component Awake {
  consume window
  state note = ""
  mount {
    note = match await window.keep_awake() {
      case unsupported => "This device turns the screen off by itself."
      case refused => "The screen may go dark: the system saves power."
    }
  }
  if note != "" { Text(note) }
}
```

- A person can leave full screen without your program, so ask `window.full_screen` for what is so. `await window.set_full_screen(true)` is `false` where it doesn't work: in a terminal, in browsers on iPhones, and in any browser when nobody has just pressed something.
- `window.keep_awake()` waits, and as long as it waits, the screen stays on. It ends with its component, so `if is_playing { Awake() }` is all that it needs. If it gives something, the screen may go dark, and the answer says why.

If nothing has the focus, the outermost view of the program gets the keys. So that is the place for shortcuts of the whole program:

```mosaic
import std.ui.{Base}

export component App {
  state books = ["Emma", "Dune", "Kindred"]
  state chosen = 0

  Column(
    width: .fill,
    height: .fill,
    pad: space.xl,
    gap: space.xs,
    on key(k) {
      if k.is(.down) {
        chosen = min(chosen + 1, books.count - 1)
      } else if k.is(.up) {
        chosen = max(chosen - 1, 0)
      } else if k.shortcut("b") {
        books.push("New book ${books.count + 1}")
      } else {
        return false
      }
      return true
    },
  ) {
    for (i, book) in books.enumerated() key book {
      Row(
        pad: space.sm,
        radius: radius.sm,
        selected: i == chosen,
        when selected {
          set background = color.accent_soft
          set color = color.on_accent_soft
        },
      ) { Text(book) }
    }
    Text("Arrow keys choose, Ctrl+B adds one", font: font.caption, color: color.text_muted)
  }
}
```

![Three titles below each other, the first one on a blue ground, and a small gray line about keys](book-keys.png)

Something that has a name, a button and a shortcut is a **command**. Write it once, and give it to the button. The button then has its text, runs it, hears its keys, and can't be pressed while the command is `disabled`:

```mosaic
import std.input.{Command, Shortcut}
import std.ui.{Button, TextField}

export component Note {
  state text = ""
  state saved = ""
  computed save = Command("Save", keys: Shortcut("s"), disabled: text == saved, run: () => saved = text)
  computed clear = Command("Clear", keys: Shortcut.key(.f8), run: () => text = "")

  Column(gap: space.md, commands: [clear]) {
    TextField(label: "Note", value: text, on change(new) => text = new)
    Button(command: save)
    Text("Saved: $saved")
  }
}
```

Ctrl+S now works wherever the focus is, also while somebody types in the field. A click on the button leaves the focus there, so one can go on typing. A field that stores its text `on blur`, such as a `TimeField`, does that before the command runs: it gets a `blur` and a `focus`, though the focus never leaves it. `clear` has no button. `commands: [clear]` lets its keys be heard as long as the view is there.

A button in a list has the same shortcut in each row. So if the row itself can have the focus, for example because it has an `on click`, only the row with the focus hears the keys. That is how `Shortcut.types("e")` archives the mail that somebody has gone to with the arrows.

`IconButton` and `MenuItem` take a `command` too, and `CommandPalette` a list of them. The entries of a menu are only there while it is open. So give their commands to `commands` as well.

A letter alone, such as `Shortcut.types("e")`, belongs in a row or a list that can have the focus. In `commands` around everything it runs wherever the focus is, and somebody who talks to the computer, or hits a key by mistake, does something without knowing it. For the whole window take `Shortcut("e")`, or let people turn the letters off.

A field where people type, also a `CodeField`, keeps the keys that type and edit: letters, digits and signs, Space, Backspace and Delete, the arrows, Home and End, Ctrl+A, C, X and V, Ctrl+Z and Y while there is something to undo or to do again, and Enter if something listens to `on submit`. So `Shortcut.types("e")` does nothing while somebody types, and a `CodeField` drops a letter that has no place in its code instead of giving it to a command. All other keys reach the commands: Ctrl+S, F5, Escape.

A text field keeps to itself what is selected in it. A program that works on that, as with a button for bold text, asks for it with `selection`:

```mosaic
import std.input.{Command, Shortcut, TextRange}
import std.ui.{Button, TextArea}

export component Letter {
  state text = "Dear Ana"
  state selection = TextRange()

  func bold() {
    let more = "**${text.slice(selection.start, selection.end)}**"
    text = "${text.slice(0, selection.start)}$more${text.slice(selection.end)}"
    selection = selection.after(more)
  }

  Column(gap: space.md) {
    TextArea(label: "Letter", value: bind text, selection: bind selection)
    Button(command: Command("Bold", keys: Shortcut("b"), run: bold))
  }
}
```

The caret is then always where `selection` says, so a function that changes the text says where it goes: `selection.after(more)` is behind what was written. `Layer(anchor: .caret)` opens a list right there, and the focus stays in the field. [`mentions.mos`](../../examples/mentions.mos) names people that way, after an `@`.

- `k.types("b")` asks for a letter alone, without Command or Control. While somebody writes in a field, only a handler on that field gets it. For something that should also work from inside of a field, use a `k.shortcut(…)`.
- A button that turns itself off or goes away when it is pressed loses the focus, and then nothing has it. The views around it get a `blur`: a game that pauses `on blur` pauses when its own "Play" button goes away. The next Tab goes on from there, also after `focus.clear()`, or when a dialog has deleted the row that it was opened from.
- `focus_group: .vertical` on a container makes a list one stop for Tab, and the arrow keys go through what is inside. Menus, tabs and tables of the library do that. For tiles in rows and columns, take `.both`: then each arrow goes where it points. If a row can be pressed and has buttons in it, give the row a `focus_group: .horizontal` of its own: F2 goes to the buttons, Escape back to the row, and Tab stops only at the buttons of the row that it has come to. In a grid of your own, give the cells `role: .cell`. Then `Segments` or a `RadioGroup` in one doesn't become a stop for Tab in every row.
- `focus.to("name")` moves the focus to the view with `id: "name"`: to the first field with a mistake, or to what comes after such a button. `focus` is a service: write `consume focus` in the component, as in [the next chapter](10-shared-state.md).
- The ring around what has the focus is there for a reason. Don't take it away.

## Gamepad

On a television, or on a computer beside it, somebody has a gamepad in the hands and no keyboard. One line in the first component of a program lets it do what the arrow keys, Enter and Escape do:

```mosaic
import std.gamepad.{gamepad}
import std.ui.{Button}

export component Films {
  consume gamepad
  state chosen = ""

  mount { await gamepad.as_keys() }

  Column(gap: space.md) {
    Row(gap: space.md) {
      for name in ["Tides", "Lanterns", "Salt"] key name { Button(name, on click => chosen = name) }
    }
    if chosen != "" { Text("Now playing: $chosen") }
    for pad in gamepad.pads { Text("${pad.name}: choose with ${pad.sign(.south)}") }
  }
}
```

The cross and the left stick go from view to view, the lowest of the four buttons presses, and the right one goes back. The shoulder buttons are Tab and Shift+Tab, which lead past a slider or a list that uses the arrows itself. This doesn't come by itself, because in a game the same button jumps. A game calls `as_keys` in its menu, and it ends when the menu goes away.

A game asks how the gamepad is held, once for each picture:

```mosaic
import std.gamepad.{gamepad}
import std.num.{float2}

export component Ship {
  consume gamepad, clock
  state at = float2(100, 100)
  state is_firing = false

  mount {
    while true {
      let time = await clock.frame()
      let pad = gamepad.read()
      at += pad.left * (300 * (time / 1s))
      is_firing = pad.holds(.south)
    }
  }

  Text("${at.x.round()}, ${at.y.round()}${if is_firing { " fires" } else { "" }}")
}
```

- **Buttons have places and no letters**: `.south`, `.east`, `.west` and `.north`, `.left_shoulder`, `.right_trigger`, `.menu` and so on. The lowest one is `A` on one gamepad, `B` on another and `✕` on a third. `pad.sign(.south)` is what this one has.
- A stick that nobody touches gives exactly 0, though the real one never stands quite still.
- `await gamepad.listen(press => …)` in a `mount` hears each press, for a program that isn't a game.
- `gamepad.problem` says why there are none: `.unsupported` in a terminal, and `.refused` if the system doesn't let the program read them, as on Linux for somebody who isn't at the computer itself. A browser shows a gamepad only after somebody has pressed a button of it, so ask for that.
- `gamepad.rumble(strong: 1, time: 300ms)` shakes those that can. `pad.can_rumble` says which ones, and on a Mac and an iPhone there are none so far.
- In a test, `TestGamepad` is one: `pad.press(.south)`, `pad.tilt(left: float2(1, 0))`, `pad.connect("DualSense", kind: .playstation)`. `pad.hold(.south)` keeps a button down until `pad.let_go_of(.south)`. `mosaic try` presses one with `pad south`, and holds it with `hold pad south; wait 500ms; release pad south`.

## For everybody

About one person in six has a disability, and everybody has one sometimes: a broken arm, bright sun, a child asleep. Mosaic insists on the most important things and does others by itself.

- **Everything that can be pressed has a name.** It is the text inside, or `label: "Close"`. A `Box`, a `Row` or an `IconButton` that has none is a mistake, and the program isn't built. `mosaic tree` finds a `Button` that has none.
- **Pictures have a `label`,** or say `label: .decorative`.
- **`role` says what something is,** when it isn't a button: `role: .slider`, `role: .tab`, `role: .list`. Library components have the right ones.
- **`live: .polite`** on a text that changes by itself, such as "3 results", has it read aloud by a screen reader. What isn't on the screen is said with `window.announce("Moved to Done")`, after `consume window`.
- **Color is never the only sign.** Beside the red there is a word or an icon.
- **What works with the pointer works with the keyboard.** `mosaic tree` lists what doesn't.

To hear what a person hears who can't see the screen, look at `view.spoken` in a [test](14-tests.md).

## Gestures of your own

`drag` and `long_press` are enough most of the time. For anything else, a `gesture` describes step by step what counts:

```mosaic
import std.drawing.{Point}
import std.input.{claim}
import std.ui.{IconButton}

gesture SwipeAway(distance: px = 80px) {
  event done()
  state from: Point = .zero

  when idle {
    on pointer_down(p) {
      from = p.position
      go pressed
    }
  }
  when pressed {
    on pointer_move(p) {
      if (p.position.x - from.x).abs() > 10px {
        claim()
        go moving
      }
    }
    on pointer_up => go idle
  }
  when moving {
    on pointer_up(p) {
      if (p.position.x - from.x).abs() > distance { done() }
      go idle
    }
  }
}

export component App {
  state books = ["Emma", "Dune", "Kindred"]

  Column(pad: space.xl, gap: space.sm, max_width: 400px) {
    for book in books key book {
      Row(
        use SwipeAway(on done => books.remove_where(b => b == book)),
        pad: space.sm,
        gap: space.sm,
        background: color.surface_raised,
        radius: radius.md,
      ) {
        Text(book, fill: true)
        IconButton(
          use Small,
          icon: .x,
          label: "Remove $book",
          on click { books.remove_where(b => b == book) },
        )
      }
    }
  }
}
```

![Three titles on white fields, each with a small cross](swipe.png)

It is a small machine with **phases**. The first one, `idle`, is where it waits. `go` changes to another. In `pressed` it isn't clear yet whether this becomes a click or a swipe. When the finger has moved ten pixels to the side, it is a swipe: `claim()` takes the press for this gesture alone, so nothing scrolls and no click follows.

There is a button with a cross, too. Not everybody can swipe, and nobody can see that it is possible.

A phase can also hear `hover`, `key` and `wheel`. The last two can have a condition, and only if it holds are they used: `on wheel(w) if w.modifiers.control => …` leaves every other turn of the wheel to the page, which scrolls.

This shows how a gesture is made. For the rows of a list there is `SwipeRow`, which shows actions behind the row and has a menu with the same ones. As the `row` of a `RowList` it gets along with `on select`: a press opens the row, and a swipe doesn't.

## Two fingers

A picture, a plan or a wide table that people want to see more closely goes into a `Zoomable`:

```mosaic
import std.ui.{Zoomable}

export component App {
  Column(pad: space.xl, max_width: 600px) {
    Zoomable(label: "Seats in the hall", height: 260px) {
      Column(size: 100%, align: .center, justify: .center, gap: space.xs) {
        for row in ["A", "B", "C", "D", "E", "F"] {
          Text((1..12).map(seat => "$row$seat").join("  "), font: font.small)
        }
      }
    }
  }
}
```

For a picture, that is `Image(asset("plan.png"), label: …, size: 100%, fit: .contain)` in it.

Two fingers enlarge it, on a screen or a trackpad, and so do the wheel with Control or Command, a double click, two buttons in its corner, and the keys `+`, `-` and `0`. Once it is enlarged, a finger, the mouse and the arrow keys move it.

A map or a canvas that draws for itself takes the gesture behind it, `Pinch`, and keeps a `Zoom`:

```mosaic
import std.drawing.{Canvas, Point, Size}
import std.ui.{Button, Pinch, Zoom}

const stars = [Point(80px, 60px), Point(130px, 90px), Point(190px, 70px), Point(230px, 120px)]

draw Sky(zoom: Zoom, tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    canvas.translate(zoom.offset)
    canvas.scale(zoom.times)
    for star in stars { canvas.fill_circle(star, 2px, tint) }
  }
}

export component App {
  state zoom = Zoom()

  Column(pad: space.xl, gap: space.md, align: .start) {
    Box(
      role: .image,
      label: "Four stars",
      size: 300px,
      clip: true,
      use Pinch(pulls: .both, on change(p) => zoom = zoom.after(p, most: 20)),
    ) { Sky(zoom: zoom, tint: color.accent, size: 100%) }
    Row(gap: space.sm) {
      Button(on click => zoom = zoom.by(1.5, at: Point(150px, 150px), most: 20)) { "Closer" }
      Button(on click => zoom = Zoom()) { "Back" }
    }
  }
}
```

`after` keeps what is between the fingers where it is. Without `pulls`, one finger is left to the page. Not everybody has two fingers or a wheel, so the buttons do the same.

---

[Look](08-look.md) · [Contents](README.md) · Next: [Shared state](10-shared-state.md)
