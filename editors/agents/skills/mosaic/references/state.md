# State, events and async

## One owner

The component that owns a value has a `state`. Others get it as a `property` and ask for changes with an `event`.

```mosaic
import std.ui.{IconButton}

component Stepper {
  property value: int
  event change(value: int)
  Row(gap: space.sm) {
    IconButton(icon: .minus, label: "Less", on click => change(value - 1))
    Text("$value", font: font.label.numeric)
    IconButton(icon: .plus, label: "More", on click => change(value + 1))
  }
}

component Order {
  state count = 1
  computed price = 4.5 * float(count) // derived, so not a state
  Column(gap: space.md) {
    Stepper(value: bind count) // same as: value: count, on change(v) => count = v
    Text(price.money("EUR"))
  }
}
```

- An event that a component only passes on needs no `=>`: `DayCell(day: day, on open)` means `on open(e) => open(e)` with an own `event open(…)`. Not for `key`.
- **Anything that can be calculated is `computed`**, so that nothing can disagree.
- `bind` works for `property x` with `event change(x: T)` or `event x_change(…)`, and into paths: `bind form.email`, `bind items[i].done`.
- Change lists and structs in place: `items.push(x)`, `items[i].done = true`, with `for (i, item) in items.enumerated() key item.id`. An `item` from `for` or `find` is a copy.
- The `key` of a `for` stays the same while the item changes: an `id`, not a position.
- State is lost when its component goes away. To keep it, own it further out or in a service.
- A component keeps its state when it gets another item. To begin anew, give it a key: `key shown.id { Details(monitor: shown) }`, not as the root view.
- `bind` doesn't go into a part of a property. A form owns its draft: `state draft = given`, `value: bind draft.title`, and `event save(draft: Person)` at the end.

## Shared state: services

```mosaic
import std.ui.{Button}

export struct Product { id: int, name: string, price: float }

export service cart {
  state items: List<Product> = []
  computed total: float = items.map(i => i.price).sum()
  func add(item: Product) { items.push(item) }
}

export component CartButton {
  consume cart
  property product: Product
  Button(on click => cart.add(product)) { "Add (${cart.items.count})" }
}
```

Only its own functions change the state of a service. Use one for what belongs to the whole app (session, cart, settings), not to avoid passing two properties.

What reaches a server is a service whose functions have no body, with an implementation that the `app` provides and another one for tests:

```mosaic
import std.http.{HttpError}

export struct NewAccount { email: string }

export service accounts {
  async func add(account: NewAccount) -> Result<void, HttpError>
}

service Remote for accounts {
  consume http
  async func add(account: NewAccount) -> Result<void, HttpError> {
    await http.post("https://api.example.com/accounts", .json(account))?
    return .ok
  }
}

app Shop {
  provide accounts = Remote()
  window Main { Text("Welcome") }
}
```

A `context` is a value for a part of the tree: `context compact: bool = false`, `provide compact = true { … }`, `consume compact`. Without `= …` something has to provide it (`context.missing`): a `provide` around the views, `provide currency = "EUR"` in the `app`, or `with { currency: "EUR" }` in a test. Leave the default out if no value is right everywhere. The component that writes `provide` doesn't see the value, also not inside of the braces (`provide.outer`): put the views into a component of their own. Like a property, a context gets its new value when the views are updated: a handler that has just changed the state behind it still reads the old one.

## Loading

```mosaic
import std.http.{HttpError}
import std.json
import std.ui.{ErrorNote, Skeleton}

struct User { id: int, name: string }

async func load_user(id: int) -> Result<User, HttpError> needs { http } {
  let answer = await http.get("https://api.example.com/users/$id")?
  return json.decode<User>(answer.text).map_error(e => .failed(e.message))
}

component Profile {
  property id: int
  consume http
  async computed user = load_user(id) // runs again when `id` changes, and drops the old call

  match user {
    case loading => Skeleton(rows: 3)
    case failed(e) => ErrorNote(message: e.message, on retry => user.reload())
    case ready(person) => Text(person.name, font: font.title)
  }
}
```

