# 11 Time and network

Some things take time: an answer from a server, a file, a pause. A program must not stand still while it waits. In Mosaic, waiting is one word.

## Wait a moment

```mosaic
import std.ui.{Button}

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
import std.http.{HttpError}
import std.json
import std.ui.{ErrorNote, Segments, Skeleton}

struct Book {
  title: string
  number_of_pages: int = 0
}

async func load_book(isbn: string) -> Result<Book, HttpError> needs { http } {
  let answer = await http.get("https://openlibrary.org/isbn/$isbn.json")?
  return json.decode<Book>(answer.text).map_error(e => .failed(e.message))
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
- `answer.text` is what the server has sent, as text. For a picture or another file there is `answer.bytes`.
- `json.decode<Book>` makes a `Book` of that text. It takes the parts whose names it knows, and ignores the rest. If the text can't be read, `map_error` makes an `HttpError` of the reason, so there is only one kind of error to show.
- If you change such a text and write it back, the names that `Book` doesn't know would be lost. A field `rest: json.Rest = json.Rest()` keeps them, and `json.encode` writes them again.
- Many services write `coverImage` where Mosaic has `cover_image`: `json.decode<Book>(text, names: .camel)` reads that, and `json.encode(book, names: .camel)` writes it. A `Date` or an `Instant` in a struct is read from a text such as `"2026-12-25"`.
- **`async computed`** is a value that has to be fetched. It has three cases, and `match` makes sure that you show something for each of them. When `isbn` changes, it is fetched again, and an answer that is still on its way for the old one is dropped. The right book is always shown, no matter which answer comes first.
- `book.reload()` tries again.

Words that somebody has typed don't belong into an address as they are, because a `&` or a space means something there. `http.get("https://openlibrary.org/search.json", query: ["title": title])` takes care of that. If it is a part of the path, write `url.encode(title)`. And `Url.parse(text)` takes an address apart: `Url.parse(text)?.host` is the name of the server, if the text is an address at all.

Show gray bars, a `Skeleton`, where something will be, and not a wheel in the middle of nothing. Then the page doesn't jump when the answer comes. While something is fetched *again*, `book.value` still has the last one, so you can keep showing it.

## Send something

To send is something that you *do*, so it belongs into a handler:

```mosaic
import std.ui.{Button, TextArea, Toasts, toasts}

struct Review { isbn: string, text: string }

component ReviewForm {
  property isbn: string
  consume http, toasts
  state text = ""
  state is_sending = false

  async func send() {
    is_sending = true
    defer is_sending = false
    match await http.post("https://example.com/reviews", .json(Review(isbn, text))) {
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
import std.ui.{EmptyState, SearchField}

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
      if titles.is_empty && found is .ready { EmptyState(title: "Nothing found", icon: .search) }
    }
  }
}
```

![A field for searching with six titles below](search.png)

Each letter changes `query`, so `search` is called again, and the call for the letter before is stopped in the middle of its pause. Only after 300 milliseconds without a new letter does it go on and ask. `found.value` still has the last titles in the meantime, so the list doesn't disappear with every letter. That is also why "Nothing found" asks for `.ready`: without it, it would stand there while the answer to the new word is still on its way. With a real server, show too that it can fail: `if let .failed(e) = found { ErrorNote(message: e.message, on retry => found.reload()) }`.

## When a value changes

`async computed` is for something that you show. If something has to *happen* when a value changes, use `watch`, as in [chapter 10](10-shared-state.md#keep-it-for-the-next-time). It can wait, too, and **a new change stops its last run**. So `watch text { await clock.sleep(1s); storage.set("draft", text) }` keeps a draft as soon as nobody has typed for a second.

`mount { … }` is similar. It runs once, when the component appears on the screen. With a loop in it, such as `while true { await clock.sleep(1s); seconds += 1 }`, something happens every second for as long as the component is there. A `defer` in it is done when the component goes away.

## Take an answer while it comes

`http.get` gives an answer when all of it is there. A service that writes its answer word by word would leave people waiting for a minute, and a film doesn't fit into memory. For these there are functions that are called while the answer comes:

```mosaic
import std.http.{Request}
import std.test.{TestHttp}
import std.ui.{Base}

