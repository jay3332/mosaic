# Annotations, and numbers for the cases of an enum

> Part of [one proposal](proposal.md) of December 2026, designed, not built. `@allow` is described in section 4 of the proposal.

`@name` in front of a declaration says how something is stored, compiled or checked. This document says which names there are, what each one costs and brings, and why the others are missing. **None of it is built.** Today every `@` is the error `syntax.attribute`, and `case hello = 1` is `syntax.case`.

```mosaic
/// What a message is about. The protocol gives the numbers.
enum Kind: uint8 { case hello = 1, case bye = 2, case data = 5 }

struct Head { kind: Kind, size: uint32, port: uint16 }

func head(packet: Bytes) -> Result<Head, BinaryError> = decode<Head>(packet, order: .big)

/// One place of a word. An index has 20 million of them, so each byte counts.
@repr(packed)
struct Hit { place: uint32, field: uint8 }

/// Runs on the thread of sound, which mustn't wait for memory.
@no_alloc
func quieter(mutating left: List<float32>, by: float32) {
  for i in 0..<left.count { left[i] *= by }
}
```

Three sentences carry everything here:

1. **What a program computes is said with words of the language. `@` only says how.** Without the `@` lines, a program computes the same or doesn't compile.
2. **The compiler checks every `@`.** What can't be checked isn't there, so nobody has to believe one. The one exception is `@no_alloc` in front of a function in C, which nobody can look into.
3. **When nothing is said, the compiler may do everything**, because no program can see how a value lies in memory. An `@repr` takes that away.

