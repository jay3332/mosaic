# Memory, layout, threads and the system

> Part of [one proposal](proposal.md) of December 2026, designed, not built. What it says about `@` is replaced by [annotations.md](annotations.md): `@repr(packed)` and numbers for the cases of an enum come, too. Links between nodes that can be removed are keys of a `Map`, as in [guarded-memory.md](guarded-memory.md).

Most programs never think about any of this. This document is for the others: filters, parsers, sound, servers, tools and devices. It says how a program changes memory in place, gives data an exact layout, runs on several threads, and calls the system. **All of it is designed and none of it is built, except that the interpreter runs `in_background`, in place.** Compiled programs refuse it today.

```mosaic
/// A softer picture. Every core works on rows of its own, and nothing is copied but the picture itself.
func softer(old: List<float32>, width: int) -> List<float32> {
  var new = old
  new.change_chunks(width, (mutating row, y) => {
    let at = y * width
    if y > 0 && at + width < old.count {
      soften(old[at - width..<at], old[at..<at + width], old[at + width..<at + 2 * width], into: &row)
    }
  })
  return new
}
```

Two sentences carry everything here:

1. **A program can't tell a fast form from its simple definition.** `&row` means "a copy goes in, the changed copy comes back". The interpreter does exactly that. Native code leaves the copies out.
2. **Values cross to other threads, places don't.** So a data race can't be written, except in C.

