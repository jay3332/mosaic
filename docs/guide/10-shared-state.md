# 10 Shared state

So far each state belonged to a component. When it goes away, the state is lost. Some things belong to the whole program: the books, who is signed in, what is in the cart. They live in a **service**.

## A service of your own

```mosaic
import std.ui.{Badge, Button, Checkbox, Heading}

struct Book {
  id: int
  title: string
  is_read: bool = false
}

service library {
  state books: List<Book> = [Book(id: 1, title: "Emma"), Book(id: 2, title: "Dune")]
  computed left = books.count_where(book => !book.is_read)

  func add(title: string) { books.push(Book(id: books.count + 1, title: title)) }
  func toggle(id: int) {
    for (i, book) in books.enumerated() {
      if book.id == id { books[i].is_read = !book.is_read }
    }
  }
}

component Header {
  consume library
  Row(gap: space.sm) {
    Heading("Books", fill: true)
    Badge("${library.left} to read", tone: if library.left == 0 { .success } else { .accent })
  }
}

component BookList {
  consume library
  Column(gap: space.sm) {
    for book in library.books key book.id {
      Checkbox(label: book.title, value: book.is_read, on change(_) => library.toggle(book.id))
    }
    Row {
      Button(on click => library.add("Another book")) { "Add" }
    }
  }
}

export component App {
  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    Header()
    BookList()
  }
}
```

![A title with a small blue label "2 to read", below it two books to check and a button](library-service.png)

`Header` and `BookList` know nothing of each other. Both write `consume library` and get the same service. When a book is read in the list, the number in the header changes.

A service has `state`, `computed` and functions, like a component, but shows nothing. **Only its own functions can change its state.** Others can read it and call the functions. If a book is wrong, you know where to look: in thirty lines, and not in the whole program.

`consume` has a second use. It is a list, at the beginning of each component, of everything that reaches in from outside. There is no other way in.

> **When to use one?** For what really belongs to the whole program. If two components side by side need a value, give it to the one around both, and pass it on as a property. That is easier to follow.

## Keep it for the next time

`storage` is a service that comes with Mosaic. It keeps values under a name, on this device, for the next start:

```mosaic
import std.ui.{Button, Checkbox, IconButton, TextField}

struct Book {
  id: string
  title: string
  is_read: bool = false
}

service library {
  consume storage, random
  state books: List<Book> = storage.load("books") ?? []

  func add(title: string) { books.push(Book(id: random.id(), title: title)) }
  func set_read(id: string, is_read: bool) {
    for (i, book) in books.enumerated() {
      if book.id == id { books[i].is_read = is_read }
    }
  }
  func remove(id: string) { books.remove_where(book => book.id == id) }

  watch books { storage.save("books", books) }
}

export component App {
  consume library
  state draft = ""

  func add() {
    if draft.trim() == "" { return }
    library.add(draft.trim())
    draft = ""
  }

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    Row(gap: space.sm) {
      TextField(
        label: "New book",
        hide_label: true,
        placeholder: "A title",
        value: bind draft,
        fill: true,
        on submit => add(),
      )
      Button(use Primary, on click => add()) { "Add" }
    }
    for book in library.books key book.id {
      Row(gap: space.sm) {
        Checkbox(
          label: book.title,
          value: book.is_read,
          fill: true,
          on change(v) => library.set_read(book.id, v),
        )
        IconButton(icon: .trash, label: "Remove ${book.title}", on click => library.remove(book.id))
      }
    }
  }
}
```

![A field and a button, and below it the books that were there the last time](library-kept.png)

- `storage.save` keeps any plain value, and `storage.load` gives it back. The first time there is none, and `?? []` says what to take then. The keys of a map have to be strings, integers or enums without payloads. Keep a map with other keys as `map.entries`, a list of pairs, and make it a map again with `Map.from(pairs)`.
- What is kept outlives your program as it is today. If you give `Book` a new field, give the field a default, or the books from before don't fit any more. `load` gives `none` for what doesn't fit and prints why, and the next `save` keeps the old text under `"books.old"`.
- `storage.set` and `storage.get` do the same with a text as it is. The text of a value is JSON, as `json.encode` writes it.
- `watch books { … }` runs each time after `books` has changed. No matter which function changed it: it is kept.
- What is kept belongs to the `id` of the app ([chapter 19](19-shipping.md)). Two programs on one site don't see each other's, and with another `id`, a program begins with nothing.
- If the program runs twice, or the page is open twice, `await storage.changed("books")` waits until the other one has written something. Read the value again then.
- `random.id()` gives a name that no other book has. Counting would give the same number twice after something was removed.

