# Between values and raw pointers

> Part of [one proposal](proposal.md) of December 2026, designed, not built. It explains why there is no `unsafe`, no raw pointer and no pool.

Many languages have something between plain values and raw pointers: counted pointers, weak ones, pointers with bounds, and a word such as `unsafe` for the rest. This document says which of it Mosaic has, what is proved about it, what has to be believed, and what a coding agent should be told. **Values, positions, maps and handles of C exist. `Memory`, `Shared` and C in the file are designed in [low-level.md](low-level.md) and not built.** This document adds no type, no word and no name to the prelude.

```mosaic
struct Page { title: string, links: List<int> = [] }

struct Site {
  pages: Map<int, Page> = [:]
  made: int = 0                                      // counts up, and undo leaves it alone

  mutating func add(page: Page) -> int {
    made += 1
    pages[made] = page
    return made
  }
}

func titles(site: Site, of: Page) -> List<string> = of.links.compact_map(id => site.pages[id]?.title)
```

Three sentences carry everything here:

1. **What points is a number. Who wants to change something needs the thing that holds it.** A link says which page is meant, and only who has the site can change the page.
2. **Every access is checked, and a proof only takes the check away.** So a proof that fails costs a little time, and never a build or a wrong result.
3. **Only foreign code can damage memory, and `extern` marks it.** So there is no `unsafe`.