component Answer {
  property question: string
  consume http
  state words = ""
  state problem = ""

  mount {
    let request = Request("https://bot.example/ask", method: .post, body: .json(question))
    let result = await http.events(request, event: e => words += e.data)
    if let .error(e) = result { problem = e.message }
  }

  Column(gap: space.sm) {
    Text(words)
    if problem != "" { Text(problem, color: color.text_danger) }
  }
}

test "shows an answer while it is written" {
  let server = TestHttp()
  let view = render Answer("What is a cat?") with { http: server }
  server.arrive("data: A small\n\n")
  expect view.text.contains("A small")
  server.arrive("data:  tiger\n\n")
  server.finish()
  expect view.text.contains("A small tiger")
}
```

- `http.events` is for *server-sent events*, which most services of this kind have. `http.lines` gives one line after the other, for those that send a piece of JSON in each. `http.parts` gives the bytes as they come.
- If the server is yours, let it name the type of what it sends: `text/event-stream`, or `application/x-ndjson` for lines of JSON. On an iPhone or a Mac, an answer without a type, or with `text/plain`, stays away until 512 bytes of it are there.
- `await http.download(Request(url), to: "films/cat.mp4", received: t => progress = t.share)` writes a file, and says how far it is. `t.share` is `none` if the server doesn't say how much there will be. The file is there when all of it has come.
- `await http.upload(request, sent: t => progress = t.share)` does the same for something large that is sent. It gives the whole answer, as `http.send` does. On the web, another server has to answer an `OPTIONS` request for it first, so take `http.send` where nobody looks at the bar.
- When the component goes away, the connection is closed, and nothing is called any more. So a button cancels a request by taking the component away: `if is_asking { Answer(question) }`, and `on click => is_asking = false`.
- `timeout` is the longest silence here. An answer may take an hour, as long as something comes every 30 seconds.

### Events that never end

`http.events` asks once, which is right for a question to a bot. News, prices or the state of a delivery go on for as long as somebody looks, and connections break. `http.subscribe` connects again, and tells the server which event was the last one, so that it can go on behind it:

```mosaic
import std.http.{HttpError, Request}
import std.test.{TestClock, TestHttp}
import std.ui.{Base}

component News {
  consume http, clock, random
  state news: List<string> = []
  state trouble: HttpError? = none

  mount {
    let result = await http.subscribe(
      Request("https://news.example/live"),
      event: e => news.push(e.data),
      problem: why => trouble = why,
    )
    if let .error(e) = result { trouble = e }
  }

  Column(gap: space.sm) {
    if let trouble = trouble { Text(trouble.message, color: color.text_danger) }
    for line in news { Text(line) }
  }
}

test "goes on after a break" {
  let server = TestHttp()
  let clock = TestClock()
  let view = render News() with { http: server, clock }
  server.arrive("id: 7\ndata: Rain\n\n")
  server.drop()
  expect view.text.contains("No internet connection")
  clock.advance(2s)
  expect server.requests.last?.headers["Last-Event-ID"] == "7"
  server.arrive("data: Sun\n\n")
  expect view.text == "Rain\nSun"
}
```

- In the test, `server` and `clock` are what the page gets, and what you move. For functions without a view, write them behind the name of the test: `test "…" with { clock: TestClock() } { … }`.
- The pauses get longer, from 1 second to 30, or are as long as the server wants them. So a server that is gone isn't asked all the time.
- It ends when the server says so: with the status 204, or with an error such as 404. All others can get better.
- `problem` is for people: it gets the error, and `none` when the connection is there again.
- After 30 seconds of silence, it connects again without a word. If your server is often silent for longer, let it send a line with `:` now and then, or write `Request(url, timeout: 10min)`.
- It only takes `.get`, because it asks again and again.

## Stay connected

A chat, a shared board and the state of a machine need a server that speaks without being asked. For that there are sockets, which other languages call WebSockets. `Socket` connects, and gives a `socket` to everything inside of it:

```mosaic
import std.sockets.{Socket, socket}
import std.test.{TestSocket}
import std.ui.{Button}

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
import std.test.{TestClock}
import std.ui.{Button}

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
- Not everybody hears it. Show the text of what is said, and say with words or an icon what a sound says: `mosaic audit` asks you about both.
- [`examples/memos.mos`](../../examples/memos.mos) is a small program with recordings of its own.

