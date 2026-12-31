# Types and constants that belong to a trait

> Part of [one proposal](proposal.md) of December 2026, designed, not built. Two things were decided differently afterwards. **Defaults:** `trait Multiply<By = Self>` and `type Output = Self` are allowed, and a function in the trait can't rely on them. **Section 6:** a type has `Add` when it says so, `extend Vec: Add { }`, and not by itself as soon as it has a `+`. That is one line more, it is how `Comparable` works, and a sign that means something else can't fit by accident.

A trait lists functions today. This document adds types and constants to it, and lets one trait ask for another. **All of it is designed and nothing is built**, except where it says "today".

```mosaic
/// What a `Store` can keep.
trait Stored {
  /// What finds one again.
  type Key: Hashable                          // new: each type says which one
  /// Where they are kept.
  const table: string                         // new
  const limit: int = 1000                     // new: with a default
  func key() -> Key
}

struct Track { id: int64, title: string }

extend Track: Stored {
  type Key = int64
  const table: string = "tracks"
  func key() -> int64 = id
}

struct Store<T: Stored> {
  rows: Map<T.Key, T> = [:]

  mutating func put(row: T) -> bool {
    if rows.count >= T.limit { return false }
    rows[row.key()] = row
    return true
  }
  func get(key: T.Key) -> T? = rows[key]
  func path() -> string = "/${T.table}/${rows.count}"
}
```

Today this is `trait Stored<Key: Hashable>`, `extend Track: Stored<int64>` and `struct Store<Key: Hashable, T: Stored<Key>>`, and every function that takes a `Store` lists both.

**The answers**

| Question | Answer |
| --- | --- |
| Types that belong to a trait (associated types) | **Yes** |
| Constants that belong to a trait | **Yes.** They are a small thing: a static function does nearly the same today |
| Generic types in a trait (GATs), `Self<U>` | **No.** What they are for in Rust is mostly lifetimes, and there are none here. Adding them later breaks nothing |
| A trait above another one, `trait Ranked: Named` | **Yes, small.** It needs the same work, and agents write it |
| Traits as types of values, `List<Shape>` | **No**, as today. An enum does it |
| Operators | The sign stays the function's name. `std.num` gets traits that *ask* for signs, `T: Multiply<float>` with `T.Output`, and nobody has to declare them. [Section 6](#6-operators) has both forms side by side |

