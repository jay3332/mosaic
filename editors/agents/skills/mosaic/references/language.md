# The language

## Values

Assigning copies, so changing one list never changes another. `let` names a value; `var` and `state` are slots that can be assigned.

```mosaic
func demo() -> string {
  var names = ["Ana", "Ben"] // List<string>
  let ages = ["Ana": 31, "Ben": 28] // Map<string, int>
  names.push("Cleo")
  for i in names.indices { names[i] = names[i].upper() } // `for name in names` gives copies
  let age = ages["Ana"] ?? 0 // a map gives an optional
  let first = names.get(9) ?? "nobody" // names[9] would stop the program
  let point = (3, "three") // tuple: point.0, point.1
  return "$first is not ${age + 1}, and ${point.1} costs \$5"
}
```

| Type | Literals |
|---|---|
| `int` (32 bits, overflow stops the program), `int64`, `float` | `42`, `1_000_000`, `2.5` |
| `string`, `char`, `bool` | `"a $name and ${a + b}"`, `#"\d+ "$5""#` where nothing is special, `'x'`, `true` |
| `px`, `Ratio`, `fr`, `deg`, `Duration`, `ByteSize` | `12px`, `50%` or `1.5x`, `2fr`, `90deg`, `300ms`, `2s`, `5min`, `4kb` (also `b`, `mb`, `gb`; `1b * n` for a number `n`) |
| `Color`, `image` | `#1f2937`, `oklch(0.6, 0.2, 250.0)`; `asset("cat.png")`, `image.url("https://…")`; `asset.text("notes.md")` is the text of a file of the package, `asset.bytes("a.pdf")` its `Bytes`, `asset.names("notes")` the files in a folder. Paths are known while building: made of constants, and of a `for` or `map` over a constant, as `asset.names("photos").map(name => asset("photos/$name"))`; never of state or a property. A folder outside of the package gets a name in `mosaic.toml`, `[assets]` with `guide = "../docs/guide"`, and is then `asset.names("guide")`. Data that people write goes into a file: `const dishes: List<Dish> = asset.value("dishes.json")` reads JSON or TOML as `json.decode` does, while compiling, and an `image` field has the path of a picture seen from that file. A blog or a handbook is a folder with Markdown: `const posts: List<Document<Post>> = markdown.files("posts", at: name => "/blog/$name")` after `import std.markdown` and `import std.markdown.{Document, Markdown}`, where `struct Post { day: Date }` is what stands between `---` and `---` at the top of each file. A `Document` has `title`, `address`, `head`, `text`, `name`; links between the files and pictures beside them just work |
| `T?` | `none`, or any `T` |
| `List<T>`, `Set<T>`, `Map<K, V>` | `[1, 2]`, `["a": 1]`, `[:]` for an empty map |

Numbers don't mix: `float(count) * 1.5`, `16px * 2`, `40px / 8px` (a `float`), `x.round()` (an `int`). `a / b` of two `int`s cuts. Their share is `Ratio.of(done, count)`, which is 0% when `count` is 0; `Progress(label: "Done", value: .of(done, count))`. Operators also work on `Point` and on `float2`, `float3`, `float4` (`x`, `y`, `z`, `w`): `(a + b) * 0.5`. Your own structs have none; give them functions.
`px`, `deg` and `Duration` round to a step: `width.floor()` to whole pixels, `y.rounded(to: 8px)` to a grid, `time.ceil(to: 5min)`.

### Texts for people

`"$n"` is the plain form, for files, addresses and other programs. What people read comes from these, which write it as in their language. Never build it from pieces, as in `"€$price"` or `"$month/$day"`.

| | English |
|---|---|
| `n.text()`, `x.text(digits: 2)`, `n.compact()` | `1,234`, `2.50`, `1.2M` |
| `price.money("EUR")`, `share.text()` for a `Ratio` | `€12.50`, `45%` |
| `x.unit(.kilometer)`, `size.text()` for a `ByteSize` | `12.5 km`, `1.2 MB` |
| `day.text(.long)`, `day.weekday.text()`, `time.text()`, `moment.text(offset: offset)` | `December 24, 2026`, `Thursday`, `6:05 PM`, `Dec 24, 2026, 6:05 PM` |
| `first.text_to(last)`, `day.ago(today)`, `duration.text()` | `Dec 24 – 26, 2026`, `in 3 days`, `1 hr, 30 min` |
| `names.listed()` | `Ana, Ben, and Cleo` |

With `consume clock`, `clock.today` is the date where the person is. Views and `computed` can read it, and follow it after midnight. They can't ask for `clock.now()` or `clock.time()`, which stand still.

One and many are two whole sentences: `if n == 1 { "1 photo is new" } else { "${n.text()} photos are new" }`. `mosaic docs Date` shows the styles of dates.

## Functions and flow

