# 11 Time and network

Some things take time: an answer from a server, a file, a pause. A program must not stand still while it waits. In Mosaic, waiting is one word.

## Wait a moment

```mosaic
export component App {
  consume clock
  state words = "Ready?"
  state is_running = false

  Column(pad: space.xl, gap: space.lg, align: .start) {
    Text(words, font: font.title)
    Button(
      use Primary,
      busy: is_running,
      on click {
        is_running = true
        for number in [3, 2, 1] {
          words = "$number"
          await clock.sleep(1s)
        }
        words = "Read!"
        is_running = false
      },
    ) { "Start" }
  }
}
```

![The word "Ready?" and a blue button](countdown.png)

`await` waits for something, and the program goes on in the meantime: the screen shows each number, and other buttons work. The handler continues where it was, with all its values.

`busy: is_running` shows a small wheel in the button and ignores clicks, so nobody starts it twice.

If the component goes away while something is waiting, the waiting ends too. You don't have to clean up.

## Ask a server

What comes from a server can fail. A function that may fail says so in its result: `Result<Book, HttpError>` is either `.ok` with a book, or `.error` with what went wrong.

```mosaic
struct Book {
  title: string
  number_of_pages: int = 0
}

async func load_book(isbn: string) -> Result<Book, HttpError> needs { http } {
  let answer = await http.get("https://openlibrary.org/isbn/$isbn.json")?
  return json.decode<Book>(answer.body).map_error(e => .failed(e.message))
}

component BookFacts {
  property isbn: string
  consume http
  async computed book = load_book(isbn)

  match book {
    case loading => Skeleton(rows: 2)
    case failed(e) => ErrorNote(message: e.message, on retry => book.reload())
    case ready(found) => Column {
      Text(found.title, font: font.heading)
      Text("${found.number_of_pages} pages", color: color.text_muted)
    }
  }
}

const isbns = ["9780061054884", "9780441172719"]

export component App {
  state isbn = isbns[0]

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    Segments(label: "Number of the book", options: isbns, name: i => i, value: bind isbn)
    BookFacts(isbn: isbn)
  }
}
```

![Two long numbers to choose from, and below them a title and a number of pages](book-facts.png)

- `async func` is a function that may wait.
- The `?` after the call means: if it failed, give the failure to whoever called me. After it, `answer` is certain. An answer with a status such as 404 has failed, too.
- `json.decode<Book>` makes a `Book` of the text that came. It takes the parts whose names it knows, and ignores the rest. If the text can't be read, `map_error` makes an `HttpError` of the reason, so there is only one kind of error to show.
- Many services write `coverImage` where Mosaic has `cover_image`: `json.decode<Book>(text, names: .camel)` reads that, and `json.encode(book, names: .camel)` writes it. A `Date` or an `Instant` in a struct is read from a text such as `"2026-12-25"`.
- **`async computed`** is a value that has to be fetched. It has three cases, and `match` makes sure that you show something for each of them. When `isbn` changes, it is fetched again, and an answer that is still on its way for the old one is dropped. The right book is always shown, no matter which answer comes first.
- `book.reload()` tries again.

Words that somebody has typed don't belong into an address as they are, because a `&` or a space means something there. `http.get("https://openlibrary.org/search.json", query: ["title": title])` takes care of that. If it is a part of the path, write `url.encode(title)`. And `Url.parse(text)` takes an address apart: `Url.parse(text)?.host` is the name of the server, if the text is an address at all.

Show gray bars, a `Skeleton`, where something will be, and not a wheel in the middle of nothing. Then the page doesn't jump when the answer comes. While something is fetched *again*, `book.value` still has the last one, so you can keep showing it.

## Send something

To send is something that you *do*, so it belongs into a handler:

```mosaic
struct Review { isbn: string, text: string }

component ReviewForm {
  property isbn: string
  consume http, toasts
  state text = ""
  state is_sending = false

  async func send() {
    is_sending = true
    defer is_sending = false
    match await http.post("https://example.com/reviews", json.encode(Review(isbn, text))) {
      case ok(_) {
        text = ""
        toasts.show("Thank you!", tone: .success)
      }
      case error(e) => toasts.show(e.message, tone: .danger, action: "Try again", run: () => send())
    }
  }

  Column(gap: space.md) {
    TextArea(label: "Your review", value: bind text)
    Row(justify: .end) {
      Button(use Primary, busy: is_sending, disabled: text.trim() == "", on click => send()) { "Send" }
    }
  }
}

export component App {
  Column(pad: space.xl, max_width: 480px) {
    ReviewForm(isbn: "9780061054884")
    Toasts()
  }
}
```

![A large field for text and a button "Send"](review.png)

- `defer` is done at the end, however the function ends. So the button can't stay busy.
- `toasts.show` shows a short message at the lower edge for a few seconds. One `Toasts()` somewhere in the program is the place where they appear.
- If it fails, the text is still there. Never throw away what somebody has written.

## Wait until somebody has finished typing

A search shouldn't ask the server for every letter. So its function begins with a pause:

