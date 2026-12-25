# Other cores, large files, and data that never ends

A window has 8 ms for each of its 120 pictures in a second. This document says how a program does work that takes longer, and how it reads and sends more than fits into memory. **Everything here is designed, and nothing is built.**
It answers entries 105, 107 and 113 to 118 of the ports ([2](../work/local/ports-2.md), [3](../work/local/ports-3.md)), the points 6 and 7 of [additions 18](additions.md#18-what-eight-more-programs-asked-for), and 1, 2, 4 and 12 of [what is still missing](additions.md#what-is-still-missing). Where it says something else than these, [this list](#where-this-differs-from-what-was-decided) names it.

The programs in section 1 went through `mosaic check`, with the new functions written as empty ones beside them, with what isn't shown here (`World.of`, `Photo.decode`, …), and with stand-ins for what other documents add (`image.pixels`, `player`). What needs new syntax (`1b`, and `count:`, `free:`, `keep`, `cancel:` in `extern`) couldn't be checked, and neither could the tests in section 6. Numbers with a "~" are estimates. Nothing here was measured.

| | Part | Order | Size |
| --- | --- | --- | --- |
| [1](#1-five-programs) | Five programs | | |
| [2](#2-in_background) | `await in_background(() => …)`: the rules | 1 | medium |
| [3](#3-many-at-once) | `map` and its relatives use all cores there | 3 | medium |
| [4](#4-native-programs) | Native: threads without atomic counts | 2 | large |
| [5](#5-the-web) | Web: typed arrays, then workers | 2, 3 | large |
| [6](#6-the-interpreter-and-tests) | The interpreter and tests | 1 | small |
| [7](#7-the-prover-and-the-optimizer) | The prover and the optimizer | 1 | small |
| [8](#8-finding-what-is-slow) | Messages that say what is slow | 1 | small |
| [9](#9-files) | Files: parts, folders, the path of a chosen file | 1 | medium |
| [10](#10-http) | HTTP: bodies, pieces, progress | 2 | medium |
| [11](#11-sockets) | `Socket` | 2 | medium |
| [12](#12-millions-of-rows) | `PagedList`, `PagedTable`, lazy tables, ten million rows | 2 | medium |
| [13](#13-c-second-round) | C: bytes, memory that is kept, stopping, calls from C | 1, 2 | medium |
| [14](#14-c-on-the-web) | C on the web | 4 | large |

Then: [messages](#15-messages), [what is appended](#16-what-is-appended), [tests](#17-tests), [order of work](#18-order-of-work), [decisions to look at](#19-decisions-to-look-at), [not added](#20-not-added).

## 1 Five programs

### A ray tracer

```mosaic
component Studio {
  property shapes: List<Shape>
  state eye = Vec(0.0, 1.0, 5.0)
  state light = Light(width: 640, height: 360)
  async computed world = in_background(() => World.of(shapes))

  watch (world, eye) {
    if let .ready(world) = world {
      var now = Light(width: 640, height: 360)
      while now.passes < 256 {
        now = await in_background(() => now.further(world, from: eye))
        light = now
      }
    }
  }

  Column {
    Image(image.pixels(width: light.width, bytes: light.bytes()), label: "The scene")
    Progress(label: "Rays", value: 1x * light.passes / 256.0)
  }
}

struct Light {
  width: int
  height: int
  passes: int = 0
  sums: List<float32> = []

  /// Sends one more ray through each point.
  func further(world: World, from: Vec) -> Light {
    let rows = (0..<height).map(y => row(world, from, y))
    return self.with(passes: passes + 1, sums: rows.flat_map(r => r))
  }
}
```

- The tree is built once for each list of shapes. The rays go through all cores, because `map` does that in the background ([3](#3-many-at-once)).
- Progress needs nothing of its own: the work is cut into passes, and each gives a picture that people can see.
- When `eye` moves, `watch` starts again. That cancels the pass that runs. Nobody writes a line for it.

### A photo editor

```mosaic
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
    if let picture = shown.value { Image(image.pixels(width: picture.width, bytes: picture.bytes), label: file.name) }
    Slider(label: "Light", value: bind wish.light, low: -1.0, high: 1.0)
    Slider(label: "Warmth", value: bind wish.warmth, low: -1.0, high: 1.0)
    Button(busy: saving, on click => save()) { "Save" }
    Text(problem)
  }
}
```

- `developed` calls a kernel. The slider moves at 120 pictures a second, and the photo follows as fast as it can ([rule 9](#the-rules)).
- `save` takes the photo and the wish of the moment when it is pressed. Whoever moves the slider while it saves changes nothing in the file.

### A log viewer with ten million lines

```mosaic
/// Where lines begin: the place of every hundredth, so that ten million lines need 800 kB.
struct Index {
  size: ByteSize = 0b
  lines: int = 0
  marks: List<ByteSize> = [0b]

  func reading(part: Bytes) -> Index {
    var next = self
    for (i, byte) in part.enumerated() {
      if byte == 10 {
        next.lines += 1
        if next.lines % 100 == 0 { next.marks.push(size + 1b * (i + 1)) }
      }
    }
    next.size = size + 1b * part.count
    return next
  }
  /// Where the hundred lines number `block` begin. After the last ones: the end of what was read.
  func mark(block: int) -> ByteSize = marks.get(block) ?? size
}

struct Hit { line: int, text: string }

component LogView {
  property file: File
  consume files
  state index = Index()
  state query = ""
  state hits: List<Hit> = []
  state problem = ""

  mount {
    var now = Index()
    while true {
      let part = match await files.read_part(file.path, from: now.size, to: now.size + 4mb) {
        case ok(part) => part
        case error(e) => { problem = e.message; return }
      }
      if part.is_empty {
        await files.changed(file.path)
      } else {
        now = await in_background(() => now.reading(part))
        index = now
      }
    }
  }

  watch query {
    hits = []
    let blocks = if query == "" { 0 } else { index.marks.count }
    for first in (0..<blocks).filter(i => i % 400 == 0) {
      let part = await files.read_part(file.path, from: index.mark(first), to: index.mark(first + 400))
      if let .ok(bytes) = part {
        let found = await in_background(() => matching(bytes, query, first: first * 100))
        hits = hits.concat(found)
      }
    }
  }

  /// The lines of one page, which begins at a mark: some kilobytes are read.
  async func page(from: int, count: int) -> Result<List<string>, string> {
    let part = await files.read_part(file.path, from: index.mark(from / 100), to: index.mark(from / 100 + 1))
    return match part {
      case ok(bytes) => .ok(string.from_utf8(bytes).lines().take(count))
      case error(e) => .error(e.message)
    }
  }

  Column(height: .fill) {
    SearchField(value: bind query)
    if problem != "" { Callout(problem, tone: .danger) }
    if query == "" {
      PagedList(count: index.lines, load: (from, count) => page(from, count), row: (_, line) => Text(line, font: font.code))
    } else {
      RowList(items: hits, key: hit => "${hit.line}", lazy: true, row: hit => Text(hit.text, font: font.code))
    }
  }
}
```

- `matching` is a function of the program: it goes through the lines and gives a `Hit` for each one with the query in it.
- The file is never in memory. The index is, and one page or two.
- The view shows the first lines after a few milliseconds, and grows while the rest is read. When the file grows, `files.changed` ends, and the loop goes on.
- A second letter in the search field restarts `watch query`, which ends the search for the first.

### A chat

```mosaic
component Room {
  consume socket
  state messages: List<Message> = []
  state draft = ""

  mount {
    while let text = await socket.next() {
      if let .ok(message) = json.decode<Message>(text) { messages.push(message) }
    }
  }
  /// After each time that the connection comes back: what was missed.
  watch socket.connected {
    if socket.connected { socket.send("after ${messages.last?.id ?? ""}") }
  }
  func send() { socket.send(draft); draft = "" }

  Column {
    if !socket.connected { Callout("No connection. What you write is sent later.", tone: .warning) }
    for message in messages key message.id { Text(message.text) }
    TextField(label: "Message", value: bind draft, on submit => send())
  }
}

component Page {
  provide socket = Socket("wss://chat.example/rooms/5") { Room() }
}
```

There is no background work in it, and that is right: one message takes some microseconds.

### A video player with subtitles

```mosaic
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

It is in the prelude, like `print`. `work` is a lambda that is written there, or the name of a function. The call is an operation like `http.get`: `await`, `spawn`, tuples, `map_async` and `async computed` do with it what they always do.

### The rules

1. **What it gives.** The value that `work()` has *at the moment of the call*. It arrives in a later turn, also if it was ready at once.
   Everything that the work reads is what it was at the call: variables, states, computed values, properties, contexts, tokens and sizes, also if a function reads them that the lambda calls. What changes later isn't seen. So there is nothing that two cores could change at the same time, and no word for guarding it.

   ```mosaic
   async func count() {
     let total = spawn in_background(() => items.count)   // 3 items
     items.push(item)
     print("${await total}")                              // 3
   }
   ```
2. **What may be in it.** Pure code, also the functions and computed values of the component around it, and calls of foreign functions in `c`, `rust` and `wasm`, also those with effects ([13](#13-c-second-round)). Nothing else: no service functions, no writing of states, no events, no `await`. A state or computed value of a service may be read (`cart.items`).
3. **What goes in and comes out.** Every value, except functions, `View`, tasks, `Canvas`, and handles of JavaScript, Swift and Kotlin. This also holds for parts of a value. Handles of C, Rust and `wasm` may go. A function that the work makes for itself is fine.
4. **What it costs the window.** Natively, nothing for the way in. For the way back, nothing for numbers, and a little for each text that was there before ([4](#4-native-programs)). On the web, values are copied, which is cheap for lists of numbers and dear for lists of structs ([5](#5-the-web)). A program can't see the difference.
5. **Several.** They run side by side, in the order of their calls as cores become free. They may arrive in any order, each in a turn of its own. Who needs an order waits: `let (a, b) = await (in_background(() => f()), in_background(() => g()))`.
6. **Cancelling** follows the rules for every task: when its owner goes, when a `watch` starts again, when the task that waits is cancelled. A work that hasn't begun never begins. One that runs is left at the next loop or call, natively within ~1 ms, and what it had made is freed. Nobody sees whether it was still running.
7. **Stops.** If the work stops (`panic`, a wrong index, an overflow), the program stops in the turn in which the value would have arrived, with the same code, message and place as anywhere. If the work was cancelled before, nothing happens. A stop can't be caught here either.
8. **`print`** in a work: the lines appear when the value arrives, in their order. Those of a cancelled work don't.
9. **An `async computed` that is directly a work** treats a change of its inputs in another way. The run that is on its way may go on for up to 250 ms. If it arrives by then, it sets `x.value`, and `x` stays `loading`. Then, or when the time is over, the run with the newest inputs begins. There is never more than one.
   Without this rule, a slider that doesn't rest would cancel each preview before it is ready, and the photo would stand still. For all other functions nothing changes: an answer from a server for an old question is of no use.
10. **Limits.** As many run at once as there are cores without one, but at least 2 and at most 64 (on the web 8). All others wait, without a limit for their number. A work has the same limits for calls inside each other, items and memory as a turn. There is no limit for its time.
11. **Nothing comes back**: `T` may be `void` if the work calls foreign functions: `await in_background(() => save_all(db, rows))`.
12. **When the program ends**, works that run are cancelled, and open handles are closed after that.

**The one mistake that is left.** While a program waits, somebody else can write the state that it began with:

```mosaic
light = await in_background(() => light.further(world))      // async.old_value: what a handler did to `light` meanwhile is lost
```

This is no race of cores, but the old one of `t += await f()`, and it gets the same warning, `async.old_value`. The ray tracer shows the way: a `var` that only the loop writes, and a state that shows it.

**A function of one's own** that uses it is `async`, and has `needs { }` as every function that waits:

```mosaic
async func thumbnail(photo: Photo) -> Photo needs { } = await in_background(() => photo.smaller(to: 200))
```

**Why this way.** *Dart* has `Isolate.run(() => …)`, which reads as well, but copies everything on the way in. If the lambda names a field, the whole object goes along, and if something in that can't go, the program fails while it runs. Here a lambda takes what it reads, and what can't go is an error in the editor. *Swift* marks functions (`@concurrent`), and who wants to know where code runs has to know the marks of everything around it. *Kotlin* (`withContext`) and *Java* share memory and leave the rest to people. *JavaScript* has workers with messages and files of their own. Purity was in Mosaic already, so all that was missing is one function.

## 3 Many at once

There is no word for it.

```mosaic
let rows = await in_background(() => lines.map(line => parse(line)))
```

**In a work, `map`, `filter`, `compact_map`, `flat_map`, `sorted`, `sorted_with` and kernels with `over` use all cores that are free.** In a turn they use one, as today.

1. *The result is the same*, in every detail: the order, the first stop (that of the least index), and the lines of `print`. This is possible because a function value that gives a value is always pure. In other languages the caller has to promise it, so they have a second word (`par_iter`, `parallelStream`).
2. *When.* The first items are run on one core for up to 1 ms. If the rest would take longer than that and a core is free, it is cut into pieces of about 1 ms. So a short list costs nothing, and nobody chooses a size.
3. *Inside of each other.* A `map` in a `map` is cut only if cores are still free. Whole works come before pieces of others, so a long export doesn't hold up a preview.
4. *Not cut:* `for`, `while` and `fold`, which go from one step to the next; functions that call foreign code with effects; and lists whose function comes from a variable on the web ([5](#5-the-web)).

**A kernel or `map`?** A kernel is for numbers: it uses lanes, the GPU, and versions that are compared with each other ([gpu.md](gpu.md)). `map` is for everything else. `f.over(…)` stays what it is, a pure function that gives its result at once. Whoever doesn't want to wait for it in the turn writes the same as for everything:

```mosaic
let shown = await in_background(() => tone_map.over(blur.over(pixels), exposure: 1.2))
```

[gpu.md](gpu.md) says `await tone_map.over(…)`. That form isn't added: one function would have two kinds of calls. Between the two kernels above, the data stays on the GPU. In a turn, a kernel runs on the CPU, because a GPU answers later.

**One by one, with something to see:** `await photos.map_async(photo => export(photo), at_once: 4)`, where `export` is an async function that works in the background, writes a file and counts. This is right for some large things. For many small ones, `map` in one work is a hundred times cheaper.

## 4 Native programs

For threads, one question decides everything: who counts the owners of a value? Mosaic's counts are plain numbers, written by one thread. That stays. **No type needs atomic counts**, and a program without `in_background` is compiled as today, to the same bytes.

**The way in costs nothing.** The call keeps an owner of each value that the work reads, as a lambda does. So for the time of the work, each of them has two owners, and whoever wants to change it copies first. This is the rule that exists. It follows for everything inside: whoever copies the outer value gives its parts one more owner. What the work can reach doesn't change and isn't freed, and nobody has to walk through it.

**The work doesn't count what isn't its own.**

1. Functions that a work can reach are generated a second time, for threads. The core of the runtime (C) is built twice as well, with other names, and linked only if it is used. The two versions differ only in the inline functions of `mosaic.h`.
2. `owners` of a block that a work has made holds the number of its thread in the upper 7 bits (1 to 126; 0 is the window's, 127 belongs to `MOS_STATIC`), and the count in the other 25. If this count is full, it stays full, and the block lives until the work ends.
3. For a thread, a block is its own, or lent. It never writes to a lent block: `mos_keep` and `mos_left` do nothing, and a change copies. That is how all code treats static data today.
4. The window's thread counts on while the work reads. So in programs with `in_background`, both read and write `owners` as relaxed atomics. On x86-64 and arm64 these are plain loads and stores, without a lock.

**Its memory is its own.** Each work has an arena: chunks for blocks up to 256 bytes, and a table of the larger ones. Being cancelled or stopped is a `longjmp` to its beginning. Then the handles that it has made are closed, and the arena is thrown away. So no function of the core may hold memory from elsewhere while it calls code of the program.

**The way back.** At its end the work walks through its result once, on its own thread, with a function for each type like `T_drop`:

- Small blocks are copied, side by side, into blocks for the window. The old block remembers where its copy is, so what was shared stays shared, and the counts are made anew.
- Large blocks change hands and aren't copied. A list of numbers is one block, so 100 MB of pixels cost as much as one.
- For each place that holds something lent (a text of the old list in a filtered new one), the address is noted.

Then the arena goes. The window's thread adds one owner for each address in the note (~5 ns each), between turns and at most 2 ms for each picture. Only then does the turn begin that gets the value. For numbers there is nothing to add.

The blocks for the results have to come from somewhere, or a program with a work in each picture would grow forever. The window's lists of free blocks (17 pointers) go along with the work, and what is left comes back with the result. If several works run, each gets what has been freed since the last one began.

**Given, not lent.** In `rows = await in_background(() => rows.concat(parse(part)))`, the call is the last use of the old `rows`. So its owner goes to the work. If it is the only one of a large block, the thread writes its own number into it at the beginning, and may change it in place. Where a state shows the same value, as in the ray tracer, the work makes a copy, on its own core.

**Pieces** ([3](#3-many-at-once)) are works for which everything of the outer work is lent. Their way back leads to the outer work instead of the window, which gets their blocks with its own number. Its own thread takes pieces as well, in its own arena, as if nothing had been cut. It takes none of other works, so nothing can wait in a circle. A work that is left waits until its pieces are left, before its arena goes.

**Threads.** Made at the first use, as many as rule 10 says. Their stack is as large as the main one. `mos_stack_end`, `mos_trying` and the pools exist once for each thread. They have the priority below that of the window: `QOS_CLASS_USER_INITIATED` on Apple's systems, `THREAD_PRIORITY_BELOW_NORMAL` on Windows, `nice` 5 on Linux and Android.

**Leaving in time.** The second version of a function looks at a flag at the end of each round of a loop that contains a call or a loop, and at the beginning of a function that calls itself. This costs the work ~1%, and the window's code nothing.

**Large things are freed in pieces, too.** When the last owner of a list with more than 10,000 blocks goes, it is put into a queue, and at most 1 ms for each picture is spent on it. Handles are the exception: a list with handles in it is freed at once.

**Found while reading, to be corrected with it:**

- `mos_foreign_text` writes a zero behind a text before C gets it. In a lent text this is a write to the window's memory: the second version copies.
- Constants that are computed must be there before the first work begins.
- `base.c`, `foreign.c`, `num.c` and `circles.c` have `static` variables. Each needs a decision: once for each thread, or not used by works.

**Why this way.** *Swift* counts everything with atomics, always, which makes a count ~5 times as dear in programs that never need it. *Rust* lets the programmer choose (`Rc`, `Arc`) and explains each wrong choice with `Send`. *Koka* and *Lean* mark a value and all of its parts as shared before a thread gets it: the window would walk through 1.2 million rows. *Dart* and *Erlang* copy. Our work doesn't count at all, because the window holds for it what it reads.

## 5 The web

A `Worker` shares no memory with the page, and that is fine: values don't change, so a copy can't be told from the original.

**What comes out.** HTML and CSS: nothing. JavaScript: `work.js`, only in programs that use `in_background`, with the functions that works can reach and the parts of the runtime that these need.

```js
// app.js: `now = await in_background(() => now.further(world, from: eye))`
now = yield* work(1, [share(now), share(world), eye]);

// work.js
const works = [shapes => World$of(shapes), (now, world, eye) => Light$further(now, world, eye)];
```

- What the lambda reads is taken at the call and sent as a list. What a function of the component reads becomes parameters of its second version. The number of the work, a number for the answer and the values are the message; the answer is a value, a stop, or lines of `print`.
- Workers are made at first use (~20 ms, not on the page's core), as many as [rule 10](#the-rules) says, by `navigator.hardwareConcurrency`. The idle ones end after 30 s.
- *Values* go as they are: numbers, texts, plain objects, arrays, `Map`, `Set` and `BigInt` can all be cloned by the browser. `share` before sending makes sure that `_own` says "nobody's" in the copy, and that the page copies before it changes the original.
- *Lists of numbers* are one block of memory. If this was their last use, their buffer is transferred, without a copy, and always so on the way back. Otherwise they are copied, ~0.2 ms for each MB.
- *Never twice.* Values don't change, so a worker keeps what it was sent, and the next message holds only a number. `world` in the example goes to each worker once. A `WeakMap` knows the numbers, and a `FinalizationRegistry` tells the workers what they can forget. This is for values of more than ~10 kB.
- *With cross-origin isolation* (the headers `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`), lists of numbers of more than 1 MB are put into a `SharedArrayBuffer` once, for all workers. Without it, there is a copy for each. Nothing else depends on it, because many sites can't send these headers without losing pictures and frames of others. `mosaic run` sends them, `mosaic build` says once that they help if the program has such lists, and they are never required.
- *Cancelling.* A worker can't be asked while it runs. If the work isn't ready within 50 ms, the worker is ended with `terminate`, and the next one is made when it is needed.
- *Pieces.* A `map` whose lambda is written there can be cut. The page gives the pieces to workers, because workers can't wait for each other without `Atomics.wait`. First only for a work that is nothing but this one `map` or kernel, as in `in_background(() => lines.map(line => parse(line)))`. Later for all: a function in `work.js` with such a `map` in it becomes a generator, which `task.js` can do already. The results are the same before and after.
- *Kernels on the GPU*: if the work is only kernels, the page starts them itself, and no worker is needed.
- *Without workers* (a page from `file://`, a strict `worker-src`): in place, in a turn of its own, with one line in the console.
- *`.exact`* and the playground: in place at first. A second module with values packed into bytes comes when a program needs it.

**Before that:** `Bytes` and all lists of numbers must be typed arrays in the web runtime: `Uint8Array`, `Int32Array`, `Float32Array`, `Float64Array`, and `BigInt64Array` for `int64` and `ByteSize`. Today they are arrays of numbers, and 40 MB took 31 s ([additions 16](additions.md#16-later-steps)). `push` needs room at the end: the array is a view into a longer buffer. This is a step of its own and helps every program with bytes.

**What it costs.** The page clones objects at ~1 µs each. A list with a million structs is a second in which nothing moves; the same data as a few lists of numbers takes some milliseconds. The message `background.large` says so ([8](#8-finding-what-is-slow)).

Size: ~0.6 kB in `app.js` with brotli.

**Terminal.** Threads, as in native programs.

## 6 The interpreter and tests

**The interpreter runs works on its own core.** Its values can't go to another thread. It can stop between two instructions, and it does so: the work has registers of its own, and gets 4 ms of each picture. So a window under `mosaic run` keeps moving, though the work takes longer. Since values don't change, it computes the same whether it is cut or not. What `mosaic build` makes shows the real speed.

**In tests** a work is done when the action returns that has started it, as with everything else:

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
- It arrives in one later turn, or is cancelled. It always ends, as `clock.sleep` does. Between the call and the arrival, everything can happen that can happen while a program waits.
- A stop in a work is a stop of the program. What must hold in it (an index in range) must be shown as elsewhere, and the states that count are those of the call.
- With rule 9, `x.value` is the result for some inputs that were there in the last runs, not always for the newest. This is what `loading` says today.
- Results of foreign functions are any value of their type, as before.
- `map` is `map`. That it is cut can't be seen, so the prover doesn't know it.

**What the optimizer may do.** It never moves a work into the turn, also if it is small: when a value arrives can be seen. It takes along only the parts of a value that are read (`photo.width`, not the photo). A `computed` that the work reads is taken along if it is up to date, and is computed in the work if not.

## 8 Finding what is slow

Nobody writes `in_background` before it is needed, and nobody should guess where. So programs in development say it. Each message comes once for each place in the program, in the terminal, in the editor and in the tool for agents.

A turn that takes more than 50 ms, or the third one of more than 8 ms from the same place:

```
turn.long: this turn took 340 ms, so 40 pictures were left out
  --> src/studio.mos:18:5
18 |     tree = Bvh.of(world)
   |            ^^^^^^^^^^^^^ 320 ms, for 82,000 items
   = it is pure, so it can run beside the window: `tree = await in_background(() => Bvh.of(world))`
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

`background.large` (web): "Sending `rows` to a worker took 800 ms in the turn, for 1,200,000 objects. Lists of numbers cost nothing." `extern.waiting`: "This turn waited 1.2 s for a work that is using `db`. Make this call in the background, too."

The interpreter has the times from the calls of a turn. A compiled program that is started with `MOSAIC_TURNS=1` measures turns only, and names the handler.

## 9 Files

```mosaic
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
| `async read(path)`, `read_bytes(path)`, `write(path, text, overwrite: true)`, `write_bytes(path, data, overwrite: true)`, `remove(path)`, `changed(path)` | as today, and as decided in additions 18 |
| `async read_part(path, from: ByteSize = 0b, to: ByteSize) -> Result<Bytes, FileError>` | The bytes from `from` up to but not including `to`, as `slice` does it. What is behind the end isn't there, so at the end the result is empty |
| `async append(path, data) -> Result<void, FileError>` | Writes at the end, and makes the file if there is none |
| `async entry(path) -> Result<File, FileError>` | What is at this path |
| `async entries(folder) -> Result<List<File>, FileError>` | What is in a folder, by name. It replaces `list` |
| `async make_folder(path)`, `move(from, to)`, `copy(from, to)` `-> Result<void, FileError>` | `make_folder` also makes those above it, and one that is there is fine. `move` and `copy` don't overwrite: `.already_exists` |
| `async choose(types, many) -> List<File>`, `choose_folder() -> File?` | The person chooses. Nothing is read |
| `async choose_place(name) -> File?` | "Save as": the person says where. Then `write` to its path. Where a program can't write to a place that was chosen, `none` |
| `async save_as(name, data) -> bool` | Writes or downloads once, everywhere |

`DropItem` has `case file(File)` instead of `case file(name, data)`. Most programs write one line more, `await files.read_bytes(file.path)`, and a film of 8 GB that somebody drops doesn't end the program.

1. **The path is the handle.** There is nothing to open and nothing to close. The runtime keeps a file open for some seconds after `read_part`, so a loop doesn't open it a thousand times.
2. *A part* has at most 2 GB, the limit of a list. More is `.failed("a part of a file can have 2 GB at most")`. `from` after `to` gives nothing.
3. *When the file changes in the middle*, a part has what is there when it is read. Whoever needs one state of a file reads it in one go.
4. `ByteSize` counts whole bytes in 64 bits, has its own text (`4.2 MB`), and can't be confused with a number of items. It gets the units `b` and `gb`: `1b * bytes.count`.
5. *Bytes and texts.* `string.from_utf8(bytes) -> string` puts U+FFFD where bytes are wrong. `string.from_bytes` keeps giving `none` then.
6. `Media.file(file)` is a film or a sound that was chosen, for `player` ([additions 15](additions.md#15-sound)). It is played from its place, not from memory.
7. A part can end in the middle of a character or a line. That is why the log viewer reads from mark to mark.

**Targets.** *Native and terminal*: `pread` on the threads for files; the path is that of the system. On macOS, iOS and Android, the permission for a chosen file holds as long as the program runs. *Web*: a chosen file gets a made-up path such as `chosen/3/cat.png`, which is valid until the page is left; behind it is the browser's `File`, and `read_part` is `file.slice(from, to).arrayBuffer()`. `write` to it works where the browser has file handles (Chrome, Edge), and is `.denied` elsewhere: then offer `save_as`. Other paths are in the private storage, as today. *Tests*: a `TestFiles([path: data])` in memory, with `chosen: List<string>`.

*Left out*: opening a file of last week again without asking (it needs marks that systems keep), and locking.

## 10 HTTP

**Bodies are the same in both directions.**

```mosaic
export enum Body {
  case empty
  case text(string)
  case bytes(Bytes, type: string)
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
- `Content-Type` comes from the case, if the program doesn't set it: `.text` is `text/plain;charset=UTF-8`, `.bytes(data, type: "image/png")` says it. In a form, `.bytes` gets the name of its field as the name of a file. A form of texts only goes as `application/x-www-form-urlencoded`, any other as `multipart/form-data`, as an HTML page does it. A form in a form gives `.failed("a form can't be inside of a form")`.
- `HttpError.status(code, body: string)` stays, with the first 64 kB of the text.

**In pieces, and with progress.** `send`, `get` and `post` take three functions, all optional:

```mosaic
/// How far it is. `total` is `none` if the server doesn't say it, and `share` too.
export struct Transfer {
  done: ByteSize
  total: ByteSize? = none
  computed share: Ratio? = total.map(all => 1x * (done / all))
}

let answer = await http.send(
  Request("https://cats.example/film", method: .post, body: .file(film.path)),
  sent: t => progress = t.share ?? 0%,
)
await http.download("https://cats.example/film.mp4", to: "film.mp4", received: t => progress = t.share ?? 0%)
await http.lines(Request(url, method: .post, body: .json(question)), line: text => add(text))
```

| | |
| --- | --- |
| `sent: (Transfer) -> void`, `received: (Transfer) -> void` | At most once for each picture, and once at the end |
| `part: (Bytes) -> void` | Each piece as it comes, in a turn of its own. `Response.body` is `.empty` then |
| `http.lines(request, line: (string) -> void)` | Whole lines, whatever the pieces are. For servers that send events or one JSON value in each line. It is Mosaic code over `part` |
| `http.download(url, to: path, received:) -> Result<Response, HttpError>` | Into a file, never into memory. The file is there when all of it is: until then it has the ending `.part`. If it fails or is cancelled, that is removed |

1. All three belong to whoever calls. After a cancel none of them is called, and the connection is closed.
2. The next piece is read when the turn for the last one is over, so a server can't fill the memory of a program that is busy. Who puts pieces aside for a slow work uses `download`, then `files.read_part`.
3. With a status outside of 200 to 299, `part` and `line` aren't called: the text is in the error.
4. If the connection breaks in the middle, the pieces that came were given, and the result is `.error(.offline)`.
5. `timeout` is the longest time in which nothing moves, in either direction. Today it counts to the last byte, which would end each download after 30 s. For short requests it is the same.
6. If the answer is packed (gzip), `done` counts what the program gets, and `total` is `none`.

**Targets.** *Native*: `mos_http_send` gets a list of parts and three functions, which are called on the main thread between turns. *Web*: `fetch`, and `answer.body.getReader()` for pieces. Only a request with `sent` goes through `XMLHttpRequest`: `fetch` doesn't tell how much was sent, in any browser. Files and forms are `Blob` and `FormData`, so nothing is read into memory. *Tests*: a fake calls the functions as it likes; `TestHttp(answers, part: 1kb)` cuts its answers into such pieces.

**Why no stream type.** *Fetch*, *Dart* and *Swift* have one, and with it a second kind of loop, of error and of cancelling. A function that is called for each piece, or an async function that gives the next one, does the same with what exists ([additions](additions.md#what-is-still-missing) left it out on purpose).

## 11 Sockets

```mosaic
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
3. **`send` never fails and never waits.** Without a connection, messages stay in a queue and go out in order when it is back. Nobody knows whether the last message before a break has arrived: a program that must know lets the server answer. Who sends much waits with `await socket.sent()`.
4. **What comes in waits until it is asked for.** Two callers of `next` get a message each, in the order in which they have asked. `next` turns a message of bytes into a text with U+FFFD, and `next_bytes` a text into UTF-8, so a program for one kind never misses anything.
5. If more than 16 MB wait, the program stops reading from the network until some are taken. A browser can't do that: there the socket closes with `.failed("messages came faster than the program took them")`.
6. If `url` changes, the old connection is closed, both queues are emptied, and the new one begins. A `next` that waits goes on waiting.
7. Natively a ping goes out after 30 s of silence, and without an answer for 10 s the connection counts as broken. Browsers can't do it, so a server should send something now and then.
8. In a window that nobody sees, it stays connected on desktops. A phone ends the connection, and rule 1 brings it back.
9. There are no headers: browsers can't send them. A token goes into the address or the first message.

**Tests.** `let server = TestSocket()`, then `server.arrive("…")`, `server.sent_texts`, `server.drop()`, `server.accept()`, `server.close(1000, "")`. Waiting goes by the `TestClock`.

**Targets.** *Web*: `WebSocket`, ~0.7 kB with brotli. *Native*: RFC 6455 over the TLS that HTTP uses, in `mosaic_shell`, without compression.

## 12 Millions of rows

**Rows that are in memory.** `RowList` and `Table` get `lazy: bool = false`, the property that `Column` has. Then only the rows near the visible part exist. The head of a `Table` stays at the top, lazy or not (`sticky`), and Up, Down, Page Up, Page Down, Home and End go from row to row, also to those that don't exist yet. With more than 500 rows and no `lazy`, development says it: "`Table` makes 4,000 rows. `lazy: true` makes only those that can be seen."

**Rows that are elsewhere**: in a file, in a database, on a server.

```mosaic
PagedTable(
  label: "Orders",
  count: orders.count,
  load: (from, count) => orders.rows(from, count, by: column, descending),
  columns: [
    TableColumn("Number", order => order.number),
    TableColumn("Total", order => order.total.text(), align: .end),
  ],
  version: orders.version,
  sorted_by: column,
  descending: descending,
  on sort(title, down) { column = title; descending = down },
)
```

| Property | |
| --- | --- |
| `count: int` | How many there are in all. It may grow and shrink |
| `load: async (int, int) -> Result<List<T>, string>` | Gives up to `count` rows, from the row `from` on (0 is the first) |
| `row: (int, T) -> View` (`PagedList`), `columns` (`PagedTable`) | How a row looks |
| `page: int = 50` | How many are loaded at once. `from` is always a multiple of it |
| `version: int = 0` | A new number loads the visible pages again. The old rows stay until the new ones are there |
| `selectable`, `selected`, `on select` | As in `RowList` and `Table`, with the number of the row instead of a key |

1. It is a lazy `Column` of pages. A page has an `async computed rows = load(from, count)`. When it is far away, it goes with its task, so the request is cancelled. This is all that exists already, and the library component has ~60 lines. A program that needs something else writes its own.
2. Until a page is there, its rows are grey bars of the usual height. If it fails, it shows the text and "Try again". If `load` gives fewer rows than it was asked for, the others stay empty; if it gives more, those are left out.
3. While somebody drags the bar through a thousand pages, a page is asked for only when it has been there for 50 ms.
4. `load` is a function, and functions never count as changed. So another order, another search or a changed row needs a new `version`. For a whole new list, `key query { PagedList(…) }` also begins at the top.
5. A `PagedTable` doesn't sort: it has only some of the rows. It sends `sort`.

**Ten million rows are 200 million px.** Two things break today:

- *`float32`* has 24 bits, so at 200 million px places are 16 px apart. `lazy.rs` and `scroll.rs` must keep sums and offsets as `f64`, and give the painter only places relative to the first row that is made. `EventData::Scroll` gets its offset as `f64`.
- *Browsers* limit the height of an element: about 33.5 million px in Chrome and Safari, and 17.9 million in Firefox, which paints only half of that. So the element of a lazy column is never higher than 8 million px. Up to there nothing changes. Above it, wheel, keys and fingers move the rows by exactly the distance that was asked for, and a jump of more than two screens (the bar) goes to the same share of the whole. When scrolling rests, the bar is put where it belongs.

For screen readers, rows say their number and how many there are: `aria-rowindex` and `aria-rowcount`, or `aria-posinset` and `aria-setsize`. Searching in the page (Ctrl F) finds only rows that exist, so a long list needs its own search.

**Why this way.** AG Grid, SwiftUI's `Table` and Android's Paging have an object between list and data, with its own states and rules. Here a page is a component, and `async computed` has the states.

## 13 C, second round

This is a library as it is, with everything that the port of a database viewer had missed (113 to 118):

```mosaic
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
  func deserialize(db: Database, schema: string, keep file: Bytes, room: int64, flags: int) -> int = "sqlite3_deserialize"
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
- `free:` names the C function that frees the memory after copying: `func pack(data: Bytes, out size: int) -> Bytes count: size free: "pack_free"`. The name stands in quotes, because it is one of C. It also works for `string`.
- A `string` may have a `count:` for texts without a zero at the end.
- *Why not a `Memory` with `read(count)`*, as additions 18 had thought: such a value could be read after C has freed it, and the next `step` does that. With the count in the signature, a pointer never becomes a value. The mistake can only be made once, by whoever writes the signature.

**Texts from C** with wrong bytes get U+FFFD in their place, as those from JavaScript. They never stop the program.

**`out rest: string?`** is new for `string` and is copied, too. For a pointer into an argument, as here, that is the rest of the text. A handle type for such a pointer is wrong, and chapter 18 will say so: after the call, the argument is gone.

**`keep`** in front of a parameter: C goes on using this memory, or this function, after the call. The program holds it until the handle of the call is closed. That is the handle that the call gives, or else the first one that it gets. C may only read it. If the program changes its value, it copies first, so C sees the old one. For memory that must become C's own (`free` is called on it), use a function of C that copies.

**Handles that belong to each other.** A handle that comes out of a call with other handles keeps those open, and calls with any of them never run at the same time (decided in additions 18). So `Statement` keeps `Database`, whatever the order in which they lose their users, and `sqlite3_close` in chapter 18 is right. If a program closes the database itself, its statements are closed first, the newest first, and using one afterwards stops with `extern.closed`.

**`cancel:`** names a function of the block that has the handle as its only parameter, gives nothing, and may be called from another thread *while* a call with this handle runs. It makes that call end soon. It is called when a work, or an `async` call, is cancelled while such a call runs. The rest of the work doesn't run, and the result is dropped. The program itself can't call it: outside of a cancel there is nothing to end.
This is the only case for which 117 needed a function that runs beside others, so there is no general word for it.

**Functions for C.** A parameter of a function type stands for two parameters in C: a pointer to a function, and right behind it a `void *`, which C gives back in each call as the first or the last argument. The C compiler is asked which. Without the `void *`, it is an error: a small C file in `sources` can add it.

1. *During the call that it was given to, on the same thread*: it runs at once and can give a result. In a work, that is the thread of the work.
2. *Later, or from another thread*: a new turn, only for functions without a result. Texts and bytes are copied before C goes on. Without `keep`, a call that comes later stops with `extern.callback`; the `void *` is a number and no address, so this is always found.
3. If the instance is gone, nothing happens, as for tasks.
4. It isn't for threads that must never wait, such as those of sound: a call takes memory and a lock.

**Numbers.** `extern.mismatch` asks whether size and sign are the same, not the name of the type. So `sqlite3_int64` is an `int64`, and `const unsigned char *` is a `string`. A result of C that isn't declared is ignored, like the `void *` of `sqlite3_update_hook`. For `out`, the generator makes a variable of C's type (118).

**Targets.** In `mos_foreign_data`, `line` becomes a list of the lines of all handles above, and there are two more lists: what is kept, and children. `keep` holds an owner. `cancel` is called under the lock of the line, so never after `close`. For Rust, `keep`, `count` and `free` don't exist, as its types say all of this. `cancel:` works there, too.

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
| `background.type` | At the name that the lambda reads, or at the call if it is the result. "`order` can't go to the background: it is a function, and a function may read what changes". "…: a `View` is made in a turn". "…: `Map` is a value of JavaScript, which lives with the window". For a part: "`columns` can't go to the background: `TableColumn.text` in it is a function". Help: "take what the work needs out of it first". For a type parameter, the message is at the use that puts such a type in, with a second place at the lambda |
| `background.lambda` | At the argument. "`in_background` needs a lambda that is written here, or the name of a function: of `work`, nobody knows what it reads". Help: "write `in_background(() => …)` where the values are" |
| `async.operand`, `load.call` | Both exist. If the call is pure, they get a second help, not a certain fix: "to run it beside the window: `await in_background(() => Bvh.of(world))`" |
| `async.old_value` | Exists. Now also for a state that is read in the lambda whose result it gets. "`light` may have changed while this ran, and that is lost". Help: "keep it in a `var`, and give the state its value from there" |
| `turn.long`, `list.copied`, `background.large`, `extern.waiting` | Messages in development, see [8](#8-finding-what-is-slow) |
| `list.not_lazy` | In development, more than 500 rows: "`Table` makes 4,000 rows. `lazy: true` makes only those that can be seen" |
| `extern.count` | "A `Bytes` from C needs its count". Help: "write where it is: `-> Bytes count: size`". And for a `count:` at a type that has none, or an expression with other effects |
| `extern.keep` | "Nothing says how long `data` is needed: the call has no handle". Help: "a function that needs memory for ever can get it from C, in `sources`" |
| `extern.cancel` | What stands after `cancel:` isn't a function of the block with this handle as its only parameter and no result, or the program calls it |
| `extern.out` | Exists. `string`, `string?`, and with `count:` also `Bytes` and lists of numbers are allowed now |
| `extern.callback` | Exists. "`changed` was called after `each` had ended". Help: "write `keep` in front of the parameter if C keeps the function" |
| `extern.context` | "`sqlite3_trace` has no `void *` behind the function, so nobody knows whose `changed` is called". Help: "add it with a function of your own in `sources`" |
| `extern.blocking` | Warning when building for the web: "`open` is called in a turn, so all of `sqlite3.h` runs beside the window's views and holds them up". Help: "make each call `async` or in the background" |
| `type.mismatch` | For a text where a `Body` is expected: "a body says what it is". Fix: `.text(…)`. For `answer.body` where a text is expected: fix `answer.text` |
| `type.pattern` for `file(name, data)` | "A `DropItem.file` has one part, a `File`". Help: "`await files.read_bytes(file.path)` reads it" |

## 16 What is appended

**Lexical:** the units `b` and `gb` for `ByteSize`. **Grammar** (nothing here is a new keyword; the words count only in these places):

```grammar
ExternType  = "type" <same-line> name ("=" string)? (<same-line> ("close" | "cancel") ":" name)*
ExternFunc  = Modifier* "func" <same-line> word <same-line> ExternParams Result? ExternGiven*
                Needs? ("=" string)?
ExternGiven = <same-line> ("count" ":" Expr | "free" ":" string)
ExternParam = ("out" &name | "keep" &name)? Param ("count" ":" Expr)?
```

Each of `close`, `cancel`, `count` and `free` stands at most once (`syntax.duplicate`).

**`mosaic_ir`:**

- `ExprKind::Background { work: FuncId, takes: Vec<(Place, LocalId)> }`, of the type `Task(T)`. `takes` lists every variable and every cell that `work` reads, directly or through functions, with the parameter that it becomes. The lowering makes the list from `Func::reads`. A function that reads cells gets a second version with these as parameters. So no code that runs elsewhere has `Cell` or `ServiceCell` in it, which `mosaic_ir`'s own check makes sure of.
- `Program::background: Vec<FuncId>`: the functions that need a second version.
- `ExternFunc` gets `count: Vec<Option<ExprId>>` and `free: Option<String>` for the result and each `out`, and `keeps: Vec<bool>`. `ExternType` gets `cancel: Option<FuncId>`.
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

void mos_files_part(mos_op *, mos_str path, int64_t from, int64_t to);
void mos_files_append(mos_op *, mos_str path, mos_bytes data);
void mos_files_entry(mos_op *, mos_str path);
void mos_files_entries(mos_op *, mos_str folder);
void mos_files_change(mos_op *, uint32_t what, mos_str from, mos_str to); // make, move, copy
void mos_socket_open(mos_op *, mos_str url, const mos_str *protocols, uint32_t count);
void mos_socket_send(uint64_t socket, const uint8_t *data, uint32_t size, bool is_text);
void mos_socket_next(mos_op *, uint64_t socket);
void mos_socket_close(uint64_t socket, uint32_t code);
```

`mos_request` gets a list of parts (text, bytes or path) in place of `body`, and `sent`, `received` and `part` as functions with a `void *`. `mos_response.body` becomes `mos_bytes`. `mos_work` for `async` foreign functions stays, and runs on the same threads.

**`std`:** `core/services.mos` (`File`, `files`, `Body`, `Transfer`, `http`, `socket`), `core/test.mos` (`TestClock.work`, `TestFiles`, `TestHttp`, `TestSocket`), `ui/lists.mos` (`lazy`, `PagedList`, `PagedTable`). `files.list` goes.

## 17 Tests

Those that would find real mistakes, not those that show that it works.

**Same everywhere.** `mosaic_fuzz` makes programs with nested lists, maps, structs and texts. It puts `in_background` around random pure calls, and changes the states that they read right after the call. The interpreter (in place), C (with threads) and JavaScript (in a worker, and in place) must give the same results, prints and stops.

**Native.**

- The same programs with the thread sanitizer and the address sanitizer, with threads that wait a random time at each loop.
- After each: no block is left, and each count is the number of its owners. This walk through all values is a function for tests only.
- 10,000 works that are cancelled at a random moment: memory is the same before and after, and each handle is closed once.
- A result that is what went in; one that holds the same block 40 million times (the count is full); one that holds a part of a lent value a thousand levels deep; an empty one.
- A work that gives a lent text to C while the window prints it.
- A `map` whose items 7 and 900 stop: always the stop of 7, and the prints before it. A `map` in a `map` in a `map` on two cores.
- A program without `in_background` compiles to the same bytes as before.
- *Pictures*: 8 works on all cores, a list that scrolls, 60 s. No turn takes more than 2 ms, and no picture is missing on the machine for measurements.

**Web.** A change right after the call, for each kind of collection (`_own` in the copy). `NaN`, `-0`, the largest `int64`, half of a surrogate pair. `terminate` in the middle, then the same work again: the worker must get the values that the old one had. A page without `Worker`. With and without the two headers.

**`async computed`.** An input that changes every 8 ms for 2 s, with works of 40 ms: the value changes about 25 times, and ends with the result for the last input. With works of 400 ms: only the last one. `reload()` in the middle, removal in the middle, and an input that changes in the turn in which the value arrives.

**HTTP.** A server that sends one byte at a time, cuts characters in two, says a wrong length, closes in the middle, answers before it has read all, or says nothing for 31 s. An upload of 1 GB from a file, with memory below 50 MB.

**Sockets.** The server closes in each state and with each code. `url` changes while `next` waits. 100,000 messages in one go. The times of trying again, on a `TestClock` with `TestRandom`.

**Rows.** Ten million rows of one height: each of 1,000 random jumps shows the right row at the right pixel, in Chrome, Safari, Firefox and natively. Wheel by 1 px across the place where the element is full. Rows that come while one reads. Down held for 10 s.

**C.** The program of section 13 with SQLite, zlib and a library that calls back from its own thread, natively and on the web: a `x'ff61'` as text; the database closed before, after and without its statements; a query that takes a minute, cancelled after 100 ms; a file kept by `deserialize` while the program changes its value. All with both sanitizers.

## 18 Order of work

*Small*: a few days for one engineer. *Medium*: a week or two. *Large*: several. What has the same number can be built side by side.

| Order | Step | Size |
| --- | --- | --- |
| 1 | Chapter 15 and `language.md`; the checker with its messages; `ExprKind::Background`; the interpreter in slices; `TestClock.work`. In C and JavaScript it runs in place, in a turn of its own. **From here on, programs can be written, and are right everywhere** | medium |
| 1 | `turn.long` and `list.copied` | small |
| 1 | `File` and `files`, all targets, with `b` and `gb` | medium |
| 1 | C: 118, texts with U+FFFD, `count:`, `free:`, `out` for texts, handles that keep others open | medium |
| 2 | Threads natively: second version of code and core, arenas, the way back, `longjmp` | large |
| 2 | Lists of numbers as typed arrays in the web runtime | large |
| 2 | `Body`, pieces, progress, `download`, `lines` | medium |
| 2 | `Socket` | medium |
| 2 | `f64` in lazy columns, the height limit on the web, `lazy` for `Table` and `RowList`, `PagedList`, `PagedTable` | medium |
| 2 | C: `keep`, `cancel:`, functions for C | medium |
| 3 | Workers on the web (after the typed arrays), first with pieces only where the work is one `map` | large |
| 3 | `mos_split`: `map` and its relatives, then `sorted` | medium |
| 4 | C on the web (after the workers) | large |
| 4 | `SharedArrayBuffer`; pieces everywhere on the web | medium |

The five programs of section 1 become `examples/`, with their tests, as soon as their step is there. They are the measure: each at 120 pictures a second, on a phone of 2021.

## 19 Decisions to look at

Each is decided as written above.

1. **`map` uses all cores in a work, without a word for it** ([3](#3-many-at-once)). *Recommended*: purity makes it safe, and a second word would be asked for by everybody and understood by few. The price: the text doesn't show how many cores a line uses.
2. **An outdated run of an `async computed` in the background may still arrive, for 250 ms** ([rule 9](#the-rules)). *Recommended*: without it, the photo editor shows nothing while a slider moves. It is one rule more in chapter 15, and `x.value` can be older than one thinks.
3. **`await kernel.over(…)` isn't added; `in_background` does it** ([3](#3-many-at-once)). *Recommended*, before gpu.md is built.
4. **`choose` and `drop` give files without their data** ([9](#9-files)). *Recommended* now: some examples get a line more. Later it would break programs.
5. **`Response.body` becomes a `Body`, and `answer.text` the text** ([10](#10-http)). It touches about 40 lines in 20 files of examples and tests, and `mosaic fix` can do most of it. *Recommended*: a second field `data` beside `body` would change nothing, but would be wrong in half of all fakes.
6. **`timeout` counts silence, not the whole time** ([10](#10-http)). *Recommended.* A server that sends one byte each 29 s would hold a request for ever; that is rare, and a download that ends after 30 s isn't.
7. **A socket connects again by itself, and `send` keeps messages** ([11](#11-sockets)). *Recommended*: every program needs it, and most do it wrong. A game that sends places 60 times a second doesn't want old ones: it looks at `connected` first.
8. **No `Memory` type for C, but `count:` in the signature** ([13](#13-c-second-round)). It changes what additions 18 had planned. *Recommended*: a pointer that isn't a value can't be used too late.
9. **`cancel:` belongs to a handle, and there is no general word for functions that may run beside others** ([13](#13-c-second-round)). *Recommended* until a second library asks.
10. **On the web, a library in C with a call in a turn holds up the window**, with a warning and not an error ([14](#14-c-on-the-web)). *Recommended*: small libraries are fast enough.

### Where this differs from what was decided

| There | Here |
| --- | --- |
| Additions 18, to be designed, 6: "What it takes is copied, and so is its result" | Nobody can tell, and natively nothing is copied on the way in. Also foreign functions with effects, not only pure ones |
| Additions 18, to be designed, 7: `Memory` with `read(count)` | `count:` |
| Additions 18, to be designed, 7: "functions that may run beside others with the same handle" | `cancel:`, for the one case that was asked for |
| Additions, still missing 1: "`text`, `bytes` and `form`" | One `Body` for both directions, also with `file` and `.json(…)` |
| gpu.md 4: `await tone_map.over(…)` | `await in_background(() => tone_map.over(…))` |
| Chapter 15: `timeout` "from the call to the last byte" | The longest silence |

## 20 Not added

- **Threads, locks, channels, atomics, actors.** With values that don't change there is nothing to guard, and nobody has asked. Two works that talk to each other would be two programs.
- **A word on a function** (`background func`). Whoever calls knows whether there is time, not whoever writes the function.
- **`await f(x)` for a pure `f`** as a short form. It would need no new name, but in `await f(hard(x))` the hard part would stay in the turn, and a forgotten `async` would no longer be found.
- **Progress from inside of a work**, such as a function `report(50%)`. It would be an effect in pure code. Cut the work, or ask C for calls of a function.
- **Priorities, and choosing the number of cores.** Nobody has asked. The order of the calls is the order of the works.
- **A time limit for works.** `watch` and `clock.sleep` can cancel a task.
- **Works that go on when the window is closed**, and works of a phone in the pocket. That belongs to `notifications` and the systems.
- **A stream type.** `next`, `part` and `line` do it.
- **Servers in a program**, UDP, WebRTC. Packages over `extern`.
- **Reading the points of a JPEG, and writing one.** The photo editor needs `Photo.decode` and `encoded`; today it would take a library in C for them. They belong to `image.pixels` in [additions 18](additions.md#18-what-eight-more-programs-asked-for).
- **A database in the library.** `extern c` and SQLite do it, on the web after [14](#14-c-on-the-web).
