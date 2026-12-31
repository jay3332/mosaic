# Other cores, large files, and data that never ends

A window has 8 ms for each of its 120 pictures in a second. This document says how a program does work that takes longer, and how it reads and sends more than fits into memory. **What is built says so in its chapter and in the [table of steps](#19-order-of-building).** Everything else is only designed.

```mosaic
import std.threads.{in_background}

component Studio {
  property shapes: List<Shape>
  async computed world = in_background(() => World.of(shapes))   // on another core; `world.value` when it is there
  // …
}
```

Whoever writes programs needs three forms:

| | |
| --- | --- |
| In a handler | `let photo = await in_background(() => Photo.decode(data))` |
| In a component, whenever something changes | `async computed shown = in_background(() => photo.developed(by: wish))`, then `shown.value` |
| A result that gets better and better | A loop with a `var`, as in the [ray tracer](#a-ray-tracer) |

[1 Five programs](#1-five-programs) · [2 `in_background`](#2-in_background) · [3 Many at once](#3-many-at-once) · [4 Native programs](#4-native-programs) · [5 The web](#5-the-web) · [6 The interpreter and tests](#6-the-interpreter-and-tests) · [7 The prover and the optimizer](#7-the-prover-and-the-optimizer) · [8 Finding what is slow](#8-finding-what-is-slow) · [9 Files](#9-files) · [10 HTTP](#10-http) · [11 Sockets](#11-sockets) · [12 Millions of rows](#12-millions-of-rows) · [13 C, second round](#13-c-second-round) · [14 C on the web](#14-c-on-the-web) · [15 Messages](#15-messages) · [16 What is appended](#16-what-is-appended) · [17 Tests](#17-tests) · [18 Not added](#18-not-added) · [19 Order of building](#19-order-of-building) · [20 Decisions to look at](#20-decisions-to-look-at)

It answers entries 105, 107 and 113 to 118 of the ports ([2](../work/local/ports-2.md), [3](../work/local/ports-3.md)), the points 6 and 7 of [additions 18](additions.md#18-what-eight-more-programs-asked-for), and 1, 2, 4 and 12 of [what is still missing](additions.md#what-is-still-missing). Where it says something else than these, [this list](#where-this-differs-from-what-was-decided) names it.

**What was tried.** The programs of section 1, `count_lines` in section 9 and the table in section 12 went through `mosaic check`, with empty functions and views in place of all that is new, here and in other documents (`image.pixels`, `position`, `player`). Today's checker gives them three wrong warnings, `lambda.stale`, which step 2 of the [order](#19-order-of-building) removes. What needs new syntax (`0b`, `1b`, and `count:`, `free:`, `keep`, `cancel:` in `extern`), `lazy` for a `RowList`, and the tests in section 6 couldn't be checked. No program ran. Two small measurements are named where they are used; both were made on a machine that was busy with other things. Numbers with a "~" are estimates.

## 1 Five programs

### A ray tracer

```mosaic
import std.binary.{Bytes}
import std.threads.{in_background}
import std.ui.{Progress, Slider, Spinner}

component Studio {
  property shapes: List<Shape>
  async computed world = in_background(() => World.of(shapes))
  match world {
    case ready(world) => Picture(world: world)
    case _ => Spinner()
  }
}

component Picture {
  property world: World
  state eye = Vec(0.0, 1.0, 5.0)
  state light = Light()
  async computed first = in_background(() => Light().further(world, from: eye))

  /// More passes, for as long as the eye rests.
  watch first.value {
    var now = first.value ?? Light()
    light = now
    while first is .ready && now.passes < 256 {
      now = await in_background(() => now.further(world, from: eye))
      light = now
    }
  }

  Column {
    Image(image.pixels(light.picture, width: light.width), label: "The scene")
    Slider(label: "Height", value: bind eye.y, low: 0.0, high: 5.0)
    Progress(label: "Passes", value: 1x * light.passes / 256.0)
  }
}

struct Light {
  width: int = 640
  height: int = 360
  passes: int = 0
  sums: List<float32> = []
  picture: Bytes = []

  /// Sends one more ray through each point.
  func further(world: World, from: Vec) -> Light {
    let rays = (0..<height).map(y => row(world, from, y)).flat_map(r => r)
    let all = if passes == 0 { rays } else { sums.zip(rays).map(pair => pair.0 + pair.1) }
    return self.with(passes: passes + 1, sums: all, picture: colors(all, passes + 1))
  }
}
```

- The tree is built once for each list of shapes. The rays go through all cores, because `map` does that in the background ([3](#3-many-at-once)).
- While the eye moves, `first` gives one picture after the other ([rule 9](#the-rules)). When it rests, `first` is `ready`, and the loop adds passes. The next movement makes it `loading`, and the loop ends.
- Progress needs nothing of its own: the work is cut into passes, and each gives a picture that people can see.

### A photo editor

```mosaic
import std.threads.{in_background}
import std.ui.{Button, Callout, Photo, Slider, Spinner}

component Editor {
  property file: File
  consume files
  async computed photo = open(file.path)
  match photo {
    case loading => Spinner()
    case failed(e) => Callout(e, tone: .danger)
    case ready(photo) => Darkroom(file: file, photo: photo)
  }
}

async func open(path: string) -> Result<Photo, string> needs { files } {
  match await files.read_bytes(path) {
    case error(e) => return .error(e.message)
    case ok(data) => return await in_background(() => Photo.decode(data))
  }
}

component Darkroom {
  property file: File
  property photo: Photo
  consume files
  state wish = Look()
  state saving = false
  state problem = ""
  async computed small = in_background(() => photo.smaller(to: 1600))
  async computed shown = in_background(() => (small.value ?? photo).developed(by: wish))

  async func save() {
    saving = true
    let data = await in_background(() => photo.developed(by: wish).encoded())
    match await files.write_bytes(file.path, data) {
      case ok => problem = ""
      case error(e) => problem = e.message
    }
    saving = false
  }

  Column {
    if let picture = shown.value { Image(image.pixels(picture.bytes, width: picture.width), label: file.name) }
    Slider(label: "Light", value: bind wish.light, low: -1.0, high: 1.0)
    Slider(label: "Warmth", value: bind wish.warmth, low: -1.0, high: 1.0)
    Button(busy: saving, on click => save()) { "Save" }
    Text(problem)
  }
}
```

- `developed` calls a kernel. The slider moves at 120 pictures a second, and the photo follows as fast as it can.
- `save` takes the photo and the wish of the moment when it is pressed. Whoever moves the slider while it saves changes nothing in the file.

### A log viewer with ten million lines

```mosaic
import std.binary.{Bytes}
import std.input.{ScrollPosition}
import std.threads.{in_background}
import std.ui.{Button, Callout, SearchField}

/// Where lines begin: the place of every hundredth, so that ten million lines need 800 kB.
struct Index {
  size: ByteSize = 0b
  lines: int = 0
  marks: List<ByteSize> = [0b]

  func reading(part: Bytes) -> Index {
    var next = self.with(size: size + 1b * part.count)
    for (i, byte) in part.enumerated() {
      if byte == 10 {
        next.lines += 1
        if next.lines % 100 == 0 { next.marks.push(size + 1b * (i + 1)) }
      }
    }
    return next
  }
  /// Where the hundred lines number `block` begin. After the last ones: the end of what was read.
  func mark(block: int) -> ByteSize = marks.get(block) ?? size
}

struct Hit { line: int, text: string }

/// What the search has found in one part, whose first line is number `first`.
struct Found {
  hits: List<Hit>
  lines: int
  static func of(part: Bytes, query: string, first: int) -> Found {
    let lines = string.from_utf8(part).split("\n")
    let hits = lines.enumerated().map(pair => Hit(first + pair.0, pair.1)).filter(hit => hit.text.contains(query))
    return Found(hits: hits, lines: lines.count - 1)
  }
}

component LogView {
  property file: File
  consume files
  state index = Index()
  state query = ""
  state hits: List<Hit> = []
  state searched = 0b
  state place: ScrollPosition = .start
  state problem = ""

  /// The next lines after `from`. At the end of the file it waits for more. `none` if the file is shorter now, or can't be read.
  async func more(from: ByteSize) -> Bytes? {
    while problem == "" {
      match await files.entry(file.path) {
        case error(e) => problem = e.message
        case ok(now) if now.size < from => return none
        case ok(now) if now.size == from => await files.changed(file.path, since: now)
        case ok(_) => match await files.read_part(file.path, from: from, to: from + 4mb, whole_lines: true) {
          case ok(part) => return part
          case error(e) => problem = e.message
        }
      }
    }
    return none
  }

  mount {
    var now = Index()
    while problem == "" {
      let part = await more(from: now.size) else { now = Index(); continue }
      now = await in_background(() => now.reading(part))
      index = now
    }
  }

  watch query {
    hits = []
    searched = 0b
    var line = 0
    while query != "" && problem == "" && hits.count < 10_000 {
      let part = await more(from: searched) else { hits = []; searched = 0b; line = 0; continue }
      let found = await in_background(() => Found.of(part, query, first: line))
      hits.append(found.hits)
      line += found.lines
      searched += 1b * part.count
    }
  }

  /// Some lines: a few kilobytes are read.
  async func page(from: int, count: int) -> Result<List<string>, string> {
    let part = await files.read_part(file.path, from: index.mark(from / 100), to: index.mark((from + count) / 100 + 1))
    return match part {
      case ok(bytes) => .ok(string.from_utf8(bytes).lines().drop(from % 100).take(count))
      case error(e) => .error(e.message)
    }
  }

  Column(height: .fill) {
    Row(gap: space.sm) {
      SearchField(value: bind query, fill: true)
      Button(on click => place = .end) { "Newest" }
    }
    if problem != "" { Callout(problem, tone: .danger) }
    if query == "" {
      PagedList(
        count: index.lines,
        load: page,
        height: .fill,
        row: (_, line) => Text(line, font: font.code),
        position: bind place,
        stick_to_end: true,
      )
    } else {
      Text("${hits.count} lines in the first ${searched.text()}")
      RowList(
        label: "Lines",
        items: hits,
        key: hit => "${hit.line}",
        lazy: true,
        height: .fill,
        row: hit => Text(hit.text, font: font.code),
        on select(hit) { query = ""; place = .item("${hit.line}") },
      )
    }
  }
}
```

- The file is never in memory. The index is, and one page or two. The first lines are there after a few milliseconds, and the list grows while the rest is read.
- The search reads the file by itself. It is right while the index is still being made, and goes on when the file grows. A second letter in the field restarts it.
- A press on a hit goes to its line among the others. "Newest" goes to the end, and stays there while lines come.

### A chat

```mosaic
import std.json
import std.ui.{Callout, TextField}

component Page {
  state messages: List<Message> = []
  provide socket = Socket("wss://chat.example/rooms/5", hello: "after ${messages.last?.id ?? ""}") {
    Room(messages: messages, on message(new) => messages.push(new))
  }
}

component Room {
  property messages: List<Message>
  event message(new: Message)
  consume socket
  state draft = ""

  mount {
    while let text = await socket.next() {
      if let .ok(new) = json.decode<Message>(text) { message(new) }
    }
  }
  func send() { socket.send(draft); draft = "" }

  Column {
    if !socket.connected { Callout("No connection. What you write is sent later.", tone: .warning) }
    for message in messages key message.id { Text(message.text) }
    TextField(label: "Message", value: bind draft, on submit => send())
  }
}
```

- `hello` is the first message of each connection. After a break the server hears which message was the last, and sends those that were missed.
- There is no background work in it, and that is right: one message takes some microseconds.

### A video player with subtitles

```mosaic
import std.threads.{in_background}
import std.ui.{ListRow, SearchField}

component Cinema {
  property film: File
  property words: File?
  consume files, player
  state query = ""
  async computed subtitles = load(words)
  async computed found = in_background(() => subtitles.value?.matching(query) ?? [])

  mount { player.play(Media.file(film)) }

  Column {
    Image(player.picture, label: film.name)
    Text(subtitles.value?.at(player.position) ?? "", role: .status)
    PlayerBar()
    SearchField(value: bind query)
    for line in (found.value ?? []).take(50) key line.number {
      ListRow(title: line.text, on click => player.seek(line.from))
    }
  }
}

async func load(file: File?) -> Result<Subtitles, string> needs { files } {
  let file = file else { return .ok(Subtitles()) }
  match await files.read(file.path) {
    case error(e) => return .error(e.message)
    case ok(text) => return .ok(await in_background(() => Subtitles.read(text)))
  }
}
```

The video itself needs nothing from this document but `File`: a film of 8 GB is opened by its path, and the system decodes it on its own threads. What would hold up pictures is reading 10,000 subtitles in the turn in which the film begins (~20 ms on the web).

## 2 `in_background`

```mosaic
async func in_background<T>(work: () -> T) -> T
```

It is in `std.threads`. `work` is a lambda that is written there, or the name of a function. The call is an operation like `http.get`: `await`, `spawn`, tuples, `map_async` and `async computed` do with it what they always do.

### The rules

1. **What it gives.** The value that `work()` has *at the moment of the call*. It arrives in a later turn, also if it was ready at once.
   Everything that the work reads is what it was at the call: variables, states, computed values, properties, contexts, tokens, sizes and the language, also if a function reads them that the lambda calls. What changes later isn't seen. So there is nothing that two cores could change at the same time, and no word for guarding it.

   ```mosaic
   import std.threads.{in_background}

   async func count() {
     let total = spawn in_background(() => items.count)   // 3 items
     items.push(item)
     print("${await total}")                              // 3
   }
   ```
2. **What may be in it.** Pure code, also the functions and computed values of the component around it, and calls of foreign functions in `c`, `rust` and `wasm`, also those with effects ([13](#13-c-second-round)). Nothing else: no service functions, no writing of states, no events, no `await`. A state or computed value of a service may be read (`cart.items`).
   So `clock.utc_offset(at)` is refused, too (`background.effect`). It gives another answer for each moment, so nobody can read it before for a table with ten thousand dates. The right way is a value, *which isn't built yet*: `clock.time_zone()` gives a `TimeZone`, and its function `offset(at: Instant) -> Duration` is pure. The zone is taken along like any other value, and rule 1 holds by itself:

   ```mosaic
   let zone = clock.time_zone()
   rows = await in_background(() => entries.map(e => Date.at(e.at, offset: zone.offset(e.at)).text()))
   ```

   It is built when a program asks for it.
3. **What goes in and comes out.** Every value, except functions, `View`, tasks, `Canvas`, and handles of JavaScript, Swift and Kotlin. This also holds for parts of a value. Handles of C, Rust and `wasm` may go, and so may an `image`. A function that the work makes for itself is fine.
4. **What it costs the window.** Natively, nothing for the way in. For the way back, nothing for numbers, and a little for each text that was there before ([4](#4-native-programs)). On the web, values are copied, which is cheap for lists of numbers and dear for lists of structs ([5](#5-the-web)). A program can't see the difference.
5. **Several.** They run side by side, and begin in the order of their calls as cores become free. They may arrive in any order, each in a turn of its own. Who needs an order waits: `let (a, b) = await (in_background(() => f()), in_background(() => g()))`.
6. **Cancelling** follows the rules for every task: when its owner goes, when a `watch` starts again, when the task that waits is cancelled. A work that hasn't begun never begins. One that runs is left at the next loop or call, and what it had made is freed. Nobody sees whether it was still running. It takes ~1 ms natively and up to a second on the web. Only C in the middle of a call goes on to its end, if it has no [`cancel:`](#13-c-second-round).
7. **Stops.** If the work stops (`panic`, a wrong index, an overflow), the program stops in the turn in which the value would have arrived, with the same code, message and place as anywhere. If the work was cancelled before, nothing happens. A stop can't be caught here either.
8. **`print`** in a work: the lines appear when the value arrives, in their order. Those of a cancelled work don't.
9. **An `async computed` that only computes** treats a change of its inputs in another way. That is one whose call uses no service and writes no state, so it is a work, or a function of one's own around works. The run that is on its way may go on for up to 250 ms. If it arrives by then, it sets `x.value`, and `x` stays `loading`. Then, or when the time is over, the run with the newest inputs begins. There is never more than one.
   The 250 ms count from the change since which *this run* has been out of date without a break; if the inputs become again what they were, it isn't out of date any more. Counted from the last change, a slider that doesn't rest would never see the time end. Counted from the first change since the last value that arrived, one run that takes too long would leave no time for those after it. `x.reload()` cancels the run at once: who asks for it doesn't want the old one.
   Without this rule, a slider that doesn't rest would cancel each preview before it is ready, and the photo would stand still. For all others nothing changes: an answer from a server for an old question is of no use.
10. **Limits.** As many run at once as there are cores without one, but at least 2 and at most 64 (on the web 8). All others wait, without a limit for their number. A work has the same limits for calls inside each other, items and memory as a turn. There is no limit for its time.
11. **Nothing comes back**: `T` may be `void` if the work calls foreign functions: `await in_background(() => save_all(db, rows))`. Without them, such a work does nothing, and neither does one whose value nobody uses: a warning, `statement.unused`.
12. **When the program ends**, works that run are cancelled. The program waits for them for at most 1 s and then closes the handles that are open. If a call of C still runs after that second, the program ends without closing its handle.

**The one mistake that is left.** While a program waits, somebody else can write the state that it began with:

```mosaic
light = await in_background(() => light.further(world, from: eye))   // async.old_value: what a handler did to `light` meanwhile is lost
```

This is no race of cores, but the old one of `t += await f()`, and it gets the same warning. There are two right ways, and the warning names them:

```mosaic
var now = light                                                 // 1. only this loop writes `now`, and a state shows it
now = await in_background(() => now.further(world, from: eye))
light = now

let more = await in_background(() => parse(part))               // 2. the work gives what is new, and the turn adds it
rows.append(more)
```

The second is also the fast one for lists: only the new rows travel.

**A function of one's own** that uses it is `async`, and has `needs { }` as every function that waits:

```mosaic
import std.threads.{in_background}
import std.ui.{Photo}

async func thumbnail(photo: Photo) -> Photo needs { } = await in_background(() => photo.smaller(to: 200))
```

**For the checker**, `in_background` is a special form and no ordinary function: its parameter takes a lambda or a name, never a value of a function type (`background.lambda`). Where an `int?` or a type with a condition is expected, the lambda gives just that, while other functions with a type parameter take the type below: `let first: int? = await in_background(() => points.find(p => p.x > 9))`. Which types a type parameter brings into a work is followed from each call of the generic function to the lambda, because generic functions are checked once. Chapter 6 has two rules for where a function with effects may stand, and this parameter is a third one, only for effects of foreign functions. `lambda.stale` isn't given in it: the lambda is used once, at the call, so `now = await in_background(() => now.further(…))` in a loop is right.

**Why this way.** *Dart*'s `Isolate.run(() => …)` reads as well, but copies everything on the way in, takes a whole object along if the lambda names one of its fields, and fails while the program runs if something in it can't go. Here a lambda takes what it reads, and what can't go is an error in the editor. In *Swift*, functions have marks (`@concurrent`), and who wants to know where code runs has to know the marks of everything around it. *Kotlin* and *Java* share memory and leave the rest to people. *JavaScript* has workers with messages and files of their own. Purity was in Mosaic already, so all that was missing is one function.

**Between the checker and the targets** it is `ExprKind::Background(func, captures)`, of the type `Task(T)`: a function and what it captures, evaluated at the call, like `Closure`. At the end of `mono`, after the text of the inputs is written down, a pass (`mosaic_ir/src/background.rs`) makes a second version of each function that a work reaches and that reads something of a component, a service or the theme. That becomes a capture. After it, a work reads no cell, no service and no token, and `validate` checks that. So a target only calls a function with values, in no instance.

A computed value needs two more things, because it "is taken along if it is up to date, and otherwise worked out once":

- `ExprKind::Known(cell)`, of the type `T?`: the value of the cell if it is up to date. `none` is always right, and only slower.
- `func.once(work: () -> T) -> () -> T`: a function that works out its value at the first call. Giving back `work` is always right, and only slower.

## 3 Many at once

There is no word for it.

```mosaic
import std.threads.{in_background}

let rows = await in_background(() => lines.map(line => parse(line)))
```

**In a work, `map`, `filter`, `compact_map`, `flat_map`, `sorted`, `sorted_with` and kernels with `over` use all cores that are free.** In a turn they use one, as today. *Built* for native programs: see [pieces.md](../work/local/pieces.md) and, for kernels, [kernel-pieces.md](../work/local/kernel-pieces.md) for what is cut and what isn't.

1. *The result is the same*, in every detail: the order, the first stop (that of the least index), and the lines of `print`. This is possible because a function value that gives a value is always pure. In other languages the caller has to promise it, so they have a second word (`par_iter`, `parallelStream`).
2. *When.* The first items are run on one core for up to 1 ms. If the rest would take longer than that and a core is free, it is cut into pieces of about 1 ms. So a short list costs nothing, and nobody chooses a size.
3. *Inside of each other.* A `map` in a `map` is cut only if cores are still free. Whole works come before pieces of others, so a long export doesn't hold up a preview.
4. *Not cut:* `for`, `while` and `fold`, which go from one step to the next; functions that call foreign code with effects, or `pure` foreign code with a handle, because a handle does one thing at a time; and on the web lists whose function comes from a variable ([5](#5-the-web)).

**A kernel or `map`?** A kernel is for numbers: it uses lanes, the GPU, and versions that are compared with each other ([gpu.md](gpu.md)). `map` is for everything else. `f.over(…)` stays what it is, a pure function that gives its result at once. Whoever doesn't want to wait for it in the turn writes the same as for everything:

```mosaic
import std.threads.{in_background}

let shown = await in_background(() => tone_map.over(blur.over(pixels), exposure: 1.2))
```

[gpu.md](gpu.md) says `await tone_map.over(…)`. That form isn't added: one function would have two kinds of calls. Between the two kernels above, the data stays on the GPU. In a turn, a kernel runs on the CPU, because a GPU answers later.

**One by one, with something to see:** `await photos.map_async(photo => export(photo), at_once: 4)`, where `export` is an async function that works in the background, writes a file and counts. This is right for some large things. For many small ones, `map` in one work is a hundred times cheaper.

## 4 Native programs

*Built in another way than this chapter says: with marks ([low-level.md 10](low-level.md#10-order-of-building), step 8) and without a second version of each function, without arenas and without a copy at the end. A block that a work gets is marked with all that is in it, and from then on its owners are counted with atomics. The price: the window walks once through what it gives, 30 ms for 1.2 million rows with 3.6 million blocks (measured), and functions in a program with works count with a branch more. What is gained: the way back costs nothing, and there is one version of everything. Programs without works are the same as before. Works are left in time without arenas, too: see `runtime/src/own.h` and what comes next. The rest is the first design.*

*Leaving, as it is built:* the window sets the end of the stack of the work's threads to the highest address. Loops with a call or another loop in them compare it in each round, short `while` loops every 1024 rounds, and functions that call themselves have compared it before anyway. A work doesn't count owners of what it was given while it runs: it adds up the changes, with a small number for each place in the pages of memory where such blocks lie, and tells the blocks at its end, so there is nothing to take back when it is left. Of what it makes, the core knows which chunks and batches its threads got for their pools, and which large blocks. All of that goes back at once.

For threads, one question decides everything: who counts the owners of a value? Mosaic's counts are plain numbers, written by one thread. That stays. **No type needs atomic counts**, and a program without `in_background` is compiled as today, to the same bytes.

**The way in costs nothing.** The call keeps an owner of each value that the work reads, as a lambda does. So for the time of the work, each of them has two owners, and whoever wants to change it copies first. This is the rule that exists. It follows for everything inside: whoever copies the outer value gives its parts one more owner. What the work can reach doesn't change and isn't freed, and nobody has to walk through it.

**The work doesn't count what isn't its own.**

1. Functions that a work can reach are generated a second time, for threads. The core of the runtime (C) is built twice as well, with other names, and linked only if it is used. The two versions differ only in the inline functions of `mosaic.h`.
2. `owners` of a block that a work has made has bit 31 set. Bits 24 to 30 are the number of its thread (1 to 125), and bits 0 to 23 the count. If this count is full, it stays full, and the block lives until the work ends. Blocks of the window look as today, so `mos_keep`, `mos_left` and `MOS_STATIC` don't change.
3. For a thread, a block is its own, or lent. It never writes to a lent block: `mos_keep` and `mos_left` do nothing, and a change copies. That is how all code treats static data today.
4. The window's thread counts on while the work reads. So in programs with `in_background`, both read and write `owners` as relaxed atomics. On x86-64 and arm64 these are plain loads and stores, without a lock.

**Rust functions that make values.** Pure code also reaches functions in Rust: `mos_unicode_upper`, `_lower` and `_graphemes` (`look.rs`), and the ~25 of `locale.rs` that give texts and lists. They ask the C core for memory, and today that is always the window's. So each of them gets a first argument, a constant table with the functions `alloc`, `text` and `list` of the core that calls it (`mos_core` in [16](#16-what-is-appended)). An `image` has a number in the window's runtime. One that a work makes is only its data, and gets its number when it arrives.

**Its memory is its own.** Each work has an arena: chunks for blocks up to 256 bytes, and a table of the larger ones. Being cancelled or stopped is a `longjmp` to its beginning. Then the handles that it has made are closed, and the arena is thrown away. So no function of the core may hold memory from elsewhere while it calls code of the program.

**With C in the middle.** A C function that calls a function of the program must not be jumped over: SQLite would keep its lock for ever. So a function that C calls is a goal of its own for `longjmp`. A stop or a cancel inside of it goes there and is noted, and C gets 0. If C calls again, it gets 0 at once. When the C function has returned, the work is left. If the handle has a `cancel:`, that is called meanwhile, so C comes back soon. The same holds in a turn for the condition of a refinement type, which may stop without ending the program (`MOS_TRY`). This is why functions for C may give only what has a 0 ([13](#13-c-second-round)).

**The way back.** At its end the work walks through its result once, on its own thread, with a function for each type like `T_drop`:

- Small blocks are copied, side by side, into blocks for the window. The old block remembers where its copy is (the number 126 in `owners`, the address behind it), so what was shared stays shared. The counts are made anew.
- Large blocks change hands and aren't copied. A list of numbers is one block, so 100 MB of pixels cost as much as one. While the work walks, their new counts are in the table, with 32 bits.
- For each place that holds something lent (a text of the old list in a filtered new one), the address is noted. Neighbours with the same address are one note with a number, so `List.filled(40_000_000, name)` is one note.

Then the arena goes. The window's thread adds the owners in the notes, between turns and for at most 2 ms of each picture. Only then does the turn begin that gets the value. For numbers there is nothing to add. One note took 6 ns when the texts lay in order and 16 ns when they didn't, in a small C program, and up to 95 ns in another try on the same busy machine. So 1.2 million rows would take one to a few dozen pictures, in which nothing stands still. Step 11 measures this on a quiet machine before the rest is built.

The blocks for the results have to come from somewhere, or a program with a work in each picture would grow forever. The window's lists of free blocks (17 pointers) go along with the work, and what is left comes back with the result. If several works run, each gets what has been freed since the last one began.

**Given, not lent.** If the call is the last use of a list of numbers, a text or `Bytes`, and this is its only owner, then the work gets it, writes its own number into it, and may change it in place. After a cancel it goes with the arena. This is only for blocks of more than 256 bytes that hold no counted parts: for them, nobody has to correct counts if the work is left in the middle. Lists of structs and texts are always lent, so a work that changes one copies it, on its own core. So for rows that come piece by piece, let the work give only the new ones ([above](#the-rules)).

**Pieces** ([3](#3-many-at-once)) are works for which everything of the outer work is lent. Their way back leads to the outer work instead of the window, which gets their blocks with its own number. Its own thread takes pieces as well, but none of other works, so nothing can wait in a circle. A work that is left waits until its pieces are left, before its arena goes.

**Threads.** Made at the first use, as many as rule 10 says. Their stack is as large as the main one. They have the priority below that of the window: `QOS_CLASS_USER_INITIATED` on Apple's systems, `THREAD_PRIORITY_BELOW_NORMAL` on Windows, `nice` 5 on Linux and Android.

**`static` variables of the core.** Once for each thread: `mos_stack_end`, `mos_trying`, the pools, and `stopping`, `waiting` and `depth` in `base.c`. `one_character` in `str.c` fills its table when it is first asked. The table becomes a constant that the generator writes. `mos_newest` in `foreign.c`, the list of open handles: a work has a list of its own, which is joined to the window's on the way back. `mos_foreign_text` writes a zero behind a text before C gets it: a lent text is copied for that. Constants that are computed are there before the first work begins.

**Leaving in time.** The second version of a function looks at a flag at the end of each round of a loop that contains a call or a loop, and at the beginning of a function that calls itself. Functions of the core that go through a whole list (`concat`, comparing, `sorted`, hashing) look every 10,000 items. This costs the work ~1%, and the window's code nothing.

**Large things are freed in pieces, too.** When the last owner of a list with more than 10,000 blocks goes, it is put into a queue, and at most 1 ms for each picture is spent on it. Handles are the exception: a list with handles in it is freed at once.

**Terminal.** The same threads.

**Why this way.** *Swift* counts everything with atomics, always, which makes a count ~5 times as dear in programs that never need it. *Rust* lets the programmer choose (`Rc`, `Arc`) and explains each wrong choice with `Send`. *Koka* and *Lean* mark a value and all of its parts as shared before a thread gets it: the window would walk through 1.2 million rows. *Dart* and *Erlang* copy. Our work doesn't count at all, because the window holds for it what it reads.

## 5 The web

A `Worker` shares no memory with the page, and that is fine: values don't change, so a copy can't be told from the original.

**What is built** (step 13), and what is different from the design below:

- Works that need nothing of the page and can take a while run in workers, from `work.js`. The others, such as those that call JavaScript, run in place. What decides it is in `crates/mosaic_js/src/code/apart.rs`, and [the README of the runtime](../../crates/mosaic_js/runtime/README.md#workers) has both sides.
- *A stop* isn't sent. The page runs the work once more and stops by itself, so that code, words and place are the same as everywhere. It takes the time of the work once more, in the page.
- *Long lists* go in pieces, so sending them doesn't hold up the page, and each worker gets a list once. This is for lists of more than 1,000 items, however large these are. Other values go each time.
- *Cancelling* ends the worker after a second, or at once if another work needs its place. The questions to a `blob:` address aren't there.
- *Without workers* there is no line in the console.
- Lists of numbers are still arrays of numbers, and are copied. Kernels on the GPU and isolation aren't there.
- *Pieces* are there for each loop that only makes a list (`map`, `filter`, `flat_map`, `compact_map`, and loops written like that), wherever it stands in a work, but not inside another loop. There are no generators: the worker leaves the work at the loop, others do the pieces, and then the work runs once more from its beginning and gets the finished lists. Works are pure, so it comes to the same place. If the loop is the whole work, the page puts the lists together, and nothing runs twice. The same pass as for native programs finds the loops (`crates/mosaic_ir/src/pieces.rs`).

**What comes out.** HTML and CSS: nothing. JavaScript: `work.js`, only in programs that use `in_background`, with the functions that works can reach and the parts of the runtime that these need. `app.js` grows by ~0.7 kB with brotli.

```js
// app.js: `now = await in_background(() => now.further(world, from: eye))`
now = yield* work(1, [share(now), share(world), eye]);

// work.js
const works = [shapes => World$of(shapes), (now, world, eye) => Light$further(now, world, eye)];
```

- What the lambda reads is taken at the call and sent as a list. What a function of the component reads becomes parameters of its second version. The number of the work, a number for the answer and the values are the message; the answer is a value, a stop, or lines of `print`.
- Workers are made at first use (~20 ms, not on the page's core), as many as [rule 10](#the-rules) says, by `navigator.hardwareConcurrency`. The idle ones end after 30 s.
- *Values* go as they are: numbers, texts, plain objects, arrays, `Map`, `Set` and `BigInt` can all be cloned by the browser. `share` before sending makes sure that `_own` says "nobody's" in the copy, and that the page copies before it changes the original. An `image` goes as its address or its data.
- *Lists of numbers* are one block of memory. If this was their last use, their buffer is transferred, without a copy, and always so on the way back. Otherwise they are copied.
- *Never twice.* Values don't change, so a worker keeps what it was sent, and the next message holds only a number. `world` in the example goes to each worker once. A `WeakMap` knows the numbers, and a `FinalizationRegistry` tells the workers what they can forget. This is for values of more than ~10 kB.
- *Pieces.* A `map` whose lambda is written there can be cut. The page gives the pieces to workers, because workers can't wait for each other without `Atomics.wait`. First only for a work that is nothing but this one `map` or kernel, as in `in_background(() => lines.map(line => parse(line)))`. Later for all: a function in `work.js` with such a `map` in it becomes a generator, which `task.js` can do already. The results are the same before and after.
- *Kernels on the GPU*: if the work is only kernels, the page starts them itself, and no worker is needed.
- *Without workers* (a page from `file://`, a strict `worker-src`): in place, in a turn of its own, with one line in the console. *`.exact`* and the playground do the same at first.

**Cancelling.** The worker looks by itself whether its work is still wanted. If not, it throws, catches that at the top, and keeps what it was sent. To look, it needs no message: each work has a `blob:` address, which the page takes back (`URL.revokeObjectURL`) when it cancels. The worker reads the address with an `XMLHttpRequest` that isn't `async`, and an error means "leave". Loops count, look at the time now and then, and ask after 16 ms, or later if the last question took long, so that asking costs at most 5%. With isolation (below), it reads a flag in shared memory instead.

This was tried in Chromium 159, without isolation: the work ended 13 to 160 ms after the cancel, and the worker still had its values. One question took ~15 ms there, with a processor that was full. Safari and Firefox weren't tried. The first worker tests it when it begins (a strict `connect-src` can forbid it), and where it fails, or when a worker hasn't answered for 1 s, the page ends the worker with `terminate` and sends the values again to the next one.

**With cross-origin isolation**, lists of numbers of more than 1 MB are put into a `SharedArrayBuffer` once, for all workers. Without it, there is a copy for each. Nothing else depends on it, because its two headers take pictures and frames of other sites away from a page. So a program asks for it:

```toml
[web]
isolated = true
```

Then `mosaic run` sends `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`, and `mosaic build` says that the server must send them, too. Without the line, neither does anything, so a program sees the same pages while it is written and when it is finished.

**`Bytes` are a `Uint8Array`** in the web runtime. As arrays of numbers, 40 MB took 31 s ([additions 16](additions.md#16-later-steps)). `push` needs room at the end: the array is a view into a longer buffer. *Lists of other numbers stay arrays*, though the first plan was typed arrays for all: measured, reading them isn't faster, and copying or making lists of up to 20 numbers takes several times longer. Only memory and the way to a worker would gain ([report](../work/local/typed-lists.md)).

**What it costs.** Sending holds up the page: in the same try, ~2 µs for each struct and ~7 ms for each MB of numbers, which on a quiet machine is a fraction of that. A list with a million structs is a second or two in which nothing moves. The same data as a few lists of numbers takes some milliseconds. The message `background.large` says so ([8](#8-finding-what-is-slow)).

## 6 The interpreter and tests

**The interpreter runs works on its own core**, one after the other, in the order of their calls. Its values can't go to another thread. It can stop where code jumps back or calls a function by its name, and it does so: the work has a stack of its own, and gets 4 ms of each picture. So a window under `mosaic run` keeps moving, though the work takes longer. `map`, `filter` and `sorted` are written in Mosaic, so they are cut, too; a kernel with `over` stays in one piece. In the playground, which has no clock for this, a slice is a number of steps. Since values don't change, a work computes the same whether it is cut or not. What `mosaic build` makes shows the real speed.

**In tests** a work is done when the action returns that has started it, as with everything else. What else is known at once comes first, then the works, in the order of their calls, each in a turn of its own:

```mosaic
test "the search finds a line" {
  let files = TestFiles(["a.log": "one\ntwo errors\nthree\n".to_bytes()])
  let view = render LogView(file: File("a.log", "a.log")) with { files }
  view.find(.search_field, "Search").type("err")
  expect view.text.contains("two errors")
}
```

Who wants to look at the middle says how long works take on the clock of the test. `TestClock` gets the property `work: Duration = 0s`:

```mosaic
import std.test.{TestClock}

test "a new search ends the old one" {
  let clock = TestClock(work: 100ms)
  let files = TestFiles(["a.log": "one\ntwo errors\nthree\n".to_bytes()])
  let view = render LogView(file: File("a.log", "a.log")) with { clock, files }
  clock.advance(1s)
  view.find(.search_field, "Search").type("err")
  clock.advance(50ms)
  view.find(.search_field, "Search").type("three")
  clock.advance(100ms)
  expect view.text.contains("three") && !view.text.contains("two errors")
}
```

With it, works arrive in the order of their calls, each `work` later than it began, and any number runs at once. Rule 9 goes by the same clock.

**Recordings** hold which operation arrived when, as for all operations, and for a work also the value only if foreign functions were called. Replaying computes the others again.

## 7 The prover and the optimizer

**What the prover assumes.**

- The value is `work()` with the states of the call. It isn't unknown, like that of a service: the prover follows it as if it stood in the turn. So it can prove that a picture has as many points as the photo, and that each `Hit` has a line that exists.
- It arrives in one later turn, or is cancelled. Between the call and the arrival, everything can happen that can happen while a program waits.
- That it arrives at all is only assumed for a work whose loops surely end: `for`, functions like `map`, and a `while` for which the prover finds a number that falls in each round. For any other, "`s.reaches(p)`" through this work is *unknown*, and says which loop it is.
- A stop in a work is a stop of the program, in the turn in which the value would have arrived. What must hold in it (an index in range) must be shown as elsewhere, and the states that count are those of the call.
- With rule 9, `x.value` is the result for some inputs that were there in the last runs, not always for the newest. This is what `loading` says today.
- Results of foreign functions are any value of their type, as before.
- `map` is `map`. That it is cut can't be seen, so the prover doesn't know it.

**What the optimizer may do.** It never moves a work into the turn, also if it is small: when a value arrives can be seen. It takes along only the parts of a value that are read (`photo.width`, not the photo). A `computed` that the work reads is taken along if it is up to date. If not, the work gets what it reads, and computes it once.

## 8 Finding what is slow

Nobody writes `in_background` before it is needed, and nobody should guess where. So programs in development say it. Each message comes once for each place in the program, in the terminal, in the editor and in the MCP server.

A turn that takes more than 50 ms, or the third one of more than 8 ms from the same place:

```
turn.long: this turn took 340 ms, so 40 pictures were left out
  --> src/studio.mos:18:5
18 |     tree = Bvh.of(world)
   |            ^^^^^^^^^^^^^ 320 ms, for 82,000 items
   = it is pure, so it can run beside the window: `tree = await in_background(() => Bvh.of(world))`
```

A handler can wait, and a `computed` can't. For a `computed`, a property or an argument in the view, the last line is another one:

```
   = it is pure, so it can run beside the window: `async computed shown = in_background(() => rows.sorted(by: r => r.name))`.
     `shown.value` is `none` until the first one is there: `shown.value ?? []`
```

A list that is copied for a change, for more than 1 MB, the third time (105):

```
list.copied: `push` has copied 1,200,000 items (19 MB) three times
  --> src/rows.mos:41:7
41 |       rows.push(row)
   |       ^^^^ `before` in line 38 has the list too
   = a list is copied when it changes while somebody else has it. If `before` isn't needed afterwards, end its use before line 41
```

The compiler knows the second place if it is in the same function. If not: "something outside of `add` has the list too".

`background.large` (web): "Sending `rows` to a worker took 800 ms in the turn, for 1,200,000 objects. Lists of numbers cost much less." `extern.waiting`: "This turn waited 1.2 s for a work that is using `db`. Make this call in the background, too."

The interpreter has the times from the calls of a turn. A compiled program that is started with `MOSAIC_TURNS=1` measures turns only, and names the handler.

## 9 Files

```mosaic
import std.time.{Instant}

/// A file or a folder. What is in it isn't read.
export struct File {
  path: string
  name: string
  size: ByteSize = 0b
  /// When it was changed last.
  changed: Instant? = none
  is_folder: bool = false
}
```

| Function of `files` | |
| --- | --- |
| `async read(path)`, `read_bytes(path)`, `write(path, text, overwrite: true)`, `write_bytes(path, data, overwrite: true)`, `remove(path)` | as today, and as decided in additions 18 |
| `async read_part(path, from: ByteSize = 0b, to: ByteSize, whole_lines: bool = false) -> Result<Bytes, FileError>` | The bytes from `from` up to but not including `to`, as `slice` does it. What is behind the end isn't there, so at the end the result is empty |
| `async append(path, data) -> Result<void, FileError>` | Writes at the end, and makes the file if there is none |
| `async entry(path) -> Result<File, FileError>` | What is at this path |
| `async changed(path, since: File? = none)` | Ends when size or time are others than in `since`, at once if they are already. Without `since`: at the next change by somebody else |
| `async entries(folder) -> Result<List<File>, FileError>` | What is in a folder, by name. It replaces `list` |
| `async make_folder(path)`, `move(from, to)`, `copy(from, to)` `-> Result<void, FileError>` | `make_folder` also makes those above it, and one that is there is fine. `move` and `copy` don't overwrite: `.already_exists` |
| `async choose(types, many) -> List<File>`, `choose_folder() -> File?` | The person chooses. Nothing is read |
| `async choose_place(name) -> File?` | "Save as": the person says where. Then `write` to its path. Where a program can't write to a place that was chosen, `none` |
| `async save_as(name, data: Bytes) -> bool` | Writes or downloads once, everywhere |
| `async save_copy(name, of: File) -> bool` | The same for a file that is there, however large: nothing of it is read into the program. Not built. It has a name of its own, so that `save_as` can stay as it is |

`DropItem` has `case file(File)` instead of `case file(name, data)`. Most programs write one line more, `await files.read_bytes(file.path)`, and a film of 8 GB that somebody drops doesn't end the program.

1. **The path is the handle.** There is nothing to open and nothing to close. The runtime keeps a file open for some seconds after `read_part`, so a loop doesn't open it a thousand times.
2. **Line by line:** `whole_lines: true`. The part ends behind its last line break. If there is none in it, the reading goes on to the next one, and at the end of the file it goes to the end. So no line and no character is cut, and the next part begins at `from + 1b * part.count`. (A line that is still being written can come in two parts.)

   ```mosaic
   import std.files.{FileError}
   import std.threads.{in_background}

   async func count_lines(path: string) -> Result<int, FileError> needs { files } {
     var (at, lines) = (0b, 0)
     while true {
       let part = await files.read_part(path, from: at, to: at + 4mb, whole_lines: true)?
       if part.is_empty { return .ok(lines) }
       lines += await in_background(() => part.count_where(byte => byte == 10))
       at += 1b * part.count
     }
   }
   ```
   `files.lines`, `read_lines`, `open` and `stream` lead here (`type.unknown_member`).
3. *A part* has at most 2 GB, the limit of a list. More is `.failed("a part of a file can have 2 GB at most")`. `from` after `to` gives nothing.
4. *When the file changes in the middle*, a part has what is there when it is read. Whoever needs one state of a file reads it in one go. Whoever follows a file asks `entry` first and gives it to `changed`, as the log viewer does. So no change between the two is missed.
5. `ByteSize` counts whole bytes in 64 bits, has its own text (`4.2 MB`), and can't be confused with a number of items. It gets the units `b` and `gb`: `1b * bytes.count`.
6. *Bytes and texts.* `string.from_utf8(bytes) -> string` puts U+FFFD where bytes are wrong. `string.from_bytes` keeps giving `none` then.
7. `Media.file(file)` is a film or a sound that was chosen, for `player` ([additions 15](additions.md#15-sound)). It is played from its place, not from memory.

**Targets.** *Native and terminal*: `pread` on the threads for files; the path is that of the system. On macOS, iOS and Android, the permission for a chosen file holds as long as the program runs. *Tests*: a `TestFiles([path: data])` in memory, with `chosen: List<string>`. *Web*: a chosen file gets a made-up path such as `chosen/3/cat.png`, which is valid until the page is left; behind it is the browser's `File`, and `read_part` is `file.slice(from, to).arrayBuffer()`. Other paths are in the private storage, as today, and `save_copy` gives the browser that file without reading it.

| On the web, for what was chosen | Chrome, Edge | Safari, Firefox |
| --- | --- | --- |
| `choose_folder` | `showDirectoryPicker` | `<input webkitdirectory>`: the files that are in it at that moment |
| `entry`, `entries`, `read`, `read_part` | yes | yes. After a change on the disk: `.failed("the file has changed: choose it again")` |
| `write`, `append`, `remove`, `make_folder`, `move`, `copy` to there | yes, the browser asks once | `.denied`: offer `save_as` |
| `choose_place` | `showSaveFilePicker` | `none`: offer `save_as` |
| `changed` | looks once a second | doesn't end |

**What is built** (step 5), and what is different:

- `save_as` takes `Bytes`, and stays so: a copy of a large file gets `save_copy`, in step 8. `Media.file` belongs to sound.
- `read_part` opens the file each time. A loop with parts of 4 MB doesn't notice it.
- On Android, `choose_folder` is always `none`. Chosen files are copies in the cache of the app, and what is written to `choose_place` goes to its place when the writing is done.
- `remove` on the web only removes files, as on the other targets.
- Folders have a time only where the system tells it, and in tests and on the web they have none.

*Left out*: opening a file of last week again without asking (it needs marks that systems keep), and locking.

## 10 HTTP

**Bodies are the same in both directions.** *Built, but for `.file`.*

```mosaic
export enum Body {
  case empty
  case text(string)
  case bytes(Bytes, type: string = "")
  /// Read while it is sent. The name goes along, and its ending says the type.
  case file(path: string)
  case form(List<(string, Body)>)
  static func json<T: Codable>(value: T) -> Body
}
```

```mosaic
let made = await http.post("https://shop.example/orders", .json(order))
let sent = await http.post("https://cats.example/new", .form([("title", .text(title)), ("photo", .file(photo.path))]))
let icon = await http.get("https://cats.example/icon.png")?
let bytes = icon.bytes
```

- `Request.body` and `Response.body` are a `Body`. `Response` has two computed values: `text`, in which wrong bytes are U+FFFD, and `bytes`. Its `headers` have a default now. In a test: `Response(status: 200, body: .text("[]"))`.
- What a server has sent is `.empty` without bytes, `.text` if all bytes are UTF-8 without a mark in front, and otherwise `.bytes` with the `Content-Type` of the answer. Only the bytes decide, because servers often say something else. `Request` has `text` and `bytes`, too: a fake reads there what the program has sent.
- `Content-Type` comes from the case, if the program doesn't set it: `.text` is `text/plain;charset=UTF-8`, `.bytes(data, type: "image/png")` says it, and without `type` it is `application/octet-stream`. (`files.save_as` takes the type from the ending of the name then.) In a form, `.bytes` gets the name of its field as the name of a file. A form of texts only goes as `application/x-www-form-urlencoded`, any other as `multipart/form-data`, as an HTML page does it. A form in a form gives `.failed("a form can't be inside of a form")`.
- `HttpError.status(code, body: string)` stays, with the first 64 kB of the text.
- A larger answer than `Request.max_size`, 100 MB if nothing else is said, is `.failed`. A few kB on the way can be many GB in memory. When `download` is there, it needs no such limit.
- Redirects are followed in `services.mos`, too, by the rules of browsers, so that no system sends a method again without its body, or a secret to another server. Only pages leave it to `fetch`, which doesn't say where an answer leads.

*How it is built:* `std/core/services.mos` makes the bytes and the `Content-Type`, and reads the answer. The runtimes know only `http.exchange`, which sends bytes and gets bytes with any status, so there is one form and one boundary for all of them.

**In parts, and with progress.** Built.

```mosaic
await http.lines(Request(url, method: .post, body: .json(question)), line: text => add(text))
await http.events(Request(url, method: .post, body: .json(question)), event: e => words += e.data)
let saved = await http.download(Request("https://cats.example/film.mp4"), to: "film.mp4", received: t => progress = t.share)
```

| | |
| --- | --- |
| `http.parts(request, part: (Bytes) -> void, start:)` | The bytes as they come, each part in a turn of its own. `start` gets the status and the headers before the first one |
| `http.lines(request, line: (string) -> void)` | Whole lines, whatever the parts are. For servers that send one JSON value in each |
| `http.events(request, event: (ServerEvent) -> void)` | Server-sent events, with `name`, `data` and `id` |
| `http.download(request, to: path, received: (Transfer) -> void)` | Into a file, never into memory. The file is there when all of it is: until then it has the ending `.part`. If it fails or is cancelled, that is removed. `Transfer` has `done`, `total` and `share` |

1. They belong to whoever calls. After a cancel nothing is called, and the connection is closed.
2. The next part is read when the turn for the last one is over, so a server can't fill the memory of a program that is busy: natively, at most 256 kB wait. Who puts parts aside for a slow work uses `download`, then `files.read_part`.
3. With a status outside of 200 to 299, nothing is called: the text is in the error.
4. If the connection breaks in the middle, the parts that came were given, and the result is `.error(.offline)`.
5. `timeout` is the longest silence here, and `max_size` the longest line or the largest event. For `send`, both are what they were.
6. If the answer is packed (gzip), `done` counts what the program gets, and `total` is `none`.
7. On macOS and iOS, a native program gets nothing of an answer without a `Content-Type`, or with `text/plain`, before 512 bytes have come or it ends. `NSURLSession` guesses the type from them, and holds back the status and the headers as well. Apple doesn't document it: [programs measured it](https://developer.apple.com/forums/thread/64875). There is no public way to turn it off. WebKit does it with a private property ([`NetworkDataTaskCocoa.mm`](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/NetworkProcess/cocoa/NetworkDataTaskCocoa.mm)). So the server has to name another type, or send `X-Content-Type-Options: nosniff`. `text/event-stream` and JSON aren't held back.

They aren't parameters of `send`, because a fake has the same parameters as `http`, so each fake would have to take them. They ask `send` themselves, and with a fake that only has that, the whole answer is one part.

*How it is built:* a request can have the number of a line. Then `send` calls `http.open(line, …)` and not `http.exchange`, and gets an answer without a body. `http.hear(line, timeout)` gives the next bytes, or none at the end, and `http.hang_up(line)` closes it. Everything else is in `std/core/services.mos`, once for all targets: lines, events, files, and what is an error. *Native*: a thread for each answer reads until 256 kB wait, and `mos_http_hear` takes what is there. *Web*: `fetch` and `answer.body.getReader()`. *Tests*: `TestHttp` is the server. *Files*: `files.move(part, to, overwrite: true)` puts the file into its place in one step. On the web, each `append` copies the file, so there it is written in larger pieces the longer it gets.

**Events that go on, and what is sent.** Built.

```mosaic
await http.subscribe(Request("https://news.example/live"), event: e => news.push(e.data), problem: why => trouble = why)
let made = await http.upload(Request(url, method: .post, body: .form([("film", .bytes(film))])), sent: t => progress = t.share)
```

*Why `subscribe` is in the library*, and not a recipe as other [retries](async.md#11-what-else-programs-need): `retry` of [async](async.md) is ten lines, because its program says what is worth another try. Here the HTML Standard and HTTP say it, and what they say is more than 100 lines in the library. Much of it is easy to get wrong: an `id` counts only when its event is finished, and stays for the events after it; `retry` isn't in a `ServerEvent`; 204 and most statuses from 400 to 499 are the end; a server that closes at once needs growing pauses, though nothing has failed; `Retry-After` is a number or a date; all programs of a server that starts again come back at the same moment. `events` still asks once, because that is right for a bot that is asked with `.post`.

| | |
| --- | --- |
| Pauses | 1 s, 2, 4, 8, 16, always 30 s, and up to half as much by chance, always longer and never shorter. `retry` takes the place of the first one, from 100 ms, so also `retry: 0` is no hot loop |
| The first pause again | After an event, or a connection of 10 s |
| `Retry-After` with 429 and 503 | Counts if it is longer |
| Whatever the server says | Never more than one hour. The number is chosen: a wrong one from a server doesn't keep a program away for a day, and one request in an hour is no load |
| 204 | The end, `.ok` |
| 400 to 499, but for 408 and 429 | The end, `.error`. `EventSource` also ends after 500 and 503, but these are what a server says that is just started again |
| Something that isn't `text/event-stream` | The end, `.error`: mostly the page of a login. Without a `Content-Type`, it is taken for events |
| Other methods than `.get` | `.failed`, and nothing is sent. Each connection would do again what the request does. Services that start something with `.post` give an address to go on with |
| Silence | `timeout` is the longest one, 30 s if nothing else is said. After it, it asks at once and says nothing, because nobody knows whether the connection was lost |
| `problem: (HttpError?) -> void` | As `socket.problem`. A cancel ends the pause and calls nothing |

*How `upload` is built:* one more function of the runtimes, `http.left(line)`, gives the number of bytes of the body that have left. The library asks for it ten times a second while it waits, so no runtime has to wake the program for it. *Native*: libcurl and `NSURLSession` tell it. For WinHTTP and `HttpURLConnection`, the body is written in pieces of 64 kB, which are counted. *`mosaic run`*: the bar of the program `curl`, to a thousandth. *Web*: `fetch` doesn't tell it, in any browser, so only such a request goes through `XMLHttpRequest`. Cookies and redirects are the same. What it costs:

- A request to another server gets a question in front of it (`OPTIONS`), because the page listens to what is sent. So it isn't what `send` does by itself.
- It can't stay where an answer leads elsewhere. With `redirects: false`, the request goes through `fetch`, and only the start is told.
- The answer comes in one piece. For an answer in parts there is no progress of what is sent.
- About 20 lines of JavaScript, only in programs with `upload`. A program whose logic is WebAssembly always has them in `mosaic.js`.

**Not built:** `.file(path)` in a `Body`, so that nothing is read into memory.

**Why no stream type.** *Fetch*, *Dart* and *Swift* have one, and with it a second kind of loop, of error and of cancelling. A function that is called for each piece, or an async function that gives the next one, does the same with what exists ([additions](additions.md#what-is-still-missing) left it out on purpose).

## 11 Sockets

```mosaic
import std.binary.{Bytes}

export service socket {
  /// Whether messages go through now.
  state connected: bool = false
  /// Why it isn't connected, or why it is over.
  state problem: SocketError? = none
  /// What was given to `send` and hasn't left yet.
  state unsent: ByteSize = 0b
  func send(text: string)
  func send_bytes(data: Bytes)
  /// The next message. `none` when the socket is over for good.
  async func next() -> string?
  async func next_bytes() -> Bytes?
  /// Goes on when `unsent` is zero.
  async func sent()
}
export service Socket for socket {
  property url: string
  property protocols: List<string> = []
  /// The first message of each connection, before all others: who this is, and what it has already.
  property hello: string = ""
}
export enum SocketError {
  case offline
  case closed(code: int, reason: string)
  case failed(message: string)
}
```

A socket is an instance of a service, so there is no object that can be lost, and removing the `provide` closes it (code 1000). Without a `provide`, `consume socket` is `service.missing` ([additions 11](additions.md#11-contexts-without-a-default)). `SocketError` has a `message` for people, as `HttpError` does.

1. **It connects by itself, again and again.** After 1 s, then 2, 4, 8, 16 and always 30 s, each times a random number from 0.5 to 1, so that 10,000 clients don't come back at the same moment. When the system says that the network is back, at once. After 10 s of connection it begins with 1 s again.
2. **It is over for good** if the server closes with 1000, 1008 or a code from 4000 on, or refuses with a status from 400 to 499 other than 408 and 429 (browsers don't tell a status, so there it goes on trying). Then `problem` is `.closed`, and `next` gives the messages that came before, then `none`.
3. **`send` never fails and never waits.** Without a connection, messages stay in a queue and go out in order when it is back, after `hello`. Nobody knows whether the last message before a break has arrived: a program that must know lets the server answer. Who sends much waits with `await socket.sent()`.
4. **`hello`** is what the property says at the moment of connecting. A change of it alone sends nothing. There are no headers, because browsers can't send them. So a token goes into `hello`, and not into the address, which servers write into their logs: `Socket(url, hello: "token $token")`.
5. **What comes in waits until it is asked for.** Two callers of `next` get a message each, in the order in which they have asked. `next` turns a message of bytes into a text with U+FFFD, and `next_bytes` a text into UTF-8, so a program for one kind never misses anything.
6. If more than 16 MB wait, the program stops reading from the network until some are taken. A browser can't do that: there the socket closes with `.failed("messages came faster than the program took them")`.
7. If `url` changes, the old connection is closed, both queues are emptied, and the new one begins. A `next` that waits goes on waiting.
8. Natively a ping goes out after 30 s of silence, and without an answer for 10 s the connection counts as broken. Browsers can't do it, so a server should send something now and then.
9. In a window that nobody sees, it stays connected on desktops. A phone ends the connection, and rule 1 brings it back.

**Tests.** `let server = TestSocket()`, then `server.arrive("…")`, `server.sent_texts`, `server.drop()`, `server.accept()`, `server.close(1000, "")`, `server.refuse(403)`. Such an instance is made before the `with` of a `render`, so it can't get the `TestClock` from there. Therefore `accept` is also the moment when the network is back, which connects at once (rule 1), and tests of programs need no clock. The pauses of `Socket` itself go by the `TestClock` and `TestRandom`.

**Targets.** *Web*: `WebSocket`. A small page with a socket has 1.9 kB more with brotli than the same page with one request of `http`, and 3.7 kB more than one that waits for nothing, because tasks, the clock and chance come with it. *Native*: RFC 6455 over the TLS that HTTP uses, in `mosaic_socket`, without compression. Windows and Apple's systems have functions of their own for it.

## 12 Millions of rows

**What is `lazy` scrolls by itself.** `RowList` gets `lazy: bool = false`, the property that `Column` has. With it, only the rows near the visible part exist, and the list is its own `Scroll`: nobody puts one around it, and nobody can forget it.

**A `Table` is lazy by itself.** Its `lazy` is `true` unless somebody says otherwise: with more than 200 rows only those near the visible part exist, and the head stays in sight. The page or the `Scroll` around it still scrolls it, so nothing changes when the 201st row comes. Nobody has to know a word to get a page that doesn't freeze. *Built* ([report](../work/local/table-size.md)):

- What this needs in a page is left out when the compiler knows that there are never more than 200 rows, as for a constant list.
- `lazy: false` leaves it out, too, for somebody who knows that there are always few. `mosaic build --explain-size` tells what that saves.
- If there are more than 200 rows then, `mosaic run` and tests say it, once for each table.

What is said below about `lazy` lists is for `RowList`, and not built.

```mosaic
RowList(items: people, key: p => p.id, lazy: true, height: .fill, row: p => ListRow(title: p.name))
```

- It takes `position` and `stick_to_end` and sends `change`, as `Scroll` does ([additions 9](additions.md#9-scrolling-to-a-place)). `.item(name)` is the row with this key, whether it was made or not.
- *Inside of a page that scrolls* it can be as high as its rows, and the page scrolls them. For that, chapter 9 changes. Today a lazy column works only directly in a `Scroll`. From now on, its visible part is what all scrolls around it and the window leave to see.
- If nothing limits its height and nothing around it scrolls, development says it (`lazy.height`).
- Up, Down, Page Up, Page Down, Home and End go from row to row, also to those that don't exist yet.
- With more than 500 rows and no `lazy`, development says it (`list.not_lazy`). Until this is built, a `RowList` makes all rows.

**Rows that are elsewhere**: in a file, in a database, on a server.

```mosaic
/// 50 orders of the server, from number `from` on.
async func page(from: int, count: int) -> Result<List<Line>, string> = await shop.orders(from, count, by: column, descending)

PagedTable(
  label: "Orders",
  count: count,
  load: page,
  columns: [
    TableColumn("Number", text: line => line.number),
    TableColumn("Total", text: line => line.total.text(), align: .end),
  ],
  version: version,
  sortable: true,
  sorted_by: column,
  descending: descending,
  on sort(title, down) { column = title; descending = down; version += 1 },
)
```

| Property | |
| --- | --- |
| `count: int` | How many there are in all. It may grow and shrink |
| `load: async (int, int) -> Result<List<T>, string>` | Gives rows: the first number is the first row (from 0), the second how many |
| `row: (int, T) -> View` (`PagedList`), `label`, `columns` (`PagedTable`) | How a row looks. The `int` is its number |
| `page: int = 50` | How many are loaded at once. The first number is always a multiple of it. The last page asks only for the rows that `count` says |
| `version: int = 0` | A new number loads the pages in sight again. The old rows stay until the new ones are there |
| `selected: int? = none`, `event select?(row: int, item: T)` | As in `RowList` and `Table`, but by the number of the row |
| `sortable: bool = false`, `sorted_by: string`, `descending: bool`, `event sort?(column: string, descending: bool)` | As in `Table`, but it sorts nothing: it has only some of the rows. With `sortable`, each title that can be seen can be pressed |
| `position`, `stick_to_end`, `event change?` | Always there: both always scroll by themselves. `.item("1200")` is row 1200 |

1. *Inside*: a lazy `Column` with `for row in 0..<count key row`, so each row is an item with its number as key, and everything in additions 9 holds. Its `Scroll` tells which row is the first in sight. For each page near that one there is a component that shows nothing and loads the page with an `async computed`. When the page is far away, the component goes with its task, so the request is cancelled. This is Mosaic code of ~80 lines. A program that needs something else writes its own.
2. Until a page is there, its rows are grey bars, as high as the other rows are on average. If it fails, it shows the text and "Try again". If `load` gives fewer rows than it was asked for, the others stay empty; if it gives more, those are left out.
3. If `count` grows and the last page isn't full, that page is loaded again, with more rows. If it is just being loaded, that ends first. So a list that grows all the time always shows its end.
4. The first pages are asked for at once. While somebody drags the bar through a thousand pages, a page is asked for only when it has been near for 50 ms.
5. `load` is a function, and functions never count as changed. So another order, another search or a changed row needs a new `version`. What is `selected` stays the same number, though another row may be there now: a program that means the item chooses again. For a whole new list, `key query { PagedList(…) }` also begins at the top.

**Ten million rows are 200 million px.** Three things break today:

- *`float32`* has 24 bits, so at 200 million px places are 16 px apart. `lazy.rs` and `scroll.rs` must keep sums and offsets as `f64`, and give the painter only places relative to the first row that is made. `EventData::Scroll` gets its offset as `f64`.
- *Sums over all rows.* `scroll.js` adds up the heights of all items after each new one, and keeps a table of all keys. It needs sums over blocks of 64 rows, as `lazy.rs` has them, and both make a block only when one of its rows was measured. A `for` over a range makes neither a list nor a table of keys: the row is the key less the start.
- *Browsers* limit the height of an element: about 33.5 million px in Chrome and Safari, and 17.9 million in Firefox, which paints only half of that. So the element of a lazy column is never higher than 8 million px. Up to there nothing changes. Above it, wheel, keys and fingers move the rows by exactly the distance that was asked for, and a jump of more than two screens (the bar) goes to the same share of the whole. When scrolling rests, the bar is put where it belongs. Inside of a page that scrolls, rows after 8 million px can't be reached: give such a list a height (`lazy.height` says it).

For screen readers, rows say their number and how many there are: `aria-rowindex` and `aria-rowcount`, or `aria-posinset` and `aria-setsize`. Searching in the page (Ctrl F) finds only rows that exist, so a long list needs its own search.

**Why this way.** AG Grid, SwiftUI's `Table` and Android's Paging have an object between list and data, with its own states and rules. Here a page is a component, and `async computed` has the states. A lazy list that scrolls by itself is as in Flutter's `ListView`.

## 13 C, second round

This is a library as it is, with everything that the port of a database viewer had missed (113 to 118):

```mosaic
import std.binary.{Bytes}
import std.threads.{in_background}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: shut cancel: interrupt
  type Statement = "sqlite3_stmt*" close: finish
  const SQLITE_ROW: int
  func open(path: string, out db: Database?) -> int needs { files } = "sqlite3_open"
  func shut(db: Database) -> int = "sqlite3_close"
  func interrupt(db: Database) = "sqlite3_interrupt"
  func prepare(db: Database, sql: string, size: int, out statement: Statement?, out rest: string?) -> int = "sqlite3_prepare_v2"
  func step(statement: Statement) -> int = "sqlite3_step"
  func finish(statement: Statement) -> int = "sqlite3_finalize"
  func text(statement: Statement, column: int) -> string? = "sqlite3_column_text"
  func size(statement: Statement, column: int) -> int = "sqlite3_column_bytes"
  func blob(statement: Statement, column: int) -> Bytes? count: size(statement, column) = "sqlite3_column_blob"
  func deserialize(db: Database, schema: string, keep file: Bytes, room: int64, flags: uint32) -> int = "sqlite3_deserialize"
  func on_change(db: Database, keep changed: (int, string, string, int64) -> void) = "sqlite3_update_hook"
}

func names(db: Database) -> List<string> needs { } {
  let (_, statement, _) = prepare(db, "select name from people", -1)
  let ready = statement else { return [] }
  var names: List<string> = []
  while step(ready) == SQLITE_ROW { names.push(text(ready, 0) ?? "") }
  return names
}

component People {
  property db: Database
  async computed people = in_background(() => names(db))
  Column {
    for name in people.value ?? [] { Text(name) }
  }
}
```

**Loops of small calls** go to the background as they are: 100,000 rows are one turn, and the window doesn't stand still (second half of 117). The work has the handle for itself until it ends. A call with it from a turn waits, as today for `async` functions, and development says so (`extern.waiting`).

**Bytes from C: `count:`.** A result, or an `out`, of the type `Bytes` or a list of numbers says where its count is: an expression with the parameters, the `out` values, and pure or foreign functions of the block. It is evaluated right after the call. Then the memory is copied, before anything else can run.

- `Bytes?` is `none` for null. `Bytes` with null and the count 0 is empty; null with another count, and a negative count, stop with `extern.result`.
- `free:` names the C function that frees the memory after copying: `func pack(data: Bytes, out size: int) -> Bytes count: size free: "pack_free"`. The name stands in quotes, because it is one of C. It also works for `string`, and for an `out`: `out problem: string? free: "sqlite3_free"`.
- A `string` may have a `count:` for texts without a zero at the end.
- *Why not a `Memory` with `read(count)`*, as additions 18 had thought: such a value could be read after C has freed it, and the next `step` does that. With the count in the signature, a pointer never becomes a value. The mistake can only be made once, by whoever writes the signature.

**Texts from C** with wrong bytes get U+FFFD in their place, as those from JavaScript. They never stop the program.

**`out rest: string?`** is new for `string` and is copied, too. For a pointer into an argument, as here, that is the rest of the text. A handle type for such a pointer is wrong, and chapter 18 will say so: after the call, the argument is gone. A script of 10,000 statements would copy its rest 10,000 times. Then four lines of C in `sources` take the text and a place, and give the next place: `prepare_at(db, sql, from, out statement, out next: int)`.

**`keep`** in front of a parameter: C goes on using this memory, or this function, after the call. The program holds it until the handle of the call is closed. That is the handle that the call gives, or else the first one that it gets. C may only read it. If the program changes its value, it copies first, so C sees the old one. For memory that must become C's own (`free` is called on it), use a function of C that copies.

**Handles that belong to each other.** A handle that comes out of a call with other handles keeps those open, and calls with any of them never run at the same time (decided in additions 18). So `Statement` keeps `Database`, whatever the order in which they lose their users, and `sqlite3_close` in chapter 18 is right. If a program closes the database itself, its statements are closed first, the newest first, and using one afterwards stops with `extern.closed`.

**`cancel:`** names a function of the block that has the handle as its only parameter, gives nothing, and may be called from another thread *while* a call with this handle runs, or with one that keeps this handle open. So cancelling `step(ready)` calls `interrupt(db)`. It makes that call end soon. It is called when a work, or an `async` call, is cancelled while such a call runs. The rest of the work doesn't run, and the result is dropped. The program itself can't call it: outside of a cancel there is nothing to end.
This is the only case for which 117 needed a function that runs beside others, so there is no general word for it.

**Functions for C.** A parameter of a function type stands for two parameters in C: a pointer to a function, and right behind it a `void *`, which C gives back in each call as the first or the last argument. The C compiler is asked which. Without the `void *`, it is an error: a small C file in `sources` can add it.

1. *During the call that it was given to, on the same thread*: it runs at once and can give a result: a number, `bool`, `char`, a dimension, or a handle with `?`. All of these have a 0, which C gets if the program stops or the work is cancelled ([4](#4-native-programs)). In a work, it runs on the thread of the work.
2. *Later, or from another thread*: a new turn, only for functions without a result. Texts and bytes are copied before C goes on. Without `keep`, a call that comes later stops with `extern.callback`; the `void *` is a number and no address, so this is always found.
3. If the instance is gone, nothing happens, as for tasks.
4. It isn't for threads that must never wait, such as those of sound: a call takes memory and a lock.

**Numbers.** `extern.mismatch` asks whether size and sign are the same, not the name of the type. So `sqlite3_int64` is an `int64`, and `const unsigned char *` is a `string`. A result of C that isn't declared is ignored, like the `void *` of `sqlite3_update_hook`. For `out` and for lists, the generator asks the C compiler which of its two types with 64 bits the header has (118).

**Targets.** In `mos_foreign_data`, `line` becomes a list of the lines of all handles above, and there are two more lists: what is kept, and children. `keep` holds an owner. `cancel` is called under the lock that knows which calls run (`CALLS` in `foreign.rs`), after a look whether this one still does. A call that ends and a handle that is closed take the same lock, so `cancel` never comes after `close`. The lock is held only for that moment, and `cancel` doesn't wait. For Rust, `keep`, `count` and `free` don't exist, as its types say all of this. `cancel:` works there, too.

**Not covered**: memory that C fills for the caller, C functions with any number of arguments, and pointers to pointers. Nobody has asked, and four lines of C in `sources` make a function with another shape.

## 14 C on the web

With `sources` in `mosaic.toml`, C is compiled for the web as well, to one WebAssembly file for each library. `extern.target` stays for a library that is only linked.

- **Compiler:** `clang` with `--target=wasm32-wasip1` and a C library for it. Neither is in every clang, so `mosaic` asks once, in words, and then loads them (~40 MB) into its cache. Functions for files and time that the C code uses are answered by ~1 kB of JavaScript: there are no files, and time is that of the clock.
- **Values:** texts and bytes are copied into the memory of the library and freed after the call, or with the handle for `keep`. Results are copied out. A handle is the number of its address, and `FinalizationRegistry` closes it, as today.
- **Where it runs.** Its memory exists once, so all calls with handles have to happen in one place. If each of them is in a work or `async`, the library lives in a worker, and so do the works that use it, one after the other. If only one call stands in a turn, the library lives with the window, and the works that use it run there, too. The build says it, and names the call: `extern.blocking`.
- `pure` functions without handles are in each worker that needs them.
- `cancel:` can't reach a worker that is busy, so a cancelled call goes on to its end, and others wait. The worker can't be ended, because it holds the handles. A database for the web asks for small steps.

## 15 Messages

| Code | Where, words, and help |
| --- | --- |
| `background.effect` | At the call in the lambda. "`files.read` can't run in the background: only pure code and functions of C, Rust and wasm can". Help: "wait for it before, and use its value in the lambda". For a state: "a state can't be written in the background", help: "let the lambda give the new value: `light = await in_background(() => …)`". For `await`: "nothing can be waited for in the background" |
| `background.effect`, for a nested call | "This already runs in the background". Certain fix: `in_background(() => f(x))` becomes `f(x)` |
| `background.type` | At the name that the lambda reads, or at the call if it is the result. "`order` can't go to the background: it is a function, and a function may read what changes". "…: a `View` is made in a turn". "…: `Chart` is a value of JavaScript, which lives with the window". For a part: "`columns` can't go to the background: `TableColumn.text` in it is a function". Help: "take what the work needs out of it first". For a type parameter, the message is at the use that puts such a type in, with a second place at the lambda |
| `statement.unused` | Exists. Now also for a work without foreign functions that gives nothing, or whose value nobody uses: "nothing uses what this gives, and running it in the background does nothing else" |
| `background.lambda` | At the argument. "`in_background` needs a lambda that is written here, or the name of a function: of `work`, nobody knows what it reads". Help: "write `in_background(() => …)` where the values are" |
| `async.operand`, `load.call` | Both exist. If the call is pure, they get a second help, not a certain fix: "to run it beside the window: `await in_background(() => Bvh.of(world))`" |
| `async.old_value` | Exists. Now also for a state that is read in the lambda whose result it gets. "`light` may have changed while this ran, and that is lost". Help: "keep it in a `var`, and give the state its value from there". For a list: "let the work give only what is new, and add it here: `rows.append(more)`" |
| `lambda.stale` | Exists. No longer given for the lambda of `in_background` |
| `syntax.number` | Exists. `0b` alone is zero bytes now. For `0b2`: "`0b2` is not a binary number: it has only 0 and 1" |
| `turn.long`, `list.copied`, `background.large`, `extern.waiting` | Messages in development, see [8](#8-finding-what-is-slow) |
| `list.not_lazy` | In development, more than 500 rows: "`RowList` makes 4,000 rows. `lazy: true` makes only those that can be seen". A `Table` with `lazy: false` says its own from 200 rows on |
| `lazy.height` | In development: "This `PagedList` is 240,000 px high, and nothing around it scrolls, so nobody can get to its end". Help: "`height: .fill` lets it scroll by itself". Above 8 million px inside of a page that scrolls: "a page can't be higher than 8 million px on the web", with the same help |
| `extern.count` | "A `Bytes` from C needs its count". Help: "write where it is: `-> Bytes count: size`". At another type: "only `Bytes`, `string` and lists of numbers have a count". For an expression that writes or waits: "a count is only read" |
| `extern.keep` | "Nothing says how long `data` is needed: the call has no handle". Help: "a function that needs memory for ever can get it from C, in `sources`" |
| `extern.cancel` | At the name after `cancel:`. "`interrupt` can't end calls with a `Database`: it must have this handle as its only parameter, and give nothing". Where the program calls it: "only a cancel calls `interrupt`: nothing runs here that it could end". Help: "cancel the task that waits" |
| `extern.out` | Exists. `string`, `string?`, and with `count:` also `Bytes` and lists of numbers are allowed now |
| `extern.callback` | Exists. "`changed` was called after `each` had ended". Help: "write `keep` in front of the parameter if C keeps the function" |
| `extern.callback_result` | "`compare` can't give C a `string`". Help: "a function for C gives nothing, a number, `bool`, `char` or a handle with `?`" |
| `extern.context` | "`sqlite3_trace` has no `void *` behind the function, so nobody knows whose `changed` is called". Help: "add it with a function of your own in `sources`" |
| `extern.blocking` | Warning when building for the web: "`open` is called in a turn, so all of `sqlite3.h` runs beside the window's views and holds them up". Help: "make each call `async` or in the background" |
| `type.mismatch` | For a text where a `Body` is expected: "a body says what it is". Fix: `.text(…)`. For `answer.body` where a text is expected: fix `answer.text` |
| `match.payload` for `file(name, data)` | "A `DropItem.file` has one part, a `File`". Help: "`await files.read_bytes(file.path)` reads it" |

## 16 What is appended

**Lexical:** the units `b` (whole bytes) and `gb` (1,000,000,000 bytes) for `ByteSize`. `0b` in front of a letter, a digit or `_` still begins a number of base two. In front of anything else it is zero bytes. **Grammar** (nothing here is a new keyword; the words count only in these places):

```grammar
ExternType  = "type" <same-line> name ("=" string)? (<same-line> ("close" | "cancel") ":" name)*
ExternFunc  = Modifier* "func" <same-line> word <same-line> ExternParams Result? ExternGiven*
                Needs? ("=" string)?
ExternGiven = <same-line> ("count" ":" Expr | "free" ":" string)
ExternParam = ("out" &name | "keep" &name)? Param ExternGiven*
```

Each of `close`, `cancel`, `count` and `free` stands at most once (`syntax.duplicate`).

**`mosaic_ir`:**

- `ExprKind::Background { work: FuncId, takes: Vec<(Place, LocalId)> }`, of the type `Task(T)`. `takes` lists every variable and every cell that `work` reads, directly or through functions, with the parameter that it becomes. The lowering makes the list from `Func::reads`. A function that reads cells gets a second version with these as parameters. So no code that runs elsewhere has `Cell` or `ServiceCell` in it, which `mosaic_ir`'s own check makes sure of.
- `Program::background: Vec<FuncId>`: the functions that need a second version.
- `LoadText::only_computes: bool`: rule 9 holds for this `async computed`.
- `ExternFunc` gets `count: Vec<Option<ExprId>>` and `free: Vec<Option<String>>` for the result and each `out`, and `keeps: Vec<bool>`. `ExternType` gets `cancel: Option<FuncId>`.
- `intrinsics.rs`: the functions that can be cut, as a table `SPLITS`, and `string.from_utf8` in `TOTAL`.

**`mosaic_abi`:** `PropId::RowCount` and `RowIndex` (I32, Meaning). `EventData::Scroll` has its offsets as `f64`. Nothing for background work: no view knows about it.

**`mosaic.h`** (`MOS_INTERFACE` goes up by 1):

```c
typedef struct mos_job {
  void (*run)(struct mos_job *);             // on a thread; leaves its result in the job
  void (*done)(struct mos_job *, mos_op *);  // on the main thread, in the turn that gets it
  void (*drop)(struct mos_job *);            // cancelled before `done`
  const uint64_t *lines;                     // of the handles that it takes, sorted
  uint32_t line_count;
  uint32_t cancelled;                        // relaxed atomic
} mos_job;
void mos_job_start(mos_op *op, mos_job *job);
void mos_split(uint32_t count, void (*piece)(void *with, uint32_t from, uint32_t to), void *with);

typedef struct mos_core {                    // how a Rust function makes a value for whoever calls it
  void *(*alloc)(size_t size);
  mos_str (*text)(const char *utf8, uint32_t bytes);
  void *(*list)(uint32_t count, const mos_type *type);
} mos_core;
mos_str mos_unicode_upper(const mos_core *core, mos_str s); // so all of `look.rs` and `locale.rs` that give a text or a list

void mos_files_part(mos_op *, mos_str path, int64_t from, int64_t to, bool whole_lines);
void mos_files_append(mos_op *, mos_str path, mos_bytes data);
void mos_files_entry(mos_op *, mos_str path);
void mos_files_entries(mos_op *, mos_str folder);
void mos_files_change(mos_op *, uint32_t what, mos_str from, mos_str to); // make, move, copy
void mos_files_changed(mos_op *, mos_str path, bool since, int64_t size, double time);
void mos_socket_open(mos_op *, mos_str url, const mos_str *protocols, uint32_t count);
void mos_socket_send(uint64_t socket, const uint8_t *data, uint32_t size, bool is_text);
void mos_socket_next(mos_op *, uint64_t socket);
void mos_socket_close(uint64_t socket, uint32_t code);
```

`mos_request` gets a list of parts (text, bytes or path) in place of `body`, and `sent`, `received` and `part` as functions with a `void *`. `mos_response.body` is a `mos_bytes`, and for now `mos_request.body` is one, too (*built*). `mos_work` for `async` foreign functions stays, and runs on the same threads.

**`std`:** `core/services.mos` (`File`, `files`, `Body`, `Transfer`, `http`, `socket`), `core/test.mos` (`TestClock.work`, `TestFiles`, `TestHttp`, `TestSocket`), `ui/lists.mos` (`lazy`, `PagedList`, `PagedTable`). `files.list` goes.

**`mosaic.toml`:** `[web] isolated = true`.

## 17 Tests

Those that would find real mistakes, not those that show that it works.

**Same everywhere.** `mosaic_fuzz` makes programs with nested lists, maps, structs and texts. It puts `in_background` around random pure calls, and changes the states that they read right after the call. The interpreter (in place), C (with threads) and JavaScript (in a worker, and in place) must give the same results, prints and stops.

**Native.**

- The same programs with the thread sanitizer and the address sanitizer, with threads that wait a random time at each loop, and texts such as "Straße", "ﬃ" and "İ", which go through the Rust functions.
- After each: no block is left, and each count is the number of its owners. This walk through all values is a function for tests only.
- 10,000 works that are cancelled at a random moment: memory is the same before and after, and each handle is closed once. The same for works that were given a list, a text or `Bytes`.
- A result that is what went in; one that holds the same block 40 million times (the count is full), lent and made there; one that holds a part of a lent value a thousand levels deep; an empty one.
- A work that gives a lent text to C while the window prints it.
- C in the middle: a function that SQLite calls (`sqlite3_progress_handler`) stops, and another one is cancelled. The next work can use the same database. The same through a Rust function.
- A `map` whose items 7 and 900 stop: always the stop of 7, and the prints before it. A `map` in a `map` in a `map` on two cores.
- A program without `in_background` compiles to the same bytes as before.
- *Pictures*: 8 works on all cores, a list that scrolls, 60 s. No turn takes more than 2 ms, and no picture is missing on the machine for measurements.

**Web.** A change right after the call, for each kind of collection (`_own` in the copy). `NaN`, `-0`, the largest `int64`, half of a surrogate pair. A cancel in the middle, then the same work again, in Chromium, Firefox and Safari: the worker still has `world`. The same with `terminate`: the new worker must get the values that the old one had. A page without `Worker`, one whose `connect-src` forbids `blob:`, and one with `isolated`.

**`async computed`.** An input that changes every 8 ms for 2 s, with works of 40 ms: the next run begins when the one before arrives, so the value changes about 50 times, and ends with the result for the last input. The same through a function of one's own (`thumbnail`). With works of 400 ms: only the last one. `reload()` in the middle, removal in the middle, and an input that changes in the turn in which the value arrives. The ray tracer: the picture changes while the slider moves, and has 256 passes 256 works after it has stopped.

**Files.** The log viewer with 250 lines: line 60 is right, also as the first line of what `page` was asked for. A search that is typed before the file is read finds the last line. The file grows between `entry` and `changed`. It becomes shorter. `whole_lines` with a line of 9 MB, with "\r\n", with a character of four bytes across the end of the part, and without a line break at the end.

**HTTP.** A server that sends one byte at a time, cuts characters in two, says a wrong length, closes in the middle, answers before it has read all, or says nothing for 31 s. An upload of 1 GB from a file, with memory below 50 MB.

**Sockets.** The server closes in each state and with each code. `drop`, `send`, `accept`: `hello` comes before what was sent. `url` changes while `next` waits. 100,000 messages in one go. The times of trying again, on a `TestClock` with `TestRandom`.

**Rows.** Ten million rows of one height: each of 1,000 random jumps shows the right row at the right pixel, in Chrome, Safari, Firefox and natively. `.item("9999999")` at once after the first picture. Wheel by 1 px across the place where the element is full. 30 rows, then 45: all 45 are there. Rows that come while one reads, and while one is at the end. A lazy list inside of a page that scrolls, inside of a box that scrolls. Down held for 10 s.

**C.** The program of section 13 with SQLite, zlib and a library that calls back from its own thread, natively and on the web: a `x'ff61'` as text; the database closed before, after and without its statements; a query that takes a minute, cancelled after 100 ms, once in `step`; a file kept by `deserialize` while the program changes its value. All with both sanitizers.

## 18 Not added

- **Threads, locks, channels and atomics** aren't part of this design. Somebody has asked for them by now, and they will be in `std.threads`, which has `in_background` already. Actors aren't planned.
- **A word on a function** (`background func`). Whoever calls knows whether there is time, not whoever writes the function.
- **`await f(x)` for a pure `f`** as a short form. It would need no new name, but in `await f(hard(x))` the hard part would stay in the turn, and a forgotten `async` would no longer be found.
- **Progress from inside of a work**, such as a function `report(50%)`. It would be an effect in pure code. Cut the work, or ask C for calls of a function.
- **Priorities, and choosing the number of cores.** Nobody has asked. The order of the calls is the order of the works.
- **A time limit for works.** `watch` and `clock.sleep` can cancel a task.
- **Works that go on when the window is closed**, and works of a phone in the pocket. That belongs to `notifications` and the systems.
- **A stream type, and a list of lines of a file.** `next`, `part`, `line` and `whole_lines` do it.
- **Servers in a program**, UDP, WebRTC. Packages over `extern`.
- **Reading the points of a JPEG, and writing one.** The photo editor needs `Photo.decode` and `encoded`; today it would take a library in C for them. They belong to `image.pixels` in [additions 18](additions.md#18-what-eight-more-programs-asked-for).
- **A database in the library.** `extern c` and SQLite do it, on the web after [14](#14-c-on-the-web).

## 19 Order of building

*Small*: a few days for one engineer. *Medium*: a week or two. *Large*: several. After each step everything works, and every program gives the same results on all targets. Threads and workers only make them faster.

| | Step | What it touches | After | Size |
| --- | --- | --- | --- | --- |
| 1 | `b`, `gb` and `0b` | `mosaic_syntax`, `mosaic_check`, `editors/`, chapter 2 | | small |
| 2 | **`in_background`, in place.** The special form with its three rules, all messages, `lambda.stale`, `ExprKind::Background`, rule 9, the interpreter in slices, `TestClock.work`. In C and JavaScript it runs in a turn of its own. From here on, programs can be written, and are right everywhere. *Built* | `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_c`, `mosaic_js`, `mosaic_prove`, `mosaic_fuzz`, `std/core`, chapters 6 and 15, `skills/mosaic/references/state.md` | | medium |
| 3 | `turn.long`, `list.copied` | `mosaic_interp`, `mosaic_c/runtime`, `mosaic_js/runtime`, `mosaic_cli`, `mosaic_mcp` | 2 | small |
| 4 | C: 118, texts with U+FFFD, `count:`, `free:`, `out` for texts, handles that keep others open | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_c`, `mosaic_rt` (`foreign.rs`), `editors/`, chapter 18 | | medium |
| 5 | `File` and `files`. *Built* ([report](../work/local/files.md)) | `std/core`, `mosaic_interp`, `mosaic_c`, `mosaic_rt`, `mosaic_shell`, `mosaic_js/runtime`, `mosaic_tui`, `examples/` | 1 | medium |
| 6 | Long columns: `f64`, block sums, ranges, the height limit, the visible part; `lazy` for `RowList` (a `Table` has it) | `mosaic_abi`, `mosaic_scene`, `mosaic_rt`, `mosaic_js`, `mosaic_check` (ranges), `std/ui`, chapter 9 | additions 9 | medium |
| 7 | `PagedList`, `PagedTable` | `std/ui`, `mosaic_abi` (rows for screen readers), `mosaic_shell` | 6 | small |
| 8 | `Body`, pieces, progress, `download`, `lines`; `save_copy`. *Built*: `Body` in requests and answers, `parts`, `lines`, `events`, `subscribe`, `download` and `upload` with `Transfer`, and `timeout` as the longest silence. *Left*: `.file` (after 5), and `save_copy` | `std/core`, `mosaic_interp`, `mosaic_c`, `mosaic_rt`, `mosaic_shell`, `mosaic_js/runtime`, `examples/`, chapter 15 | 5 | medium |
| 9 | `Socket`. *Built*, see [socket.md](../work/local/socket.md); not on Android, and not tried on Windows and Apple's systems | `std/core`, `mosaic_interp`, `mosaic_c`, `mosaic_rt`, `mosaic_socket`, `mosaic_js/runtime` | 1 | medium |
| 10 | C: `keep`, `cancel:`, functions for C | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_c`, `mosaic_rt`, `mosaic_interp`, chapter 18 | 4 | medium |
| 11 | **Threads natively.** First on paper and measured: the notes of the way back, the table `mos_core`, C in the middle. Then the second version of code and core, arenas, `longjmp` | `mosaic_c` with its runtime, `mosaic_rt` (`look.rs`, `locale.rs`, `images.rs`), `mosaic_fuzz` | 2 | large |
| 12 | Lists of numbers as typed arrays. *Built for `Bytes`*; the others stay arrays, because short lists would get slower | `mosaic_js` with its runtime | | large |
| 13 | **Workers**, with pieces where the work is one `map`. *Built, with pieces of loops anywhere in a work* | `mosaic_js` with its runtime, `mosaic_cli` | 2, 12 | large |
| 14 | `mos_split`: `map` and its relatives, then `sorted`. *Built* | `mosaic_c` with its runtime, `mosaic_ir` (`SPLITS`), `mosaic_compute` | 11 | medium |
| 15 | C on the web | `mosaic_package`, `mosaic_cli`, `mosaic_js` | 4, 13 | large |
| 16 | `isolated`, `SharedArrayBuffer`, pieces everywhere on the web | `mosaic_package`, `mosaic_cli`, `mosaic_js` | 13 | medium |

**Side by side:** first 1, 2, 4, 6 and 12, by five engineers. 1 and 4 both change the lexer or the parser, but in other files; 2 and 4 meet only in `mosaic_ir`'s list of kinds. Then 3, 5, 7, 9, 10 and 11, then 8, 13 and 14, and last 15 and 16. Whichever of 10 and 11 comes second brings the rule for C in the middle.

The five programs of section 1 become `examples/`, with their tests, as soon as their steps are there: the photo editor and the ray tracer after 5, the log viewer after 7, the chat after 9, the player with additions 15. They are the measure: each at 120 pictures a second, on a phone of 2021.

## 20 Decisions to look at

Each is decided as written above.

1. **`map` uses all cores in a work, without a word for it** ([3](#3-many-at-once)). *Recommended*: purity makes it safe, and a second word would be asked for by everybody and understood by few. The price: the text doesn't show how many cores a line uses.
2. **An outdated run of an `async computed` that only computes may still arrive, for 250 ms** after it has become out of date ([rule 9](#the-rules)). *Recommended*: without it, the photo editor shows nothing while a slider moves. It is one rule more in chapter 15, and `x.value` can be older than one thinks.
3. **What is `lazy` scrolls by itself** ([12](#12-millions-of-rows)). *Recommended*: a `Scroll` that is forgotten makes ten million rows. A `Table` stays with what is around it. The price: `RowList(lazy: true)` takes `position` and has a height of its own, and `Column(lazy: true)` still needs its `Scroll`.
4. **`await kernel.over(…)` isn't added; `in_background` does it** ([3](#3-many-at-once)). *Recommended*, before gpu.md is built.
5. **`choose` and `drop` give files without their data** ([9](#9-files)). *Recommended* now: some examples get a line more. Later it would break programs.
6. **`Response.body` becomes a `Body`, and `answer.text` the text** ([10](#10-http)). It touches about 40 lines in 20 files of examples and tests, and `mosaic fix` can do most of it. *Recommended*: a second field `data` beside `body` would change nothing, but would be wrong in half of all fakes.
7. **`timeout` counts silence, not the whole time** ([10](#10-http)). *Recommended.* A server that sends one byte each 29 s would hold a request for ever; that is rare, and a download that ends after 30 s isn't.
8. **A socket connects again by itself, begins with `hello`, and keeps messages** ([11](#11-sockets)). *Recommended*: every program needs it, and most do it wrong. A game that sends places 60 times a second doesn't want old ones: it looks at `connected` first.
9. **No `Memory` type for C, but `count:` in the signature** ([13](#13-c-second-round)). It changes what additions 18 had planned. *Recommended*: a pointer that isn't a value can't be used too late.
10. **`cancel:` belongs to a handle, and there is no general word for functions that may run beside others** ([13](#13-c-second-round)). *Recommended* until a second library asks.
11. **On the web, a library in C with a call in a turn holds up the window**, with a warning and not an error ([14](#14-c-on-the-web)). *Recommended*: small libraries are fast enough.
12. **A worker looks for its cancel through a `blob:` address** ([5](#5-the-web)). It is a trick, and only tried in Chromium. *Recommended*, because the other way ends the worker and sends 20 MB again. Where it fails, that is what happens.

### Where this differs from what was decided

| There | Here |
| --- | --- |
| Additions 18, to be designed, 6: "What it takes is copied, and so is its result" | Nobody can tell, and natively nothing is copied on the way in. Also foreign functions with effects, not only pure ones |
| Additions 18, to be designed, 7: `Memory` with `read(count)` | `count:` |
| Additions 18, to be designed, 7: "functions that may run beside others with the same handle" | `cancel:`, for the one case that was asked for |
| Additions, still missing 1: "`text`, `bytes` and `form`" | One `Body` for both directions, also with `file` and `.json(…)` |
| gpu.md 4: `await tone_map.over(…)` | `await in_background(() => tone_map.over(…))` |
| Chapter 15: `timeout` "from the call to the last byte" | The longest silence |
| Chapter 9: a lazy `Column` works "inside a vertical `Scroll`" and sees only that one | What all scrolls around it and the window leave to see |
| Chapter 6: two rules for functions with effects in pure code | A third, for the parameter of `in_background` |
