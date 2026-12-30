//! `enum`, `module`, `import`, `export`, `extend`, `name` and `naming`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "list.outside",
        "This position isn't in a list of this length",
        "`float32[4]` has four items, at the positions 0 to 3. Its type says so, and an index that is written as a number is compared with that. Without a known length, the same mistake stops the program.",
        r#"
func last(corner: float32[4]) -> float32 = corner[4]
"#,
        r#"
func last(corner: float32[4]) -> float32 = corner[3]
"#,
    ),
    error(
        "type.fixed",
        "A list can't have this length, or not of these items",
        "In `float32[16]`, the number of items is written as a whole number, and the type of the items is known. For any number of items, or items of a type parameter, there is `List<T>`.",
        r#"
struct Grid<T> { cells: T[9] }
"#,
        r#"
struct Grid<T> { cells: List<T> }
"#,
    ),
    error(
        "binary.type",
        "This type has no fixed size in bytes",
        "`encode`, `decode` and `Reader` of `std.binary` take what has the same size for every value: numbers, `bool`, enums with numbers, and structs and tuples of these. A text or a list has none, so formats write its length before it. More than 2147483647 bytes are too many, because an `int` counts them.",
        r#"
import std.binary.{encode, Bytes}

struct Track { id: uint32; title: string }

func save(track: Track) -> Bytes = encode(track, order: .little)
"#,
        r#"
import std.binary.{encode, Bytes}

struct Head { id: uint32; length: uint16 }
struct Track { id: uint32; title: string }

func save(track: Track) -> Bytes {
  let title = track.title.to_bytes()
  var out = encode(Head(track.id, length: uint16.from(title.count) ?? 0), order: .little)
  out.append(title)
  return out
}
"#,
    ),
    error(
        "enum.number",
        "A case lacks its number, or can't have the one it has",
        "Every case of an enum has a number, or none has. Nothing is counted on, because a new case in the middle would change all numbers behind it, and with them what files and other programs mean. No number stands twice, and a case that holds something has none.",
        r#"
enum Message: uint8 { case hello = 1, case bye, case data = 5 }

const first: Message = .hello
"#,
        r#"
enum Message: uint8 { case hello = 1, case bye = 2, case data = 5 }

const first: Message = .hello
"#,
    ),
    error(
        "export.private_member",
        "Only the module of this member knows it",
        "`private` keeps a member to its module, which can change it without breaking others. Use what the module offers instead, or add a function there.",
        r#"
// file: main.mos
import counter.{Counter}

export func seen(counter: Counter) -> int = counter.count
// file: counter.mos
export struct Counter {
  private count: int = 0

  mutating func add() { count += 1 }
}
"#,
        r#"
// file: main.mos
import counter.{Counter}

export func seen(counter: Counter) -> int = counter.total()
// file: counter.mos
export struct Counter {
  private count: int = 0

  mutating func add() { count += 1 }
  func total() -> int = count
}
"#,
    ),
    error(
        "export.private_type",
        "Something exported shows a type that isn't",
        "Whoever uses an exported item also meets the types in its signature, so these are exported too. Write `export` in front of the type, or keep the item to yourself.",
        r#"
struct Track { title: string }

export func first(tracks: List<Track>) -> Track? = tracks.first
"#,
        r#"
export struct Track { title: string }

export func first(tracks: List<Track>) -> Track? = tracks.first
"#,
    ),
    error(
        "extend.clash",
        "The type already has a member with this name",
        "A member that is added must not hide one that is there. Give it another name.",
        r#"
extend string {
  func trim() -> string = replace(" ", "")
}
"#,
        r#"
extend string {
  func without_spaces() -> string = replace(" ", "")
}
"#,
    ),
    error(
        "extend.type",
        "This type can't be extended",
        "Members can be added to structs, enums, and the types of the library, such as `int`, `string` and `List<T>`, but not to functions, tuples and views. Write a function that takes the value, or put it into a struct.",
        r#"
extend (int, int) {
  func sum() -> int = self.0 + self.1
}
"#,
        r#"
func sum(pair: (int, int)) -> int = pair.0 + pair.1
"#,
    ),
    error(
        "import.not_exported",
        "The module keeps this to itself",
        "Other modules only see what has `export` in front of it.",
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
func double(n: int) -> int = n * 2
"#,
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "import.unknown_item",
        "The module has nothing with this name",
        "The message names what is close to it in the module.",
        r#"
// file: main.mos
import numbers.{duoble}

export func four() -> int = duoble(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
    ),
    error(
        "import.unknown_module",
        "There is no such module",
        "The path of a module is that of its file below the source folder, with dots: `cards/track_row.mos` is `cards.track_row`. A path can also start with a dependency from `mosaic.toml`, or be a standard module such as `json`. Components, types and services of the library need no import.",
        r#"
// file: main.mos
import number.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
"#,
    ),
    warning(
        "import.unused",
        "The import isn't used",
        "Nothing in this file uses the name. Remove it, so that it is clear what the file depends on.",
        r#"
// file: main.mos
import numbers.{double, triple}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
export func triple(n: int) -> int = n * 3
"#,
        r#"
// file: main.mos
import numbers.{double}

export func four() -> int = double(2)
// file: numbers.mos
export func double(n: int) -> int = n * 2
export func triple(n: int) -> int = n * 3
"#,
    ),
    error(
        "module.name",
        "The file can't be imported by this name",
        "The path of a file is the name of its module, so folders and files are named like everything else: with lower-case letters, digits and `_`, and not with a word of the language. Rename the file.",
        r#"
// file: main.mos
export func one() -> int = 1
// file: Track-Row.mos
export func two() -> int = 2
"#,
        r#"
// file: main.mos
export func one() -> int = 1
// file: track_row.mos
export func two() -> int = 2
"#,
    ),
    error(
        "name.duplicate",
        "The name is already taken",
        "A name means one thing in a module, and one thing in a block. An inner block may use a name again.",
        r#"
func size() -> int = 1
func size(n: int) -> int = n
"#,
        r#"
func size(n: int = 1) -> int = n
"#,
    ),
    error(
        "name.not_a_value",
        "The name doesn't stand for a value",
        "Types, components and modules aren't values. A component makes a view with `( )` or `{ }`, a struct a value with `( )`, and a module gives what is in it: `numbers.double`.",
        r#"
component Logo { Text("Mosaic") }

component Header { Row { Logo } }
"#,
        r#"
component Logo { Text("Mosaic") }

component Header { Row { Logo() } }
"#,
    ),
    error(
        "name.reserved",
        "The name belongs to a type",
        "Types such as `int`, `string`, `px` and `image` are known everywhere, so variables, parameters and items can't be called like them. Fields and other members can: they are written with a dot.",
        r#"
func wider(px: int) -> int = px * 2
"#,
        r#"
func wider(width: int) -> int = width * 2
"#,
    ),
    error(
        "name.self",
        "There is no `self` here",
        "`self` is the value that a function of a type is called on, or the component around the code. Functions of a module and static functions have none, so they need a parameter.",
        r#"
struct Track {
  title: string
  static func shown() -> string = self.title
}
"#,
        r#"
struct Track {
  title: string
  func shown() -> string = self.title
}
"#,
    ),
    error(
        "name.unknown",
        "Nothing has this name",
        "The name is neither declared around this place, nor in the module, nor imported, nor part of the library. The message suggests what was probably meant: a similar name, an import, or what the thing is called in Mosaic.",
        r#"
func double(number: int) -> int = nubmer * 2
"#,
        r#"
func double(number: int) -> int = number * 2
"#,
    ),
    warning(
        "name.unused",
        "Nothing uses the name",
        "A value was given a name, and nobody asks for it. Either something was forgotten, or the name isn't needed: then write `_` in its place, or remove the line. In a package with an `app`, which no other package uses, this is also said of declarations, of properties that no call gives, and of tokens. In others, it is said of declarations without `export` in a module that exports something.",
        r#"
func area(width: int, height: int) -> int {
  let size = width * height
  return width * width
}
"#,
        r#"
func area(width: int, height: int) -> int {
  let size = width * height
  return size
}
"#,
    ),
    error(
        "naming.case",
        "The name is written in another way",
        "Types, traits, components, themes, templates, layouts, drawings, gestures, platform views, apps and windows are written like `TrackRow`, and so is a service that is made with a call. Everything else is written like `track_row`. So a name shows what it stands for, and all code looks alike.",
        r#"
struct track_info { title: string }
"#,
        r#"
struct TrackInfo { title: string }
"#,
    ),
];
