# The language

## Values

Assigning copies, so changing one list never changes another. `let` names a value; `var` and `state` are slots that can be assigned.

```mosaic
func demo() -> string {
  var names = ["Ana", "Ben"]             // List<string>
  let ages = ["Ana": 31, "Ben": 28]      // Map<string, int>
  names.push("Cleo")
  for i in names.indices { names[i] = names[i].upper() }   // `for name in names` gives copies
  let age = ages["Ana"] ?? 0             // a map gives an optional
  let first = names.get(9) ?? "nobody"   // names[9] would stop the program. Any whole number type is an index
  let point = (3, "three")               // tuple: point.0, point.1
  return "$first is not ${age + 1}, and ${point.1} costs \$5"
}
```

| Type | Literals |
|---|---|
| `int` (32 bits, overflow stops the program), `int64`, `float` | `42`, `1_000_000`, `2.5` |
| `string`, `char`, `bool` | `"a $name and ${a + b}"`, `#"\d+ "$5""#` where nothing is special, `'x'`, `true` |
| `px`, `Ratio`, `fr`, `deg`, `Duration`, `ByteSize` | `12px`, `50%` or `1.5x`, `2fr`, `90deg`, `300ms`, `2s`, `5min`, `4kb` (also `b`, `mb`, `gb`; `1b * n` for a number `n`) |
| `Color`, `image` | `#1f2937`, `oklch(0.6, 0.2, 250.0)`; `asset("cat.png")`, `image.url("https://…")`; `asset.text("notes.md")` is the text of a file of the package, `asset.bytes("a.pdf")` its `Bytes`, `asset.names("notes")` the files in a folder. Data that people write goes into a file: `const dishes: List<Dish> = asset.value("dishes.json")` reads JSON or TOML as `json.decode` does, while compiling, and an `image` field has the path of a picture seen from that file |
| `T?` | `none`, or any `T` |
| `List<T>`, `Set<T>`, `Map<K, V>` | `[1, 2]`, `["a": 1]`, `[:]` for an empty map |

Numbers don't mix: `float(count) * 1.5`, `16px * 2`, `40px / 8px` (a `float`), `x.round()` (an `int`). The share of two `int`s is `float(done) / float(count) * 1x`. Operators also work on `Point` and on `float2`, `float3`, `float4` (`x`, `y`, `z`, `w`): `(a + b) * 0.5`. Your own structs have none; give them functions.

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

`Date.at(clock.now(), offset)` is today. `mosaic docs Date` shows the styles. One and many are two whole sentences: `if n == 1 { "1 photo is new" } else { "${n.text()} photos are new" }`.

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
  for n in numbers { if n % 2 == 0 { return n } }
  return none
}
```

- One statement per line, or `;` between them.
- `1..5` includes 5, `0..<n` doesn't include `n`. `for (i, x) in xs.enumerated()`, `for (key, value) in map`.
- Lambdas: `x => x * 2`, `(a, b) => a + b`, `() => 0`. A pair is one value: `xs.enumerated().map(p => "${p.0}: ${p.1}")`.
- A lambda has its own copies of the `var`s around it. What it changes for good is a `state`.
- `let user = found else { return }` leaves when there is nothing. `if let user = found, user.active { … }`.
- Angles are `deg`: `angle.sin()`, `dy.atan2(dx)`. `angle.radians()` and `deg.radians(x)` are for numbers of radians.
- `match` takes several values at once, and an optional says "nothing yet". This is a table that people can read:

  ```mosaic
  enum Status { case up  case down  case pending }

  func is_news(before: Status?, now: Status) -> bool = match (before, now) {
    case (none, _) => true
    case (.up, .down) | (.down, .up) | (.pending, .down) => true
    case _ => false
  }
  ```

- `text.chars()` and `text.lines()` are functions. `count`, `first`, `last` and `is_empty` of a list aren't.
- `??` is weaker than a comparison: `(items.last ?? 0.0) > 1.0` needs its parentheses.
- An `if` that gives a value has an `else`, also for a `T?` or a `View?`: `else { none }`.
- `text?.count` is `none` when `text` is. `page?.count += 1` and `page?.lines.push(x)` change what is in an optional, or in an entry of a map as in `pages[id]?.count += 1`, and do nothing without a value. `value?` at the end of an expression returns early with the `none` or the error.
- `.value` of a `Result` is what is in `ok`, or `none`. `.or(x)` gives the value or `x`. For a `Result<void, E>` the arm is `case ok => …`.
- A value that needs several statements: `run(() => { … return x })`.
- List tools: `map filter find any all count_where fold sum join sorted sorted(by: x => x.name) reversed take drop take_while enumerated zip grouped min_by unique chunked compact_map`. `mosaic docs List` shows all.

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

- Make one with `Track(id: 1, title: "Intro")`, and a changed copy with `track.with(title: "Outro")`.
- Write `.done` where the type is known, `Step.done` elsewhere. `step is .payment` tests a case, and `if let .payment(card) = step { … }` takes it apart.
- A line that begins with a dot goes on with the line above. At the end of a block write `return .ball(size)`, or `Shape.ball(size)` where the block is a value.
- `private` in front of a field or function keeps it to its file: `private uses: int = 0`. If a private field has no default, only that file can make the struct, so give it a `static func new(…)`. `extend Token: Codable { }` there allows JSON for it.
- `match` must cover every case.
- `match` on an optional enum uses the plain cases and `none`: `case top => …`, `case none => …`.
- Prefer one enum over several flags: a `Step` can't be "loading" and "failed" at once.
- `extend Track { func shout() -> string = title.upper() }` adds to any type. `extend Track: Comparable { func compare(other: Track) -> Order = id.compare(other.id) }` implements a trait. A trait that you give to `float` can't have functions called `times`, `plus` or `scaled`: the library has these names, and `pow` then gives wrong numbers without a message.
- An enum without values in its cases has a list of them, `Weekday.cases`, and `day.name`.
- `type Percent = int where self >= 0 && self <= 100` is checked when compiling. `Percent.from(x)` gives `Percent?`.

## Files

A file is a module. `export` shows something, and the types in it, to others: `import cards.track_row.{TrackRow}` reads `src/cards/track_row.mos`. The library needs no import, except for `markdown`: `import markdown.{Markdown}`.

Packages of others are folders or Git repositories, listed in `mosaic.toml`. `mosaic add github.com/ana/charts` adds one and names the modules to import, `mosaic update` takes newer versions, and `mosaic remove charts` takes it out. `mosaic docs` knows them, too. Look in the library first, and ask before you add code of somebody else.