[1 What to use when](#1-what-to-use-when) · [2 Lent parts](#2-lent-parts) · [3 Layout](#3-layout) · [4 Threads and atomics](#4-threads-and-atomics) · [5 The system, and memory that isn't yours](#5-the-system-and-memory-that-isnt-yours) · [6 What each part of Mosaic does](#6-what-each-part-of-mosaic-does) · [7 Messages](#7-messages) · [8 Left out](#8-left-out) · [9 Before the first release](#9-before-the-first-release) · [10 Order of building](#10-order-of-building) · [11 What changes in other documents](#11-what-changes-in-other-documents) · [12 Not known](#12-not-known) · [13 Decisions to look at](#13-decisions-to-look-at)

**Numbers.** "Measured" means: on a shared machine with 4 cores that was busy all the time. So only the ratios count, and what several free cores gain is not measured. What the compiler doesn't make yet was written by hand in C. "Counted" means: by a script over sources.

## 1 What to use when

Take the first line that fits.

| Need | Tool | Where |
| --- | --- | --- |
| A loop over very many numbers | `kernel` with `Lanes` | the language, today |
| Work that takes longer than a picture | `in_background`; in it, `map`, `filter` and `sorted` use all free cores | `std.threads` |
| Reading a part of a list | `xs[a..<b]`, or `xs.slice(a, b)`. No copy if it is only read | the language |
| Changing a part of a list | `xs[a..<b] = part` | the language |
| Changing a list on all cores, in place | `xs.change_chunks(size, …)` | member of `List` |
| A function that changes what its caller has, or C that fills memory | a `mutating` parameter, and `&` at the call | the language |
| A thread that keeps something of its own, or never ends | `in_thread` | `std.threads` |
| Handing values from thread to thread | `Channel` | `std.threads` |
| One value that several threads change | `Shared` | `std.threads` |
| One number that several threads change, or a structure without locks | `Atomic` | `std.threads` |
| A list of a fixed length that needs no memory of its own | `float32[16]` | the language |
| The bytes of a file or a protocol | `encode`, `decode`, `Reader` | `std.binary` |
| Sockets, other programs, devices, mapped files | the service `os` | `std.os` |
| Memory that belongs to a device or another program | `Memory` | `std.os` |
| Any other call of the system or of a library | C, in the same file | `extern c` |
| A struct with exactly the bytes that C gives it | `@repr(c)` | the language |
| A promise that a function takes no memory | `@no_alloc` | the language |

**New words: none. New names in the prelude: none.** New are these forms, and each of them is an error today: `mutating` in front of a parameter, `&` in front of an argument, `[a..<b]` behind a list, `T[n]` in a type, `@repr(c)` and `@no_alloc` in front of a declaration, C in an `extern` block, and `run` in an `app`.

**What `@` is for.** Words of the language say what code means. `@name` says how something is stored or compiled. Only the language defines such names, and there are two. Without the `@` lines, a program computes the same or doesn't compile. Each one is checked, and it is an error if it can't be kept. None is a hint, so there is no `@inline` and no `@likely`.

## 2 Lent parts

### Reading

`xs[a..<b]`, `slice`, `take` and `drop` give a value, as today. Native code doesn't copy it where it is only read: as an argument that the function doesn't keep, in a `for`, in a comparison, or as a `let` that ends before the list changes. Everywhere else it is copied. Nothing about this is an error, and there is no type for a view.

A function that only looks at a list, and gets a part of one somewhere, takes two parameters in C: the first item and how many there are (`crates/mosaic_c/src/lent.rs`). It may ask for items and their number, go through them, cut parts of its own, and hand all of this to functions that do no more, itself among them. If the part comes from the very list that the call changes, it is copied: with a second owner, the function would have to copy the whole list. Development builds copy, because there each file is made alone, and a change in one could change how a function is called from another.

- A part that is *kept* is always a copy. So a word of 10 bytes never holds a file of 100 MB.
- `xs[a..<b]` stops the program outside of the list, like `xs[i]`. `slice` takes what is there, like `get`.
- The library's documentation promises it for native programs. On the web, short parts are copied, because that is faster there.

For a parser, the pattern is: keep positions, not parts.

### Changing

```mosaic
/// One row, made softer with its neighbours.
func soften(up: List<float32>, row: List<float32>, down: List<float32>, mutating into: List<float32>) {
  for x in 1..<row.count - 1 { into[x] = (row[x - 1] + row[x + 1] + up[x] + down[x]) * 0.25 }
}
```

```mosaic
soften(up, row, down, into: &next[at..<at + width])      // the function changes this part of `next`
next[at..<at + width] = row                              // the same count on both sides
rows[2].cells[a..<b].swap(0, 1)                          // any mutating function
```

`mutating` means for a parameter what it means for `self` in a `mutating func`. `&` at the call shows the reader what changes. The rules:

1. After `&` stands a place that may change here: a `var`, a field of `self` in a `mutating func`, or a `mutating` parameter. From there, fields and items, and at the end a range. A `state` can be lent only to a function without effects, because an effect could change the state meanwhile.
2. The places of one call can't meet. `&a.x, &a.y` is right, `&xs[i], &xs[j]` isn't. What a `mutating func` is called on counts as one of them. Reading the same place in the same call is fine, and gives the old value.
3. Nothing is lent while a program waits. An `async func` has no `mutating` parameters. It takes a value and gives one back.
4. A part comes back with as many items as it had, or the program stops. A whole list may grow.
5. The type fits exactly. A value with a condition (`where`) can't be lent for changing, unless the condition is only about its count.

A lambda names it in the same way: `(mutating row, y) => { … }`. Such a lambda is written where it is used, and may change nothing but its `mutating` parameters.

**When it is right.** For C that fills memory, for sound, for two places at once, for `Shared`, and for rows of large lists. Not for speed in general: a function that takes the whole list and an offset was as fast (measured). Everywhere else, a function that gives a result is easier to read and to test.

**`change_chunks`** cuts a list as `chunked` does and gives each part, with its number, to the function. In a work, all free cores take part, and in a turn one. The result can't differ, because the parts don't meet. Without it, each core would make a list of its own, and joining them took 19 ms for 32 MB (measured).

## 3 Layout

**A value has no bytes. A format has.** The size of a value and the order of its fields in memory belong to the compiler. They differ between targets and versions, and no program can see them. So the compiler may move small fields into gaps: a struct of three `bool`s and two `float`s takes 40 bytes today and 24 then (measured). [annotations.md 5](annotations.md#5-the-order-of-fields) says why it doesn't sort them. It never splits a list into columns by itself, because that can be slower.

### `@repr(c)`: the compiler may not

```mosaic
/// What the camera writes at the beginning of its memory.
@repr(c)
struct Head { ready: uint32, count: uint32, gain: float32 }

func head(camera: Memory) -> Head needs { } = camera.get<Head>(at: 0)
```

The order, the gaps and the size are those that C gives the same struct on the target. The fields are numbers, `bool`, `char`, `Color`, fixed lists, and structs that are laid out like this. A struct in an `extern c` block is laid out by its header, as today, and needs no `@repr(c)`.

It adds three things to what `extern c` and `std.binary` do: a struct can be read from `Memory` in one go, a list of such structs goes to C as an address and a count without a copy, and a C header that `mosaic build --lib` writes can show the struct. Nobody else needs it, and it makes nothing faster.

### Lists of a fixed length

```mosaic
struct Matrix {
  at: float32[16]

  func *(other: Matrix) -> Matrix {
    var out = Matrix(at: List.filled(16, 0.0))
    for row in 0..<4 {
      for column in 0..<4 {
        for k in 0..<4 { out.at[row * 4 + column] += at[row * 4 + k] * other.at[k * 4 + column] }
      }
    }
    return out
  }
}
```

`T[n]` *is* `List<T> where self.count == n`, which exists. It is no second kind of list: it goes wherever a `List<T>` goes, and every function of lists works on it.

- `n` is known while compiling. There are no functions over any `n`: these take a `List<T>`.
- `float32[4][3]` reads as in C: four lists of three.
- What keeps the count keeps the type: `xs[i] = …`, `swap`, `map`, `reversed`, `sorted`. Today no item of a list with a condition can be changed.
- An index outside of a known count is an error and no longer a stop.
- Native code puts it into its struct, up to 1 kB. Nobody can see that. A product of matrices was 2.7 times as fast that way (measured).

### Formats: `std.binary`

```mosaic
import std.binary.{BinaryError, Reader, Bytes}

struct WavHead { riff: uint8[4], size: uint32, wave: uint8[4] }
struct WavPart { name: uint8[4], size: uint32 }

func samples(file: Bytes) -> Result<List<int16>, BinaryError> {
  var reader = Reader(file, order: .little)
  let head = reader.read<WavHead>()?
  if head.riff != "RIFF".to_bytes() { return .error(BinaryError("this is no WAV file", at: 0)) }
  while reader.at < file.count {
    let part = reader.read<WavPart>()?
    let size = int64(part.size).to_int() ?? file.count
    if part.name == "data".to_bytes() { return reader.items<int16>(size / 2) }
    reader.skip(size + size % 2)
  }
  return .error(BinaryError("there are no samples", at: reader.at))
}
```

| Name | |
| --- | --- |
| `encode(value, order:) -> Bytes`, `decode<T>(bytes, order:) -> Result<T, BinaryError>` | One value |
| `Reader(data, order:, at: 0)` with `read<T>()`, `items<T>(count)`, `skip(count)`, `at` | One after the other |
| `ByteOrder` | `.little`, `.big`. Never a default: each one would be silently wrong for half of all formats |
| `BinaryError` | `message` and `at` |

The fields stand in the order of the struct, without gaps. If the format has a gap, it is a field. The compiler makes the code, as for `json`: 5.2 times as fast as shifting bytes by hand, and as fast as a struct laid over the memory (measured, 1.15 against 1.13 ns). So nobody needs a packed struct to read a file, and the byte order can't be forgotten.

**What the compiler does unseen**, so that nobody writes it: fields in the best order, long lists of numbers at addresses that vector units like, and each `Atomic` on a cache line of its own. Two threads on two cores that add to numbers in one line were 8.5 times as slow (measured).

## 4 Threads and atomics

All of it is in `std.threads`: `in_background`, `in_thread`, `cores`, `Channel`, `Shared`, `Atomic`, `MemoryOrder`.

**Nearly every program needs `in_background` and nothing else** ([cores.md](cores.md)). Its work only computes, so its result is always the same. Progress needs no thread either: cut the work, and count in the handler after each part.

### A thread of one's own

```mosaic
async func in_thread<T>(work: async () -> T) -> T needs { }
```

It starts a thread and gives what `work` gives. It is an async function like others: `await` waits for the end, `spawn` lets it run beside, and it belongs to the instance that started it.

```mosaic
//! A server for the files of a folder: the path goes in, the file comes back. All cores answer, and they share one cache.
import std.os.{Handle, os}
import std.threads.{Atomic, Channel, Shared, cores, in_thread}
import std.binary.{Bytes}

app Serve { run = main }

struct Shop {
  root: string
  asked: Atomic<int64>
  pages: Shared<Map<string, Bytes>>
}

async func main(args: List<string>) -> int needs { os, files, log } {
  let door = match os.listen(8080) {
    case ok(door) => door
    case error(e) => { log.error("port 8080: ${e.message}"); return 1 }
  }
  let shop = Shop(args.first ?? ".", asked: Atomic(int64(0)), pages: Shared([:]))
  let arrived: Channel<Handle> = Channel(room: 256)
  for _ in 0..<cores() { let _ = spawn in_thread(() => answer_all(arrived, shop)) }
  while let .ok(client) = await os.accept(door) { await arrived.send(client) }
  return 0
}

async func answer_all(arrived: Channel<Handle>, shop: Shop) needs { os, files } {
  while let client = await arrived.next() { let _ = spawn answer(client, shop) }   // one thread, many clients
}

async func answer(client: Handle, shop: Shop) needs { os, files } {
  defer os.close(client)
  let path = string.from_bytes((await os.read(client)).value ?? []) ?? ""
  let _ = await os.write(client, (await page(path.trim(), shop)) ?? [])
}

async func page(path: string, shop: Shop) -> Bytes? needs { files } {
  if path.contains("..") { return none }
  shop.asked.fetch_add(1)
  if let known = await shop.pages.read(all => all[path]) { return known }
  let page = (await files.read_bytes("${shop.root}/$path")).value?
  await shop.pages.update((mutating all) => all[path] = page)
  return page
}
```

**What a thread may touch**

1. What the lambda reads is taken once, at the call, as with `in_background`. Functions, `View`, tasks, `Canvas` and values of JavaScript, Swift and Kotlin can't cross. Everything else can, also handles of C and of `std.os`.
2. Its own `var`s.
3. `Channel`, `Shared` and `Atomic`. These three are places that threads have in common. They can be stored and passed on, but not compared or saved. Using one is an effect.
4. The services `os`, `files`, `http`, `clock`, `log` and `random` of the library, which run on the thread that calls them.
5. Async functions of services that the program has written. Those live with the window: each call is a turn there, and the thread waits for it. States of a service or a component can't be read from a thread.

**How a thread ends**

- Its function returns, for example because its channel was closed.
- Its owner goes away, or its task is cancelled. It leaves at its next `await` or at the end of a round of a loop, and its `defer`s run. `in_background` leaves in the same way.
- It stops, by a wrong index for example. Then the program stops, as everywhere, after the window's turn is over, or after one second. If the thread was cancelled before, nothing happens.

Threads that run at the same time may finish, and send, in any order.

### The three types

**What may wait has an `await`.** So the window never stands still for another thread.

| | Functions | |
| --- | --- | --- |
| `Channel<T>(room: n)` | `await send(x) -> bool` | Waits while `n` items are in it. `false` once it is closed |
| | `await next() -> T?` | Waits for an item. After `close()`: what is left, then `none` |
| | `offer(x) -> bool`, `poll() -> T?`, `close()` | Never wait |
| `Shared(x)` | `await read(all => all[path])` | Gives what the function gives |
| | `await update((mutating all) => all.pop(), when: all => !all.is_empty)` | Changes it in one step, and gives what the function gives. `when:` waits until it holds |
| `Atomic(x)` | `load`, `store`, `exchange`, `compare_exchange`, `fetch_add`, `_sub`, `_and`, `_or`, `_xor`, `_min`, `_max` | Never wait. All but `store` give the *old* value |

- **`Shared`** is what others call a mutex. The change is a function without effects, so nobody can wait inside, take a second lock inside, or forget to unlock. Change big values in it, and don't keep the whole value outside: the next change would copy it.
- **An `update` without `when:` always happens** once it was called, also if its caller is cancelled. An item leaves a channel only when the task that waited for it goes on. So a cancelled task never keeps a place or loses an item.
- **`Atomic`** holds a whole number, a `bool`, a `float`, a `float32`, or an enum whose cases hold nothing. The `fetch_` functions are for whole numbers. `fetch_add` stops on overflow, like `+`, so counters are `int64`.
- **`order:`** is the last argument of each function of `Atomic`: `.relaxed`, `.acquire`, `.release`, `.acquire_release` or `.sequential`. The default is `.sequential`, the strongest. A weaker one is only for numbers by which nobody decides anything, or for structures that `every_order` has tried.

A number that all threads count is the slow way: 4.5 to 14 ns for each step. If each thread counts for itself and the sums are added at the end, it is 0.25 ns (measured).

| What others have | Here |
| --- | --- |
| Mutex, lock for readers and writers | `Shared` |
| Condition variable | `when:` |
| Semaphore | a `Channel` with a room for each place |
| Join, future, pool | `await`, `spawn`, `in_background` |
| Thread-local data | a `var` in the thread's function |

### Trying every order

```mosaic
import std.test.{every_order}
import std.threads.{Atomic, Shared, in_thread}

/// Lets two threads through at once.
struct Gate {
  free: Shared<int>
  async func enter() needs { } { await free.update((mutating n) => n -= 1, when: n => n > 0) }
  async func leave() needs { } { await free.update((mutating n) => n += 1) }
}

test "never more than two inside" {
  await every_order(async () => {
    let gate = Gate(Shared(2))
    let inside = Atomic(0)
    await (0..<3).map_async(async _ => {
      await in_thread(async () => {
        await gate.enter()
        expect inside.fetch_add(1) < 2
        inside.fetch_sub(1)
        await gate.leave()
      })
    })
  })
}
```

In an ordinary test, threads take turns in a fixed order, so the result is the same in each run. `every_order` runs its function in all orders that can matter, and also cancels tasks in between. Because everything else is a value, the state of all threads can be compared, and equal ones are tried once: 190 states and 13 ms for a gate like this one, where trying all orders wasn't done after 200,000 (measured, with a trial in JavaScript). It says how much it tried: "all 190 states" or "100,000 states, not all". If all threads wait for each other, the test fails and names them. For weak orders it also gives older values, but not everything that a processor may do.

`Atomic` and `Shared` don't come without `every_order`.

### Who counts, in native code

Counts stay plain numbers. A value is **marked** when a second thread gets it, and only marked blocks count with atomics. Programs without threads are compiled as today.

| | Marks | Atomic everywhere |
| --- | --- | --- |
| Making 1,000 rows | 1.02 to 1.06 | 1.40 |
| Clearing 10,000 rows | 1.04 to 1.23 | 2.32 |
| A loop that does nothing but swap rows | 1.5 | 10 |

(Measured, as a multiple of today. In five whole programs, even atomic counts everywhere made no difference that could be measured. Marks are also how a work that is cancelled knows which blocks aren't its own.)

1. The highest bit of the count is the mark. Constant blocks have all bits set and are never counted. So there is still one test and one branch.
2. What a marked block reaches is marked or constant, always. What is stored into a marked block is marked first. A block stays marked for good.
3. A walk at the border marks what has a second owner, and everything below that. It takes 0.23 to 0.31 ms for 100,000 rows (measured). Longer walks are cut into pieces of 1 ms for each picture. The walks of a thread are done one after the other and always to their end, and a value crosses only when the walks before it are done.
4. A work doesn't count what came in, and never takes a marked block for its own, also if it has one owner. What the result keeps is counted once, at the end, by the work.
5. Blocks that another thread frees go to a common store. Without it, an indexer took 203 to 620 MB in place of 3 to 8 (measured).

The rules for the counts were tried in all orders for three threads with a checker for such programs, and each of three versions with a weaker step failed.

## 5 The system, and memory that isn't yours

### No pointers

Pointers are used for six things, and each has another way here:

| A pointer to | Here |
| --- | --- |
| The next node of a tree or graph | the place in a list, an `int`. As fast as C with pointers in an arena (measured, 0.95 to 1.04) |
| A buffer that a function fills | a `mutating` parameter |
| The next number in a fast loop | an index, checked once before the loop. Where that can't be, leaving out all checks would gain 0 to 21% (measured) |
| A thing of a C library | a handle, `type Port = "…"` |
| What two threads have in common | `Channel`, `Shared`, `Atomic` |
| Memory of a device, a mapped file, another program | `Memory` |

No program can get the address of a value. C sees one for as long as a call takes. Values move, are shared and are used again, so an address that is kept would soon be wrong.

### C in the file

```mosaic
extern c {
  func port_setup(port: int64, speed: int) -> bool needs { }
  #"""
  #include <asm/termbits.h>
  #include <sys/ioctl.h>
  bool port_setup(int64_t port, int32_t speed) {
    struct termios2 t;
    if (ioctl((int)port, TCGETS2, &t)) return false;
    t.c_iflag = t.c_oflag = t.c_lflag = 0;
    t.c_cflag = CS8 | CREAD | CLOCAL | BOTHER;
    t.c_ispeed = t.c_ospeed = (speed_t)speed;
    return ioctl((int)port, TCSETS2, &t) == 0;
  }
  """#
}

func open_port(path: string, speed: int) -> Handle? needs { os } {
  let port = os.open(path, write: true).value?
  return if port_setup(port.number, speed) { port } else { none }
}
```

Without a header, the declarations are the header: the compiler writes the prototypes. The C stands at the end, in a raw string, or `'\n'` would become a line break. Mistakes are shown at their line. This reaches every call of every system and every library. Today it takes a C file, a header and lines in `mosaic.toml`.

- **C that fills memory:** `func read(door: int, mutating into: Bytes) -> int64 needs { }` gives C an address and a count, and `mutating t: Termios` the address of a struct. With both, `mosaic bind` would take 80% of the functions in 25 headers of Linux and not 52% (counted).
- **Several threads:** two calls with the same handle never run at once, as today. Functions without a handle run one at a time for each block, unless they are `pure`.
- **C is the only thing that can break a program silently.** So a dependency with foreign code of any kind has to be allowed by the program: `charts = { git = "…", version = "2.1", foreign = true }`. Without that, `needs` would promise too much. *Built as the warning `package.foreign`; the error is to come.*

### `std.os`

One service for the systems that Mosaic runs on, except the web. Its errors are those of `files`, so `?` joins them. What waits is async, and the runtime waits with `epoll`, `kqueue` or IOCP.

| Functions of `os` | |
| --- | --- |
| `open(path, write: false) -> Result<Handle, FileError>` | Devices, pipes, and files to map. For all else about files there is `files` |
| `async read(handle, at_most: 65536)`, `async write(handle, bytes)`, `close(handle)` | `read` gives nothing at the end. `write` writes all |
| `listen(port)`, `async accept(door)`, `async connect(host, port)` | TCP |
| `start(program, args) -> Result<Process, FileError>`, `async ended(process) -> int` | `Process` has `input` and `output`, two handles |
| `map(handle, count: none, write: false) -> Result<Memory, FileError>` | A file or a device in memory |
| `memory(count) -> Memory` | New memory, with zeros |

What a system doesn't have, such as other programs on iOS, is an error that the function gives. A `Handle` closes after its last use or with `close`, and `handle.number` is what C needs. Calls that only one system has are C in the file. `std.os.linux` and others can come later, written in Mosaic.

**Programs without a window:** `app Lines { run = main }`, where `main` is a function `(List<string>) -> int`, async or not. What it gives is the exit code. If somebody ends the program (Ctrl+C, SIGTERM), its task is cancelled and its `defer`s run. Scene, layout, text and painting aren't linked.

### `Memory`

```mosaic
/// Asks a sensor for one value. `none` if it doesn't answer.
func temperature(sensor: Memory) -> float? needs { } {
  sensor.set(at: 0, value: uint32(1))
  for _ in 0..<100_000 {
    if sensor.get<uint32>(at: 4) & 1 != 0 { return float(sensor.get<uint32>(at: 8)) / 256.0 - 40.0 }
  }
  return none
}
```

| Members | |
| --- | --- |
| `count: int64`, `lost: bool` | `lost`: the file became shorter. What is gone reads as zeros, and nothing stops |
| `get<T>(at:)`, `set(at:, value:)` | A number, `bool`, or a struct with `@repr(c)` |
| `bytes(from:, to:) -> Bytes`, `write(at:, bytes:)` | A copy. Large work takes one piece after the other |
| `atomic<T>(at:) -> Atomic<T>` | An atomic that lies there. This is also how a long list of atomics is made |

It is a handle and no value, because others can change it at any moment. So reading it is an effect, and views, `computed` and kernels can't. Each access happens exactly once, in the order of the program, and is checked: inside, and the right kind of value. Up to 8 bytes at an address that their size divides are read in one piece. Anything longer may be half old and half new. It ends with its last owner. Like a handle of C it may go to a work or a thread, and reading it there counts like a call of C.

For reading a file, `files.read_part` is as good: 31 to 32 ms for 200 MB in pieces, 25 to 30 ms with a map (measured). `Memory` is for devices, for memory that programs have in common, and for jumping around in very large files.

### `@no_alloc`

```mosaic
@no_alloc
func fill(mutating left: List<float32>, mutating phase: float32, pitch: float32) {
  for i in 0..<left.count {
    phase = (phase + pitch / 48_000.0) % 1.0
    left[i] = (phase * 6.2831853).sin()
  }
}
```

The compiler checks that this function, and all that it calls, neither takes nor frees memory in a native program, and waits for nothing. It may read, compute, change items in place, and use `Atomic`, `offer` and `poll` with numbers and structs of numbers. A C function counts only if its declaration has `@no_alloc`, which is a promise. If it can't be kept, the message shows the calls that lead there.

Threads of sound need it. A parameter of a function type in an `extern` block may have it as well: then C can call the function at any time from a thread of its own, without a turn. `std.audio` will be the first to use this.

### Small things that belong to it

- **Bits:** `|=`, `&=`, `^=`, `<<=`, `>>=`, and as members of whole numbers `count_ones()`, `leading_zeros()`, `trailing_zeros()`, `rotate_left(n)`, `rotate_right(n)`. `x.to_bits()` and `float32.from_bits(b)` for floats.
- **`key.hash() -> int`** for everything `Hashable`, the same on each target and in each run. Without it, nobody can write a map of their own.

## 6 What each part of Mosaic does

| | Lent parts, fixed lists | Threads | `os`, C, `Memory` |
| --- | --- | --- | --- |
| **Checker** | Knows which parameters are `mutating`, and compares the places after `&`. It never looks into the function that is called | The rules of `in_background` for async functions. No marks on types: it finds out what can cross | `Memory` is a handle, and using it is an effect |
| **Interpreter** | Copies in and out | Threads take turns on one real thread: after each operation on a shared thing, and every few milliseconds. So it is right, but not faster | C and `os` run in a second process. A crash there ends a test and not the window |
| **Tests** | The same result in each run | Only after each operation on a shared thing, in a fixed order, so each run is the same. `every_order` for the rest | C runs, which it doesn't today, and in checks each argument lies before a page that can't be read. `os` stops with `test.outside`, unless one starts `mosaic test --system`. For all else: a small service of one's own, and another one for tests |
| **Prover** | A `mutating` parameter is one more result. Of a part it knows that the count is the same and nothing beside it changed | Pure code as ever. `load`, `read`, `next` and `in_thread` give *any* value of their type. A `Shared` with a condition in its type keeps it | Any value of its type. If a program has C, the report says that proofs hold as long as the C keeps its rules |
| **C** | An address and a count. A list with a second owner is copied before it is lent | Threads of the system, marks | An inline function with a check and one access |
| **Cranelift** | The same | The same. Every order of an atomic is `.sequential` | The same. Only C in the file needs a C compiler, which `mosaic` offers to fetch |
| **Web** | A function gives back what it changed, as `mutating func` does today | Below | `extern.target`. C without calls of the system becomes WebAssembly ([cores.md 14](cores.md#14-c-on-the-web)) |
| **Hot reload, saving** | Nothing lent outlives a call | Threads end and are started again. Nothing shared is saved. An instance that holds one of the three types, a `Handle` or a `Memory` begins anew with *all* of its states | The same |

**Threads on the web** are workers. Programs without `std.threads` get nothing of it, and small pages don't grow.

| | Any page | With `isolated = true` |
| --- | --- | --- |
| `in_background`, `in_thread` | values are copied into a worker | the same |
| `Channel.send` and `next`, `Shared` | messages, 6 to 12 µs there and back (measured in Node) | the same |
| `Atomic`, `offer`, `poll` between threads | error `web.isolated` | shared memory, for numbers and structs of numbers |

Without isolation a worker that only asks `poll` never gets anything (measured: nothing in 13.7 million rounds). That is why it is an error there and not a slow way. Isolation keeps pictures and frames of other sites away from a page, so the program has to ask for it ([cores.md 5](cores.md#5-the-web)).

## 7 Messages

`thread.type` and `thread.effect` take the place of `background.type` and `background.effect`.

| Code | Words, and help |
| --- | --- |
| `lend.missing` | "`into` changes what it is given, so the call has to say `&`". Certain fix. The other way round: `lend.needless` |
| `lend.twice` | "`&xs[i]` and `&xs[j]` may be the same place". Help: "`xs.swap(i, j)`", or "change one after the other" |
| `lend.place` | "`&` needs something that can change, and `rows.sorted()` is a new value". For a state in a call with effects: "`fill` could change `rows` while it has it". Help: "`var now = rows`, and give the state its value afterwards" |
| `lend.waits` | "`load` waits, and nothing can be lent meanwhile". Help: "take it and give it back: `room = await load(room)`" |
| `syntax.parameter`, for `inout` | "a parameter that changes is written `mutating xs: List<int>`". Certain fix |
| `syntax.reference`, for all other `&` and `*` | "there are no pointers". Help: "a link in a tree is a place in a list, an `int`; memory of a device is `Memory` in `std.os`; a thing of a C library is a handle" |
| `type.count` | "the count in a type must be known while compiling". Help: "take a `List<float32>`" |
| `list.index`, now also while compiling | "`at` has 16 items, so it has no place 16" |
| `repr.type` | "`Head` can't be laid out as in C: `name` is a `string`". Help: "`uint8[32]`" |
| `alloc.found` | "`fill` promises to take no memory, and `push` may take some", with the calls that lead there |
| `binary.type` | "a `Track` has no fixed size in bytes, because `title` is a `string`". For `sizeof`: "a value has no size that a program can count on" |
| `thread.type` | "`Job.done` can't go to another thread: it is a function, and a function may read what changes". Help: "send what it needs, and call it where the answer arrives" |
| `thread.state` | "`done` belongs to the window's thread". Help: "give the value back: `done = await in_thread(…)`" |
| `thread.service` | "`library.count` isn't async, so a thread can't call it" |
| `thread.old_value` (warning) | "`running` was read when the thread started, so this loop never sees a change". Help: "end the loop by closing its channel, or keep `running` in an `Atomic`" |
| `thread.asks` (warning) | "this loop asks again and again". Help: "`await` the next item of a `Channel`" |
| `thread.circle` | "a `Node` that holds itself in a `Shared` would never be freed" |
| `shared.lost` (warning) | "another thread may change `total` between `read` and `update`". Help: "change it in one step" |
| `type.unknown_member`, for `lock` | "in Mosaic the change is a function: `await total.update((mutating n) => n += 1)`". `Mutex` and `Thread` as names lead to `Shared` and `in_thread` |
| `web.isolated` | "threads of a page have no memory in common". Help: "`isolated = true` under `[web]`, or `await` `send` and `next`" |
| `extern.string` | "C needs a raw string, or `'\n'` becomes a line break". Certain fix |
| `package.foreign` | "`charts` has C in `render/fast.mos`, and nobody has allowed it" |

New stops: `list.part` (a range outside of the list), `list.part_count`, `memory.outside`, `memory.value`, `memory.place` (an atomic at a crooked address), `extern.crashed`.

## 8 Left out

| | Why |
| --- | --- |
| Pointers, `unsafe`, `std.raw` | No program was found that needs them beside `Memory` and C. The name `std.raw` stays free. Adding is easy, taking away isn't |
| A type for a view of a list, such as `Span` | Every function would exist twice |
| `inout` as a word | `mutating` exists and means the same |
| Lending across `await`, and reading a file into an existing buffer | It gains 0 to 6% up to parts of 4 MB (measured). The runtime's own second copy costs up to 4.5 times and goes away without any of this |
| `@repr(packed)` | Formats are for `std.binary`. In memory it saves 3 of 8 bytes for a number with a byte. A walk through 1 and 20 million of them took 0.7 and 0.9 times as long, and with two lists 0.5 and 0.7 (measured). It would be safe here, because nobody can point into a struct, so it can come later |
| `@align(n)` | Whoever needs it is served: C by its header, atomics and vector units by the compiler, devices by the system |
| Numbers for the cases of an enum | A `match` also says what an unknown number means, and each reader of a format has to |
| Offsets and sizes of values | A value has no bytes |
| `Columns<T>`, a list with a column for each field | Later, in `std.collections`. First, lists in the fields of a struct get as fast as they can be (today 4.8 to 5.5 times too slow, measured) |
| `impl c` in a kernel | Later, if `Lanes` lacks something |
| Own allocators | An arena for each turn would save about 2% of a program's own code (measured over 25 examples). A library in C brings its own |
| Names, priorities and cores for threads | The compiler names a thread after its function. The window's thread always comes first |
| Atomics, channels and services in `in_background` | Its result would no longer be the same each time |
| Actors, barriers, executors of one's own | Nobody has asked. `Channel` and `when:` do it. Waiting for the first of several, a time limit and cancelling by name are a matter of all async functions, and not of threads |

## 9 Before the first release

Nothing here has to be built for it. This has to be decided, or programs would come to depend on the opposite:

1. **The forms of [section 1](#1-what-to-use-when) stay errors** until they mean what is written here.
2. **Size and order of fields are never promised**, except with `@repr(c)` and in `extern c`.
3. **Nobody can see an address, the number of owners, or whether two values are one block.** When something ends isn't promised either. All of this holds today and has to be written down as a rule.
4. **A slice is a value.** Whether it is copied is no part of the language.
5. **`in_background` is in `std.threads`** and not in the prelude, and the messages are called `thread.…`.
6. **Works and threads may finish in any order.** Chapter 14 says "a program runs on one thread". It becomes: the window and everything with state run on one thread, in turns; other threads only send values.
7. **What can't cross to another thread** stays as it is. Allowing more later is easy.
8. **A state that holds a handle isn't saved.**
9. **Foreign code in a dependency must be allowed.** Asking for it later breaks every package that has C.
10. **What tests do with C.** Chapter 19 says that it runs, and today it stops with `test.outside`.
11. **An index outside of a known count is an error.** It refuses only programs that would stop there.

## 10 Order of building

*Small*, *medium* and *large* as in [cores.md 19](cores.md#19-order-of-building). They are estimates.

**First, without any change to the language.** Every later step relies on it, and all programs gain.

| | Step | What it touches | Size |
| --- | --- | --- | --- |
| 1 | *Done.* **A wrong result.** A mutating function whose lambda reads the same state sees half of the change in native code, and the interpreter doesn't. The call gets a second owner, as on the web. The random programs learn such calls | `mosaic_c`, `mosaic_fuzz` | small |
| 2 | *Done. The second copy of `sorted` stays: without both copies, sorting 1,000,000 numbers takes 103 ms instead of 105, and up to 1,000 there is no difference (measured on a model in C). 80,000 times `m[k] ?? []`, `push` and `m[k] = …` took 140 ms natively and take 2.* **Needless copies.** `let last = xs.last ?? 0` and then `xs.push(…)` copies the list each time: 326 ms for 64,000 items in place of 0.14 (measured). The same for entries of maps (`grouped`, `m[k] ?? []`), and `sorted` copies twice. `xs.indices` builds a list | `mosaic_ir`, `mosaic_c`, `mosaic_js`, `std/core` | medium |
| 3 | **Checks once, before a loop**, also for lists in fields of a struct. A blur over bytes takes 10.5 times as long as C, and 1.2 times after this (measured; 1.03 by hand). *Done* for lists in locals, in fields of structs and in `state` | `mosaic_ir`, `mosaic_c` | medium |
| 4 | *Done.* Files are read straight into their list. Small fields move into gaps: *done*, for structs of the program. Those of the library keep their order, because the runtime knows some of them | `mosaic_rt`, `mosaic_shell`, `mosaic_c` | small |
| 5 | **Parts that are only read are lent**. *Done in native code* for loops, texts, a `let` and arguments (these in finished programs only) | `mosaic_ir`, `mosaic_c` with its runtime, `mosaic_js` | medium to large |

**Then**

| | Step | What it touches | After | Size |
| --- | --- | --- | --- | --- |
| 6 | `xs[a..<b]`, also as a place | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, all generators, `mosaic_interp`, `mosaic_prove`, chapters 5 and 6 | 2 | medium |
| 7 | `mutating` parameters and `&` | the same, `mosaic_shader`, `editors/`, chapters 3 to 7 | 1, 6 | medium to large |
| 8 | *Done, for the C core and the texts of the scene.* A runtime that survives a second thread: two places that count on being the last owner, a table that is filled at first use, pools, marks. With both sanitizers, and with a wrong version that must fail | `mosaic_c/runtime`, `mosaic_rt`, `mosaic_scene` | | medium |
| 9 | *Native programs do it, but works that call Rust, give a function to C or use an `image` run in their turn. Lists are made and sorted in pieces on all free processors. Workers are to come.* **`in_background` on real threads**, then workers: steps 11, 13 and 14 of [cores.md](cores.md#19-order-of-building). `change_chunks` as soon as 7 is there | `mosaic_c`, `mosaic_rt`, `mosaic_js` | 8 | large |
| 10 | C in the file, `foreign = true` (*done as a warning*), C in tests | `mosaic_syntax`, `mosaic_check`, `mosaic_c`, `mosaic_package`, `mosaic_interp`, chapters 7, 18 and 19 | | medium |
| 11 | `in_thread`, `Channel`, `Shared`, `Atomic`, and `every_order` with them | `std`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_c`, `mosaic_js`, chapters 14 and 15 | 7, 9 | large |
| 12 | `run`, `std.os`, `mosaic test --system` | `std`, `mosaic_check`, `mosaic_shell`, `mosaic_rt`, `mosaic_interp`, chapter 20 | 10 | large |
| 13 | `T[n]`, `std.binary`, bits, `hash()` | `mosaic_syntax`, `mosaic_check`, `mosaic_interp`, `mosaic_c`, `mosaic_js`, `std` | | medium to large |
| 14 | Fixed lists inside of their struct | `mosaic_ir`, `mosaic_c` | 3, 13 | large |
| 15 | `Memory` and `@repr(c)` | `mosaic_check`, `mosaic_interp`, `mosaic_c`, `std` | 11, 12 | medium |
| 16 | `@no_alloc`, functions that C calls from threads of its own, with `std.audio` | `mosaic_check`, `mosaic_ir`, `mosaic_c` | 7, 11 | medium |

Steps 1 to 5, 8, 10 and 13 don't wait for each other. After 11, 12, 15 and 16, look whether a program has asked: they are for a few, and the rest is for all.

**How to know that it is right.** The random programs get parts that overlap or are empty, calls with `&`, and works that share values. A build that never lends must give the same as one that does. One that calls something "only read" that isn't would use freed memory, so the address sanitizer runs over all tests.

## 11 What changes in other documents

| Where | Now | Then |
| --- | --- | --- |
| [cores.md](cores.md) 2 | `in_background` is in the prelude | In `std.threads` |
| cores.md 4 | Lent blocks that aren't marked, thread numbers in the head, notes on the way back, a second version of all code | Marks ([above](#who-counts-in-native-code)). The arena of a work and "given, not lent" stay |
| cores.md 4, "Why this way" | "The window would walk through 1.2 million rows" | It does, in pieces. The notes cost the window as much (measured) |
| cores.md 13 | "Not covered: memory that C fills" | `mutating` in `extern c`. For functions without a handle: one at a time for each block |
| cores.md 13, functions for C, rule 4 | Not for threads that must never wait | With `@no_alloc` |
| cores.md 15 | `background.…` | `thread.…` |
| cores.md 18 | "Threads, locks, channels, atomics, actors" and "Servers" aren't added | Actors, UDP, WebRTC and the HTTP server stay out, and so do progress from inside of a work, priorities and streams |
| cores.md 19 | Steps 11, 13 and 14 | After steps 7 and 8 here |
| cores.md 20, point 9 | No `Memory` for what C lends | It stays so. `Memory` comes only from `std.os`, which knows where it ends |
| [native.md](native.md), "Values" | Counts aren't atomic, because the program runs on one thread | Plain until a second thread gets the value. Small fields move into gaps. Fixed lists up to 1 kB lie in their struct. A part is an address and a count |
| [language.md](language.md) 3 | "There are no references" | It stays, and `mutating` parameters are defined as a copy in and a copy out. New: `T[n]`, `@repr(c)`, "a value has no bytes" |
| language.md, "Turns" | "One logical thread" | The window and everything with state. Others only send values |
| [runtime.md](runtime.md) | "Everything runs on one thread" | The same |
| Specification | | Chapters 2 to 7, 14, 15, 18, 19 and 20, the lists of errors, stops and limits |

## 12 Not known

- **How much several cores gain.** The same result on 1, 2 and 4 threads was tried, but no core was free, so nobody has seen a program get faster.
- Nothing was tried on arm64, macOS, Windows, a phone, or in a browser. Weak orders of atomics hide their mistakes on Intel.
- A list that was once with another thread counts with atomics from then on. If that shows in a real program, the last owner can take the marks away again, unseen.
- `@no_alloc` with lists inside of a lent struct: the caller has to make sure that nobody else has them. Nobody has tried it.
- How a voice keeps its state between two blocks of sound belongs to `std.audio`, which isn't designed.
- Whether many programs need threads: none of the examples uses even `in_background` yet. And how often agents take a thread where a work is right.

## 13 Decisions to look at

Each is decided as written above.

1. **No pointers, and `std.raw` is only a free name.** *Recommended*: `Memory` and C reach everything, and mistakes with `Memory` stop at their line. The price: whoever needs an address writes some lines of C.
2. **Two names with `@` at the start, `@repr(c)` and `@no_alloc`.** *Recommended*: `@repr(packed)`, `@align(n)` and numbers for the cases of an enum can come later without breaking anything, and no program was found that needs them. The price: a very long list of small structs takes more memory than it could.
3. **A program has to allow foreign code in its dependencies, from the first release on.** *Recommended*: otherwise a package without `needs { files }` can open files through C. The price: one line for each such package.
4. **Tools and servers are a goal**: `run`, sockets and other programs belong to the library. *Recommended*, but an HTTP server stays a package. The price: `std.os` is the largest piece of work here that no window needs.