`watch` is for things *outside* of the program's own values: keeping, sending, playing a sound. If you want to use it to set another state, a `computed` is almost always better.

## Secrets

`storage` is a plain file, and every program of the same person can read it. A token that a server has given to somebody who has signed in belongs where the system keeps its own passwords. That is what `secrets` is for:

```mosaic
import std.secrets.{SecretError, secrets}
import std.ui.{Button}

service account {
  consume secrets
  state token: string? = none
  state problem: SecretError? = none

  async func start() {
    match await secrets.get("token") {
      case ok(found) => token = found
      case error(why) => problem = why
    }
  }

  async func signed_in(new: string) {
    token = new
    if let .error(why) = await secrets.set("token", new) { problem = why }
  }

  async func sign_out() {
    token = none
    let _ = await secrets.remove("token")
  }
}

export component App {
  consume account
  mount { await account.start() }
  Column(pad: space.xl, gap: space.md) {
    if account.token == none {
      Button("Sign in", on click => account.signed_in("a token of the server"))
    } else {
      Text("You are signed in.")
      Button("Sign out", on click => account.sign_out())
    }
    if account.problem != none { Text("You will have to sign in again next time.") }
  }
}
```

- `get`, `set` and `remove` wait, because the system may ask the person first. All three can fail. `.unsupported` says that there is no safe place, `.locked` that somebody has to unlock it, and `.refused` that the person said no. `.failed(message)` is anything else.
- **Nothing is written elsewhere** when it fails, and the old text is still there. So say that people have to sign in again next time, as above.
- It is the keychain on macOS and iOS, the keystore on Android, the keyring of the desktop on Linux, and a file on Windows that only this person can decrypt. On Windows and Linux, other programs of the same person can still get at it. It is safe from other people, and from whoever finds the disk.
- **A page has no such place**, because every script in it can read whatever the page can. There it is always `.unsupported`. Let your server answer the sign-in with a cookie that has `HttpOnly`, `Secure` and `SameSite`: the browser sends it along, and no script sees it.
- `mosaic try`, `mosaic why`, `print` and the message of a program that stops show `•••` in its place, also inside of another text such as `"Bearer $token"`, though not in a page, which never keeps one. That holds from four characters on, and for shorter ones only where they stand alone. What you compute from it isn't hidden.
- Names aren't secret, so no address of a person belongs into one. For bytes there is `data.base64()`.

In a test, it is empty and works. `TestSecrets(fails: .unsupported)` of `std.test` is a computer without a place for secrets.

## Take it back

`History<T>` is a value that can go back to what it was. Call `step()` before a change, and `undo()` brings back what was there:

```mosaic
import std.input.{Command, History, Shortcut}
import std.ui.{Button, Checkbox}

struct Item {
  name: string
  is_done: bool = false
}

export component Shopping {
  state items: History<List<Item>> = History([Item("Bread"), Item("Milk"), Item("Apples")])
  computed undo = Command("Undo", keys: Shortcut("z"), disabled: !items.can_undo, run: () => items.undo())
  computed redo = Command(
    "Redo",
    keys: Shortcut("z", shift: true),
    more_keys: [Shortcut("y")],
    disabled: !items.can_redo,
    run: () => items.redo(),
  )

  func set_done(at: int, is_done: bool) {
    items.step()
    items.value[at].is_done = is_done
  }

  func clear_done() {
    items.step()
    items.value.remove_where(item => item.is_done)
  }

  Column(pad: space.xl, gap: space.lg, commands: [undo, redo]) {
    for (i, item) in items.value.enumerated() key item.name {
      Checkbox(label: item.name, value: item.is_done, on change(v) => set_done(i, v))
    }
    Row(gap: space.sm) {
      Button(command: undo)
      Button(command: redo)
      Button(disabled: !items.value.any(item => item.is_done), on click => clear_done()) {
        "Remove what is done"
      }
    }
  }
}

test "what was removed comes back" {
  let view = render Shopping()
  view.find(.checkbox, "Milk").click()
  view.find(.button, "Remove what is done").click()
  expect !view.has(.checkbox, "Milk")
  view.shortcut("z")
  expect view.find(.checkbox, "Milk").checked == true
  view.shortcut("z")
  expect view.find(.checkbox, "Milk").checked == false
  expect view.find(.button, "Undo").disabled
}
```