```mosaic
func area(width: float, height: float = 1.0) -> float = width * height

func grade(points: int) -> string {
  if points < 0 { return "?" }
  let name = match points {
    case 90..100 => "A"
    case 75..<90 => "B"
    case n if n > 100 => "A+"
    case _ => "C"
  }
  return name
}

func first_even(numbers: List<int>) -> int? {
  for n in numbers {
    if n % 2 == 0 { return n }
  }
  return none
}
```

- One statement per line, or `;` between them, also in `{ … }` on one line: `when hovered { set opacity = 50%; set radius = 4px }`.
- Cases, arms, fields and the values of a theme have commas between them on one line, `match n { case 0 => 1, case _ => 2 }`, and nothing on lines of their own.
- `for (i, x) in xs.enumerated()`, `for (key, value) in map`, `0..<n` without `n` and `1..n` with it.
- Lambdas: `x => x * 2`, `(a, b) => a + b`, `() => 0`. One that gets a tuple can name its parts: `xs.enumerated().map((i, x) => "$i: $x")`.
- `let user = found else { return }` leaves when there is nothing. `if let user = found, user.active { … }`.
- `text.map(int.parse)` on a `string?` is an `int?`: there is only one "nothing", also when the function gives an optional itself.
- `xs.find_last(test)`, `Map.from(pairs)`, and `a.union(b)`, `a.intersection(b)`, `a.minus(b)`, `filter`, `map`, `any`, `all` of sets.
- `var random = Random(seed: 7)`, then `random.int(1, 6)`: the same numbers each time. The service `random` has others each time.
- Modules to import: `import std.csv` for `csv.decode(text)`, `csv.records(text)` (a map per row, by the first row) and `csv.encode(rows)`; `import std.paths` for `paths.join(folder, name)`, `name`, `stem`, `ending`, `folder`, `clean`, `between(folder, path)`, and `paths.inside(folder, path)` for names from others (`none` when it leads out); `import std.compression.{pack, unpack}` for gzip, `.zlib` and `.deflate`: `unpack(bytes)` gives a `Result`; `import std.hash.{sha256}`, also `hmac_sha256`, `is_same`, `sha1`, `crc32`, of `Bytes`: `sha256(text.to_bytes()).hex()`.
- Binary formats: `import std.binary.{Reader, decode, encode}`. `decode<Head>(bytes, order: .big)` gives a `Result<Head, BinaryError>`, `encode(head, order: .little)` gives `Bytes`; the order is always written. A struct has its fields one after the other without gaps. It works for numbers, `bool`, enums with numbers, and structs, tuples and fixed lists such as `uint8[4]` of these; a text or a list of any length needs its length written before it, and `encode_items(list, order: .big)` gives the bytes of its items. For one after the other: `var reader = Reader(bytes, order: .big)`, then `reader.read<Head>()?`, `reader.items<int16>(count)?`, `reader.skip(4)`, `reader.at`, `reader.left`.
- In a sorted list, `sorted.binary_search(item)` gives a position or `none`, and `sorted.partition_point(x => x < item)` the place where `item` belongs.
- `bytes.base64()`, `Bytes.from_base64(text)`, `bytes.hex()`, `Bytes.from_hex(text)`; `text.to_bytes()`, `string.from_bytes(bytes)`.
- `text?.count` is `none` when `text` is. `page?.count += 1` and `pages[id]?.lines.push(x)` do nothing without a value. `value?` at the end of an expression returns early with the `none` or the error.
- `??` is weaker than a comparison: `(items.last ?? 0.0) > 1.0`.
- `.value` of a `Result` is what is in `ok`, or `none`. `.or(x)` gives the value or `x`. For a `Result<void, E>` the arm is `case ok => …`.
- `match (before, after) { case (none, _) => …, case (.up, .down) | (.down, .up) => … }` takes several values at once.
- A value that needs several statements: `run(() => { … return x })`.
- List tools: `map filter find any all count_where fold sum join sorted(by: x => x.name) reversed take drop take_while enumerated zip grouped min_by unique chunked compact_map concat insert(x, at: 0) remove_where`. `mosaic docs List` shows all.

## Your own types

```mosaic
struct Track {
  id: int
  title: string
  length: Duration = 0s
  computed minutes: float = length / 1min
  func label() -> string = "$title (${length.text()})"
}

enum Step {
  case address
  case payment(card: string)
  case done
}

func describe(step: Step, track: Track) -> string = match step {
  case address => track.label()
  case payment(card) => "Card ending in ${card.slice(card.count - 4)}"
  case done => "Done"
}
```

