//! `type`, `number`, `generic`, `json`, `trait` and `refine`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "generic.bound",
        "A type lacks a trait that is asked for",
        "A type parameter such as `<T: Comparable>` only takes types that have the trait. Give the type the trait with `extend`, or use another type.",
        r#"
struct Track { title: string }

func newer<T: Comparable>(a: T, b: T) -> T = max(a, b)
func pick(a: Track, b: Track) -> Track = newer<Track>(a, b)
"#,
        r#"
struct Track { title: string }

extend Track: Comparable {
  func compare(other: Track) -> Order = title.compare(other.title)
}

func newer<T: Comparable>(a: T, b: T) -> T = max(a, b)
func pick(a: Track, b: Track) -> Track = newer<Track>(a, b)
"#,
    ),
    error(
        "generic.infinite",
        "A generic function, component or type never stops growing",
        "Generic code is made once for every type it is used with. Here each use needs another one with a larger type, so this would never end. Take the type parameter as it is.",
        r#"
func depth<T>(value: T, left: int) -> int = if left == 0 { 0 } else { depth([value], left - 1) + 1 }
func three() -> int = depth("a", 3)
"#,
        r#"
func depth<T>(value: T, left: int) -> int = if left == 0 { 0 } else { depth(value, left - 1) + 1 }
func three() -> int = depth("a", 3)
"#,
    ),
    error(
        "generic.missing",
        "A type lacks a trait that is needed here",
        "What is used here asks for a trait, such as `Equatable` for `contains` or `Hashable` for the key of a map, and this type doesn't have it. Functions and views have none of them.",
        r#"
func has(actions: List<() -> int>, action: () -> int) -> bool = actions.contains(action)
"#,
        r#"
func has(names: List<string>, name: string) -> bool = names.contains(name)
"#,
    ),
    error(
        "json.same_name",
        "Two fields would have the same name in JSON",
        "With `names`, a field such as `line_2` is written as `line2`. If the type has a field `line2` as well, nobody could tell them apart when the text is read. So rename one of them, or leave out `names`.",
        r#"
import std.json

struct Address { line2: string, line_2: string }

func saved(address: Address) -> string = json.encode(address, names: .camel)
"#,
        r#"
import std.json

struct Address { line2: string, line3: string }

func saved(address: Address) -> string = json.encode(address, names: .camel)
"#,
    ),
    error(
        "json.two_rests",
        "Two fields would get what a struct doesn't know",
        "A field with the type `json.Rest` gets every name of a JSON object that no other field has. With two of them, nobody could say which one gets a name. So a struct that is read or written has one at most.",
        r#"
import std.json

struct Settings { theme: string, rest: json.Rest, unknown: json.Rest }

func saved(settings: Settings) -> string = json.encode(settings)
"#,
        r#"
import std.json

struct Settings { theme: string, rest: json.Rest }

func saved(settings: Settings) -> string = json.encode(settings)
"#,
    ),
    error(
        "number.range",
        "The number is too large for its type",
        "Every integer type has a smallest and a largest value: an `int` goes from -2147483648 to 2147483647, and a `uint8` from 0 to 255. Use a larger type, such as `int64`.",
        r#"
const people: int = 8_000_000_000
"#,
        r#"
const people: int64 = 8_000_000_000
"#,
    ),
    warning(
        "list.negative",
        "A position is counted from the end",
        "The first item of a list and the first character of a text are at 0, and a negative number is outside. In Python and in `slice` of JavaScript it counts from the end. Here that is written out, `xs[xs.count - 1]`. `xs.last` gives the last item, or `none` if the list is empty.",
        r#"
func newest(names: List<string>) -> string = names[-1]
"#,
        r#"
func newest(names: List<string>) -> string = names[names.count - 1]
"#,
    ),
    warning(
        "number.whole_share",
        "The share of two whole numbers has no fraction",
        "A division of two whole numbers gives a whole number, as `7 / 2` is `3`. So `done / count` is `0` as long as anything is missing, and `done / count * 1x` is 0% or 100%, but nothing between them. `Ratio.of(done, count)` is the share. To count whole percents, write `done * 100 / count * 1%`.",
        r#"
func share(done: int, count: int) -> Ratio = done / count * 1x
"#,
        r#"
func share(done: int, count: int) -> Ratio = Ratio.of(done, count)
"#,
    ),
    error(
        "refine.unproved",
        "It isn't certain that the value fits the type",
        "A refinement type has a condition, and a value goes into it only if the condition follows from what is known at this place: from constants, from the types, and from the `if`s around it. Ask with an `if`, keep the value in its range with `clamp`, or use `from`, which gives an optional.",
        r#"
type Percent = int where self >= 0 && self <= 100

func done(part: int, all: int) -> Percent = part * 100 / all
"#,
        r#"
type Percent = int where self >= 0 && self <= 100

func done(part: int, all: int) -> Percent = (part * 100 / all).clamp(0, 100)
"#,
    ),
    error(
        "trait.foreign",
        "Neither the type nor the trait is from this package",
        "A package can give a type a trait if one of the two is its own. Otherwise two packages could do so in different ways. Put the value into a struct of your own.",
        r#"
import std.drawing.{Point}

extend Point: Describable {
  func describe() -> string = "$x, $y"
}
"#,
        r#"
import std.drawing.{Point}

struct Place { point: Point }

extend Place: Describable {
  func describe() -> string = "${point.x}, ${point.y}"
}
"#,
    ),
    error(
        "trait.missing_member",
        "The members don't match the trait",
        "An `extend` with a trait has every type, constant and function of the trait, with the same parameters and result, and no others. What has a default there can be left out. Members that don't belong to the trait go into an `extend` without one.",
        r#"
struct Track { title: string }

extend Track: Describable {
}
"#,
        r#"
struct Track { title: string }

extend Track: Describable {
  func describe() -> string = title
}
"#,
    ),
    error(
        "trait.cycle",
        "The trait or the type needs itself",
        "A trait can't ask for itself, neither with a trait above it nor with a trait of its types, because then nothing could have it. What an `extend` gives for a type of a trait can't need itself either. For values that contain others of their kind, a function that gives a `List<Self>` does.",
        r#"
trait Tree {
  type Child: Tree
  func children() -> List<Child>
}
"#,
        r#"
trait Tree {
  func children() -> List<Self>
}
"#,
    ),
    error(
        "trait.overlap",
        "The type has the trait twice",
        "A type can have a trait only once, so that it is clear which function is meant. Remove one of the two.",
        r#"
struct Track { title: string, year: int }

extend Track: Describable {
  func describe() -> string = title
}

extend Track: Describable {
  func describe() -> string = "$title, $year"
}
"#,
        r#"
struct Track { title: string, year: int }

extend Track: Describable {
  func describe() -> string = "$title, $year"
}
"#,
    ),
    warning(
        "trait.parameter",
        "What follows from the type is no type parameter",
        "A type has a trait once, because it can't have two functions with the same name. So whatever differs between the types that have the trait follows from the type, and belongs into the trait: `type Item` there, `type Item = string` in the `extend`, and `S.Item` where it is used. Otherwise everything that has to do with the trait names one more type parameter. Only a trait whose functions are all signs needs one, because a type can have `*` for several operands.",
        r#"
trait Source<Item> {
  mutating func next() -> Item?
}

func first<S: Source<Item>, Item>(of: S) -> Item? {
  var source = of
  return source.next()
}
"#,
        r#"
trait Source {
  type Item
  mutating func next() -> Item?
}

func first<S: Source>(of: S) -> S.Item? {
  var source = of
  return source.next()
}
"#,
    ),
    error(
        "trait.unclear_type",
        "Two traits have a type with this name",
        "A type parameter with two traits that both have a type `Key` has two of them, so `T.Key` could mean either. A type parameter of its own gives one of them a name, and is found by itself when the function is called.",
        r#"
trait Stored { type Key; func stored() -> Key }
trait Cached { type Key; func cached() -> Key }

func key<T: Stored + Cached>(of: T) -> T.Key = of.stored()
"#,
        r#"
trait Stored { type Key; func stored() -> Key }
trait Cached { type Key; func cached() -> Key }

func key<K, T: Stored<Key = K> + Cached>(of: T) -> K = of.stored()
"#,
    ),
    error(
        "type.alias_cycle",
        "The type is defined by itself",
        "An alias is another name for a type, so it can't stand for itself, directly or through others. A type that holds values of its own kind is a `struct` or an `enum`.",
        r#"
type Tree = List<Tree>
"#,
        r#"
struct Tree { children: List<Tree> }
"#,
    ),
    error(
        "type.arguments",
        "The wrong number of type arguments",
        "A generic type is written with a type for each of its parameters: `List<int>`, `Map<string, int>`. Other types have none.",
        r#"
func count(names: Map<string>) -> int = names.count
"#,
        r#"
func count(names: Map<string, int>) -> int = names.count
"#,
    ),
    error(
        "type.conversion",
        "The type can't be made from this value",
        "Calling a type only converts what fits without loss: `float(3)`, `int64(3)`. Where something can be lost, say how: `round`, `floor`, `ceil` and `truncate` make an `int` of a `float`, `int.from` gives `none` for what doesn't fit, `to_float32` takes the nearest `float32`, and `int.parse` reads a text.",
        r#"
func stars(rating: float) -> int = int(rating)
"#,
        r#"
func stars(rating: float) -> int = rating.round()
"#,
    ),
    error(
        "type.duplicate_member",
        "Two members have the same name",
        "Every member of a type needs its own name. Structs already have `with`, and enums whose cases hold nothing have `all` and `name`.",
        r#"
struct Track {
  title: string
  func title() -> string = "?"
}
"#,
        r#"
struct Track {
  title: string
  func heading() -> string = "“$title”"
}
"#,
    ),
    error(
        "type.infinite",
        "The type contains itself",
        "Every value of this type would hold another one, without an end. Make the inner one optional, or put it into a list.",
        r#"
struct Comment { text: string, answer: Comment }
"#,
        r#"
struct Comment { text: string, answers: List<Comment> }
"#,
    ),
    error(
        "type.mismatch",
        "The value has another type than expected",
        "The place where the value goes decides which type it needs: a parameter, a property, a result or a variable with a type. Few types turn into others by themselves, such as `int` into `float`. The message names both types and, where there is one, a way from one to the other.",
        r#"
func heading(count: int) -> string = count
"#,
        r#"
func heading(count: int) -> string = "$count tracks"
"#,
    ),
    error(
        "type.missing_else",
        "The `if` gives no value when its condition doesn't hold",
        "An `if` is a value only if it has an `else`. Say what the value is otherwise.",
        r#"
func label(count: int) -> string = if count == 0 { "Nothing here" }
"#,
        r#"
func label(count: int) -> string = if count == 0 { "Nothing here" } else { "$count tracks" }
"#,
    ),
    error(
        "type.no_join",
        "The values have no type in common",
        "The branches of an `if`, the arms of a `match` and the parts of a list become one value, so they need one type. Convert one of them, or write down the type that is wanted.",
        r#"
func f(ok: bool) -> string {
  let size = if ok { 1 } else { "none" }
  return "$size"
}
"#,
        r#"
func f(ok: bool) -> string {
  let size = if ok { "1" } else { "none" }
  return "$size"
}
"#,
    ),
    error(
        "type.not_a_type",
        "The name isn't a type",
        "A trait says what a type can do, and a component makes views. Neither is the type of a value. For any type with a trait, write a type parameter: `func show<T: Describable>(value: T)`. A view has the type `View`.",
        r#"
func show(value: Describable) -> string = value.describe()
"#,
        r#"
func show<T: Describable>(value: T) -> string = value.describe()
"#,
    ),
    error(
        "type.not_comparable",
        "The values have no order",
        "`<`, `<=`, `>` and `>=` work on numbers, lengths, texts, characters and tuples of these. Other types get an order by `extend T: Comparable` with a function `compare`.",
        r#"
struct Track { year: int }

func older(a: Track, b: Track) -> bool = a < b
"#,
        r#"
struct Track { year: int }

func older(a: Track, b: Track) -> bool = a.year < b.year
"#,
    ),
    error(
        "type.not_describable",
        "The value has no text",
        "Numbers, lengths, texts, characters and `bool` can stand in a text. For an optional, say what is shown without a value: `${name ?? \"nobody\"}`. A type of your own gets a text by `extend T: Describable` with a function `describe`.",
        r#"
struct Track { title: string }

func playing(track: Track) -> string = "Now: $track"
"#,
        r#"
struct Track { title: string }

func playing(track: Track) -> string = "Now: ${track.title}"
"#,
    ),
    error(
        "type.not_equatable",
        "The values can't be compared",
        "Functions and views can't be asked whether they are equal, and so can't structs that hold one. Compare the part that tells them apart, such as an `id`.",
        r#"
struct Action { id: int, run: () -> int }

func same(a: Action, b: Action) -> bool = a == b
"#,
        r#"
struct Action { id: int, run: () -> int }

func same(a: Action, b: Action) -> bool = a.id == b.id
"#,
    ),
    error(
        "type.not_iterable",
        "`for` can't go through this",
        "`for` goes through lists, sets, maps, ranges and the characters of a text. For an optional, use `if let`.",
        r#"
func sum(n: int) -> int {
  var total = 0
  for i in n { total += i }
  return total
}
"#,
        r#"
func sum(n: int) -> int {
  var total = 0
  for i in 0..<n { total += i }
  return total
}
"#,
    ),
    error(
        "type.not_optional",
        "The value is always there",
        "`??` and `?.` are for values that may be `none`. This one never is, so they do nothing. Remove them.",
        r#"
func shown(title: string) -> string = title ?? "Untitled"
"#,
        r#"
func shown(title: string?) -> string = title ?? "Untitled"
"#,
    ),
    error(
        "type.operator",
        "The operator doesn't work on these types",
        "Both sides of an operator have the same type, except that lengths and points can be multiplied by numbers. A struct or an enum of your own has the operators that it declares: `func +(other: Money) -> Money`. Nothing is converted on the way: write `float(count) * 1.5`. Something goes into a text by `\"$count tracks\"`, and two lists are joined with `concat`.",
        r#"
func label(count: int) -> string = "Tracks: " + count
"#,
        r#"
func label(count: int) -> string = "Tracks: $count"
"#,
    ),
    error(
        "type.optional",
        "The value may be missing",
        "A `T?` holds a `T` or `none`, so it can't be used like a `T`. `x ?? other` puts something in place of `none`, `x?.name` gives `none` if there is no `x`, and `if let value = x { … }` runs only if there is one.",
        r#"
struct Track { title: string }

func title(track: Track?) -> string = track.title
"#,
        r#"
struct Track { title: string }

func title(track: Track?) -> string = track?.title ?? "Nothing playing"
"#,
    ),
    error(
        "type.parameters",
        "The lambda has another number of parameters",
        "What a lambda is given to decides how many values it gets. Use `_` for one that isn't needed. Only a tuple can be taken by one parameter or by one for each of its parts.",
        r#"
func sum(numbers: List<int>) -> int = numbers.fold(0, n => n)
"#,
        r#"
func sum(numbers: List<int>) -> int = numbers.fold(0, (sum, n) => sum + n)
"#,
    ),
    error(
        "type.range",
        "Only a range of integers can be a list",
        "There is a next number after 1, but none after 1.5 or `'a'`, so such a range can only be used to ask whether something is in it. Count with integers, and compute the values from them.",
        r#"
func steps() -> List<float> = (0.0..1.0).map(x => x * 2.0)
"#,
        r#"
func steps() -> List<float> = (0..10).map(i => float(i) / 10.0)
"#,
    ),
    error(
        "type.too_large",
        "The type has too many parts",
        "A tuple of two tuples has the parts of both. So a few steps that each put the last value into a tuple twice lead to types of enormous size. A `struct` without type parameters counts as one part, whatever it holds.",
        r#"
func f() -> int {
  let a = (1, 2, 3, 4, 5, 6, 7, 8)
  let b = (a, a, a, a, a, a, a, a)
  let c = (b, b, b, b, b, b, b, b)
  let d = (c, c, c, c, c, c, c, c)
  return d.0.0.0.0
}
"#,
        r#"
struct Row { a: int; b: int; c: int; d: int }
func f() -> int {
  let a = Row(a: 1, b: 2, c: 3, d: 4)
  let b = [a, a, a, a, a, a, a, a]
  let c = [b, b, b, b, b, b, b, b]
  let d = [c, c, c, c, c, c, c, c]
  return d[0][0][0].a
}
"#,
    ),
    error(
        "type.tuple_index",
        "The tuple has no such part",
        "The parts of a tuple are counted from 0, so a pair has `.0` and `.1`.",
        r#"
func second(pair: (string, int)) -> int = pair.2
"#,
        r#"
func second(pair: (string, int)) -> int = pair.1
"#,
    ),
    error(
        "type.unknown",
        "The type can't be found out",
        "An empty list, `none`, `.name` and the parameters of a lambda get their type from the place where they stand, and nothing says it here. Write the type down.",
        r#"
func names() -> List<string> {
  var found = []
  found.push("Ana")
  return found
}
"#,
        r#"
func names() -> List<string> {
  var found: List<string> = []
  found.push("Ana")
  return found
}
"#,
    ),
    error(
        "type.unknown_implied",
        "The type has no such member",
        "`.name` means a case, a constant or a static function of the type that is expected here, and this type has none with the name.",
        r#"
enum Phase { case work, case rest }

func first() -> Phase = .wrok
"#,
        r#"
enum Phase { case work, case rest }

func first() -> Phase = .work
"#,
    ),
    error(
        "type.unknown_member",
        "The value has no such member",
        "The type of the value has no field, computed value or function with this name. Constants and static functions belong to the type, as in `Date.parse(text)`, and everything else to its values. The message suggests names that are close.",
        r#"
struct Track { title: string }

func shown(track: Track) -> string = track.titel
"#,
        r#"
struct Track { title: string }

func shown(track: Track) -> string = track.title
"#,
    ),
    error(
        "type.void",
        "There is no value",
        "A function without a result gives nothing that could be kept or passed on. Call it in a line of its own.",
        r#"
func double(numbers: List<int>) -> List<int> {
  var all = numbers
  let longer = all.append(numbers)
  return longer
}
"#,
        r#"
func double(numbers: List<int>) -> List<int> {
  var all = numbers
  all.append(numbers)
  return all
}
"#,
    ),
    error(
        "type.whole_division",
        "The division has lost its rest",
        "A division of two whole numbers gives a whole number, as `7 / 2` is `3` and `2 / 3` is `0`. Where a `float` or a share is expected, and beside a `float`, the rest is nearly always wanted. So make both sides `float` before they are divided. If the whole number is meant, as for the row of a grid, write `float(index / columns)`.",
        r#"
func strength(i: int, count: int) -> float = 1.0 - 0.85 * (i / count)
"#,
        r#"
func strength(i: int, count: int) -> float = 1.0 - 0.85 * (float(i) / float(count))
"#,
    ),
];