- **One step is what a person sees as one change.** "Remove what is done" is one, however many things go. For something that is dragged, call `step()` when it begins, and not for each movement.
- **What is in one history goes back together.** Leave out what nobody wants to undo, such as which page is open or what is selected.
- A new change ends what could be redone.
- To know whether something has to be saved, compare: `items.value != saved`. After an undo back to the saved state, there is nothing to save any more.
- It keeps 200 steps. They cost little memory, because only what has changed is there twice.
- A `TextField` has an undo of its own, and Ctrl+Z in it goes to that one first. If its text is part of what your own "Undo" takes back, `step_text` finds out what was typed, so each word is one step: `on change(new) { note.step_text(note.value, new); note.value = new }`. In a table or a form with one history for several fields, say which one it is, so that a word never goes on in the next field: `orders.step_text(order.customer, new, field: "customer ${order.id}")`.
- `TextChange.between(old, new)` says what was written over which characters, for a server that wants to hear only that.
- For a text that your program edits itself, `History<EditedText>` makes one step of each word: `text.step(more, over)`, then `text.value.write(more, over)`.

## Services that come with Mosaic

| Service | For |
|---|---|
| `clock` | What time it is, the date of today, and waiting |
| `random` | Chance, and names for new things. For what nobody may guess, such as a key, there is `random.secret()` |
| `http` | Talking to servers |
| `storage`, `files` | Keeping things |
| `secrets`, from `std.secrets` | Keeping a [token](#secrets), where the system keeps its own |
| `clipboard`, `share`, `notifications` | What their names say |
| `router`, `window`, `focus` | Where in the program you are |
| `system`, `log` | On what it runs; notes for you |
| `socket`, from `std.sockets` | A server that [stays connected](11-async.md#stay-connected) |
| `player` and `sounds`, from `std.media` | [Music and short sounds](11-async.md#play-something) |
| `microphone`, from `std.media` | [What somebody says](11-async.md#record-something) |
| `camera`, from `std.media` | [What the camera sees](11-async.md#see-something) |
| `location`, from `std.location` | [Where the device is](11-async.md#where-the-device-is) |
| `haptics`, from `std.haptics` | [A tap that a finger feels](09-input.md#a-tap-that-is-felt) |
| `speech`, from `std.speech` | [Reading a text aloud](11-async.md#read-a-text-aloud) |
| `gamepad`, from `std.gamepad` | [Gamepads](09-input.md#gamepad), in games and on televisions |
| `cli`, from `std.cli` | The words, the input and the output of a [program for the command line](21-command-line.md) |

Some of these can fail, and say so:

- `await clipboard.write_text(text)` is `false` when the text isn't in the clipboard afterwards. Browsers allow it only right after a press, so don't wait for something else before it. Say "Copied" only when it is `true`.
- `await clipboard.write_picture(data)` does the same with the bytes of a PNG file, and `await clipboard.read_picture()` gives those of the picture that was copied last, or `none`. For Ctrl+V and Command+V there is `on paste(items)`, for which no browser asks the person. A text goes into the field that has the focus, and a picture comes as `case picture(data)`. The cells of a spreadsheet bring both, a text and a picture of themselves, and count as a text: a button with `read_picture()` gets the picture then. The bytes come from another program and can be anything, so read them with `image.decode(data)`, which says what is wrong with them.
- `await notifications.request()` asks the person for permission and is `true` when the program has it. Call it first in the handler of the button that turns messages on, because a browser doesn't ask at any other time.
- `await notifications.show("Ann", text: "Hello!", to: "/chats/7")` shows a message, and is `false` when nobody sees it. A click on it brings your program to the front and opens the [page](12-screens.md) in `to`, without any code for that.
- `await notifications.ask("Tea is ready", buttons: ["5 more minutes"], to: "/timers")` shows one with up to three buttons, and waits for the answer: `.button(0)` for the first button, `.opened` for a click on the message, `.closed` when it is gone, `.refused` when nobody sees it. Some systems show no buttons, so the page in `to` should have the same choice.
- `await notifications.schedule("Tea", text: "It is ready", at: clock.now() + 3min, id: "tea")` shows a message later, and `notifications.withdraw("tea")` takes it back. The answer comes at once and says who will do it: `.by_system`, also if your program has ended by then; `.while_running`, so tell people to leave it open; or `.refused`. Phones, Windows and installed programs on a Mac have something for it. On Linux, in browsers and in terminals the program has to run.
- `storage.problem` is `none` as long as everything can be kept. `if storage.problem != none { Text("Your changes can't be saved on this device.") }` in a view appears and goes by itself.

Everything that makes a program behave differently today than yesterday is a service: time, chance, the network, files. That is on purpose. Whoever uses one says so with `consume`, and a [test](14-tests.md) can put something else in its place.

A function outside of a component says it with `needs`:

```mosaic
import std.ui.{Base}

func greeting() -> string needs { clock } {
  return match clock.time().hour {
    case 5..11 => "Good morning"
    case 12..17 => "Good afternoon"
    case _ => "Good evening"
  }
}

export component App {
  consume clock
  state words = greeting()
  Box(width: .fill, height: .fill, align: .center) { Text(words, font: font.title) }
}
```

![A greeting in the middle of the window](greeting.png)

## Files

`files` reads and writes files. A program finds them by their paths, or somebody chooses them:

```mosaic
import std.test.{TestFiles}
import std.ui.{Button, Callout}

component OpenNote {
  event open(name: string, text: string)
  consume files
  state problem = ""

  async func choose() {
    let file = (await files.choose(types: ["txt", "md"])).first else { return }
    match await files.read(file.path) {
      case ok(text) => open(file.name, text)
      case error(e) => problem = "${file.name}: ${e.message}"
    }
  }

  Column(gap: space.sm) {
    Button(on click => await choose()) { "Open a note…" }
    if problem != "" { Callout(text: problem, tone: .danger) }
  }
}

test "a note is opened" {
  let files = TestFiles(["notes/milk.txt": "Buy milk".to_bytes()], chosen: ["notes/milk.txt"])
  let view = render OpenNote() with { files }
  view.find(.button, "Open a note…").click()
  expect view.events == [.open("milk.txt", "Buy milk")]
}
```

- **A `File` is not what is in it.** It has a `path`, a `name`, a `size`, the time when it was `changed`, and `is_folder`. Nothing is read before you ask for it, so somebody can choose a film of 8 GB. `on drop(items: List<DropItem>)` gives a `.file(file)` of the same kind.
- `files.entries("notes")` lists what is in a folder, and `files.entry(path)` tells what is at a path. `make_folder`, `move` and `copy` do what they say. The last two never overwrite something: then they give `.error(.already_exists)`.
- `files.choose_folder()` asks for a folder. `files.choose_place("note.txt")` asks where a file is to be, and then you write to its path, also the next time that somebody presses "Save". In Safari and Firefox it is always `none`, because pages can't write there. `files.save_as` works everywhere, and is a download on the web.
- **Large files** are read in parts: `files.read_part(path, from: at, to: at + 4mb, whole_lines: true)`. No line is cut, and the next part begins at `at + 1b * part.count`. `files.append` writes at the end.
- **For a library in C** that opens files itself, `await files.whole_path("notes.db")` is the path from the top of the disk. The library doesn't know where the folder of your app is.
- `await files.changed(path, since: file)` ends when the file isn't as it was then. With that and `read_part`, a program can follow a log that grows.

On the web, a path belongs to a storage of the browser that only your site sees, and there to your program, except for what somebody has chosen. In a test, `TestFiles` is a disk in memory. `chosen` are the paths that somebody chooses in it.

## A value for a part of the screen

Sometimes all views in one place should know something, but not the whole program: that they are in a narrow list, or which language is spoken here. You could hand it through every component on the way. A **context** saves you that:

```mosaic
import std.ui.{Base}

context compact: bool = false

component BookLine {
  property title: string
  consume compact
  Row(pad: if compact { space.xs } else { space.md }, gap: space.sm, border_bottom: color.line) {
    Icon(.book_open, size: if compact { 14px } else { 20px })
    Text(title, font: if compact { font.small } else { font.body })
  }
}

export component App {
  Row(pad: space.xl, gap: space.xl, align: .start) {
    Column(width: 200px) {
      BookLine(title: "Emma")
      BookLine(title: "Dune")
    }
    provide compact = true {
      Column(width: 200px) {
        BookLine(title: "Emma")
        BookLine(title: "Dune")
      }
    }
  }
}
```

![The same two titles twice, on the left with much room, on the right small and close](compact.png)

`context` declares it with a value that holds when nobody says otherwise. `provide` gives another one to everything inside of its braces. `consume` reads it.

Three things to know:

- Often there is no value that is right when nobody says one. Then leave it out, `context currency: string`, and Mosaic reports every place where nothing provides it. For the whole app, one line in the `app` is enough: `provide currency = "EUR"`. A test gives it with `render Price(amount: 3) with { currency: "EUR" }`.
- `provide` is for the components inside. The component that writes it still reads the value from around itself, also between the braces, and Mosaic warns there.
- A context changes together with the views, as a property does. If `on click` changes the state behind `provide compact = is_small { … }`, `compact` still has the old value in that handler. Read the state itself, `is_small`, if you need the new one at once.

---

[Input](09-input.md) · [Contents](README.md) · Next: [Time and network](11-async.md)