[1 The list](#1-the-list) · [2 Numbers for cases](#2-numbers-for-cases) · [3 `@repr(packed)`](#3-reprpacked) · [4 Alignment](#4-alignment) · [5 The order of fields](#5-the-order-of-fields) · [6 Promises](#6-promises) · [7 Hints](#7-hints) · [8 Grammar](#8-grammar) · [9 Rules](#9-rules) · [10 Messages](#10-messages) · [11 Order of building](#11-order-of-building) · [12 What changes in other documents](#12-what-changes-in-other-documents) · [13 Not known](#13-not-known) · [14 Decisions to look at](#14-decisions-to-look-at)

**Numbers.** "Counted" means: by a script over the 1,135 Mosaic files of this repository, over the 4,525 C headers of a Linux system, or over 340 Rust packages that happened to be installed, without bindings to systems. "Measured" means: in C, on a busy machine with 4 cores, so only the ratios count.

## 1 The list

| Name | Stands in front of | What it promises | For whom |
| --- | --- | --- | --- |
| **`@repr(c)`** | a struct | The order, the gaps and the size are those of C | memory shared with C, a device or another program |
| **`@repr(packed)`** | a struct | There are no gaps between the fields, nor behind them | lists with very many small items |
| **`@no_alloc`** | a function, or a parameter that is a function | It takes and frees no memory, and waits for nothing | sound, and work in each picture |
| `@allow(code, "why")` | what gets the warning | The warning is right in general and wrong here. It gets a document of its own, and shares the [grammar](#8-grammar) and the [rules](#9-rules) | everybody |

And without `@`, because it is no matter of storing: **numbers for the cases of an enum**.

| Asked for | Answer |
| --- | --- |
| "Fields aren't ordered" | `@repr(c)`. [Section 5](#5-the-order-of-fields) |
| "No padding" | `@repr(packed)`. [Section 3](#3-reprpacked) |
| "You're allowed to do this" | The default. There is nothing to write |
| "You're not allowed" | `@repr(c)` |
| `repr(uint16)` for an enum | `enum Message: uint16 { … }`. [Section 2](#2-numbers-for-cases) |
| `align(n)` | No. [Section 4](#4-alignment) |
| Hints such as `inline`, `likely`, `unroll` | No. [Section 7](#7-hints) |

## 2 Numbers for cases

### What it is

```mosaic
/// 0 is Monday.
enum Weekday { case monday = 0, case tuesday = 1, case wednesday = 2 }      // and so on

func next(day: Weekday) -> Weekday? = Weekday.from(day.number + 1)

func say(kind: uint8) -> string = match Kind.from(kind) {
  case hello => "hello"
  case bye => "bye"
  case data => "data"
  case none => "nobody knows ${kind}"
}
```

An enum with numbers has two members more:

| Member | |
| --- | --- |
| `kind.number` | The number, in the type after the `:`. Without a `:` it is an `int` |
| `Kind.from(7)` | A `Kind?`. An unknown number gives **`none`**. It takes any whole number, like `uint8.from` |

1. **Every case has a number, or none has.** Nothing is counted on, as C does it: a new case in the middle would then change all numbers behind it, and with them every file that was ever saved.
2. No number stands twice, and each fits the type. For a second name, `const last: Kind = .data` in the enum.
3. A number is written as a number, also as `0x51` or `-1`.
4. Only enums whose cases hold nothing have numbers.
5. No case and no other member is called `number` or `from`.

### Meaning, so no `@`

The test is sentence 1. Take `= 2` away, and `Kind.bye.number`, the bytes of a file and what C gets are different. So it is meaning. The width is meaning too: it is the type of `number`, and the count of bytes in a format. How many bits the case has in memory is something else. Nobody can see it, the compiler takes 8, and there is no word for it.

`enum Kind: uint8` is also how Swift, C++, C# and C since 2023 write it (from memory).

### Who does it by hand

| Where (counted) | |
| --- | --- |
| Mosaic files that turn a case into a number or back | 10 of 1,135. Three of them for a file from outside (MIDI, drawings), the others for the position among the cases |
| Mosaic files that turn a case into a text | 60, nearly all of them titles for people |
| Rust packages with enums that have written numbers | 52 of 340 |
| Enums in C headers | 3,563. In 56% the cases count from 0, 6% are flags, the others have numbers of their own |
| Functions in the headers of 22 libraries that take or give an enum | 917 of 14,478, or 6%. In Vulkan it is nearly every second one |

So in Mosaic programs it saves little: about 35 lines, most of them in the library, and three times something like `Stage.cases.index_of(self) ?? 0`, with a zero that nobody chose. At the border to C and to formats it is common. And the form by hand has a hole, because only one of its two halves is checked:

```mosaic
enum Message {
  case hello, case bye, case data

  computed number: uint8 = match self { case hello => 1, case bye => 2, case data => 5 }
  static func from(number: uint8) -> Message? = match number { case 1 => .hello, case 2 => .bye, case _ => none }
}
```

`data` is missing in the last line. `mosaic check` says nothing (tried), and a message is lost. In `number`, the same mistake is `match.missing`.

It doesn't make anything faster. Both forms become the same `switch` (by reading the C).

### Who uses the numbers

| | How |
| --- | --- |
| **`std.binary`** | A field of the type `Kind` takes one byte, one of `enum Message: uint16` two, in the order that was asked for. An unknown number is a `BinaryError`: "`kind` is 7, and no `Kind` has this number", with its place. Who wants to go on with unknown ones declares the field as `uint8` and asks `Kind.from`. An enum without numbers is `binary.type` |
| **`@repr(c)`, `Memory`** | The field has the type after the `:`. An unknown number stops the program, `memory.value`, like a `bool` that is 3 |
| **C, Rust, WebAssembly** | An enum with numbers crosses as its number. JavaScript keeps the names, as today |
| **JSON, saved state** | Nothing changes: it is the name of the case, `"bye"`. So giving numbers to an enum breaks no file that was saved |
| **`match`** | By name, as today, so a new case shows every place that forgets it. A number is no pattern for an enum |
| **Sorting** | `stages.sorted(by: s => s.number)` |
| **Prover** | Knows the numbers as a table, so `Kind.from(k.number) == k` is proved |
| **`mosaic docs`, `mosaic diff`** | Show the numbers. `diff` says when one has changed: "`bye` was 2 and is 3, so what others have saved means something else" |

**Flags** stay as [operators.md 7](operators.md#7-flags) says: a struct with `bits`. `Kind.from(3)` would be `none` for two flags at once.

### Enums of C headers

Today an enum can't cross to C (`extern.type`), and can't stand in the block. `mosaic bind` makes a `uint32` and a list of constants (tried). That has two holes:

```mosaic
func name(kind: uint32) -> string = match kind {
  case WIRE_HELLO => "hello"                       // a new name, not the constant: it fits everything
  case WIRE_BYE => "bye"
  case _ => "?"
}
```

- **This gives "hello" for every number.** There are warnings, and the *certain* repair makes it worse: `mosaic fix` writes `case _ => "hello"` (tried). This has to be mended in any case, see step 1.
- A constant of another enum is accepted as well.

New is an enum in the block. Its cases are the names in the header, or have their C name in quotes:

```mosaic
extern c "cairo.h" link "cairo" {
  enum cairo_operator_t { case CAIRO_OPERATOR_CLEAR, case CAIRO_OPERATOR_SOURCE, case CAIRO_OPERATOR_OVER }
}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close
  enum Answer = "int" { case ok = "SQLITE_OK", case busy = "SQLITE_BUSY", case locked = "SQLITE_LOCKED" }
  func sqlite3_busy_timeout(db: Database, ms: int) -> Answer? needs { files }
}
```

- **The header has the numbers**, and the C compiler puts them in, so none is copied and none can be wrong. A name that the header doesn't have is `extern.mismatch`. Such an enum has no `number` and no `from`.
- The names may be macros. That matters: SQLite has 291 functions and no enum at all, only `#define` (counted).
- **`Answer?` gives `none` for a number without a case. `Answer` stops the program**, `extern.result`, as for every wrong value of C. `mosaic bind` writes `?` for what a function gives, because a newer library can have more cases, and no `?` for what it takes.
- `mosaic bind` makes enums, except from flags. They stay constants.
- **Outside of such a block, no text stands behind `=`.** `case ideas = "Ideas"` would be a title for people, and those get translated, so they belong in a `match`. For machines there is `name`.

## 3 `@repr(packed)`

Five programs that could want it, each in both forms:

| | With what is designed | With `@repr(packed)` | Better |
| --- | --- | --- | --- |
| **A list with 20 million small items** | `struct Hit { place: uint32, field: uint8 }`, 8 bytes each. Or two lists | 5 bytes each, one line more | **packed** |
| **A device** | Registers have no gaps to take away: `@repr(c)`. What USB sends is a format, 7 bytes for an endpoint: `reader.read<Endpoint>()`, `.little` | `memory.get<Endpoint>(at: 0)`. The same bytes, and the order of bytes is written nowhere | designed |
| **The header of a packet** | `decode<Udp>(packet, order: .big)` | **Port 13568 and not 53** (tried in C). The network has the large byte first, and no message says so | designed |
| **A mapped file**, 17 bytes for each entry | `file.read<Key>(at: n * 17, order: .little)`, new | `file.get<Key>(at: n * 17)` | the same speed: 2.0 to 2.2 ns as designed, 2.0 to 2.6 packed (measured). So designed, for the order of bytes |
| **C with a packed struct** | `struct epoll_event { … }` in the `extern` block. The header decides, and the fields are copied one by one (tried) | The same, and a second statement about the header that can be wrong | designed |

**Four of five are formats.** A format has an order of bytes and a list of kinds that are allowed, and `packed` says nothing about either. 418 structs in the headers of Linux are packed, and 60% of them would lie the same without it (counted). The rest are nearly all file systems, networks, devices and firmware.

**The first one is real.** Of the 14 Rust packages that pack structs, three do it only to save memory: Cranelift, which [native.md](native.md) names as the generator for development, for its values (10 bytes and not 12), aho-corasick for its steps (9 and not 12), and wasmparser for its numbers of resources. The other eleven do it for formats and systems. For 20 million items (measured, as a multiple of the plain struct):

| | A number with 4 bytes and a byte | | A number with 8 bytes and a byte | |
| --- | --- | --- | --- | --- |
| | packed | two lists | packed | two lists |
| Memory | **0.62** (100 and not 160 MB) | 0.62 | **0.56** (180 and not 320 MB) | 0.56 |
| Through all of them | 0.75 | 0.64 | 0.70 | 0.55 |
| Reading items here and there | **1.03** | 1.76 | **0.95** | 1.47 |
| Changing items here and there | 0.96 | 1.69 | 1.01 | 1.50 |

An earlier measurement, in low-level.md, had 0.9 and 0.7 for a walk through 20 million, in the same order. For a million items packing was never slower either, and for 20,000 it made no difference. So packing is what two lists can't be: small, and quick when whole items are read in any order. Whoever always goes through all items, or reads one field of many, takes two lists.

**The rules**

1. The fields are numbers, `bool`, `char`, `Color`, enums whose cases hold nothing, fixed lists, and structs with `@repr(packed)`. Anything else is `repr.type`.
2. It is about memory in native programs, and nobody can see it. On a page and in the interpreter it changes nothing.
3. It says nothing about bytes for others. So `Memory` and C don't take such a struct, and the message names `read` and the header.
4. A field that is lent with `&` is copied in and out, because C wants addresses that its size divides. That is what `&` means anyway.
5. If there is no gap to take away, it is the warning `repr.needless`.

**In the programs here nobody needs it yet.** 40 of 134 structs with plain values have a gap that the best order leaves; none of them is in a list of a million.

### What a mapped file needs

Two small things that [low-level.md](low-level.md#memory) lacks:

```mosaic
import std.binary.{size}

struct Key { object: uint64, kind: uint8, offset: uint64 }

/// The first entry whose object isn't smaller. The entries are sorted.
func find(file: Memory, object: uint64) -> int64 needs { } {
  let each = int64(size<Key>())                                  // 17
  var low = int64(0)
  var high = file.count / each
  while low < high {
    let middle = (low + high) / 2
    if file.read<Key>(at: middle * each, order: .little).object < object { low = middle + 1 } else { high = middle }
  }
  return low
}
```

- **`memory.read<T>(at:, order:)`** reads everything that `decode` reads, straight from the memory. `decode(file.bytes(…))` makes a list for each entry, and took 7 times as long (15.6 against 2.2 ns, measured).
- **`size<T>()`** in `std.binary`: how many bytes `encode` makes of a `T`. It is a fact about the format, not about the value.

## 4 Alignment

| | With what is designed | With `@align(n)` | Better |
| --- | --- | --- | --- |
| **A list with 20 million items** | | Items get larger, never smaller | designed |
| **Memory shared with a driver**, where the second half begins at 64 | The header decides. Without one: `@repr(c)` and a field `gap: uint8[48]` | `@align(64) tail: uint32` | a tie. The gap is wrong if somebody adds a field in front and doesn't count again |
| **Vector units** | Long lists of numbers begin at 64, unseen. A bad address costs up to 1.6 times (measured) | One has to know it, and says it at each list | designed |
| **Two threads, two numbers** | Each `Atomic` has a cache line of its own, unseen. Together they are 8.5 times as slow (measured) | One has to know it | designed |
| **C with an aligned struct** | The header decides | A second statement | designed |

In the headers of Linux, 45 structs change with their `aligned`, and only 6 of them get another size (counted). The one that comes nearest to a program of ours is the mailbox of a disk driver:

```mosaic
@repr(c)
struct Mailbox {
  version: uint16
  flags: uint16
  ring_at: uint32
  ring_size: uint32
  head: uint32                 // the kernel writes it
  gap: uint8[48]
  tail: uint32                 // the program writes it, on a cache line of its own
}
```

28 of 340 Rust packages align something, mostly for vector types and tables, cache lines, layouts of C, allocators of their own, and spare bits in pointers. The first two are done by the compiler here, the third by the header, and the last two don't exist in Mosaic. **So there is no `@align`.** If a program with two such structs is found, it can come as `@align(64)` in front of a field, and breaks nothing.

## 5 The order of fields

**No word beyond `@repr(c)`.** It is the word: the order of the declaration, with the gaps of C.

Who else could want it? Nobody can see the order, so only speed is left: in a big struct, the fields that are read together should lie together. There the plan "sort fields by size" does harm. A struct with 25 fields, of which a loop reads a number and a `bool` (measured, half a million of them, read here and there):

| As declared | Sorted by size | Small fields moved into gaps |
| --- | --- | --- |
| 184 bytes, 1 | 176 bytes, **1.2** | 176 bytes, 0.9 |

Sorting puts all `bool`s at the end, far from the number in front. So the compiler does the third: **fields stay in the order of the declaration, and only one that fits into a gap is moved there.** `{ bool, float, bool, float, bool }` still takes 24 bytes and not 40. Whoever cares writes what is used together side by side, and that is all that a word could have said.

The one thing lost: a struct with a `string` can't have a fixed order, because `@repr(c)` doesn't take it. No program was found that would notice.

## 6 Promises

A promise is worth an `@` if three things hold: it is true or false for the code alone, the compiler can decide it, and it stays true with the next version of the compiler.

| Promise | Where it belongs | Why |
| --- | --- | --- |
| Takes no memory, waits for nothing | **`@no_alloc`** | All three hold, and one mistake can be heard. 57% of the functions in 8 example programs would keep it (counted roughly) |
| **Changes a list in its place** | For a function: `mutating xs`, and `@no_alloc` if it must be certain, because a copy takes memory. For a component: **`budget self.copies <= 0`**, new | Whether somebody else has the list is only known when it runs. `let before = rows` for undo is one owner more, and right. So it is measured |
| Has no checks left in a loop | **none** | It fails the third test: the rule may get better or worse with each version, and a program that no longer compiles after an update is worse than a check. `mosaic bench` names the checks that are left, new. That an index is *right* is what `mosaic prove` says |
| Runs on the graphics card, or with vector units | **`kernel`**, today: `impl simd`, `verify`, `keep if self.speedup >= 1.05x` | It is a second body and not a wish. This is the honest form of a hint: it is measured, and goes if it doesn't pay |
| Is small | **`budget`**, or the build | Size is a fact of the whole program. `--explain-size` says what takes it. A limit that stops a build belongs to the work on small scripts, not here |
| Is quick | `budget self.update_time <= 2ms`, today | It depends on the device |
| Has no effects | no `needs`, today. `pure` for foreign functions | It is meaning |
| Never stops the program | `mosaic prove`, today | It is meaning |
| Its result must be used | nothing to write: `statement.unused` and `statement.lost_error`, today | It holds for all functions |
| Takes the same time for every key | none. A library in C | The C compiler can break it, and nobody could check that |

```mosaic
component Sheet {
  spec {
    budget self.update_time <= 2ms on .mid_android
    budget self.copies <= 0                          // new: items copied because the list had a second owner
  }
}
```

**`@no_alloc` in full**, beyond [low-level.md](low-level.md#no_alloc):

1. What only runs when the program stops doesn't count. So `xs[i]`, `+` and `panic("…$x")` are allowed.
2. Calls are followed into every function of the same package and of the library. In another package, the function must have `@no_alloc` itself, or its next version could break this one.
3. A function in a parameter needs the promise in front of it: `func each(xs: List<float32>, @no_alloc change: (float32) -> float32)`. The lambda at the call is then checked. In a trait it stands in front of the function, and every implementation has to keep it.
4. An `async func` can't have it.
5. In front of a C function, it is a promise by whoever writes the block. A test with the counting allocator can catch a wrong one, the compiler can't.

**The next one, if any: `@deprecated(new_name, "why")`.** 67 of 340 Rust packages have it. Only two marks that aren't about speed or layout are more frequent, and Mosaic doesn't need them: `must_use` is a rule for all here, and `non_exhaustive` is meaning. It fits all rules: the program computes the same, the new name is checked, and `mosaic fix` could change the calls of a whole package. It says something to the callers and not to the compiler, so it wasn't in the question. It should come when packages have second versions.

## 7 Hints

A hint can't be wrong, only useless. Nobody notices that, so it stays forever. Agents would write `@inline` because others do: of the marks that were counted it is by far the most frequent, 38,113 times in 223 of 340 Rust packages. So four functions were tried, a ray tracer, a loop over numbers, a parser and a counter of words, as the compiler of today writes them in C:

| Compared with no hint (measured) | Rays | Numbers | Parser | Words |
| --- | --- | --- | --- | --- |
| `inline` on the one function that was left | 0.97 | 0.96 | 0.98 | 0.97 |
| "This branch is likely", a good guess | 1.15 | 0.91 | 1.03 | 1.00 |
| The opposite guess | 0.95 | 0.94 | 0.99 | 0.98 |
| Unrolling the loop | **0.57** | 0.83 | 0.98 | 0.98 |
| Nothing written, `optimize = .speed` | **0.57** | 0.96 | 0.99 | 1.02 |
| Nothing written, compiled again with what a run has counted | 1.15 | 0.88 | 0.98 | 0.88 |

Up to about 0.15 is noise here: the wrong guess is as good as the right one.

- **`inline`** has nothing to do. Five of the six small functions were gone before C saw them, because Mosaic puts them in place itself.
- **`likely`** does nothing that can be measured. What stops the program is marked as unlikely by the compiler.
- **Unrolling** helps in one of four, perhaps in two. For the clear one, `optimize = .speed` does it alone.
- **On a page**, the engine decides at run time and reads no hints.

**So there is none.** If one ever comes, it is the only one with an effect: "compile this function as with `optimize = .speed`", in a program that is small otherwise. It needs a program first that is too large with it and too slow without.

## 8 Grammar

```grammar
Annotation  = "@" <touching> name
                (<touching> "(" AnnotationPart ("," AnnotationPart)* ")")?
AnnotationPart = Path | string

Item        = Import | Test | Explore | App | Annotation* "export"? Exported
Member      = Annotation* (Property | Event | State | …)        # as today, all of them
TypeMember  = Annotation* Private? (Const | TypeComputed | Func)
Field       = Annotation* Private? name TypeNote Default?
Param       = Annotation* name TypeNote Default?
Stmt        = Annotation* (If | Match | Provide | SimpleStmt)

Enum        = "enum" <same-line> name Generics? TypeNote? "{"
                (";" | Case ","? | TypeMember)* "}"
Case        = Annotation* "case" <same-line> name
                (<same-line> "(" (Payload ("," Payload)* ","?)? ")")? ("=" "-"? number)?
ExternEnum  = "enum" <same-line> name ("=" string)? "{" (";" | ExternCase ","?)* "}"
ExternCase  = "case" <same-line> name ("=" string)?
```

Functions of traits, services and `extern` blocks begin with `Annotation*` as well. `@` is a new token. (`mutating` in front of a parameter comes from low-level.md, and stands behind the annotations.)

- **The grammar takes an annotation in front of everything that is declared, and of statements and views.** Where each name belongs is a rule of the checker. So `@repr(c)` in front of a field gets a sentence that helps, and a new name doesn't change the grammar.
- It stands in front of everything that belongs to the declaration, also `export` and `private`, and behind the `///` text.
- Several may stand on one line or on lines of their own. The arguments are names or a text, never values that are computed.
- **`mosaic fmt`** puts each on a line of its own above the declaration, without empty lines, and moves a `///` that stands behind them to the front. In front of a parameter it stays on the line: `@no_alloc fill: (mutating List<float32>) -> void`.
- **`mosaic docs` and `outline`** show `@repr(c)` and `@no_alloc` as a part of the signature. In the editor, the pointer shows what the name promises, and for a struct also size and gaps: "8 bytes, 5 with `@repr(packed)`".
- The type after an enum is one of the whole numbers. Any other type there is the error of today, `syntax.conformance`.

This grammar was run on all 639 files of the library and the examples and on the programs of the specification, and accepts them. It accepts the programs of this document, and refuses `@ repr(c)`, `@repr (c)` and `export @repr(c)`.

## 9 Rules

1. **Only the language defines them.** A program can't, because it couldn't say what is checked.
2. **Unknown is an error, never skipped.** So an older compiler doesn't drop a promise that a newer program relies on.
3. **It is an error if it can't be kept, on every target.** `@repr` and `@no_alloc` have an effect in native programs. On a page they are checked all the same, so a program doesn't fail when it is first built for a phone.
4. **One for each question.** `@repr(c)` and `@repr(packed)` together are an error, `annotation.argument`. So is the same one twice, `syntax.duplicate`.
5. **`@repr(c)` and `@no_alloc` on something exported belong to what a package promises**, and `mosaic diff` says when one goes. `@repr(packed)` doesn't: nobody can see it.
6. **Nothing turns them on from outside**, not `mosaic.toml` and not a command.
7. **A new name has to pass three questions.** Does the program compute the same without it? Can the compiler decide it? Is there a program that is better with it, measured or counted?

## 10 Messages

### What Mosaic knows

| Code | Words, and help |
| --- | --- |
| `syntax.attribute` | For an unknown name: "there is no `@fast`; there are `@repr`, `@no_alloc` and `@allow`" |
| `annotation.place` | "`@repr` says how a struct lies in memory, and this is a function". For a field: "it belongs in front of the struct". For an enum: "write `enum Kind: uint8`", certain fix if it has numbers |
| `annotation.argument` | "`@repr` takes `c` or `packed`". For both: "a struct lies as in C or without gaps. If others wrote it without gaps, it is a format: `read<Key>(at: 0, order: .little)`" |
| `repr.type` | "`Hit` can't be packed: `word` is a `string`". Help: "keep the texts in a list, and their place here". For `@repr(c)` as in low-level.md, and: "`Kind` has no numbers, so nobody knows its bytes" |
| `repr.needless` (warning) | "`Point3` has no gaps, 12 bytes with and without" |
| `enum.number` | "`data` has no number, and the other cases have one". "`bye` and `data` are both 2". "a case that holds something can't have a number". For `case bye` behind `= 1`, likely fix: `= 2` |
| `number.range` | As today: "`300` doesn't fit in `uint8`" |
| `match.constant` (warning), in place of `name.unused` | "`WIRE_HELLO` is a new name here, not the constant, so it fits everything". Help: "`case x if x == WIRE_HELLO`, or an `enum` in the `extern` block" |
| `extern.type` | For an enum without numbers: "C doesn't know the cases of `Kind`". Help: "give them numbers, or declare the enum of the header in the block" |

### What people know from elsewhere

`mosaic fix` may remove what has no meaning here. What did mean something is never removed silently.

| Written | Words, and fix |
| --- | --- |
| `#[repr(C)]`, `@repr(C)` | "written `@repr(c)`". Certain |
| `#[repr(packed)]`, `@packed`, `packed struct`, `__attribute__((packed))` | "written `@repr(packed)`". Certain. For `#[repr(C, packed)]` no fix, and the help of `annotation.argument` |
| `#[repr(u16)]`, `@repr(uint16)` on an enum | "written `enum Message: uint16`". Certain |
| `#[repr(align(64))]`, `alignas(64)`, `@align(64)` | "the compiler places values itself". Help: "for memory of others, a field `gap: uint8[48]`" |
| `#[repr(transparent)]`, `@frozen` | "nobody can see how a value lies in memory". Certain: remove |
| `@inline`, `#[inline]`, `inline func`, `@cold`, `@inlinable`, `#pragma unroll` | "the compiler decides this". Help: "`optimize = .speed` in the app". Certain: remove |
| `[[nodiscard]]`, `#[must_use]`, `@discardableResult` | "a lost error is always reported; `let _ = …` drops it". Certain: remove |
| `#[derive(…)]`, `@dataclass`, `@Serializable` | "every struct can be compared, copied, shown and written as JSON". Certain: remove |
| `@override`, `@Override`, `@objc`, `@MainActor`, `@escaping`, `@Sendable` | "nothing to write for this". Certain: remove |
| `@State var x`, `@Published`, `@Binding` | As today: "`@State var` is written `state`", and for `@Binding` it is `property` with `event change`. New: also with `private` in between, where the *certain* fix of today writes `state private var` (tried) |
| `@Environment(…) var x` | "a value from outside is read with `consume`". Today the fix leaves `var x` behind |
| `@Composable fun Greeting(…)`, `@Preview`, `@ViewBuilder` | "a view is declared with `component Greeting { … }`". One message, and not three as today, of which the last wants to rename it to `greeting` |
| `@media (max-width: 600px) { … }` | "sizes are asked for in the view: `Row(pad: space.md, when self.width < 600px { set pad = space.sm })`", as **one** message for the whole block. Today there are four or five (tried). The same for `@keyframes`, `@font-face`, `@import`, each with its own help |
| `#[test]`, `@Test` | "a test is written `test "…" { … }`" |
| `#[cfg(…)]`, `#if` | "ask `system.platform()`; the other code is left out of the build" |
| `#[allow(…)]`, `@SuppressWarnings` | "written `@allow(name.unused, "why")`". No fix, because the reason has to be written by somebody |
| `@deprecated("…")`, `#[deprecated]` | "there is no mark for this yet; say it in the `///` text". Likely: move the text there |
| Anything else | "there is no `@Injectable`". No fix |

**What the plain error of today becomes.** `syntax.attribute` stays, with the second table. Its repair is "maybe: remove it" for nearly everything today, also for `@media` and `@Composable`, where it leaves rubble behind. `[[nodiscard]]` and `__attribute__((packed))` aren't known at all, and the messages are about statements (tried).

## 11 Order of building

*Small* and *medium* as in [cores.md 19](cores.md#19-order-of-building).

| | Step | What it touches | Size |
| --- | --- | --- | --- |
| 1 | **A constant in a pattern**: `match.constant`, and no repair to `_`. Doesn't wait for anything | `mosaic_check` | small |
| 2 | The table of names from elsewhere, one message for each | `mosaic_syntax` | small |
| 3 | **Numbers for cases**, `number`, `from`. `Weekday`, `DateStyle` and `TextLength` of the library use them | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_prove`, `mosaic_tools`, `editors/`, chapters 3 and 4 | medium |
| 4 | Enums in `extern c`, and `mosaic bind` | `mosaic_check`, `mosaic_c`, `mosaic_bind`, chapter 18 | medium |
| 5 | Fields move only into gaps, in place of "sorted by size". Step 4 of low-level.md | `mosaic_c` | small |
| 6 | `@` in the parser, `fmt`, `docs`, `outline`, `diff`, the editor. With `@allow`, which comes first | `mosaic_syntax`, `mosaic_tools`, `mosaic_lsp`, `editors/` | small |
| 7 | `@repr(packed)`, `memory.read`, `size`, enums in `std.binary` and `@repr(c)`. With steps 13 and 15 of low-level.md | `mosaic_check`, `mosaic_c`, `std` | small |
| 8 | `budget self.copies`, and the checks that are left in `mosaic bench`. After steps 2 and 3 of low-level.md | `mosaic_c`, `mosaic_cli` | medium |

**How to know that it is right.** A build that drops every `@repr(packed)` gives the same results in all tests and random programs. The random programs lend packed fields with `&`, and run with the checker for crooked addresses. For numbers: every enum goes to its number and back, in the interpreter, C and JavaScript.

## 12 What changes in other documents

| Where | Now | Then |
| --- | --- | --- |
| [low-level.md](low-level.md) 1, "What `@` is for" | "there are two", for how something is stored or compiled | Three with `@repr(packed)`, and `@allow` for how it is checked |
| low-level.md 3, step 4 in 10, and the row of native.md in 11 | "sort fields by size" | [Section 5](#5-the-order-of-fields) here. Sorting was wrong for big structs |
| low-level.md 5, `Memory` | `get`, `set`, `bytes`, `write`, `atomic` | And `read<T>(at:, order:)` |
| low-level.md 3, formats | `encode`, `decode`, `Reader`, `ByteOrder` | And `size<T>()`. Enums with numbers are allowed |
| low-level.md 8 | `@repr(packed)`, "safe here, because nobody can point into a struct" | It isn't left out. The reason was wrong too: `&hit.place` does point into one, so it is copied in and out |
| low-level.md 8 | Numbers for cases are left out, because "a `match` also says what an unknown number means" | `Kind.from` says it with `none`, and a `match` over cases finds the forgotten one |
| low-level.md 13, decision 2 | "no program was found that needs them" | That holds for programs in Mosaic. Elsewhere, Cranelift, aho-corasick and wasmparser pack to save memory |
| [operators.md](operators.md) 10 | `Flags<E>` and numbers for cases, in one row | Only `Flags<E>` |
| [language.md](language.md) 3, "Enums"; chapters 2, 3, 4, 16, 18 of the specification | | As here |

## 13 Not known

- Nothing was measured on arm64 or on a phone, where crooked addresses may cost more.
- Whether agents write `@repr(packed)` everywhere because it sounds fast. `repr.needless` finds only a part of it.
- How often a newer library really gives a number that the header doesn't have. That decides whether `?` in what `mosaic bind` writes is a help or a burden.
- Whether enums whose cases hold something should have numbers, for formats where a byte says what follows. It would be useful, and lengths between the two make it hard. Allowing it later breaks nothing.
- The four functions for the hints are small. A large program may gain more from a second compilation with counts.
- `enum Kind: uint8` takes the place behind the `:`. If types ever name their traits there, both have to share it: `enum Kind: uint8, Comparable`.
- `@allow` is designed at the same time. Its arguments and where it may stand are taken here as `@allow(code, "why")`, in front of declarations, statements and views.
- Which marks of other languages agents really bring along. The table of section 10 is from memory and not counted.

## 14 Decisions to look at

Each is decided as written above.

1. **Numbers for cases, in the language and without `@`.** *Recommended*: C, files and networks are full of them, and the form by hand loses cases silently. The price: few programs of today get shorter, the place behind the `:` is used, and there are two more names on such an enum.
2. **`@repr(packed)` comes, for lists and for nothing else.** *Recommended*: it is the only form that is small and quick in any order, and it can't break a program. The price: one word more, for few. Without a program that needs it, it could also wait.
3. **No `@align` and no hints.** *Recommended*: what they do is done unseen, or couldn't be measured. The price: whoever shares memory with a driver counts a gap by hand.
4. **Fields stay in the order of the declaration, except into gaps.** *Recommended*: smaller than today, and in the one big struct that was measured, sorting was 1.2 times slower. The price: some structs may take a few bytes more than with sorting. That wasn't counted.