## Show a video

`Video` has everything that people need: the picture, the bar, captions, and a button that fills the screen. Give it a `label` for those who can't see it, and `captions` for those who can't hear it:

```mosaic
import std.media.{Media, Video, player}
import std.ui.{Button}

const said = """
WEBVTT

00:01.000 --> 00:03.500
Fold the paper in half.
"""

component Lesson {
  Video(Media.url("https://example.org/crane.mp4"), label: "Folding a paper crane", captions: said)
}

component Stage {
  consume player
  Column(gap: space.sm) {
    Image(player.picture, label: "The band on the stage", aspect: 16.0 / 9.0, radius: radius.lg)
    Button("Play", on click => player.play(Media.url("https://example.org/band.mp4")))
  }
}
```

- In a program of your own, the video is `asset("crane.mp4")` and its captions are `asset.text("crane.vtt")`. A video that comes with the program knows its size, so nothing jumps when it is there.
- If nobody speaks in it, write `captions: none`. Without either, `mosaic check` reminds you.
- `autoplay: true` begins without sound, and not for people who want less motion. For a short silent one that goes round: `Video(clip, label: "…", muted: true, repeat: true, autoplay: true)`.
- With a player of your own, `player.picture` is an image like any other: with corners, a shadow, or in a `Canvas`. `player.prepare(media)` shows the first picture and waits.
- `.mp4` with H.264 plays everywhere. On Linux it needs GStreamer, which most desktops have.

## Record something

`microphone.record` asks for the permission, listens until `microphone.stop()`, and gives a `Media`, which `player` can play:

```mosaic
import std.media.{Media, microphone, player}
import std.test.{TestClock, TestMicrophone}
import std.ui.{Button, Progress}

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
- For phones and the Mac, your `app` says why it records, as `microphone_reason = "To record what you say in a note."`. The person reads that when they are asked.

## See something

`CameraView` shows what the camera sees, and `camera.photo()` takes a photo of it:

```mosaic
import std.media.{CameraView, Snapshot, camera}
import std.test.{TestCamera}
import std.ui.{Button}

component Receipt {
  consume camera
  state photo: Snapshot? = none
  Column(gap: space.md) {
    if let taken = photo {
      Image(taken.picture, label: "Your receipt", width: 300px)
      Button("Again", on click => photo = none)
    } else {
      CameraView(label: "What the camera sees")
      Button("Take a photo", disabled: !camera.is_open, on click { photo = (await camera.photo()).value })
      if let why = camera.problem { Text(why.message) }
    }
  }
}

test "a photo is shown" {
  let view = render Receipt()
  view.find(.button, "Take a photo").click()
  expect view.has(.image, "Your receipt")
}

test "somebody doesn't want to be seen" {
  let view = render Receipt() with { camera: TestCamera(fails: .refused) }
  expect view.text.contains("The camera isn't allowed")
}
```

- The camera is open as long as the `CameraView` is shown, and not a moment longer. Nothing has to be closed. When somebody goes to another program, its light goes out too.
- Show it after a press, and not at the start: then people know why they are asked.
- `side: .front` is the camera that looks at the person. That picture is mirrored, as people know it, but a photo isn't.
- [`examples/receipts.mos`](../../examples/receipts.mos) is a small program that keeps photos.
- `photo.data` is a JPEG file, for `files.save_as("receipt.jpg", photo.data)` or to send it to a server.
- Pages can see only with HTTPS, or on your own computer.
- For phones and the Mac, your `app` says why, as `camera_reason = "To photograph your receipts."`.

## Read a text aloud

`speech.say` reads a text with a voice of the system, and is over with its last word. Here it reads one step of a recipe after the other, for somebody whose hands are in the dough:

```mosaic
import std.speech.{speech}
import std.test.{TestSpeech}
import std.ui.{Button}