- Make one with `Track(id: 1, title: "Intro")`, and a changed copy with `track.with(title: "Outro")`. `mutating func` may change the fields.
- `.done` where the type is known, `Step.done` elsewhere. `step is .payment` tests a case, and `if let .payment(card) = step { … }` takes it apart.
- A line that begins with a dot goes on with the line above, so write `return .done` at the end of a block.
- `match` on an optional enum has the plain cases and `case none => …`.
- Prefer one enum over several flags: a `Step` can't be "loading" and "failed" at once.
- An enum without values in its cases has a list of them, `Weekday.cases`, and `day.name`.
- For numbers of a file or protocol: `enum Kind: uint8 { case hello = 1, case bye = 2 }`. Then `kind.number` is a `uint8`, and `Kind.from(7)` a `Kind?`. Every case has a number, or none has.
- A function that changes what its caller has: `func add_all(from: List<int>, mutating into: List<int>)`, called as `add_all([2, 3], into: &all)`. After `&` stands a `var`, a `state`, a field, an item or a part of a list. Use it for two results in place or for rows of large lists; everywhere else give the new value back. Not for `async` functions, lambdas or traits.
- A part of a list is `xs[a..<b]`, which stops outside of the list, or `xs.slice(a, b)`, which takes what is there. `xs[a..<b] = ys` changes as many items as `ys` has, and `xs[a..<b].swap(0, 1)` works too. A text only has `slice`.
- Signs for a type of your own: `func +(other: Money) -> Money = Money(cents + other.cents)` in it, only for signs that one would write on paper. `a += b` comes by itself, `n * v` means `v * n`, `func -() -> Money` stands in front. Moments and points have them: `clock.now() - began`, `at + step`. Generic code asks for signs with `import std.num.{Add, Subtract, Multiply, Divide, Summable}`: `<T: Add + Multiply<float, Output = T>>`. A type with `func +` gets it with `extend Money: Add {}`, and `items.sum()` needs `extend Money: Summable { const zero = Money(0) }` too
- `extend Track { func shout() -> string = title.upper() }` adds to any type. `extend Track: Comparable { func compare(other: Track) -> Order = id.compare(other.id) }` implements a trait.
- A trait has functions, constants and types: `trait Source { type Item; const name: string; mutating func next() -> Item? }`. The `extend` says `type Item = string` and `const name = "words"`. Then `S.Item` and `S.name` belong to a type parameter `S: Source`. `type Output = Self` and `trait Scaled<By = Self>` are defaults, and a bound can ask for more: `S: Source<Item = int>`, `S: Source<Item: Hashable>`. What the implementation decides goes there, not into `trait Source<T>`. No `where` and no `::`.
- `trait Ranked: Named` can only be given to what has `Named`, and `T: Ranked` has both. A trait is no type of a value: for a list of different kinds, write an `enum`.
- `key.hash()` is an `int` for every value that can be the key of a map, the same on every target, for tables of your own: `struct Table<K: Hashable> { … }`. No type can define it for others.
- `private` keeps a field or function to its file. A struct with a private field that has no default needs a `static func new(…)`.
- `const func` asks for calls with constant arguments to be computed while the program is checked, so that a mistake such as `Regex.of("a(b")` is found there and the work is done once.
- `type Percent = int where self >= 0 && self <= 100` is checked when compiling. `Percent.from(x)` gives `Percent?`.
- `float32[16]` is a list with 16 items, `int[4][3]` four lists of three. It goes wherever a `List` goes; literals, `List.filled(16, 0.0)`, `map`, `reversed` and `sorted` fit, `xs[i] = …` and `swap` work, `push` doesn't. A list of any length needs `if xs.count == 16 { … }` first. No type parameters as items: `T[4]` is an error there.

## Files

A file is a module. `import cards.track_row.{TrackRow}` reads `src/cards/track_row.mos`. `export` shows something to other files, and the types that it names need an `export` of their own.

Known without an import are the basic types, `List Map Set Result Load View TextPart`, `min max run print panic asset`, `Border Font Transition`, and the plain views `Row Column Box Grid Flow Scroll Spacer Text Span TextInput Image Icon Layer Router`. Everything else of the library is in a module that begins with `std.`: `std.ui` (every component with a design, themes, `toasts`), `std.style`, `std.drawing` (`Canvas`, `Point`, `Size`), `std.input` (`Key`, `Pointer`), `std.time` (`Date`, `Instant`), `std.http`, `std.files`, `std.binary` (`Bytes`), `std.num` (`clamp`), `std.text`, `std.threads`, `std.json`, `std.url`, `std.regex`, `std.locale`, `std.app`, `std.test` (`TestClock`), `std.markdown`, `std.code`, `std.icons`.

**Don't look modules up and don't guess them: write the names, then run `mosaic fix`. It writes the import lines.**

Without an import: services after `consume clock` or `needs { http }`, templates of an imported component (`Button(use Primary)`), members, and names behind a dot such as `.star`. `space.md`, `color.accent` and the other tokens come with any import from `std.ui`, or with `import std.ui.{Base}`. A theme made from the library's look says `theme Mine: Base`.

`mosaic search charts` finds packages, and `mosaic add charts` or `mosaic add github.com/ana/charts` adds one and names the modules to import, and `mosaic docs` knows it then. Look in the library first, and ask before you add code of somebody else. If `package.foreign` warns, ask before you write `foreign = true`: that package runs code which Mosaic can't check.