- A service that writes `firstName` or `first-name`: `json.decode<User>(text, names: .camel)`, or `.kebab`, `.pascal`. The same argument for `json.encode`.
- `Instant`, `Date` and `Time` in a struct are texts such as `"2026-12-25T09:30:00Z"`. For what has no fixed shape there is `json.Json`; `image: json.Json?` with `.null` sends a `null`, and with `none` nothing. A part of it becomes one of a type with `data.read<Track>()`, and `json.Json.of(track)` is the way back.
- Before changing JSON that others write too, give the struct a field `rest: json.Rest = json.Rest()`. It gets every name that no other field has, and `json.encode` writes them back; without it they are lost. One for each struct.
- Show all three cases, and something useful when a list is empty. `user.value` keeps the last result while reloading, without a flash of skeletons.
- `await f()?` is all that a `?` needs. Anything else goes behind parentheses: `(await http.get(url)).map_error(e => e.message)?`.
- `http.get(address, query: ["name": name])` for values in an address, never `"$address?name=$name"`: a `&` in a name would break it. `url.encode(text)` does the same for one piece of a path.
- `Url.parse(text)` is a `Url?` with `scheme`, `host`, `port`, `path`, `query.get("page")`, `fragment`, and `text()` as the way back.
- `Request(address, method: .put, headers: …, body: …, timeout: 10s, redirects: false)` with `http.send` is for everything else. `answer.url` is the address that has answered. An answer can have 100 MB; `max_size: 500mb` allows more. `.get` and `.head` take no body.
- A body says what it is, and the `Content-Type` comes from that: `.json(value)`, `.text(words)`, `.bytes(data, type: "image/png")`, or `.form([("title", .text(title)), ("photo", .bytes(data, type: "image/jpeg"))])`. Of an answer, `answer.text` is the text and `answer.bytes` the bytes. Not `answer.body`: that is a `Body`, too.
- An answer that comes word by word: `await http.events(Request(address, method: .post, body: .json(question)), event: e => words += e.data)` for server-sent events, `http.lines(request, line: text => …)` for one JSON value in each line, `http.parts(request, part: bytes => …)` for anything else. All give a `Result` at the end, whose body is empty. Leaving the component closes the connection. `timeout` is the longest silence for these. The server must send a `Content-Type` other than `text/plain`, or the first 512 bytes come late on iOS and macOS.
- Events that never end: `await http.subscribe(Request(address), event: e => news.push(e.data), problem: why => trouble = why)` with `consume http, clock, random`. It connects again by itself, with `Last-Event-ID` and growing pauses, so write no loop around `http.events`. It ends with 204, with most statuses from 400 to 499, or with the component. Only `.get`. `trouble` is an `HttpError?`, and `none` when it is connected again.
- Something large that is sent: `await http.upload(request, sent: t => progress = t.share)` with `consume http, clock`. It gives the answer as `http.send` does.
- A large file: `await http.download(Request(address), to: "films/cat.mp4", received: t => progress = t.share)`. `t.share` is a `Ratio?`. It is there when all of it is, and never half. On the web, it is in the storage of the site, where `files` finds it.
- A server that speaks by itself: `import std.sockets.{Socket, socket}`, then `provide socket = Socket("wss://…", hello: "token $token") { Room() }` around the views, and in them `consume socket`, `while let text = await socket.next() { … }` in a `mount`, and `socket.send(text)`. It connects again by itself and sends later what was written meanwhile, so write no loop for that. `socket.connected` and `socket.problem` are for the view. Bytes: `send_bytes`, `next_bytes`.
- Sound: `import std.media.{PlayerBar, player, sounds}` and `consume player`. `player.play(asset("rain.mp3"))` or `player.play_all(songs, from: at)` plays, `PlayerBar()` has the controls, and `player.playing`, `.position`, `.length`, `.media`, `.problem` can be followed. `sounds.play(asset("coin.wav"))` is for short ones that may overlap. No `provide` is needed. Begin only at a press: browsers refuse everything else.
- Video: `import std.media.{Video}` and `Video(asset("crane.mp4"), label: "Folding a paper crane", captions: asset.text("crane.vtt"))`. It has the bar, the captions and the full screen, and a player of its own. If nobody speaks in it, write `captions: none`; without either there is a warning. A short silent one that goes round: `muted: true, repeat: true, autoplay: true`. For a picture without all that: `Image(player.picture, label: …, aspect: 16.0 / 9.0)`, with `player.prepare(media)` for the first picture.
- The camera: `import std.media.{CameraView, camera}`. `CameraView(label: "What the camera sees", side: .front)` is open exactly as long as it is shown, so there is nothing to close. `(await camera.photo()).value` with `consume camera` is a `Snapshot?` with `data`, a JPEG file, and `picture` for an `Image`. Show `camera.problem?.message`, and turn off the button while `!camera.is_open`. For iOS, macOS and Android the `app` needs `camera_reason = "To photograph your receipts."`.
- The microphone: `import std.media.{microphone}`, `consume microphone`, `match await microphone.record(at_most: 2min) { case ok(memo) => …; case error(why) => … }` with `microphone.stop()` on another press. `memo` is a `Media`: `player.play(memo)` plays it, and `memo.data` is a WAV file. Show `microphone.recording`, `.level` and `.position`, and `why.message`.
- Where the device is: `import std.location.{location}`, then `match await location.now() { case ok(place) => …, case error(e) => note = e.message }` in the handler of a button, never at the start. It is rough; `now(.exact)` only for a map that shows the way. While something shows it: `mount { problem = await location.follow(.exact, new => place = new) }`. For iOS, macOS and Android the `app` needs `location_reason = "To show the shops near you."`. Keep no list of places, and put none into an address or a log.
- A token or a password goes into `secrets` and never into `storage`: `import std.secrets.{SecretError, secrets}`, then `await secrets.set("token", text)`, `secrets.get("token")` and `secrets.remove("token")` with `consume secrets`. Each gives a `Result`; `.unsupported` on every page and on a Linux without a keyring, where nothing is kept: tell the person, and don't fall back to `storage`. On pages, the server sets a cookie with `HttpOnly`. `(await secrets.get("token")).or(none)` is a `string?`.
- Functions outside of components say which services they use: `needs { http, clock }`.
- `async computed found = search(query)` asks with every letter. For a field, `watch query { await clock.sleep(300ms); asked = query }` and `search(asked)`.

