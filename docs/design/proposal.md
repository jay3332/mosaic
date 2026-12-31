# One design: memory, layout, threads, operators, traits, annotations, waiting

**Approved on 27 December 2026, with every recommendation of [section 13](#13-decisions). Nothing is built yet**, except for what it calls "today". It is the short version; each part links to a longer one with all rules. It ends with [the decisions](#13-decisions).

## 1 The answers

| Question | Answer |
| --- | --- |
| Does the memory model change? | No. Everything stays a value. Programs get faster ways to say the same thing |
| Raw pointers? | No. Every access is checked, and a proof only takes the check away |
| `unsafe`? | Not needed: only foreign code can damage memory, and `extern` marks it already |
| Smart pointers, pools, handles? | No. A link is a position in a `List`, or a key of a `Map` |
| System calls, devices, shared memory? | `std.os`, checked `Memory`, and C right in the file |
| Threads and atomics? | Yes: `in_background`, `in_thread`, `Channel`, `Shared`, `Atomic`, all in `std.threads` |
| Control over layout? | The compiler orders fields by itself. `@repr(c)` forbids it |
| Annotations? | A small, closed list that the compiler checks. No hints |
| Operators for own types? | Yes: `func +(other: Money) -> Money`, and traits in `std.num` for generic code |
| Associated types and constants? | Yes. No GATs |
| `await` with a limit, or the first of several? | `within` and `first`, in `std.tasks` |

Nothing of this is in the prelude, and nothing stands directly in `std`.

## 2 Parts without a copy

Values stay values, so nobody can change your list behind your back. What was missing is a way to work on a part of one. Details: [low-level.md 2](low-level.md#2-lent-parts).

```mosaic
let head = bytes[0..<16]                  // a part. Not copied if it is only read

func clear(mutating row: List<float>) { for i in row.indices { row[i] = 0.0 } }
clear(&pixels[start..<end])               // changes these items in place

pixels.change_chunks(width, (mutating row, y) => clear(&row))     // each row on some core
```

`mutating` on a parameter means that the caller's place is changed, and `&` at the call shows it. This isn't a pointer: it ends with the call and can't be stored.

## 3 Layout and annotations

**What layout means.** `struct P { on: bool, x: float, off: bool }` takes 24 bytes as written, and 16 when `off` moves into the gap behind `on`. More of them fit into the processor's cache then. The compiler may do that by itself, because no program can tell. Where another program reads the same bytes, it mustn't:

```mosaic
@repr(c)                                  // exactly as C has it: order and gaps
struct Head { ready: uint32, count: uint32, gain: float32 }

@repr(packed)                             // no gaps: 5 bytes and not 8
struct Hit { place: uint32, field: uint8 }

@no_alloc                                 // an error if anything in here could ask for memory
func fill(mutating left: List<float32>, phase: float32) { … }

struct Matrix { at: float32[16] }         // a list of exactly 16. The product is 2.7 times as fast
```

**When `@`, when a word?** `@` is for what changes how something is stored or compiled, and never what a program computes. Everything else stays a word, such as `mutating`. The list is closed: programs can't define their own.

| Asked for | Answer |
| --- | --- |
| Fields in a fixed order | `@repr(c)` |
| No gaps | `@repr(packed)`, for very long lists: 20 million of the items above took 100 MB and not 160, and weren't slower. For files and networks `std.binary` is better, because it knows the order of the bytes |
| Allow the compiler to move fields | Always allowed, so there is nothing to write |
| Forbid it | `@repr(c)` |
| Numbers for the cases of an enum | Yes, **without** `@`, because they change what a program computes: `enum Kind: uint8 { case hello = 1, case bye = 2 }`. `Kind.from(7)` is `none`. Enums of C headers become real enums |
| `align(64)` | No. 6 structs in all C headers of a Linux system need it |
| Hints: `inline`, `likely`, `unroll` | No. The compiler does the useful part already, or no difference could be measured |

Without the `@` lines, a program computes the same or doesn't compile. Details: [annotations.md](annotations.md).

Each field in a list of its own ("columns") is a type, `Columns<T>` in `std.collections`, and no annotation, because it makes some programs slower. It comes later.

## 4 Silencing a warning

Approved already, new since you asked, and built (chapter 7 of the specification has the rules):

```mosaic
@allow(layout.overflow, "the banner is meant to run off the edge")
Banner(title)
```

- It names one warning and needs a reason. An unknown name is an error.
- It covers what follows, but **not** what stands in braces inside of it. So one line above a component can't hide everything in it.
- If there is no such warning any more, that is a warning, and `mosaic fix` takes the line away.
- Errors can't be silenced. `mosaic fix` never writes an `@allow`, and `mosaic diff` lists new ones.

## 5 Threads

One sentence carries it: **values cross to other threads, places don't.** What two threads really share has to be one of three types. Details: [low-level.md 4](low-level.md#4-threads-and-atomics).

```mosaic
import std.threads.{Atomic, Channel, Shared, in_background, in_thread}

let sorted = await in_background(() => rows.sorted())       // any pure work, on another core

let asked = Atomic(0)                                       // one number
asked.fetch_add(1)
let pages: Shared<Map<string, Bytes>> = Shared([:])         // one value, changed in one step
await pages.update((mutating all) => all[path] = page)
let jobs: Channel<Job> = Channel(room: 64)                  // things that are handed over
await jobs.send(job)
```

Atomics take an order, such as `order: .relaxed`. A test can run `every_order(…)`, which tries the orders in which threads can meet, instead of hoping that a bad one turns up.

## 6 The system, C, and why there is no `unsafe`

```mosaic
extern c {
  func ticks() -> int64 needs { }
  #"""
  #include <x86intrin.h>
  int64_t ticks(void) { return (int64_t)__rdtsc(); }
  """#
}
```

- **`std.os`**: open, read, write, sockets, child programs, memory that a file or device maps into yours. All of it is checked. `app Serve { run = main }` is a program without a window.
- **`Memory`** is the one thing like a pointer. It knows its size, each access is checked, and it can't outlive what it points at.
- **What only C can do** is written in C, in the same file.

`unsafe` helps where a language has operations that nobody can check. Here all of them are in foreign code. A dependency with foreign code must be allowed once, with `foreign = true` in `mosaic.toml`. (So far a warning asks for it, `package.foreign`.) In your own package it is shown by `mosaic check` and `mosaic diff`, and not stopped: whoever could open such a gate could also write the C.

**Would proofs be enough for raw pointers?** No. For 48 small functions, the solver could show 1% of the accesses to be right with plain addresses, 46% when the size is known, and 92% when the function also says what it expects. Good enough to make checks go away, not to do without them. Details: [guarded-memory.md](guarded-memory.md).

## 7 Links instead of pointers

```mosaic
struct Site {
  pages: Map<int, Page> = [:]
  made: int = 0                           // counts up, and undo leaves it alone

  mutating func add(page: Page) -> int { made += 1; pages[made] = page; return made }
}
```

Things that are only added: a position in a `List`. Things that come and go: a key of a `Map`, and a number that only counts up. A link that leads nowhere is `none`, never something else. Undo, `==` and saving keep working, which they don't with shared cells such as `Rc<RefCell>`. Those were also 3 to 6 times as slow as raw pointers in a list test, and positions 1.3 times.

## 8 Operators

```mosaic
struct Vec {
  x: float
  y: float

  func +(other: Vec) -> Vec = Vec(x + other.x, y + other.y)
  func *(by: float) -> Vec = Vec(x * by, y * by)
  func *(other: Vec) -> float = x * other.x + y * other.y
}
```

- For `+ - * / %`, `-` and `!` in front, and `& | ^`. `+=` follows from `+`, and `2 * v` means `v * 2`.
- `==` always compares the parts. `<` comes from `Comparable`, as today.
- No effects, and only in the package that declares the type. `+` gives one of its two types; `-`, `*` and `/` can give a third.

**With traits, for generic code.** `std.num` has `Add`, `Subtract`, `Multiply<By = Self>`, `Divide<By = Self>` and `Summable`:

```mosaic
import std.num.{Add}

extend Vec: Add { }                       // it has `+` already, so nothing to write

func total<T: Add>(items: List<T>, start: T) -> T = items.fold(start, (sum, x) => sum + x)
```

You asked for operators as traits, as in Rust. **That works too**, and this is the honest comparison for the same three types (money, vector, matrix):

| | Signs, with traits where needed | Traits only |
| --- | --- | --- |
| Lines | 38 | 62 |
| To know | nothing for simple types | an import and a trait for each sign, `type Output` |
| One way, as `<` has | no: in the type, or in an `extend` | **yes** |
| A type says openly what it can do | only where somebody asks | **always** |
| `2 * v` | a rule | the same rule: `float` belongs to the library, so nobody can extend it |

Details: [operators.md](operators.md) and [traits.md 6](traits.md#6-operators).

**Bits.** `& | ^ ! << >>` exist today. New: `|=` and the others, `count_ones()`, `leading_zeros()`, `rotate_left(n)`, `uint8.wrapping(x)`. And `1 | 2 & 2` becomes 3, as in C, Rust and Python. Today it is silently 2.

## 9 Traits

```mosaic
trait Stored {
  type Key: Hashable                      // each type says which one
  const table: string
  const limit: int = 1000                 // with a default
  func key() -> Key
}

extend Track: Stored {
  type Key = int64
  const table = "tracks"
  func key() -> int64 = id
}

struct Store<T: Stored> { rows: Map<T.Key, T> = [:] }
```

- **The rule for `type` or `< >`:** what the type decides goes into the trait. A type parameter is only for the operand of a sign.
- **Defaults:** `trait Multiply<By = Self>` and `type Output = Self`, for traits only. A function in the trait can't rely on such a default, because a type may choose another. Rust leaves defaults for these types out of its stable form.
- **One trait above another**, `trait Ranked: Named`, comes with it.
- **No GATs.** In Rust they are mostly for lifetimes, and there are none here. Later is possible and breaks nothing.

Details: [traits.md](traits.md).

## 10 Waiting

```mosaic
import std.tasks.{first, within}

let page = await within(5s, () => load(id)) else { said = "It took too long"; return }
let fastest = await first(() => load(mirror_a), () => load(mirror_b))      // ends the slower one
```

`() =>` stands there because the function has to start the work itself to be able to end it. A third one, `until(() => ready)`, waits for a condition. There is no `task.cancel()`: a state says what should run, and `watch` ends the old work when it changes, as today. Retry, debounce and streams work with what is there and become recipes. Details: [async.md](async.md).

## 11 What you were told differently before

| Before | Now | Why |
| --- | --- | --- |
| A type `Pool<T>` with handles | `Map` and a number | After an undo, a pool gives the same handle to two things. Price: 7 ns for a lookup and not 1 |
| `unsafe` on single operations, behind `std.raw` | Neither exists | Nothing would be left for it to mark |
| Associated types make the puzzles example shorter | Its types get simpler, but it is **14 lines longer** | It was rewritten and counted. Of ten traits in the repository, one needs them |
| The compiler sorts fields by size | It only moves small ones into gaps | Sorting made a big struct 1.2 times as slow |
| `@align`, `@repr(uint16)` | No `@align`. Enums get numbers without `@` | See section 3 |
| `within(5s, load(id))`, `task.cancel()` | `() =>` in front, no `cancel` | A started task can't be handed on. In five programs that stop old work by hand, `cancel` would have helped none |
| A trial with three writers would show which style agents handle best | It shows nothing about that | Only one of three delivered |

## 12 How sure is this?

**Measured, in C or Rust on a busy machine:** the speeds above. **Tried:** operators and traits, turned into today's language by a script. **Shown by nobody:** how agents do with these rules in Mosaic; how fast lent parts are in large programs; `until` in native code. The parts about traits, annotations and waiting had no second reader who tried to break them.

**The strongest argument against all of it:** hardly any program has asked. Most of the lost speed comes from flaws in what exists, not from missing features. So the order is:

| | What | Size |
| --- | --- | --- |
| 1 | **Repairs, no new syntax.** A wrong result: a mutating function whose lambda reads the same value sees half of the change in native code. `mosaic fix --all` hides mistakes with `max(i, 0)`. The prover refutes right claims about maps. A constant's name in a `match` arm matches everything: `mosaic check` warns, but `mosaic fix` makes the mistake permanent. Lists are copied without need (326 ms and not 0.14, for 64,000 items). Checks once before a loop (10 times as slow as C today, 1.03 after) | small to medium |
| 2 | `@allow`, the order of `& ^ \|`, bits, operators, traits | medium |
| 3 | Parts without a copy, `mutating` parameters | medium to large |
| 4 | Threads for real | large |
| 5 | `std.os`, C in the file, `Memory`, the other annotations, numbers for enums | large |

`std.tasks` is small and fits anywhere after 1.

## 13 Decisions

| | Question | I recommend | The price | If you say the opposite |
| --- | --- | --- | --- | --- |
| 1 | No raw pointers and no `unsafe`? | Yes | Whoever needs an address writes some lines of C | Pointers behind `std.raw` can still come later. Taking them away can't |
| 2 | Operators: signs with traits where needed, or traits only? | Signs with traits | Two places where a `+` can stand | Traits only is sound, and about 60% more lines. It has to be decided before it is built |
| 3 | `@repr(packed)` from the start? | Yes. You asked for it, and it is small | No program in the repository needs it yet, and agents may put it everywhere | It waits for the first program that does. Nothing breaks |
| 4 | Must dependencies with foreign code be allowed? | Yes, one line each | One more step for whoever adds such a package | Any package can bring C unnoticed |
| 5 | Are command-line tools and servers a goal? | Yes for tools and sockets. An HTTP server stays a package | `std.os` is a large piece of work | Step 5 shrinks to C in the file |
| 6 | Start with the repairs? | Yes | New features wait a little | |

**What I would simply do**, unless you object: no `Pool`; `& ^ |` in the order of C; the library's `plus`, `minus` and `adding` go, with an automatic fix; `first`, `within` and `until`; no `task.cancel()`; associated types, constants and defaults, no GATs.