```mosaic
const titles = ["Emma", "Dune", "Kindred", "Beloved", "Middlemarch", "The Dispossessed"]

async func search(words: string) -> List<string> needs { clock } {
  if words == "" { return titles }
  await clock.sleep(300ms)
  // A server would be asked here.
  return titles.filter(title => title.lower().contains(words.lower()))
}

export component App {
  consume clock
  state query = ""
  async computed found = search(query)

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    SearchField(value: bind query)
    if let titles = found.value {
      for title in titles { Text(title) }
      if titles.is_empty { EmptyState(title: "Nothing found", icon: .search) }
    }
  }
}
```

![A field for searching with six titles below](search.png)

Each letter changes `query`, so `search` is called again, and the call for the letter before is stopped in the middle of its pause. Only after 300 milliseconds without a new letter does it go on and ask. `found.value` still has the last titles in the meantime, so the list doesn't disappear with every letter. With a real server, show too that it can fail: `if let .failed(e) = found { ErrorNote(message: e.message, on retry => found.reload()) }`.

## When a value changes

`async computed` is for something that you show. If something has to *happen* when a value changes, use `watch`, as in [chapter 10](10-shared-state.md#keep-it-for-the-next-time). It can wait, too, and **a new change stops its last run**. So `watch text { await clock.sleep(1s); storage.set("draft", text) }` keeps a draft as soon as nobody has typed for a second.

`mount { … }` is similar. It runs once, when the component appears on the screen. With a loop in it, such as `while true { await clock.sleep(1s); seconds += 1 }`, something happens every second for as long as the component is there. A `defer` in it is done when the component goes away.

## Stay connected

A chat, a shared board and the state of a machine need a server that speaks without being asked. For that there are sockets, which other languages call WebSockets. `Socket` connects, and gives a `socket` to everything inside of it:

```mosaic
import std.sockets.{Socket, socket}
import std.test.{TestSocket}

export component ChatPage {
  provide socket = Socket("wss://chat.example/rooms/5") { Room() }
}

component Room {
  consume socket
  state lines: List<string> = []
  state draft = ""

  Column(pad: space.xl, gap: space.md) {
    if !socket.connected { "No connection. What you write is sent later." }
    for line in lines { Text(line) }
    TextInput(bind draft, label: "Message")
    Button(
      disabled: draft == "",
      on click {
        socket.send(draft)
        draft = ""
      },
    ) { "Send" }
  }

  mount {
    while let text = await socket.next() { lines.push(text) }
  }
}

test "what is written without a connection arrives later" {
  let server = TestSocket()
  let view = render Room() with { socket: server }
  server.arrive("Ada: hello")
  expect view.text.contains("Ada: hello")
  server.drop()
  view.find(.text_field, "Message").type("hi")
  view.find(.button, "Send").click()
  expect server.sent_texts == []
  server.accept()
  expect server.sent_texts == ["hi"]
}
```

- The connection is there as long as the views inside. If it breaks, `Socket` connects again by itself, after a second at first and later after half a minute at most.
- `send` never waits and never fails. Without a connection, messages stay in a queue and go out in their order. If a message must not get lost, let the server answer it: nobody knows whether the last one before a break has arrived.
- `next` gives the next message, and `none` when it is over for good because the server doesn't want to go on. `socket.problem` says why.
- Who this is belongs into `hello`, the first message of every connection: `Socket(url, hello: "token $token")`. An address ends up in the logs of servers.
- For bytes there are `send_bytes` and `next_bytes`. A browser doesn't notice when a server is gone without a word, so a server should send something now and then.

## Play something

`asset("rain.mp3")` is a recording that comes with your program, and knows how long it is. `player` plays it, and `PlayerBar` has all that people need for it: play and pause, the bar with the time, and how loud it is.

```mosaic
import std.media.{Media, PlayerBar, player}

const songs = [
  Media.url("https://example.org/rain.mp3").with(title: "Rain", length: 3min),
  Media.url("https://example.org/tides.mp3").with(title: "Tides", length: 200s),
]

component Record {
  consume player
  Column(gap: space.sm) {
    for (at, song) in songs.enumerated() {
      Button(on click => player.play_all(songs, from: at)) { song.title }
    }
    Text("Now: ${player.media?.title ?? "nothing"}")
    PlayerBar()
  }
}

test "the second song begins after the first" {
  let clock = TestClock()
  let view = render Record() with { clock }
  view.find(.button, "Rain").click()
  clock.advance(181s)
  expect view.text.contains("Now: Tides")
}
```

- `player` is there without a `provide`, and every view can follow it: `player.playing`, `player.position`, `player.waiting` while data is on its way, and `player.problem` with a `message`.
- Tests are silent. A recording goes by the `clock`, so three minutes of music take no time.
- For short sounds that may overlap there is `sounds`: `sounds.play(asset("coin.wav"), volume: 60%)`. What is longer than 30 seconds belongs into `player`.
- Begin only when somebody presses something. Browsers refuse everything else, and then `player.blocked` is `true`. People who use a screen reader can't hear it over sound that begins by itself.
- [`examples/memos.mos`](../../examples/memos.mos) is a small program with recordings of its own.

## Record something

`microphone.record` asks for the permission, listens until `microphone.stop()`, and gives a `Media`, which `player` can play:

```mosaic
import std.media.{Media, microphone, player}
import std.test.{TestMicrophone}

component Memo {
  consume microphone
  consume player
  state memo: Media? = none
  state problem = ""
  Row(gap: space.sm) {
    if microphone.recording {
      Progress(label: "Loudness", value: microphone.level)
      Button("Stop", on click => microphone.stop())
    } else {
      Button(
        "Record",
        on click {
          match await microphone.record(at_most: 1min) {
            case ok(made) => memo = made
            case error(why) => problem = "${why.message}"
          }
        },
      )
    }
    if let memo = memo { Button("Listen", on click => player.play(memo)) }
    Text(problem)
  }
}

test "a memo can be heard" {
  let clock = TestClock()
  let view = render Memo() with { clock }
  view.find(.button, "Record").click()
  clock.advance(2s)
  view.find(.button, "Stop").click()
  expect view.has(.button, "Listen")
}

test "somebody doesn't want to be recorded" {
  let view = render Memo() with { microphone: TestMicrophone(fails: .refused) }
  view.find(.button, "Record").click()
  expect view.text.contains("The microphone isn't allowed")
}
```

- The microphone is only open while `record` waits. If the view goes away, it closes, and nothing is kept.
- Show that you listen, and how loud it is: `microphone.level` goes from 0% to 100%.
- A recording is a WAV file with 48 kB for each second. `memo.data` has it, for `files.save_as("memo.wav", data)` or to send it to a server.
- Pages can record only with HTTPS, or on your own computer.

## What comes from outside

A program can rely on what it has calculated itself. A file that somebody chose, an answer of a server and a text in a field can hold anything. Some of that would stop the program: a division of whole numbers by zero, a position that a list doesn't have, a sum that is larger than an `int`. So look at such values where they come in, and once:

```mosaic
struct Sheet {
  rows: int
  columns: int
  cells: List<string>

  func cell(row: int, column: int) -> string? = cells.get(row * columns + column)
}

/// Reads `rows columns` in the first line, and a cell in each line after it.
func sheet(text: string) -> Sheet? {
  let lines = text.split("\n")
  let sizes = lines[0].split(" ").compact_map(size => int.parse(size))
  if sizes.count != 2 { return none }
  let rows = sizes[0]
  let columns = max(sizes[1], 1)
  if rows < 0 || rows > 1000 || columns > 1000 { return none }
  return Sheet(rows: rows, columns: columns, cells: lines.drop(1))
}

test "a good file and three broken ones" {
  expect sheet("1 2\na\nb")?.cell(0, 1) == "b"
  expect sheet("") == none
  expect sheet("1000000000 1000000000") == none
  expect sheet("9 9\na")?.cell(8, 8) == none
}
```

- `int.parse(text)` and `int.from(number)` give `none` for what isn't a whole number, and `cells.get(i)` for a position that isn't there. `cells[i]` would stop the program.
- `max(n, 1)` in front of a division, and limits in front of a multiplication, are enough for the rest.
- The test with broken files is the important one. `random` with a seed can make hundreds of them.

If the program stops all the same, nothing goes on, and nobody can catch it. But the `app` has a last moment in which it can save what would be lost: `on stop(problem) { storage.set("draft", drafts.text) }`.

## Several at once

- `await (load_book(a), load_book(b))` waits for both, which takes as long as the slower one.
- `await isbns.map_async(isbn => load_book(isbn), at_once: 4)` does it for a whole list, four at a time.
- `await within(5s, () => load_book(isbn))` gives `none` when it takes longer than five seconds, and cancels the work. `await first(() => load_book(a), () => load_book(b))` gives what comes first, and cancels the other one. Both come from `import std.tasks.{first, within}`, and take functions because they start the work themselves.
- `await until(() => !is_saving)` goes on as soon as the condition holds, at once if it does already. If several wait, only one goes on at a time. So with `is_saving = true` on the next line, one saves after the other. It comes from `import std.tasks.{until}`. For a time, use `clock.sleep`.
- `spawn send()` starts something and doesn't wait. In a handler that doesn't wait for anything else, `send()` alone does the same.

## Compute for a long time

While your code computes, the window can't move. For a sum of ten numbers nobody notices. For a file with a million lines, everything stands still. Then let the work happen in the background:

```mosaic
component Words {
  property text: string
  async computed count = in_background(() => count_words(text))
  Text("${count.value ?? 0} words")
}

func count_words(text: string) -> int = text.split(" ").filter(word => word != "").count
```

- The part in the brackets runs beside the window, and `await` gives you its value when it is ready, just like an answer from a server.
- It works with the values from the moment of the call. If `text` changes meanwhile, it doesn't notice, and `count` begins again by itself.
- It can only compute. It can't change a `state` or ask a server. Do that before or after it.

> **If you know React:** there is no `useEffect`. What was fetched is `async computed`, what follows is `computed`, and what happens because of a click is in the handler. `watch` and `mount` are left for the few other cases.

---

[Shared state](10-shared-state.md) · [Contents](README.md) · Next: [Screens](12-screens.md)