## Doing things

```mosaic
import std.ui.{Button, TextArea, toasts}

component Editor {
  property name: string
  consume clock, files, toasts
  state text = ""
  state saving = false

  async func save() {
    saving = true
    defer saving = false // at the end, whatever happens
    if let .error(_) = await files.write(name, text) { toasts.show("$name isn't saved", tone: .danger) }
  }
  mount { // once on the screen; a `defer` in it runs when the component goes away
    if let .ok(old) = await files.read(name) { text = old }
  }
  watch text { // after a change. The next one stops a run that still waits,
    await clock.sleep(300ms) // which is all that debouncing needs
    await save()
  }
  Column(
    gap: space.md,
    on key(k) {
      if !k.shortcut("s") { return false }
      save() // goes on by itself: a `key` handler answers at once, so it can't `await`
      return true
    },
  ) {
    TextArea(label: name, value: bind text)
    Button(busy: saving, on click => save()) { "Save" }
  }
}
```

- A handler starts an `async` function by calling it. In `async` code each call has `await`, or `spawn` to go on without waiting.
- A `watch` doesn't run at the beginning. For a loop that runs while something holds: `state on_screen = false`, `mount { on_screen = true }` and `watch on_screen && playing { while playing { … } }`.
- `await (a(), b())` waits for both at once, `await ids.map_async(id => load(id), at_once: 4)` for a whole list.
- After `import std.tasks.{first, within}`: `let page = await within(5s, () => load(id)) else { said = "It took too long"; return }` ends the work after 5 seconds, and `await first(() => load(a), () => load(b))` ends the slower one. They take functions, and a `Result` comes back as it is, also an error: `(await within(5s, () => load(id))) ?? .error("too long")`.
- `await until(() => !is_saving)`, also from `std.tasks`, goes on as soon as the condition holds. Of several that wait, one goes on at a time, so `is_saving = true` on the next line is a lock. A condition that reads no state is an error; for a time there is `clock.sleep`.
- What takes longer than a few milliseconds goes to the background: `rows = await in_background(() => parse(text))`. The lambda, or the name of a function, only computes with the values of the moment of the call: no services, no writing of states, no events, no `await`. Functions, views and services can't go there. `async computed preview = in_background(() => render(photo, exposure))` follows a slider that doesn't rest: `preview.value` keeps getting results.
- `state = await in_background(() => state.changed())` loses what a handler did to `state` meanwhile. Let the work give only what is new, and add it after: `let more = await …`, then `rows.append(more)`.
- In a test, a work is done when the action returns. `TestClock(work: 100ms)` lets it take time.
- What a component does itself stops when it goes away. What has to outlive the screen, as in "save, then close", begins in a function of a service that isn't `async`.
- Clocks count from a moment, `clock.now() - began`. `sleep(1s)` in a loop comes a little later each time; `next += 1s`, then `await clock.until(next)`, doesn't.
- An event that is sent while a component goes away, in the `defer` of a `mount` or on `disappear`, doesn't arrive. A function of a service does: `mount { defer desk.set_typing(false) }`.
- A component that only does something shows `if false { Spacer() }`.