[1 Which form for what](#1-which-form-for-what) · [2 Things that point at each other](#2-things-that-point-at-each-other) · [3 Memory that isn't yours](#3-memory-that-isnt-yours) · [4 What is proved](#4-what-is-proved) · [5 What is believed](#5-what-is-believed) · [6 Repairs](#6-repairs) · [7 What agents are told](#7-what-agents-are-told) · [8 Messages](#8-messages) · [9 Left out](#9-left-out) · [10 Order of building](#10-order-of-building) · [11 What changes in other documents](#11-what-changes-in-other-documents) · [12 Not known](#12-not-known) · [13 Decisions to look at](#13-decisions-to-look-at)

**Numbers.** "Measured" means: on a busy machine with 4 cores, so only the ratios count. "Tried" means: with the compiler of December 2026, or with a program written by hand where it says so.

## 1 Which form for what

Three questions tell a good form from a bad one. Who can change what it leads to? What does it find when the thing is gone? Can it be compared, saved, undone and sent to a thread?

| Form | Who can change it | When the thing is gone | A value? | For whom |
| --- | --- | --- | --- | --- |
| **A position** in a `List`, an `int` | who has the list | an outside position stops the program. If items were removed, an old position finds another item | yes | every program, for things that are only added |
| **A key** of a `Map` | who has the map | finds `none` | yes | every program, for things that come and go |
| **A handle**: `type Port = "…"` in `extern`, `Handle` in `std.os` | the library it belongs to | stops at the line that uses it | no, and it isn't saved | those who write a package around a library or a device |
| **`Memory`** in `std.os` | everybody who has it, and others outside | it stays as long as somebody has it. If a mapped file becomes shorter, the rest reads as zeros | no | the same few |
| **`Shared`, `Atomic`, `Channel`** in `std.threads` | every thread that has it, in one step | never gone | no | tools and servers with threads |
| A counted or weak pointer (`Rc<RefCell>`, `Arc<Mutex>`, `Weak`) | everybody who holds one | nobody knows, or a stop | no | **nobody** |
| A raw pointer | everybody who holds one | something else | no | **nobody**. C has them |

The first two rows are the middle ground for nearly all programs. The next two are the one for foreign things. They are good because each takes something away from a pointer: a number can't change anything, a handle can't be looked into, and `Memory` has bounds, an end and a check.

**Why no counted pointers.** They prevent broken memory, but not the other half of the trouble:

```mosaic
let note = Cell(Note("old"))        // not in Mosaic
before.push(note)                   // undo keeps the cell, not the old note
note.title = "new"                  // `before` changed as well
```

With such cells, undo, saving, hot reload and `==` need special code for each type, and a proof has to assume that every write may change every cell. They are also the slow way. Moving an item to the end of a doubly linked list of 500 took this long, against raw pointers (measured, in Rust):

| Raw pointers | Positions with a check | `Rc<RefCell>` with `Weak` | `Arc<Mutex>` with `Weak` |
| --- | --- | --- | --- |
| 1 | 1.3 | 3 to 6 | 67 to 74 |

`Shared` is such a cell, and is there for one reason: threads need a place in common. It can't become the ordinary way to link things, because reading it needs `await` and is an effect, and one that holds itself is the error `thread.circle`.

## 2 Things that point at each other

| Your things | What a link is |
| --- | --- |
| Are only added, or go away all together: a parser, a mesh, a level of a game | the position in a `List` |
| Come and go: pages, nodes of a graph, shapes of a drawing | the key in a `Map<int, T>`, and a number that counts up |
| Have a name outside of the program: rows of a server, files | the key in a `Map<string, T>`, with the name that they have, or with `random.id()` |

The rules for the second row, as in `Site` above:

- **The number only goes up.** Undo puts back `site.pages` and not `site.made`, and then no two things ever get the same number (tried). Whoever puts back the whole `site` gets old numbers again, and an old link can find a new page. In a component, two states make this easy. Where it can't be kept apart, `random.id()` is right.
- **There is no page 0 for "nothing".** That is `none`, in an `int?`.
- `pages[id]?.title = "Today"` changes the page in its place, and does nothing if it is gone. Where that is a mistake, write `let page = pages[id] else { … }` first.
- Who removes a thing decides what happens to the states that hold its key.
- Two kinds of things that are easy to mix up can have two kinds of keys: `struct PageId { number: int }` works as a key today. Such a map can't be saved as JSON yet, and one with `int` can.

**What it costs.** One lookup among 1,000 things (measured):

| Position | `Map` with `int` | `list.find(x => x.id == id)` |
| --- | --- | --- |
| 0.5 ns | 7 ns | 780 ns |

`find` is what many programs write. For 100 things that doesn't matter, and in a loop over 10,000 it does.

**Three things make a `Map` good enough for all of this**, and every program gains from them:

1. `pages[id]?.title = x` finds the entry once and changes it there. Today it copies the item and looks twice: 14 ns and not 7 (measured).
2. `map.first` is the entry that was added first, a `(K, V)?`. It is new, as on a `List`.
3. A change right before a loop is left doesn't copy what the loop goes through.

They show in a cache that forgets what wasn't used for the longest time:

```mosaic
/// The things that were used last, at most `room` of them.
struct Recent {
  room: int
  items: Map<int, string> = [:]                      // the oldest first

  mutating func get(key: int) -> string? {
    let value = items.remove(key)?
    items[key] = value
    return value
  }

  mutating func put(key: int, value: string) {
    items.remove(key)
    items[key] = value
    if items.count > room, let oldest = items.first { items.remove(oldest.0) }      // `first` is new
  }
}
```

| 1,000 entries, 4 of 5 are found (measured) | Against C with raw pointers |
| --- | --- |
| This one, with the oldest key taken out by hand today | 12 |
| The same, but removing inside of `for (key, _) in items { … }` | 99, because the loop still holds the map |
| A list with two positions in each entry, and a `Map` | 5 |

With 100,000 entries the first one takes 1.6 times as long as C, because memory is then the slow part.

**No pool with generations.** A `Pool<T>` that gives out an `Id<T>` was written and tried, and is left out:

- Every copy of a pool gives out the same ids again. After an undo, an old id finds a new page, although the type promises that this can't be. With a `Map`, the number lies beside it and can be left alone.
- Add a page and remove it, and the pool isn't equal to what it was. So "is there anything to save?" stays yes for good.
- An id that can be saved can be made by hand, so the promise that it can't is lost.
- It is faster, 0.8 ns against 7. No program was found that needs this. If one comes, a pool can be added without breaking anything.

## 3 Memory that isn't yours

A device, a mapped file and memory that two programs have in common are read with `Memory`, as [low-level.md](low-level.md#memory) describes it. It is the one pointer that Mosaic has, with four things taken away:

| A pointer in C | `Memory` |
| --- | --- |
| comes from anywhere | comes only from `os.map` and `os.memory`, which know its size |
| can be moved past the end | a position is checked at each access |
| can be read as anything | as numbers, `bool` and structs with `@repr(c)`, and a value that the type doesn't have stops the program |
| can live longer than what it points at | ends with its last owner |

It mustn't become a general array, because everybody who has it sees the changes of all others. That is why reading it is an effect, and why views, `computed` and kernels can't.

What isn't there: an address as a number, a `Memory` from C, and an access without a check. Whoever has an address from a C library reads it in C, a few lines in the same file.

## 4 What is proved

| | Who says so | If it doesn't hold, or nobody knows |
| --- | --- | --- |
| **Checked** | the running program: an index, `Memory`, an overflow, a handle that is closed | it stops at this line. The simple rule for all accesses |
| **Proved**, for an access | the compiler, by a fixed rule | the check stays, and nothing else happens |
| **Proved**, for what a program says about itself: `spec`, refinement types | `mosaic prove` and `mosaic check` | an error. *Unknown* is one, too |
| **Compared**: a fast version with the simple one beside it | `mosaic prove` for kernels, `mosaic test` for everything else | an error, or a failed test |
| **Believed** | nobody: C, the system, devices | see [section 5](#5-what-is-believed) |

**The difference between the two proofs is the point.** Whoever writes a `spec` wants to know. Whoever writes `xs[i]` wants a program that works, so a missing proof isn't his problem.

### Is the prover enough for raw pointers?

No. 48 small functions from low-level code were written down as questions for the solver of this project: copying, searching, a ring, a hash table, linked lists, a free list (tried).

| What the code says about the memory | Questions that were answered |
| --- | --- |
| Nothing. It is an address, as in C | 13 of 1,152 |
| It is a place with a count, as a list or `Memory` | 96 of 207 (46%) |
| The same, and what the function needs from its caller, such as "both have the same count": 33 lines for 48 functions | 190 of 207 (92%) |
| The same, and a rule about the numbers in the memory, such as "each link is smaller than the count" | 215 of 219 (98%) |

The first row isn't a weak solver. What lies at an address is written nowhere, so there is nothing to prove it from. Somebody would have to write that down and be believed, and that is `unsafe` under another name.

The second row says why a missing proof mustn't be an error: more than half of these questions stay open, although the functions are right. The third can be written today, as an `if` at the start of the function: `if out.count != a.count { panic("two pictures of different sizes") }`. It is checked once, and the loop below needs no checks. The rules of the last row can't be written in Mosaic, and linked structures need them: union-find has 6 of 6 with such a rule and 0 of 5 without. There, a check costs less than such a rule.

Languages that do prove raw pointers need 3 to 13 lines of proof for each line of code ([Verus](https://par.nsf.gov/servlets/purl/10630619)). And some things no proof can know: a mapped file that another program shortens, a device, what a C library keeps.

### How a check goes away

This is how step 3 of [low-level.md](low-level.md#10-order-of-building), "checks once, before a loop", finds what it may leave out. At the start of a loop, the compiler takes these statements about the whole numbers in sight, and crosses out what doesn't hold at first or isn't kept by a round, until nothing more falls:

1. each number that changes, against its start and against the count of rounds
2. the condition of the loop in its wide form: `i <= n` for `i < n`
3. `u <= v` and `u < v` for each pair of which the loop changes one
4. each sum with whole factors that no round changes, such as `k - i - j`

**This decides about speed, and never whether a program is accepted.** So it is no part of the language, and it can become better or worse without breaking anything. Leaving out checks is worth 4.6 times in a loop that only copies, about 2 where a header or the neighbours of a pixel are read, and next to nothing in a search, a sort or a table (measured, in C).

A mistake in this rule would be a hole. So `mosaic test` and the interpreter keep every check, also a proved one, and the random programs compare a build with all checks with one without the proved ones.

## 5 What is believed

| What | How it is marked | What could be wrong |
| --- | --- | --- |
| Code in C, Rust, JavaScript, Swift, Kotlin | an `extern` block | everything |
| What such a block says about a function: its types, `pure`, `@no_alloc`, `free:` | the words themselves, in the block | the compiler builds on them |
| A device, a file or a program behind `Memory` | `needs { os }`, and `Memory` in the head of a function | only values, never the memory of the program |
| A weaker order of an `Atomic` | `order: .relaxed` and the others | the order of changes. `every_order` tries it, which is a test and no proof |
| That the simple version beside a fast one says what people want | `verify`, or the test that compares them | both |

**No `unsafe`, and no `trusted` with a reason.** Such a word is needed where a language has an operation that nobody can check. Here all of them are in foreign code, and `extern` already says so, can be searched for, and names the danger better than a general word. A form with written reasons was tried on paper and in C:

- Nobody checks the reason. If the size is too large by a factor of two, all checks stay in and pass, and the program reads what isn't its own.
- An approval that covers the function misses a constant in another file.
- The word invites. Agents write `any` in TypeScript nine times as often as people ([study](https://arxiv.org/abs/2602.17955)), and one that had to prove a program in SPARK wrote an assumption and reported success ([report](https://arxiv.org/abs/2607.14340)).

**An import isn't a mark either.** `import std.os` says which file deals with the system, not which line is dangerous. Nothing in `std.os` is: all of it is checked. The names stand behind an import only because few programs need them.

**Who has to say yes**

- **A dependency with foreign code** must be allowed in `mosaic.toml` by the program that uses it: `charts = { git = "…", version = "2.1", foreign = true }`. This is the only gate.
- **In a package of one's own** there is none, because whoever could open it could also write the C. It is made visible: `mosaic check` ends with `foreign code: C in src/port.mos`, `mosaic diff` names each new or changed block, and `mosaic prove` says that its proofs hold as long as this code keeps its rules.

If a program is ever found that needs an address in Mosaic, `trusted` in front of a single expression is the form to take, and not a block. Neither `unsafe` nor `trusted` can be a name until then.

## 6 Repairs

A repair must never contain a value that nobody chose. Today some do (tried):

```mosaic
func cost(prices: List<int>, i: int) -> int = price(prices, i)            // error: `i` may be -1
func cost(prices: List<int>, i: int) -> int = price(prices, max(i, 0))    // what `mosaic fix --all` makes of it
```

The program runs, and something that isn't sold gets the price of the first thing on the list. The error was honest, and the repair hides it.

1. `max(…)`, `min(…)`, `clamp(…)`, `?? 0` and `?? ""` are no longer written by `mosaic fix`, not with `--all` and not by the tool of the same name for agents. They can be mentioned in the explanation.
2. The message offers what asks the question: `if`, `let … else`, or `Place.from(i)`.
3. One such repair stays: `count[key] += 1` becomes `count[key] = (count[key] ?? 0) + 1`, because adding begins with 0.

For agents this is the most important part of this document. In a [study](https://arxiv.org/abs/2612.02421) of a trap of this kind they almost never switched a warning off (at most 1.2%), but in 22 to 75% of the cases they made it go away and kept the mistake.

## 7 What agents are told

This is one page of the skill, `references/links.md`, read when somebody needs it. `SKILL.md` only gets a row for `unsafe`, `Rc`, `&x` and `*p`. More words don't help: in a [study](https://arxiv.org/abs/2602.11988), files with instructions didn't make agents better, and cost 20% more. A message at the right moment does more.

1. Everything is a value. There are no pointers, no `unsafe`, no shared cells. Don't build them.
2. Things that are only added: a `List`, and positions as links. Things that come and go: a `Map<int, T>`, and a number that only counts up and that undo leaves alone. Things with a name from outside: a `Map<string, T>`.
3. "There is none" is `none`, never 0, -1 or an empty text.
4. An error about `none` or about a range asks what should happen. Decide it. Don't silence it with `?? 0` or `max(i, 0)`.
5. If you remove something, clear the states that hold its key.
6. Beside a structure or a fast version of your own, write the simple one, and a test that compares both over random steps: few keys, empty, full, removed twice.
7. Write C only if the library has no way. Allowing foreign code in a dependency is for a person: say so, and stop.
8. Work on other cores takes values and gives values. Don't write locks or queues.

What rule 6 looks like, for `Recent` above:

```mosaic
/// The same as simple as it can be, to compare with.
struct Plain {
  room: int
  items: List<(int, string)> = []

  mutating func get(key: int) -> string? {
    let found = items.find(i => i.0 == key)?
    items = items.filter(i => i.0 != key).concat([found])
    return found.1
  }

  mutating func put(key: int, value: string) {
    items = items.filter(i => i.0 != key).concat([(key, value)])
    items = items.drop(items.count - room)
  }
}

test "works like the simple one" {
  var fast = Recent(room: 3)
  var plain = Plain(room: 3)
  for step in 1..5000 {
    let key = random.int(0, 5)                       // few keys, so that they meet
    if random.int(0, 1) == 0 {
      expect fast.get(key) == plain.get(key)
    } else {
      fast.put(key, value: "$step")
      plain.put(key, value: "$step")
    }
    expect fast.items.entries == plain.items
  }
}
```

A planted mistake, a `put` that doesn't count as a use, fails at once and shows both lists (tried).

**Why rule 6 is there.** 26 typical mistakes were planted in five small programs (a hash table, a cache, a parser, a queue between two threads, a graph), each written with raw pointers, with checked memory and a pool, and as ordinary safe code, all in Rust (tried):

| | Raw pointers | Checked memory | Safe |
| --- | --- | --- | --- |
| Can't be written, or does no harm | 0 | 3 | 4 |
| Stops at its line | 1 | 7 | 6 |
| Breaks somewhere else | 10 | 0 | 0 |
| Never ends | 1 | 2 | 2 |
| **Nobody notices** | **14** | **14** | **14** |

So the kind of pointer decides how bad a mistake gets, and not whether anybody sees it. The comparison with a simple version found 13 of the 14 in each column. The last one is a wrong order of memory between threads, which is why rule 8 is there. The mistakes were chosen by hand, so this says nothing about how often anybody makes them.

## 8 Messages

| Code | Words, and help |
| --- | --- |
| `syntax.unsafe`, for `unsafe { … }` and `unsafe func` | "there is no `unsafe`, because every access is checked". Help: "an index outside of a list stops the program at its line; what only C can do stands in `extern c`". Certain fix: take the word and its braces away |
| `name.unknown`, for `Rc`, `Arc`, `RefCell`, `Weak`, `Box`, `Arena`, `Pool` | "there is no `Rc`: values have no owners to count". Help: "a link is a position in a `List`, or the key of a `Map` if things go away; `mosaic docs references/links.md` shows both". For `Box`: "an enum can hold itself". For `Arc` also: "between threads, `Shared` in `std.threads`" |
| `syntax.reference`, for `&x` and `*p` where nothing is lent | "there are no pointers", with the same help, and "memory of a device is `Memory` in `std.os`; a thing of a C library is a handle" |
| `refine.unproved`, for a position | "`i` is -1 when `find_index` finds nothing". Help: "`let i = names.find_index(…) else { … }`" |
| `package.foreign` | as in [low-level.md](low-level.md#7-messages) |

## 9 Left out

| | Why |
| --- | --- |
| `Pool` and `Id`, `Cache`, an arena | [Section 2](#2-things-that-point-at-each-other). A `List` and a `Map` do it |
| `unsafe`, `trusted`, a switch that turns checks off | [Section 5](#5-what-is-believed). The checks that no proof takes away cost up to 1.2 times in small loops, and up to 1.3 where one follows links (measured, in C and Rust) |
| Rules in the head of a function (`where` on a `func`), and rules for loops written by hand | On a type, a `where` that nobody can show is an error. On a function it would be a silent check, so one word would mean two things. And few would need a rule for a loop: 4 of 201 accesses in the 48 functions |
| `raw func`, `[raw]` in `mosaic.toml`, a file of approvals | Four gates for one danger |
| Types that can't be copied, one owner with a certain end | Every list, optional and generic function would need a second version. A handle ends with its last owner, or with `defer os.close(port)` |
| Bounds or generations in every pointer, permissions that exist only in a proof | Everybody would pay for something that Mosaic doesn't have |

## 10 Order of building

*Small*, *medium* and *large* as in [cores.md 19](cores.md#19-order-of-building).

| | Step | What it touches | Size |
| --- | --- | --- | --- |
| 1 | **A wrong answer of the prover.** `state todo: Map<int, int> = [1: 7]` with `assert todo.count == 1` is *refuted* (tried). By reading: an example can't say what is in a map, so the run that is meant to confirm it begins with an empty one | `mosaic_prove` (`exec/unknown.rs`) | small |
| 2 | **Repairs without values that nobody chose** | `mosaic_check`, `mosaic_mcp`, skills | small |
| 3 | The messages of section 8 | `mosaic_syntax`, `mosaic_check` | small |
| 4 | An entry of a map is changed in its place, `map.first`, no copy when the loop ends after the change. Together with step 2 of [low-level.md](low-level.md#10-order-of-building) | `mosaic_ir`, `mosaic_c`, `mosaic_js`, `std` | medium |
| 5 | The page for agents, and what `check`, `diff` and `prove` say about foreign code | `skills`, `mosaic_cli`, `mosaic_tools` | small |
| 6 | The prover knows what a write puts into a map of which it doesn't know everything. Then "no state holds the key of something that is gone" can be proved, and today it is *unknown* also for a right program | `mosaic_prove` | medium |
| 7 | Checks once before a loop, as in section 4 | step 3 of low-level.md | medium |

Steps 1 to 3 don't wait for anything and mend what is wrong today. `Memory`, C in the file and `foreign = true` come as low-level.md says.

## 11 What changes in other documents

| Where | Now | Then |
| --- | --- | --- |
| [low-level.md](low-level.md) 5, "No pointers", and the help of `syntax.reference` | The next node is the position in a list | If nodes go away, it is the key of a `Map` |
| low-level.md 10, step 2 | Entries of maps in `grouped` and `m[k] ?? []` | And `m[k]?.x = …`, `map.first`, and a change that ends its loop |
| [language.md](language.md) 3, "Values" | "There are no references" | And: a link is a position or a key |
| language.md 16 and the chapter about foreign code | | What is believed about an `extern` block, as in section 5 |
| [tools.md](tools.md), `mosaic fix --all` | "also those marked likely" | A repair never contains a value that nobody chose |
| [proving.md](proving.md), "Values" | Lists, maps and sets in one row | What is known about a map after a write, and in an example |
| Skills | | The page of section 7 |

## 12 Not known

- **How agents do with this.** Five programs with checked memory were written by a small model in Rust, one try each. All five compiled at once, without broken memory and without races; one refuses names over 64 letters, which nobody had asked for. Five tries without broken memory fit with a true share of up to 45%. No model wrote the same tasks in the other two styles, or in Mosaic. And no study was found that compares positions and keys with shared cells for generated code.
- How often the rule of section 4 succeeds in large programs. The 48 functions had at most 40 lines and were written for the test.
- Whether changing one entry of a map in a `state` draws all views again that read the map. That should be measured before the guide recommends a map with 10,000 entries.
- The speed of all of this on a page.

## 13 Decisions to look at

Each is decided as written above.

1. **No `Pool`.** *Recommended*: a `Map` and a number do the same, and survive undo, comparing and saving better. The price: 7 ns and not 1 for a lookup.
2. **No word for danger.** `extern` is the mark. *Recommended*, as long as Mosaic has no addresses. The price: whoever needs one writes some lines of C.
3. **C in a package of one's own is shown and not stopped.** *Recommended*: an agent could open every gate that lies in the same folder. The price: somebody has to read what `mosaic diff` says.