const steps = ["Peel the onions", "Heat the oil", "Wait until they are golden"]

component Recipe {
  state reads = false
  Column {
    Button(if reads { "Stop" } else { "Read to me" }, on click => reads = !reads)
    if reads { Reader() }
  }
}

component Reader {
  consume speech
  state step = 0
  state note = ""
  Column {
    Text(steps[step])
    if note != "" { Text(note) }
  }

  mount {
    for (i, text) in steps.enumerated() {
      step = i
      if let .error(problem) = await speech.say(text, language: "en") {
        note = "${problem.message}"
        return
      }
    }
  }
}

test "it reads step by step, and stops at once" {
  let speech = TestSpeech(waits: true)
  let view = render Recipe() with { speech }
  view.find(.button, "Read to me").click()
  expect speech.now == "Peel the onions"
  speech.finish()
  expect speech.now == "Heat the oil"
  view.find(.button, "Stop").click()
  expect speech.now == none
}
```

- The voice stops with its component, also in the middle of a word. So a component that is there as long as it reads needs nothing else for its "Stop".
- `language` is the one of the text. Without it, the text is in the language of your program. A French word needs `language: "fr"`, or a voice reads it as if it were English.
- Not every device can do it: some have no voice for a language, a Linux needs speech-dispatcher, and a browser only reads after somebody has pressed something on the page. `problem.message` says it to people.
- A second `say` waits for the first.
- It isn't for screen readers. Whoever uses one hears your program already, and would hear two voices at once. [For everybody](09-input.md#for-everybody) says what helps them.

## Where the device is

The weather here, the way home, the shops near by: `location` knows where the device is.

```mosaic
import std.location.{LocationError, Place, location}
import std.test.{TestLocation}
import std.ui.{Button}

export component Shops {
  consume location
  state place: Place? = none
  state problem: LocationError? = none

  Column(pad: space.xl, gap: space.md) {
    Button(
      "Shops near me",
      on click => match await location.now() {
        case ok(found) => place = found
        case error(why) => problem = why
      },
    )
    if let place = place {
      Text("I look within ${(place.accuracy / 1000).round() + 5} km.")
    }
    if let problem = problem { Text(problem.message) }
  }
}

test "the shops are looked for where the device is" {
  let device = TestLocation()
  let view = render Shops() with { location: device }
  view.find(.button, "Shops near me").click()
  device.move(59.33, 18.07, accuracy: 2000)
  expect view.text.contains("within 7 km")
}
```

- The person is asked at the first call. So call it when they press something that needs it, and not when the program opens: who doesn't know what it is for says no.
- `now()` finds a rough place, within a few kilometers. That is enough for the weather and for shops, and more people allow it. Only a map that shows the way needs `now(.exact)`.
- To follow the device, let a component wait: `mount { problem = await location.follow(.exact, new => place = new) }`. It ends with the component, and nothing is measured while nobody can see the program.
- For phones and the Mac, your `app` says why you want to know, as `location_reason = "To show the shops near you."`. The person reads that when they are asked. Without it, Mosaic doesn't build the app for them, and tells you the line to write.
- `place.distance(other)` is how many meters lie between two places. Streets are longer.
- Always have another way, such as a field for the name of a town. Some people say no, and some devices don't know it.

Where somebody is says a lot about them. Keep only the place that you need now, and no list of places. Send it to a server only if the person expects that, in a body and not in an address, because addresses are written into logs. Mosaic helps: its tools and recordings show `•••` instead of the numbers.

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
- `await until(() => !is_saving)` goes on as soon as the condition holds, at once if it does already. If several wait, only one goes on at a time. So with `is_saving = true` on the next line, one saves after the other. It comes from `import std.tasks.{until}`. For a time, use `clock.sleep`. In a test, the condition can be about a view: `await until(() => view.text.contains("Saved"))`.
- `spawn send()` starts something and doesn't wait. In a handler that doesn't wait for anything else, `send()` alone does the same.

## Compute for a long time

While your code computes, the window can't move. For a sum of ten numbers nobody notices. For a file with a million lines, everything stands still. Then let the work happen in the background:

```mosaic
import std.threads.{in_background}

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