## Undo

```mosaic
import std.input.{History}
import std.ui.{Button, IconButton}

component Shopping {
  state items: History<List<string>> = History(["Bread"])
  Column(gap: space.sm) {
    for (i, item) in items.value.enumerated() key item {
      Text(item)
      IconButton(
        icon: .x,
        label: "Remove $item",
        on click {
          items.step() // before the change: what is there now can come back
          items.value.remove(i)
        },
      )
    }
    Row(gap: space.sm) {
      Button(disabled: !items.can_undo, on click => items.undo()) { "Undo" }
      Button(disabled: !items.can_redo, on click => items.redo()) { "Redo" }
    }
  }
}
```

- One `step()` for all that a person sees as one change: before the first change of a drag, not for each movement. No `step()` for what isn't undone, such as a selection.
- `on change(new) { text.step_text(text.value, new); text.value = new }` makes a field part of your own `History<string>`, one step for each word. `TextChange.between(old, new)` is the difference itself: `more` over the characters `over`.
- `History<EditedText>` is for a text that the program edits itself: `text.step(more, over)`, then `text.value.write(more, over)`. Then a word is one step, and so are letters that are deleted one behind the other.
- What is in one history goes back together. What has to be saved compares: `items.value != saved`.
- It keeps 200 steps. A `TextInput` has its own undo and needs nothing.

## Screens

```mosaic
import std.ui.{Button, EmptyState}

app Shop {
  title = "Shop"
  route "/" => Home()
  route "/product/:id" => ProductScreen(id: route.id)
  route "/*rest" => EmptyState(title: "Nothing here") // every other address
  window Main(width: 1000px) { Router() }
}

component Home {
  Button(href: "/product/42") { "Open" }
}

component ProductScreen {
  property id: string
  Text("Product $id")
}
```

When the items are known while the program is built, a `for` makes a route for each. The page gets the item itself, so nothing has to be looked up:

```mosaic
import std.json
import std.ui.{Redirect}
import std.url

struct Post { name: string, text: string }
const posts = [Post("Lemon cake", "With a thick crust.")]

app Blog {
  site = "https://ana.example" // where it is on the web: url.full("/a") is https://ana.example/a
  route "/" => Text("Blog")
  for post in posts { route "/${url.slug(post.name)}" => Text(post.text) }
  route "/cake" => Redirect(to: "/lemon-cake") // an old address
  route "/posts.json" => json.encode(posts.map(post => post.name)) // a file: a text or Bytes
}
```

The list is a constant, or comes from `asset.value` or `markdown.files`. `if` can't stand around a route: use `posts.filter(…)`. `http.get("/posts.json")` gives the program its own file on every target.

A feed is a file too: `import std.feed`, then `route "/feed.xml" => feed.write(title: "Ana cooks", entries: posts.map(post => feed.Entry(title: post.title, address: "/${post.name}", day: post.day, summary: post.about)))`. It needs `site`. `feed.escape(text)` is for other files in XML.

