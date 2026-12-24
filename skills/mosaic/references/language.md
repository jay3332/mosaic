# The language

## Values

Everything is a value. Assigning copies; there are no references, so changing one list never changes another. `let` names a value, `var` and `state` are slots that can be assigned.

```mosaic
func demo() -> string {
  let point = (3, "three")          // tuple: point.0, point.1
  var names = ["Ana", "Ben"]        // List<string>
  let ages = ["Ana": 31, "Ben": 28] // Map<string, int>
  names.push("Cleo")
  names[0] = "Anna"
  let age = ages["Ana"] ?? 0        // a map gives an optional
  let first = names.get(9) ?? "nobody"   // names[9] would stop the program
  return "$first is not ${age + 1}, and there are ${names.count} names"
}
```

| Type | Literals |
|---|---|
| `int` (32 bits, overflow stops the program), `int64`, `float` | `42`, `1_000_000`, `2.5` |
| `string`, `char`, `bool` | `"a $name and ${a + b}"`, `'x'`, `true` |
| `px`, `Ratio`, `fr`, `deg`, `Duration` | `12px`, `50%` or `1.5x`, `2fr`, `90deg`, `300ms`, `2s`, `5min` |
| `Color` | `#1f2937`, `oklch(0.6, 0.2, 250.0)` |
| `T?` | `none`, or any `T` |
| `List<T>`, `Set<T>`, `Map<K, V>` | `[1, 2]`, `["a": 1]`, `[:]` for an empty map |

Numbers don't mix: `float(count) * 1.5`, `16px * 2`, `40px / 8px` (a `float`), `x.round()` (an `int`). An `int` becomes a `float` by itself, never the other way.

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

- `1..5` includes 5, `0..<n` doesn't include `n`. `for (i, x) in xs.enumerated()`, `for (key, value) in map`.
- Call with names where it helps: `area(2.0, height: 3.0)`. Lambdas: `xs.map(x => x * 2)`, `(a, b) => a + b`, `() => 0`.
- `let user = found else { return }` leaves when there is nothing. `if let user = found, user.active { … }`.
- `text?.count` is `none` when `text` is. `value?` at the end of an expression returns early with the `none` or the error.
- List tools: `map filter find any all count_where fold sum join sorted sorted(x => x.name) reversed take drop enumerated zip grouped min_by unique chunked compact_map`. `mosaic docs List` shows all.

## Your own types

```mosaic
struct Track {
  id: int
  title: string
  length: Duration = 0s
  computed minutes: float = length / 1min
  func label() -> string = "$title (${minutes.fixed(1)} min)"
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

- Make one with `Track(id: 1, title: "Intro")`; a changed copy with `track.with(title: "Outro")`.
- Write `.done` where the type is known, `Step.done` elsewhere. `step is .payment` tests a case.
- `match` must cover every case. The compiler lists what is missing and can insert it.
- Prefer one enum over several flags: `state step: Step = .address` can't be "loading" and "failed" at once.
- `extend Track { func shout() -> string = title.upper() }` adds functions to any type of your package. `extend Track: Comparable { func compare(other: Track) -> Order = id.compare(other.id) }` implements a trait.
- `type Percent = int where self >= 0 && self <= 100` is a number that is checked when compiling. `Percent.from(x)` gives `Percent?`.

## Files

A file is a module. `export` makes something visible to others. `import cards.track_row.{TrackRow}` reads `src/cards/track_row.mos`. The library needs no import.