[1 Types](#1-types-that-belong-to-a-trait) · [2 Constants](#2-constants-that-belong-to-a-trait) · [3 Generic types in traits](#3-generic-types-in-traits) · [4 Traits above traits, and as values](#4-traits-above-traits-and-traits-as-values) · [5 Real programs](#5-real-programs) · [6 Operators](#6-operators) · [7 Grammar](#7-grammar) · [8 Rules](#8-rules-for-the-specification) · [9 Messages](#9-messages) · [10 Order of building](#10-order-of-building) · [11 Other documents](#11-what-changes-in-other-documents) · [12 Not known](#12-not-known) · [13 Decisions](#13-decisions-to-look-at)

## 1 Types that belong to a trait

### When

> **What the type decides goes into the trait, as `type Item`. A type parameter of a trait is only for the operand of a sign, as in `Multiply<By>`.**

This rule has no exceptions for traits with named functions, because of something that holds today: a type can't have two functions with the same name and the same labels. So it can have such a trait only once, whatever stands in the `< >`. A second `extend Id: From<string>` beside `extend Id: From<int>` is `extend.clash` (tried). Whatever could be a type parameter there follows from the type. Only signs may stand twice on one type with different operands ([operators.md 3](operators.md#3-rules)).

So the compiler can say it: a trait with a type parameter and a named function gets the warning `trait.parameter`. People who come from TypeScript, Java or C# write `trait Source<T>` by habit, and learn it there. In Rust both can be right, and one has to choose.

### Declare, give, use

| | How | From other languages |
| --- | --- | --- |
| Declare | `type Item`, `type Item: Hashable + Describable` | as in Rust. Swift's `associatedtype Item` gets a certain fix |
| Give | `type Item = string`, in the `extend` with the trait | as in Rust |
| Use inside | `Item`, in the trait and in the `extend` | as in Swift. Rust's `Self::Item` gets a certain fix; `Self.Item` means the same |
| Use outside | `T.Item` for a type parameter, `Words.Item` for a type, `T.Item.Key` for a type of that one | as in Swift. `T::Item` and `<T as Source>::Item` get a certain fix |
| Demand a type | `<S: Source<Item = int>>` | as in Rust |
| Demand a trait | `<S: Source<Item: Describable>>` | as in Rust [since 1.79](https://blog.rust-lang.org/2024/06/13/Rust-1.79.0/) |

```mosaic
/// Something that gives one item after the other.
trait Source {
  type Item
  /// The next one, or `none` at the end.
  mutating func next() -> Item?
}

/// Two at a time, until one of them ends.
struct Pairs<A: Source, B: Source> { a: A, b: B }

extend<A: Source, B: Source> Pairs<A, B>: Source {
  type Item = (A.Item, B.Item)
  mutating func next() -> Item? {
    let x = a.next() else { return none }
    let y = b.next() else { return none }
    return (x, y)
  }
}

func collect<S: Source>(from: S) -> List<S.Item> {
  var source = from
  var out: List<S.Item> = []
  while let item = source.next() { out.push(item) }
  return out
}

func total<S: Source<Item = int>>(from: S) -> int = collect(from).sum()
func shown<S: Source<Item: Describable>>(from: S) -> string = collect(from).map(x => "$x").join(", ")
```

**There is no `where`.** What is asked of a type stands with it, as today. `<A: Source, B: Source<Item = A.Item>>` says that two are the same.

**The type is always given.** Swift finds `Item` from `func next() -> string?`. Here the compiler finds it in the same way, but only to write the line: "`Words` doesn't say what `Item` is", with the certain fix `type Item = string`. Reasons:

- The line is what one looks for in an `extend` of 200 lines, and what `docs`, `diff` and a search show.
- Rust programmers write it anyway, and who doesn't write it has it after one `mosaic fix`.
- In Swift, finding it "has historically been a major source of bugs" ([Generics Manifesto](https://github.com/swiftlang/swift/blob/main/docs/GenericsManifesto.md#associated-type-inference)). A function here has one form for each name, so one look at its signature is enough, and this can be allowed later. It can't be taken back.

**No defaults for types.** `type Error = never` in a trait would be a default. Rust has none in its stable form ("nor can they be given a default implementation in traits", [Reference](https://doc.rust-lang.org/reference/items/associated-items.html)). No program here asks for one, and later is possible.

**Two traits with a type of the same name.** For `<T: Stored + Cached>` with a `Key` in both, `T.Key` is an error. A type parameter gives it a name, and is found by itself: `<K, T: Stored<Key = K> + Cached>`. There is no `<T as Stored>.Key`.

**The same trait twice**, for a sign: `T: Multiply<float> + Multiply<Rate>` has two `Output`s, so `T.Output` is the same error, with the same way out: `Multiply<Rate, Output = R>`.

### Can it always be decided, and fast?

Yes, by two rules. The rewritten programs of [section 5](#5-real-programs) don't come near them.

1. **On the right side of `type X = …`, `.Y` stands only directly behind a type parameter of this `extend`, or behind a type without arguments.** `type Item = (A.Item, B.Item)` is fine, `type Key = A.Item.Key` isn't. So each step from `Pairs<A, B>.Item` goes to a *part* of the type, and types without arguments are finitely many, where a circle is seen at the declaration. Without this rule there are programs that never end: `type Item = Box<Box<Box<T>>>` with `type Key = T.Item.Key` grows for ever (tried in a model).
2. **No trait asks for itself**, neither above it nor in the bounds of its types: `trait Tree { type Child: Tree }` is `trait.cycle`. So a type parameter has finitely many types behind it, and "are these two the same" is a table and no proof. Swift allows it and has a limit on the work instead (from memory).

Each question costs at most one step for each different part of the type and each name in the trait, because answers are kept. In the model with 20,000 random sets of declarations it was never more. The same thing written with type parameters, 400 types with the trait and 400 nested calls, takes today's compiler 0.18 s, against 0.06 s for a file with one line.

Nothing of it is left in the program that runs: generic code is made for each type, and `S.Item` is `string` there. It costs no time and no memory.

### Where else it shows

| | |
| --- | --- |
| Private and exported | What an exported type gives for an exported trait must be exported: `export.private_type`. Today `extend Open: Has<Hidden>` gets through (tried); it should be the same error |
| `mosaic docs Puzzle` | Types first, then constants, then functions. Each type that has the trait is shown with what it gives: `Net   Params = NetParams, Hand = NetHand` |
| Pointer on `S.Hand` | "What the player holds and undo leaves alone. A type of `Puzzle`", and "`NetHand` for `Net`" with the way there. Renaming renames all |
| Messages | `S.Hand` in generic code, `NetHand` as soon as `S` is known |
| `mosaic diff` | Under "breaks": "`Puzzle` asks for the type `Score`, too", "`Net.Hand` is `Grip` and was `NetHand`". A new constant or function with a default breaks nothing |
| `==`, map keys, JSON | A struct with a field `T.Key` has these if the bounds of `Key` say so |
| Refinement types | `type Small = int where …` has the types and constants of `int`, as it has the functions |

## 2 Constants that belong to a trait

`const table: string` asks for one, `const limit: int = 1000` has a default. The `extend` gives it like a struct has constants today, and may leave out the type. It is used as `T.table`, and as `Track.table`.

| | `const sides: int` | `static func sides() -> int` |
| --- | --- | --- |
| Used | `T.sides`, as `Point.zero` and `int.greatest` | `T.sides()` |
| Worked out | once for each type, while compiling | at each call, unless a constant asks |
| Depends on | nothing | its arguments. It may have `needs` |
| In another constant | yes | **yes, today** (tried): `const eight = corners<Square>()`, even if nobody promised that `sides` stays free of effects |
| In `T[n]` of [low-level.md](low-level.md#lists-of-a-fixed-length) | `Point[Square.sides]` | `Point[Square.sides()]` |

So a constant gives little that is new: the promise, the name without `()`, and a list that isn't made again at each use. It is worth it because it is small and because agents write it: Rust has it, and in Swift it is `static var zero: Self { get }`.

**Rule:** no parameters and no effects → `const`. Otherwise a static function.

- `Point[T.sides]` with a type parameter `T` is an error. `n` must be known where it stands, and in generic code it is another number for each type. Write `List<Point>`. This can come later.
- Kernels have no type parameters, so there only constants of known types occur. They work like all others.
- A default may use other constants, `Self.limit / 2`. A circle is `const.cycle`, for the types where there is one.
- A `const func` with `T: Shape` can use `T.sides`.

In the library, `Summable.zero()` becomes `const zero: Self`.

## 3 Generic types in traits

**No**, and there is no way to write them: `type Of<T>` and `Self<U>` are errors.

| What Rust uses them for | Here |
| --- | --- |
| Items that are borrowed from the source, `type Item<'a>`. "The primary application" in [the proposal](https://rust-lang.github.io/rfcs/1598-generic_associated_types.html) | No lifetimes. An item is a value, and copying is the compiler's work ([low-level.md](low-level.md)) |
| The `Future` of an async function in a trait | `async func load(id: int) -> string` in a trait works today (tried) |
| A family of pointers, `Rc` or `Arc` | One kind of memory |
| A repository that reads several types | `func read<T: Codable>(name: string) -> T?` in a trait works today (tried) |
| "The same container with other items", `func mapped<U>(…) -> Self<U>` | `map` of lists and of optionals, and one's own `func map<R>(…) -> Field<R>`. What can't be written is one function over all containers. It takes a `List`, or a function as a parameter |

The last line is the only real loss. A search through the 814 programs of this repository found no function that would use it.

**Later breaks nothing**, because both forms are errors until then. It would cost much: finding type arguments would have to find functions from types to types.

## 4 Traits above traits, and traits as values

### `trait Ranked: Named`

Today this is `syntax.conformance`, and the proposed change is to take `: Named` away, so that what was meant is lost. A default function can't use `name()`, and asking for `name()` in both traits is `extend.clash` (all tried). Programs write `<T: Named + Ranked>` each time.

```mosaic
trait Named { func name() -> string }

/// Asks for `Named`, too.
trait Ranked: Named {
  func rank() -> int
  func title() -> string = "${rank()}. ${self.name()}"
}
```

- `extend Track: Ranked` is an error if `Track` doesn't have `Named`. It doesn't give it.
- `T: Ranked` has everything of `Named`.
- In the trait, what comes from above needs `self.` or `Self.`, so that a new name in `Named` never changes what a name in `Ranked` means.

**It belongs to this work**: "what is known of `T.Key`, because the trait says so" and "what is known of `T`, because the trait says so" are the same table in the compiler. The need is small: one function in all programs has two bounds on one parameter. The reasons are the habit, the harmful message of today, and `Summable: Add`.

### Traits as types of values

| | |
| --- | --- |
| Today | `List<Shape>` is `type.not_a_type`. For `dyn Shape`, `any Shape` and `some Shape`, the message only takes the word away, and the next one says that `Shape` is a trait |
| What programs do | An `enum Shape` with a case for each, and one `match`. In a library that doesn't know the cases: a struct with functions in its fields, `Drawer(name: "Circle", area: () => c.area())` (both tried). For pages and games: a list of views |
| Needed? | **No.** The four games of `puzzles` have a trait and stand in a grid, and it takes a line for each. `ray_weekend` has its materials in an enum |
| Later? | Possible. A trait with types would then need `Source<Item = int>` |

What should change is the message: for a list or a field it should name the enum, and not `<T: Shape>`, with which a list still can't have two kinds.

## 5 Real programs

**`examples/ports/puzzles`** is the only program with a trait that has type parameters. Its trait and everything that uses it were rewritten:

```mosaic
import std.num.{Random}

/// One position of a game.
export trait Puzzle {
  /// How big and how hard.
  type Params: Params
  /// What the player holds and undo leaves alone.
  type Hand

  const about: About
  static func invent(params: Params, random: Random) -> Invented
  func press(hand: Hand, input: Input) -> (Hand, Reply)
}
```

| Today | Then |
| --- | --- |
| `struct Midend<P: Params, S: Puzzle<P, U>, U>` | `struct Midend<S: Puzzle>` |
| `params: P`, `hand: U` | `params: S.Params`, `hand: S.Hand` |
| `func game_from<P: Params, S: Puzzle<P, U>, U>(text: string) -> Result<Midend<P, S, U>, SaveError>` | `func game_from<S: Puzzle>(text: string) -> Result<Midend<S>, SaveError>` |
| `GameTable<UntangleParams, Untangle, UntangleHand>()` | `GameTable<Untangle>()` |
| `P.standard().decoded(long)` | `S.Params.standard.decoded(long)` |

| Counted | Today | Then |
| --- | --- | --- |
| Places where one of these types or functions has `< >` | 77 | 61 |
| Types that stand in them | 206 | 61 |
| Names in `import` | 343 | 319 |
| Lines, characters | 7,681, 273,853 | 7,695, 272,664 |

So the program doesn't get shorter: four games and one for the tests give their two types, which takes 14 lines more. What goes away is that every place that has to do with a game knows three names and their order. A next type of a game, such as a score, would change all 77 places today, and then six: the trait and five `extend`s.

The rewritten program was turned back into today's language by a script, which makes a type parameter of each type of a trait. Its 131 tests pass. One bound had to go for that, because of a fault of today: rule 8 in [section 8](#8-rules-for-the-specification).

**Elsewhere there is little**, and that should be said plainly. Looked at were 1,131 files, 814 of them programs:

| Where | Types | Constants |
| --- | --- | --- |
| `examples` | `puzzles`. The traits of `ray_weekend` and `piano_roll` have only functions of values | `about`, `standard` and `presets` of `puzzles` |
| `examples/ports/fluid` | Its `Amount` goes, with the traits of [section 6](#6-operators) | `zero`, twice |
| `std` | none | `Summable.zero`: one of 8 functions in its traits |
| `site`, `playground` | none: they declare no trait | none |

| What would want it | |
| --- | --- |
| `for x in mine` | Not planned: `for` goes over lists, sets, maps, texts and ranges, and `for card in deck.cards` says what runs. In Rust and Swift, this is where most people meet such a type. If it ever comes, it is `trait Sequence { type Item … }` |
| `std.collections` | Nothing. A heap takes `<T: Comparable>`, a map `<K: Hashable, V>` |
| Map keys | `Hashable` stays automatic. `type Key: Hashable` is the common case |
| `std.binary` | `reader.skip(3 * WavPart.size)` could be a constant of a built-in trait. Nobody has asked yet |
| `std.num` | [Section 6](#6-operators), and `T.greatest`, if there is ever a trait for whole numbers |

So why build it for one program? The first thing written for that port was `type Hand` in the trait, and it was refused. The way around it doesn't stay in one place. And operators in generic code need `Output`.

## 6 Operators

### Both forms

*With a trait for each sign, as in Rust.* `Output` and not `Result`, because `Result<T, E>` is a type of the prelude, and inside of the trait the name would hide it. Rust programmers write `Output` anyway.

```mosaic
// std.num
export trait Add { func +(other: Self) -> Self }
export trait Subtract { func -(other: Self) -> Self }
export trait Negate { func -() -> Self }
export trait Multiply<By> { type Output; func *(by: By) -> Output }
export trait Divide<By> { type Output; func /(by: By) -> Output }
```

<table><tr><th>A trait for each sign</th><th>The sign is the function's name</th></tr><tr><td>

```mosaic
import std.num.{Add, Divide, Multiply, Negate, Subtract}

struct Money {
  cents: int64
  currency: string = "EUR"
}

extend Money: Add {
  func +(other: Money) -> Money = same(other, cents + other.cents)
}
extend Money: Subtract {
  func -(other: Money) -> Money = same(other, cents - other.cents)
}
extend Money: Negate {
  func -() -> Money = Money(-cents, currency)
}
extend Money: Multiply<int64> {
  type Output = Money
  func *(by: int64) -> Money = Money(cents * by, currency)
}
extend Money: Divide<Money> {
  type Output = float
  func /(by: Money) -> float = same(by, cents).cents.to_float() / by.cents.to_float()
}
```

```mosaic
import std.num.{Add, Multiply}

struct Vector { items: List<float> }

extend Vector: Add {
  func +(other: Vector) -> Vector = Vector(items.zip(other.items).map(p => p.0 + p.1))
}
extend Vector: Multiply<float> {
  type Output = Vector
  func *(by: float) -> Vector = Vector(items.map(x => x * by))
}
extend Vector: Multiply<Vector> {
  type Output = float
  func *(by: Vector) -> float = items.zip(by.items).map(p => p.0 * p.1).sum()
}

struct Matrix { rows: List<Vector> }

extend Matrix: Multiply<float> {
  type Output = Matrix
  func *(by: float) -> Matrix = Matrix(rows.map(row => row * by))
}
extend Matrix: Multiply<Vector> {
  type Output = Vector
  func *(by: Vector) -> Vector = Vector(rows.map(row => row * by))
}
```

</td><td>

```mosaic
struct Money {
  cents: int64
  currency: string = "EUR"

  func +(other: Money) -> Money = same(other, cents + other.cents)
  func -(other: Money) -> Money = same(other, cents - other.cents)
  func -() -> Money = Money(-cents, currency)
  func *(by: int64) -> Money = Money(cents * by, currency)
  func /(by: Money) -> float = same(by, cents).cents.to_float() / by.cents.to_float()
}
```

```mosaic
struct Vector {
  items: List<float>

  func +(other: Vector) -> Vector = Vector(items.zip(other.items).map(p => p.0 + p.1))
  func *(by: float) -> Vector = Vector(items.map(x => x * by))
  func *(by: Vector) -> float = items.zip(by.items).map(p => p.0 * p.1).sum()
}

struct Matrix {
  rows: List<Vector>

  func *(by: float) -> Matrix = Matrix(rows.map(row => row * by))
  func *(by: Vector) -> Vector = Vector(rows.map(row => row * by))
}
```

</td></tr></table>

`same` stops the program if the currencies differ. With it, and with the same test in both, `Money` takes 34 lines against 21, vector and matrix 28 against 17. Both were turned into today's language and compute the same.

| | A trait for each sign | The sign is the name |
| --- | --- | --- |
| How `<` works already | the same: `Comparable` | another way |
| Generic code asks for a sign | `T: Multiply<float>` | only with a trait that the program writes itself |
| Known from | Rust | Swift, C++, C# and Kotlin write it in the type, too |
| To learn | ten names, an import, `Output` | nothing |
| `Complex + float` | `Add<By>` with a parameter, so `extend Money: Add<Money>`: there is no "`Self` if nothing is said" | a second `func +` |
| `2 * v` | In Rust a second `impl` for the number. Here `extend float: Multiply<Vector>` would be `trait.foreign`, since both belong to the library. So the rule "`n * v` is `v * n`" is needed as well | the rule |
| A wrong result | `Add` can't give a `string`: the trait says it | rule 4 says it |
| Search | `grep ": Add"` | `grep "func +"` |

### The best of both

**The sign declares, the trait asks.**

> A type has `Add`, `Subtract`, `Multiply<By>` or `Divide<By>` of `std.num` as soon as it has the sign with this operand. `Output` is what the sign gives. Nobody writes an `extend` for it.

That is how `Equatable` works today: every type whose parts have it has it. And one can write it as in Rust: `extend Money: Add { func +(other: Money) -> Money = … }` declares the same function at another place.

```mosaic
import std.num.{Add, Multiply, Subtract, Summable}

func scaled<T: Multiply<float>>(items: List<T>, by: float) -> List<T.Output> = items.map(x => x * by)

/// `by` is the part of the way from `a` to `b`.
func mixed<T: Add + Subtract + Multiply<float, Output = T>>(a: T, b: T, by: float) -> T = a + (b - a) * by

struct Velocity {
  x: float
  y: float

  func +(other: Velocity) -> Velocity = Velocity(x + other.x, y + other.y)
  func -(other: Velocity) -> Velocity = Velocity(x - other.x, y - other.y)
  func *(by: float) -> Velocity = Velocity(x * by, y * by)
}

extend Velocity: Summable { const zero: Velocity = Velocity(0, 0) }
```

`mixed` is meant to take `Velocity`, `float`, `px` and `float2` without another line. In `fluid`, this takes the place of the trait `Amount`, and of its function `mixed` that is written three times.

**A sum**: `trait Summable: Add { const zero: Self }`. `lines.map(l => l.price).sum()` needs `extend Money: Summable`. `Money` with a currency has no zero, so there it is `fold`, as [operators.md 4](operators.md#4-traits-and-generic-code) says.

### What changes in operators.md

| Where | Now | Then |
| --- | --- | --- |
| 4, first bullet | No trait for each sign, because it would be `Multiply<int64, Money>` | Four traits that ask, `Add`, `Subtract`, `Multiply<By>`, `Divide<By>`, and `Summable`. Behind `import std.num`, none for `%`, bits and signs in front: a program writes `trait Bits { func &(other: Self) -> Self }` |
| 4, `Summable` | `static func zero() -> Self` and `func +` | `trait Summable: Add { const zero: Self }` |
| 4, `Scaled` | `extend float: Scaled { }` | `Multiply<float>`. For one's own traits the empty `extend` stays |
| 3, rule 3, what may stand beside a sign | A type parameter | Also a type of a trait: `T.Output * 2` needs `T: Multiply<float, Output: Multiply<float>>` |
| 3, rule 4, results | `+`, `%`, `&`, `\|`, `^` give one of the two types | So a trait can leave only the result of `-`, `*` and `/` open with `type Output` |
| 3, rule 6, several functions for one sign | In the type | Also from two `extend`s: `Multiply<int64>` and `Multiply<Rate>` on `Money` are no `extend.clash`, because signs are told apart by their operand. The same sign twice for one operand is `operator.twice`, wherever the two stand |
| 3, lookup, rule 3 | `n * v` is `v * n` | Also for a type parameter: with `T: Multiply<float>`, `2 * t` is `t * 2.0`. `extend float: Multiply<Vector>` is `operator.twice`: "`n * v` already means `v * n`" |
| 9 | `Add`, `Mul` and the like are unknown names | [Section 9](#9-messages) here |

If **only traits** are wanted, more has to change: ten traits instead of four, signs only in an `extend`, an import in each file with a sign, `Add<By>` with an operand, rules 3 and 4 become part of the traits, and the lookup, literals and `2 * v` stay as they are. It is possible at any time before the first release, and no program would compute anything else.

**Recommended: the best of both.** It has what traits are for, generic code that asks, in the form that Rust programmers know. What it saves is the declaration by hand: a third of the lines, and with them the mistakes in `Output`, imports and names. An agent that writes either of the two forms gets a program that compiles. Only `Negate` is missing then, and `mosaic fix` moves its sign into the type.

## 7 Grammar

Chapter 3 of the specification changes here. `type` stays a name everywhere else, such as in `struct Entry { type: string }`:

```grammar
Trait       = "trait" <same-line> name Generics? (":" <joined> Bounds)? "{"
                (";" | TraitMember)* "}"
TraitMember = "type" <same-line> name (":" <joined> Bounds)?
            | "const" <same-line> name TypeNote Default?
            | Func
Extend      = "extend" Generics? <same-line> Type "{" (";" | TypeMember)* "}"
            | "extend" Generics? <same-line> Type ":" <joined> Type "{"
                (";" | GivenType | TypeMember)* "}"
GivenType   = "type" <same-line> name "=" Type

Generic     = name (":" <joined> Bounds)?
Bounds      = Bound ("+" Bound)*
Bound       = Path (<same-line> "<" BoundPart ("," BoundPart)* ">")?
BoundPart   = name "=" Type | name ":" Bounds | Type
```

`S.Item` needs nothing: it is a path of names, as `frame.puzzle.Puzzle` is. The formatter puts types first, then constants, then functions, and leaves one blank line behind the types.

With this and the grammar of [operators.md](operators.md#2-grammar), `check_grammar.py` accepts all 780 files of the library, the examples, the site and the playground, the rewritten puzzles, and the programs of this document.

## 8 Rules for the specification

Chapter 4, "Traits":

1. A trait is a set of functions, constants and types. What belongs to it can't be private. An `extend` with a trait has every type, every constant without a default and every function without a body, and nothing else.
2. `X` stands for `Self.X` in the trait and in an `extend` with it. The trait in a bound is looked up among traits only. On the right side of `type X = …`, names mean what they mean outside of the block. So `type Params: Params` and `type Hand = Hand` say what they seem to say.
3. `T.X` is a type if `T` is a type parameter, `Self`, a type without arguments, or another `U.Y`, and exactly one trait of `T` has a type `X`. If `T` is known, it is what the `extend` gives. If a bound says `X = U`, it is `U`. Otherwise it equals only itself, and has the traits that the trait and the bounds ask for.
4. On the right side of `type X = …`, `.Y` stands only directly behind a type parameter of the `extend` or a type without arguments. What is given there never needs itself.
5. No trait needs itself, through a trait above it or a bound of its types.
6. `trait A: B`: a type can have `A` only if it has `B`. What comes from `B` needs `self.` or `Self.` in `A`.
7. A constant has the type that the trait says, and its value is a constant expression, worked out for each type that uses it. In a default, `Self` is that type.
8. Inside of a trait, `Self` has the trait. (Today `Scene<Self>` in a trait is an error if `Scene` asks for the trait.)

"Finding type arguments" gets two sentences:

- *What follows from a trait* holds for `X = Q` in a bound as for type arguments. A trait's types never have several answers.
- An argument whose parameter has the type `S.X` waits until `S` is known, and never says what `S` is: several types can give the same `X`.

"Exports": what is given for a type is seen by users if the type and the trait are exported. "Built-in traits": a row for the four of `std.num`.

## 9 Messages

`trait.missing_function` becomes `trait.missing_member` and names all that is missing at once.

| Written | Today | Then |
| --- | --- | --- |
| `type Item` in a trait | "a trait lists functions only. Ask for a value with `func Item() -> T`", which leads nowhere | works |
| `associatedtype Item`; `typealias Item = int` in an `extend` | the same; "expected `func`" | Certain fix: `type` |
| `Self::Item`, `T::Item`, `<T as Source>::Item` | "expected `func`"; "`f` needs a body" | Certain fix: `Item`, `T.Item` |
| `func f<S: Source>(s: S) -> S.Item` without such a type | "there is no type `S` here", though it stands in front of it | "`Source` has no type `Item`. It has `Element`" |
| `where S: Source, S.Item: Hashable` | A certain fix that leaves `S.Item: Hashable` behind the result, so that nothing fits any more | Certain fix: `<S: Source<Item: Hashable>>`. The same for `S.Item == int` and `S.Item = int` |
| `Source<int>` for a trait with one type | | "`Source` has no type parameters. Its `Item` is named": certain fix `Source<Item = int>` |
| `trait Source<T> { func next() -> T? }` | nothing | `trait.parameter`, a warning: "a type can have `Source` only once, so `T` follows from it: write `type T` in the trait". It shows the places that change |
| `extend Id: From<int>` and `extend Id: From<string>` | "`Id` already has a member with the name `from`" | With it: "a type has a trait once. Give the functions names, such as `from_text`" |
| No `type Item = …` | | "`Words` doesn't say what `Item` is". Certain fix if a function says it, as `next` does |
| A function with another type | "the result of `next` must be `int?`" | With it: "because `Item` is `int`", and the place |
| `type Item = float` in a struct | A **certain** fix makes a field `type: Item` of it | "a type of a trait stands in the `extend` with the trait. Another name for a type stands in the module". No fix |
| `made(params)` with `params: S.Params` only | | `type.unknown`: "nothing says what `S` is. Several games could have these `Params`: `made<Net>(…)`" |
| `T.Key` with two traits that have one | | `trait.unclear_type`, with the fix of [section 1](#1-types-that-belong-to-a-trait) |
| `trait Tree { type Child: Tree }`, a type that is given by itself | | `trait.cycle` |
| `type Item<'a>`; `type Of<T>`; `Self<U>` | a letter in quotes; as for `type Item`; "`Self` has no type parameters", with a change that means something else | "there are no lifetimes": certain fix `type Item`. "A type of a trait has no type parameters; a function has: `func read<T>(…)`". For `Self<U>`: "a trait can't say 'the same with other items'. Give each type its own `map`" |
| `const sides: int` in a trait | "expected `func`" | works. `static const` and `static var sides: int { get }`: certain fix `const sides: int` |
| `T.sides()` for a constant, `T.sides` for a function | "maybe: call it" for the second | Certain fix, both ways |
| `trait Ranked: Named`, `trait Ranked extends Named` | "a trait is implemented apart from the type", and the change takes `: Named` away | works; certain fix `:` |
| `x.name()` with `T: Ranked` | "`T` has no member `name`" | "`Named` has it: `<T: Ranked + Named>`", with the import |
| `List<Shape>`, `any Shape`, `Box<dyn Shape>` | take the word away, then "is a trait, not a type" | "a trait isn't a type of values. If you know all kinds: `enum Shape { case circle(Circle) … }`. For a parameter: `<T: Shape>`" |
| `extend Money: Add { type Output = Money func add(other: Money) -> Money … }`, `impl Add for Money` | no module `std.num` | Certain fixes: "`Add` has no type `Output`: `+` gives a `Money`", and "`Add` asks for `func +`" |
| `T: Mul<float>`, `T: Number`, `extend Money: Negate` | | "`Multiply`, in `std.num`". For `Number`: "ask for the signs that are used: `T: Add + Multiply<T, Output = T>`". For `Negate`: "a sign in front has no trait", certain fix: `func -()` into the type |

## 10 Order of building

*Small*, *medium* and *large* as in [cores.md 19](cores.md#19-order-of-building).

| | Step | What it touches | Size |
| --- | --- | --- | --- |
| 1 | **Repairs that need nothing new**: the two certain fixes that break a program, `S.Item`, `trait A: B` that loses `B`, `Self` in its own trait, a private type for an exported trait | `mosaic_syntax`, `mosaic_check` | small |
| 2 | Constants, with defaults | `mosaic_syntax`, `mosaic_check`, `mosaic_ir` (`mono` and the evaluation), `editors/`, chapters 3, 4 and 5 | small to medium |
| 3 | **Types**: parser and forms of other languages, `T.X` as a kind of type, bounds with names, the search for type arguments, what is given, the two rules against circles | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, chapters 3, 4 and 7. A new kind of type touches the 17 files that know `Self` today, 15 of them in the checker and `mosaic_ir` | medium |
| 4 | Traits above traits | `mosaic_check`, with step 3 in mind | small |
| 5 | `docs`, `diff`, pointer and renaming, colors in editors, random programs with types in traits, the skill | `mosaic_tools`, `mosaic_lsp`, `editors/`, `mosaic_fuzz`, `skills` | medium |
| 6 | `puzzles` and `Summable`; the warning `trait.parameter` | `examples`, `std`, `mosaic_check` | small |
| 7 | The four traits of `std.num`, with steps 3 to 5 of [operators.md](operators.md#11-order-of-building) | `std`, `mosaic_check`, `mosaic_ir` | small |

Interpreter, JavaScript, prover and runtime aren't touched, and C and shaders get one line each for a type that never reaches them: `mono` leaves neither traits nor types of traits.

**How to know that it is right.** The random programs get traits with types. Each has a twin with type parameters, made by the script of [section 5](#5-real-programs), and both must give the same. Wrong programs, such as a type that needs itself, must end with a message.

The skill gets three lines: "What a type decides goes into the trait: `type Item`, given by `type Item = string` in the `extend`, used as `S.Item`, demanded as `S: Source<Item = int>`", "No `where`, no `::`, and a trait is no type of values: use an enum", and "`T: Add` from `std.num` for generic code with signs; `func +` in the type is enough for it".

## 11 What changes in other documents

| Where | Now | Then |
| --- | --- | --- |
| [language.md](language.md) 3 | "A trait has functions only, and no types of its own" | Types, constants, traits above |
| [additions.md](additions.md) 18, "Type parameters that follow" | "No types inside of traits" | They exist. What follows from a trait stays, for signs |
| additions.md 18, "Not added" | Values of a trait's type | It stays |
| Specification, chapter 4 | "A trait has no types of its own. What differs between its implementations is a type parameter of the trait" | [Section 8](#8-rules-for-the-specification) |
| [low-level.md](low-level.md) 3, lists of a fixed length | "`n` is known while compiling" | Also `Square.sides`, and not `T.sides` |
| [operators.md](operators.md) | | [Section 6](#6-operators) |

## 12 Not known

- **How agents get along with it.** Nobody has written a program with this syntax who hadn't seen this document.
- How good the messages are when types of traits stand in each other, `A.Item.Key`.
- Whether `trait.parameter` is a warning that annoys. One trait of the repository gets it.
- `T.Output` of a sign that the type has in an unlucky way: `int * float` doesn't exist, so `int` doesn't have `Multiply<float>`, and an `average` of whole numbers needs a conversion first.
- The time that the real checker takes. The number in section 1 is from type parameters.

## 13 Decisions to look at

Each is decided as written above.

1. **Types in traits, though one program of today needs them.** *Recommended*: agents write them first, and the way around it spreads. The price: a new kind of type in the checker, and three new codes.
2. **`type Item = string` is always written.** *Recommended*: it can be loosened, and not tightened. The price: a line that a function repeats.
3. **A warning for `trait Source<T>`.** *Recommended*: there is one right form, so the compiler says it. The price: another warning.
4. **The sign declares, the trait asks**: signs as in operators.md, and four traits in `std.num` that every type with the sign has. *Recommended*. The price: one more kind of trait that a type has without saying so, and `+` can be written in two places.
5. **No generic types in traits.** *Recommended*. The price: no function over all kinds of containers.

---