Opening hours: `facts.Hours(days: [.friday, .saturday], from: Time(18), to: Time(1))`, and `facts.is_open(hours, zone: "Europe/Vienna", at: now)`, with the time zone of the place. A view can't ask the clock: `state now: Instant? = none` and `mount { now = clock.now() }`.

A build for the web writes `404.html` (the view of `/*rest`), and with `site` also `sitemap.xml` and `robots.txt`. A link such as `/abuot` or `/about#tem` that leads to no page, file or `id` is `link.broken`: a warning in `mosaic check`, an error of the build.

Only the first window is there at the start. `window.open(.settings)`, with `consume window`, opens `window Settings(width: 480px) { SettingsPage() }`, or brings it to the front: `Command("Settings…", keys: Shortcut(","), run: () => window.open(.settings))`. `MenuBar(menus: [BarMenu("File", [create])], settings: choose)` puts such commands into the bar of macOS, and into a row of menus elsewhere. What both windows need is in a service. In pages, on phones and in terminals the window covers the first one, and so it does in tests: `view.shortcut(",")`, then `view.has(.dialog, "Settings")`. `window.close()` in it closes only it.

`page(title: product.name, description: "…")`, a member of a component like `semantics(…)`, says the title of the window and of the tab while the component is there. Of several components the innermost counts, and the title follows the state. `picture: image.url("/a.png")`, `listed: false`, `about:` (a `Json`) and `also: ["/feed.xml"]` are for search engines and previews, like `description`. `import std.facts` writes `about`: `facts.article(published: day, author: "Ana")`, `product(price: 6.8, currency: "EUR")`, `restaurant`, `shop`, `event`, `questions`; name, picture and address of the page come by themselves. Not `window.set_title` in a `mount` and a `watch`.

`Link("Help", href: "/help")` goes to a place, and so do `Button`, `ListRow` and `NavItem` with `href`. In a handler, `router.push("/done")` and `router.back()` do it, with `consume router`. `router.back(to: "/")` leaves a flow of several pages at once. All three come true when the handler has ended, so `router.path` is still the old place in the next line.

With `schemes = ["com.example.shelf"]` in the `app`, the system opens `com.example.shelf:/books/7` with the program, at its route. Anybody can open such an address, so a page must not change, send or buy anything just because it is shown. For an answer, as after signing in, `await arrivals.place("/signed-in")` gives the whole place, and the router stays: compare the `state` in it with the one that you have sent, and go on waiting when it is another one. `mosaic run` registers no `schemes`; there, and for services that take no scheme, `await arrivals.listen("/signed-in", async address => { window.open_url("…redirect_uri=${url.encode(address)}…"); return await arrivals.place("/signed-in") })` gives an address `http://127.0.0.1:<port>/signed-in` while the function runs, and `none` on pages and phones. For OAuth take the package `packages/sign-in` instead of writing it. Files of the `file_types` of the `app` come from `await arrivals.opened()`, in a loop in `mount`. Both also work in a page that somebody has installed (Chrome and Edge on computers, and only with an `icon`). There `shelf` is `web+shelf:`, and a scheme with dots does nothing, so add a short one for pages: `schemes = ["com.example.shelf", "shelf"]`.

A `Scroll` with `Router()` in its block begins at the top for each new page, and is at the old place after going back or forward. `SidebarLayout` does the same. If your own component gets the page as `children`, write `PageScroll(fill: true) { children }` for it. `Link("Prices", href: "#prices")` and `router.push("/tea#prices")` lead to the view with `id: "prices"`.

## What stays after closing

`storage` keeps values between runs with `save` and `load`, and texts with `set` and `get`, on the web and in native programs. It needs `consume storage`. In a test it is empty at first and gone at the end, so a second `render` is the next start of the program:

