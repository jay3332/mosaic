//! `operator`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "operator.foreign",
        "The signs of a type belong to its package",
        "`a + b` means the same in every file, so only the package that declares a type can give it signs. Give the function a name. If the other side is a type of your own, it can have the sign: `n * v` means `v * n`.",
        r#"
struct Vector { x: float }

extend float {
  func *(vector: Vector) -> Vector = Vector(vector.x * self)
}
"#,
        r#"
struct Vector {
  x: float

  func *(by: float) -> Vector = Vector(x * by)
}

func twice(vector: Vector) -> Vector = 2 * vector
"#,
    ),
    error(
        "operator.shape",
        "A function with a sign has one form",
        "What stands before the sign is `self`, and what stands behind it is the only parameter. `-` and `!` can have none, and then stand in front. Nothing is written before `func`, and there are no `needs`. Numbers, lengths and other dimensions, structs, enums and type parameters can stand beside a sign. `+`, `%`, `&`, `|` and `^` give the type of one of the two sides, and `-`, `*` and `/` can give another one. `a += b` comes from `+` by itself.",
        r#"
struct Money {
  cents: int

  static func +(a: Money, b: Money) -> Money = Money(a.cents + b.cents)
}
"#,
        r#"
struct Money {
  cents: int

  func +(other: Money) -> Money = Money(cents + other.cents)
}
"#,
    ),
    error(
        "operator.sign",
        "This sign can't be defined",
        "A type can have `+`, `-`, `*`, `/`, `%`, `&`, `|`, `^` and `!`. `+=` and the like follow from these. Two values are `==` if all their parts are. `<` and the others come from the trait `Comparable`. For everything else, give the function a name.",
        r#"
struct Money {
  cents: int

  func ==(other: Money) -> bool = cents == other.cents
}
"#,
        r#"
struct Money {
  cents: int

  func +(other: Money) -> Money = Money(cents + other.cents)
}

func same(a: Money, b: Money) -> bool = a == b
"#,
    ),
    error(
        "operator.twice",
        "Two functions fit the same use of a sign",
        "A type can have several functions for one sign if nothing fits two of them. Only one of them can take a number, because `2` could be any of them. An `extend` with a trait leaves out a sign that the type has already.",
        r#"
struct Money {
  cents: int

  func *(count: int) -> Money = Money(cents * count)
  func *(share: float) -> Money = Money((float(cents) * share).round())
}
"#,
        r#"
struct Money {
  cents: int

  func *(count: int) -> Money = Money(cents * count)
  func share(part: float) -> Money = Money((float(cents) * part).round())
}
"#,
    ),
    warning(
        "operator.lost_part",
        "A sign forgets a part of the other value",
        "`a + b` gives a value of the same type, and has a part of `a` in it without looking at the one of `b`. Nobody sees in `a + b` that this part is lost: a sum of euros and dollars would be in euros. Compare the parts first, or give the function a name that says what happens.",
        r#"
struct Money {
  cents: int
  currency: string

  func +(other: Money) -> Money = Money(cents + other.cents, currency)
}
"#,
        r#"
struct Money {
  cents: int
  currency: string

  func +(other: Money) -> Money {
    if currency != other.currency { panic("$currency and ${other.currency} don't add up") }
    return Money(cents + other.cents, currency)
  }
}
"#,
    ),
];
