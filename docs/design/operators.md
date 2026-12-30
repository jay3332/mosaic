# Operators for types of one's own, and bits

> Part of [one proposal](proposal.md) of December 2026. Steps 1, 3 and 4 of [section 11](#11-order-of-building) are built, step 2 mostly, and step 5; of step 6, `operator.lost_part` and the skill. [traits.md 6](traits.md#6-operators) adds traits that generic code can ask for, and lists what changes here.

Before this, `a + b` worked on numbers, lengths, times, texts, `Point` and `float2` to `float4`, and on nothing else. This document says how a type of a program gets it, and what was missing for working with bits. "Today" is the state before it was built.

```mosaic
/// An amount of one currency, in its smallest unit.
export struct Money {
  cents: int64
  currency: string = "EUR"

  /// Both together. Stops if the currencies differ.
  func +(other: Money) -> Money = same(other, cents + other.cents)
  func -(other: Money) -> Money = same(other, cents - other.cents)
  func -() -> Money = Money(-cents, currency)
  func *(count: int64) -> Money = Money(cents * count, currency)
  /// How many times `other` fits in.
  func /(other: Money) -> float = same(other, cents).cents.to_float() / other.cents.to_float()

  private func same(other: Money, cents: int64) -> Money {
    if currency != other.currency { panic("$currency and ${other.currency} don't add up") }
    return Money(cents, currency)
  }
}

struct Line { name: string, price: Money, count: int64 }

func total(lines: List<Line>, shipping: Money) -> Money {
  var sum = shipping
  for line in lines { sum += line.price * line.count }
  return sum
}
```

Three sentences carry everything here:

1. **The sign is the name of the function.** There is no `Add` and no `plus` to know, nothing to import and nothing new in the prelude. `grep "func +"` finds every `+` of a program.
2. **Both types are known before the function is looked up.** So there is one short list to look at, and never a search.
3. **An operator has no effects and can't surprise with its result.** `a += b` is always `a = a + b`, `==` always compares the parts, and `+` gives one of the two types beside it.

[1 Which signs](#1-which-signs) · [2 Grammar](#2-grammar) · [3 Rules](#3-rules) · [4 Traits and generic code](#4-traits-and-generic-code) · [5 More programs](#5-more-programs) · [6 Bits](#6-bits) · [7 Flags](#7-flags) · [8 What each part of Mosaic does](#8-what-each-part-of-mosaic-does) · [9 Messages](#9-messages) · [10 Left out](#10-left-out) · [11 Order of building](#11-order-of-building) · [12 What changes in other documents](#12-what-changes-in-other-documents) · [13 Not known](#13-not-known) · [14 Decisions to look at](#14-decisions-to-look-at)

**What was tried.** The programs of this document and two more, a decimal number and a big integer, were turned into calls by a script that asks today's compiler for the types and then follows the rules of section 3. Their tests pass, with 40 signs and 53 functions looked at. The grammar of section 2 was put into a copy of the specification and run by `check_grammar.py`: it accepts these programs and all 638 files of the library and the examples. Messages and speed of a built version couldn't be tried.

## 1 Which signs

| Sign | For one's own types? | Why |
| --- | --- | --- |
| `+` `-` `*` `/` `%`, and `-` in front | yes | |
| `&` `\|` `^`, and `!` in front | yes | flags, big numbers |
| `+=` and the like | they follow | `a += b` is `a = a + b`. Making it fast is the compiler's work |
| `==` `!=` | no | two values are equal if all their parts are. So keep each value in one form: 1.50 as 15 with one place |
| `<` `<=` `>` `>=` | through `Comparable`, as today | four signs out of one function can't contradict each other |
| `<<` `>>` | no | only whole numbers have bits that move. A big integer can have `shifted(by: 8)` |
| `[ ]` | not yet | [section 10](#10-left-out) |
| `&&` `\|\|` `??` | no | they don't always evaluate both sides |
| `in`, `for`, calls | no | `rect.contains(p)` and `for card in deck.cards` say what runs |
| New signs, other precedence | no | |

## 2 Grammar

Chapter 3 of the specification changes in three places:

```grammar
Func        = Modifier* "func" <same-line> (word Generics? | Sign) <same-line> Params
                Result? Needs? Body?
Sign        = "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "!"

Bits        = BitXor ("|" BitXor)*
BitXor      = BitAnd ("^" BitAnd)*
BitAnd      = Shift ("&" Shift)*

AssignSign  = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "|=" | "&=" | "^=" | "<<="
            | ">" <touching> ">" <touching> "="
```

`|=`, `&=`, `^=` and `<<=` are new tokens. `>>=` is three that touch, for the same reason as `>>`. The formatter writes `func +(other: Money)`.

**The order of `&`, `^` and `|` changes.** Today all three are alike and go from the left, so `1 | 2 & 2` is 2. In C, Rust, JavaScript, Java and Python it is 3, and nobody gets a message about it. Now `&` binds tighter than `^`, and `^` tighter than `|`. None of the 1,051 Mosaic files in the repository has two of them side by side without parentheses (tried, with a grammar that refuses it), so nothing changes there.

## 3 Rules

### A sign in a type

1. A function of a struct, an enum, an `extend` of one of these, or a trait can have a sign as its name.
2. It has one parameter without a default. `-` and `!` can also have none, and then they stand in front. It has a result, and nothing stands before `func` or as `needs`. So it is pure, like every function of a type without `needs`. It may stop the program, as `+` on an `int` does.
3. What stands beside a sign and what comes out of it is a number, a length, time or other dimension, a struct, an enum, or a type parameter. It is never a `string`, `char`, `bool`, collection, optional, tuple or function. So a text is joined only with a text, and `price + " EUR"` stays an error.
4. The result of `+`, `%`, `&`, `|`, `^` and of a sign in front has the type of one of its operands. `-`, `*` and `/` can give another one: `Instant - Instant` is a `Duration`, and `Meters / Duration` can be a `Speed`.
5. It stands in the package that declares the type, and is known wherever the type is, also without `export` in front of an `extend`. So no two packages can disagree, and `a + b` never means something in one file and nothing in the next.
6. A type can have several functions for one sign if no operand fits two of them. At most one of them takes a number. A type parameter fits everything except what it is a part of: `*(by: T)` can stand beside `*(other: Matrix<T>)`, and not beside `*(by: float)`.

### Which function `a ∘ b` calls

The types `A` and `B` are found as today, each by itself. A type with a condition counts as its base.

1. If the language has the sign for `A` and `B`, it is that. Nothing is converted, so `count * 1.5` stays an error.
2. Otherwise it is the function of `A` whose operand is `B`, or the only one that `B` fits as an `int` fits a `float`. For a type parameter, the functions are those that its bounds ask for.
3. If there is none, `A` is a number or a `Ratio`, and the sign is `*` or `+`: rule 2 with the sides changed. **`n * v` means `v * n`, and `n + v` means `v + n`.** `n` is still evaluated first.
4. Otherwise it is `type.operator`, with the same help as today. So `"a" + 1` still says "use an interpolation".

What is expected around the expression plays no part.

**Literals.** Beside a type of one's own, `2` and `0.5` take the number type that the function for this sign takes. There is at most one. A literal never becomes a value of one's own type: `price + 2` is an error, and `Decimal.of("0.19")` in a `const` is checked while compiling, today. An implied member takes the type of the other side: `Open.write | .append`.

**If the program stops in a sign**, the message of `mosaic run` and `mosaic test` names the place of the sign first and the line in the function second. Today it names the line in the library, `self + other`, and not that of the program. This holds for every function of the library.

## 4 Traits and generic code

A trait asks for a sign as for any other function:

```mosaic
// std.num
export trait Summable {
  /// Adding this one changes nothing. It is the sum of an empty list.
  static func zero() -> Self
  func +(other: Self) -> Self                                 // today `adding`
}
```

```mosaic
import std.num.{Summable}

trait Scaled {
  func *(by: float) -> Self
}

extend float: Scaled { }                                      // it has `*` already

func average<T: Summable + Scaled>(items: List<T>) -> T {
  var sum = T.zero()
  for x in items { sum += x }
  return sum * (1.0 / float(max(items.count, 1)))
}
```

- **There is no trait for each sign**, as Rust has. Traits here have no types of their own, so it would be `Multiply<int64, Money>`: ten names more, and a second `extend` for the second operand.
- An `extend` with a trait leaves out a sign that the type has already. Built-in types need this, and `extend Money: Weight { … }` doesn't have to repeat `+`.
- Two traits that ask for the same sign with the same operand ask for the same function.
- All number types and dimensions are `Summable`. Today only `int`, `int64`, `float`, `px` and `Duration` are.
- **`Money` with a currency isn't `Summable`**, because it has no zero: with `Money(0)` in euros, the sum of one amount in dollars would stop. `lines.fold(shipping, (sum, line) => sum + line.price)` needs none.
- There is no `Number` with `+`, `-` and `*` in the library. The one program that would use it multiplies with a `float` and not with its own type. A program writes the three lines of its own trait.

A generic function with `+` becomes the same C as a loop written by hand (tried, with `adding`). It can be proved for each type that it is used with, and not for all at once: `(a + b) + c == a + (b + c)` holds for whole numbers and not for `float`.

## 5 More programs

**Three meanings of `*`**, told apart by the operand:

```mosaic
struct Vector {
  items: List<float>

  func +(other: Vector) -> Vector = Vector(items.zip(other.items).map(p => p.0 + p.1))
  func *(by: float) -> Vector = Vector(items.map(x => x * by))
}

struct Matrix {
  rows: List<Vector>

  /// Every number, times `by`.
  func *(by: float) -> Matrix = Matrix(rows.map(row => row * by))
  /// The vector, turned and stretched.
  func *(vector: Vector) -> Vector =
    Vector(rows.map(row => row.items.zip(vector.items).map(p => p.0 * p.1).sum()))
}

test "matrix" {
  let turn = Matrix([Vector([0, -1]), Vector([1, 0])])
  expect 2 * turn * Vector([1, 0]) == Vector([0, 2])
  expect turn * (Vector([1, 0]) + Vector([0, 1]) * 0.5) == Vector([-0.5, 1])
}
```

**A unit that must not multiply** simply has no `*` with itself:

```mosaic
struct Speed { per_second: float }

/// A length in the world, which isn't one on the screen.
struct Meters {
  number: float

  func +(other: Meters) -> Meters = Meters(number + other.number)
  func *(by: float) -> Meters = Meters(number * by)
  func /(other: Meters) -> float = number / other.number
  func /(time: Duration) -> Speed = Speed(number / (time / 1s))
}

test "meters" {
  expect (Meters(80) + 2 * Meters(10)) / 10s == Speed(10)
  expect Meters(3) / Meters(2) == 1.5
}
```

**A number that adds a plain number**, from both sides:

```mosaic
struct Complex {
  re: float
  im: float
  const i: Complex = Complex(0, 1)

  func +(other: Complex) -> Complex = Complex(re + other.re, im + other.im)
  func +(real: float) -> Complex = Complex(re + real, im)
  func -() -> Complex = Complex(-re, -im)
  func *(other: Complex) -> Complex = Complex(re * other.re - im * other.im, re * other.im + im * other.re)
  func *(by: float) -> Complex = Complex(re * by, im * by)
}

test "complex" {
  expect 3 + 2 * Complex.i == Complex(3, 2)
  expect -Complex.i + 1 == Complex(1, -1)
}
```

## 6 Bits

| Today | New |
| --- | --- |
| `a & b`, `a \| b`, `a ^ b`, `!a`, `a << n`, `a >> n` on whole numbers | `&=` `\|=` `^=` `<<=` `>>=` |
| `!a` flips all bits. `>>` fills with the sign for signed numbers and with zeros for the others. A shift by a negative number, or by all bits and more, stops the program | The order of `&`, `^`, `\|`. A shift that is wrong for certain, such as `<< 9` on a `uint8`, is an error while compiling |

There is no `~`, because `!` does it, and no `>>>`: `x.to_bits() >> 2` says what is meant.

The members of the number types need no import. The names are those that programmers and agents know:

| Member | Of | What it gives |
| --- | --- | --- |
| `count_ones()` | whole numbers | how many bits are 1 |
| `leading_zeros()`, `trailing_zeros()` | whole numbers | how many zeros stand before the first and behind the last 1. All bits for 0 |
| `rotate_left(n)`, `rotate_right(n)` | whole numbers | `n` may be any number, and goes around, so it never stops |
| `to_bits()`, and `int.from_bits(b)` for the way back | signed whole numbers and floats | the same bits as `uint8` to `uint64`. NaN has one pattern |
| `uint8.wrapping(x)` | whole numbers, for any whole number `x` | the lowest bits of a larger number. Today that is `uint8.from(x & 255) ?? 0`, with a zero that nobody means |

Each has its definition in Mosaic beside the fast form, and a test compares them, for the small types with all numbers. Written by hand as a loop, `count_ones` is 21 times as slow as one instruction, `leading_zeros` 10 to 62 times, and a rotation 4 times (measured, in C).

## 7 Flags

| What you have | Use |
| --- | --- |
| Options in a program | `Set<Style>` for an `enum Style`: `[.bold, .italic]` and `.bold in style`. It works today, and there is nothing to learn |
| Numbers that C, a file or a network gives a meaning | A struct with one field `bits` |

```mosaic
/// How a file is opened, with the numbers of `fcntl.h`.
struct Open {
  bits: uint32

  const write: Open = Open(1)
  const create: Open = Open(64)
  const append: Open = Open(1024)

  func |(other: Open) -> Open = Open(bits | other.bits)
  func &(other: Open) -> Open = Open(bits & other.bits)
  func !() -> Open = Open(!bits)
  func has(all: Open) -> bool = self & all == all
}

func log_mode(is_new: bool) -> Open {
  var how = Open.write | .append
  if is_new { how |= .create }
  return how
}

test "flags" {
  expect log_mode(is_new: true).bits == 1089
  expect log_mode(is_new: true) & !Open.create == log_mode(is_new: false)
}
```

`!` gives an `Open`, so `if !how { … }` is an error and never a condition by accident. There is no annotation for flags and no type for them in the library. For `Style.bold | .italic` on an enum, the message names `Set`.

## 8 What each part of Mosaic does

| Part | How |
| --- | --- |
| **Library** | The signs of the numbers, dimensions, `Point`, `float2` to `float4`, `Instant` and `Lanes` are written down as `intrinsic func +(…)`. The code that is made stays as it is. So `mosaic docs` can show them, and traits find them. `Point.plus`, `Point.minus`, `Instant.plus`, `Instant.since`, and `add`, `bit_and` and the others of `Lanes` go, with certain fixes. Whole numbers in `Lanes` get no `+`: there it would wrap, and `+` on an `int` stops |
| **IR, interpreter, C, shaders** | A call, or a call through a trait. In C, a chain of such calls takes 0.97 to 1.04 times as long as the same written by hand (measured) |
| **JavaScript** | A body that is one expression is put in place of the call. Without that it takes 1.4 to 1.7 times as long, because each result is an object (measured, in Node) |
| **Prover** | Enters the function like any other |
| **`mosaic docs Money`** | Begins with the signs, and so does `mosaic docs px`: `a * n   Money, int64 -> Money   also n * a`. Today `mosaic docs Point` doesn't say that `Point` has a `+` |
| **Editor** | Shows the function when the pointer rests on a sign, and goes to it. Such a sign has its own kind of color |

## 9 Messages

Everything that `type.operator` says today stays: 10 of 17 wrong pairs that were tried have a help or a repair of their own, such as `concat`, `float(n)` and `2px`. New are:

| Code | Words, and help |
| --- | --- |
| `type.operator` | "`*` doesn't work between two `Meters`". Help: "`Meters` has `a + b`, `a * float`, `a / Meters` and `a / Duration`" |
| | for `1 - z`: "`Complex` has no `-` with a number in front". Help: "`-z + 1`" |
| | for a `T` without a bound: "ask for it: `<T: Summable>`", with the import |
| | for `\|`, `&` and `^` on two `bool`s: `\|\|`, `&&` and `!=`. Certain fix. On an enum without payloads: "a `Set<Style>` holds several of them: `[.bold, .italic]`" |
| `operator.shape` | "`+` has one operand behind the sign; the one before it is `self`". For `static func +(a: Money, b: Money)`, certain fix: `func +(other: Money)`, with `self` for `a` and `other` for `b` in the body |
| | for `mutating func +`: "`a += b` already changes `a`, and comes from `+`" |
| | for a result or an operand that isn't allowed: "`+` gives a `Money` or an `int64`, and this one gives a `string`" |
| `operator.sign` | "`+=` can't be defined, because it follows from `+`". "`==` can't be defined: two values are equal if all their parts are". "`<` comes from `extend Money: Comparable`". For `<<`, `[]` and others: "give the function a name" |
| `operator.twice` | "`Money` has `*` for a number already, and a literal couldn't choose between two". For a pair such as `n * v`: "`n * v` already means `v * n`" |
| `operator.foreign` | "`Color` is declared in another package, so its signs are, too". Help: "give the function a name" |
| `operator.lost_part` (warning) | "`+` never looks at `currency` of `other`, so the sum silently has that of the left side". For a sign between two values of one struct. Of 38 functions like `plus` in the programs, it would find one, and rightly (counted by script) |
| `name.unknown`, for `Add`, `Mul` and the like, and `syntax.expected` for `operator func plus` and `__add__` | "an operator is a function with the sign as its name: `func +(other: Money) -> Money`" |
| `syntax.operator`, for `~` | "there is no `~`; `!` flips the bits". Certain fix. Today it teaches `x ^ -1`, which is wrong for unsigned numbers |
| `syntax.operator`, for `>>>` | "`>>` fills with zeros if the number is unsigned". Certain fix: `x.to_bits() >> 2` for an `int`, `x >> 2` for a `uint32` |
| `int.shift`, now also while compiling | "a `uint8` has 8 bits, so `<< 9` always stops" |

## 10 Left out

| | Why |
| --- | --- |
| **`[ ]`** for one's own types | Reading is easy, changing isn't: `m[0, 2] += 1` needs a second function, or a function whose body names a place. With the second, `items[row * columns + column]` accepts a column that is too large and changes the next row. A `List` of rows, or `m.at(row, column)` and `m.set(…)`, do it until lent parts are built |
| `<<` and `>>` | [Section 1](#1-which-signs) |
| `+` with a third type as its result, as `Date + Time` would have | A function with a name does it. Allowing it later breaks nothing |
| `Date + Duration` | Is a day 24 hours? `plus_days` says it |
| `+` on lists, `\|` on sets | `concat` and `union`. A copy of a list should be seen |
| `reversed_bits`, `reversed_bytes` | The order of bytes belongs to `std.binary`. Nobody has asked for the other |
| `Flags<E>`, numbers for the cases of an enum | [Section 7](#7-flags) |
| Signs with `needs` or `async` | Nobody would see that `a + b` asks a server |

## 11 Order of building

*Small*, *medium* and *large* as in [cores.md 19](cores.md#19-order-of-building).

| | Step | What it touches | Size |
| --- | --- | --- | --- |
| 1 | **The order of `&`, `^` and `\|`**, before the first release, because it changes what a program computes. With it `\|=` and the others, and the messages for `~`, `>>>` and `\|` on a `bool` | `mosaic_syntax`, `mosaic_check`, `editors/`, chapters 2, 3 and 5 | small |
| 2 | The members for bits, and wrong shifts while compiling | `std`, `mosaic_check`, `mosaic_interp`, `mosaic_c`, `mosaic_js`, `mosaic_shader`, `mosaic_prove` for the range of the results | medium |
| 3 | A sign as the name of a function: parser, forms of other languages, formatter, grammars for editors | `mosaic_syntax`, `editors/` | small |
| 4 | Rules, the lookup in front of today's messages, literals, bounds, `extend` with a sign that is there already | `mosaic_check`, `mosaic_ir` for traits on built-in types, chapters 5 and 7 | medium |
| 5 | Signs in the library, `Summable` with `+`, and the 324 calls of `.plus(` and `.minus(` in the programs of this repository by `mosaic fix` | `std`, `examples` | medium |
| 6 | Bodies in place of calls on pages, stops that name the program first, `docs`, the editor, `operator.lost_part`, signs in the random programs, the skill | `mosaic_js`, `mosaic_interp`, `mosaic_tools`, `mosaic_lsp`, `mosaic_fuzz`, `skills` | medium |

Steps 1 and 2 don't wait for the others. `[ ]` can follow after lent parts, step 7 of [low-level.md](low-level.md#10-order-of-building).

The skill gets two lines: "`func +(other: T)` only for signs that one would write on paper", and "`+=` comes by itself, `!x` flips bits, `n * v` is `v * n`".

## 12 What changes in other documents

| Where | Now | Then |
| --- | --- | --- |
| [language.md](language.md) 3, "Several numbers at once" | "No other struct has operators, and none can be declared: whoever reads `a + b` knows what it does" | Declared as in section 3. What it does is one function of the left type, without effects |
| language.md 4, table of precedence, level 7 | `\| ^ &` alike | Three levels: `\|`, then `^`, then `&` |
| language.md 5, assignments | `+= -= *= /= %=` | And `\|= &= ^= <<= >>=` |
| [additions.md](additions.md) 696 | "One's own types still have no operators" | They have |
| [low-level.md](low-level.md) 5, "Small things that belong to it" | Bits | Here. `to_bits` also for signed whole numbers, `uint8.wrapping(x)` is new, and `key.hash()` stays there |
| Specification | "None can be declared" in chapter 5 | Section 3 of this document. The members of an `extend` in chapter 7, `extend` with a trait in chapter 4 |

## 13 Not known

- How long the messages take to be right. The rules were tried with a script, on ten programs.
- Whether agents give a type every sign "for completeness". The guide says not to, and nothing stops them.
- `a += b` on a big value copies it, unless the compiler hands its memory over at the last use. That isn't designed.
- `a * b` can hide a loop over a million items, more than a name does.
- Functions for 64 bits on a page, and own signs in shaders, weren't measured.

## 14 Decisions to look at

Each is decided as written above.

1. **`+` can't give a third type.** *Recommended*: whoever reads `a + b` knows one of two types comes out. It can be loosened later, and not tightened. The price: `Date + Time` needs a name.
2. **The order of `&`, `^` and `|` changes now.** *Recommended*: no program here changes, and today's difference is silent. The price: none before the first release.
3. **`plus`, `minus`, `since` and `add` of the library go.** *Recommended*: one way to write each thing, and `mosaic fix` changes the calls. The price: who follows a tutorial of today sees a message.