```mosaic
import std.ui.{Checkbox, TextField}

struct Item { name: string, bought: bool = false }

component Shopping {
  consume storage
  state items: List<Item> = storage.load("items") ?? []
  state draft = ""
  watch items { storage.save("items", items) }

  func add() {
    let name = draft.trim()
    if name != "" && !items.any(item => item.name == name) { items.push(Item(name: name)) }
    draft = ""
  }

  Column(gap: space.md) {
    TextField(label: "Thing to buy", value: bind draft, on submit => add())
    for (i, item) in items.enumerated() key item.name {
      Checkbox(label: item.name, value: bind items[i].bought)
    }
  }
}

test "keeps the list after closing" {
  let today = render Shopping()
  today.find(.text_field, "Thing to buy").type("Milk")
  today.press(.enter)
  today.find(.checkbox, "Milk").click()
  let tomorrow = render Shopping()
  expect tomorrow.find(.checkbox, "Milk").checked == true
}
```

## The system

These are services too: `storage` keeps small values between runs, `files` reads and writes files, and there are `clipboard`, `notifications`, `share` and `random`.
- `random.id()` names things. What nobody may guess, a key or the `state` of a sign-in, is `random.secret()`: 32 bytes from the system, as a text that an address can have.
- `await clipboard.write_text(text)` and `await notifications.request()` give a `bool`. Browsers allow both only right after a press, so nothing else may be awaited before them in the handler. Say "Copied" only after a `true`.
- Pictures: `on paste(items)` on the outermost view, or around a field, gets files, a picture or text on Ctrl+V, as `DropItem`s: `case picture(data)` has the bytes of a PNG file for `image.decode(data)` or `image.bytes(data)`. Text goes into the field that has the focus and isn't told. `await clipboard.read_picture()` is `Bytes?`, for a button and for a picture that has text with it. `await clipboard.write_picture(data)` is a `bool`; make `data` with `await pixels.png()` before the press.
- A new field in something that `storage.save` keeps needs a default. What doesn't fit any more is `none` for `load`, and the next `save` puts it under `"key.old"`.
- `storage.problem` is `none`, `.full` or `.refused`. A program whose texts matter shows it: `if storage.problem != none { Text("Your changes can't be saved on this device.") }`.
- A `File` has `path`, `name`, `size`, `changed: Instant?` and `is_folder`, and not its data. `files.choose(types: ["png"], many: true)` gives a `List<File>`, `choose_folder()` and `choose_place("note.txt")` a `File?`, and `on drop(items: List<DropItem>)` items such as `.file(file)`. Then `await files.read(file.path)` or `read_bytes`. `files.save_as(name, text.to_bytes())` saves once, everywhere: `choose_place` is `none` in Safari and Firefox.
- `files.entries(folder)` lists a folder as `List<File>`, and `files.entry(path)` is one of them. There is no `files.list`. `make_folder`, `move` and `copy` also make the folders above. `move` and `copy` never overwrite.
- `await files.whole_path(path)` is the path from the top of the disk, for a function in C or Rust that opens the file itself. Never give such a function a path like `"notes.db"`.
- Large files: `files.read_part(path, from: at, to: at + 4mb, whole_lines: true)?` until the part is empty, with `at += 1b * part.count`. `files.append(path, data)` writes at the end.
- `files.write(path, text, overwrite: false)` only makes a new file, and gives `.error(.already_exists)` otherwise.
- Tests: `TestFiles(["a.txt": "one".to_bytes()], chosen: ["a.txt"])`.
- `await storage.changed("key")` and `await files.changed(path)` wait for the next change by another window or program, in a `while true` of a `mount`. Its own changes don't count. `files.changed(path, since: file)` ends when size or time are others than in `file`, at once if they are already.
- `await notifications.show("Ann", text: "Hello!", to: "/chats/7")` gives `false` when nobody sees it. A click opens the route in `to` by itself, also for `schedule` and `ask`.
- `match await notifications.ask("Tea is ready", buttons: ["5 more minutes"], to: "/timers") { case button(at) => …; case opened | closed | refused => {} }` shows up to three buttons, and waits, maybe for days. Some systems show none, so the page in `to` needs the same choice.
- `await notifications.schedule("Tea", at: clock.now() + 3min, id: "tea")` plans a message, and `notifications.withdraw("tea")` takes it back. It answers at once: `by_system`, `while_running` (say that the program has to stay open) or `refused`. The same `id` takes the place of the last one, so plan again at each start what matters.
- `share.send(…)` gives `.shared`, `.copied` or `.cancelled`. After `.copied`, say so: nothing else is seen.
