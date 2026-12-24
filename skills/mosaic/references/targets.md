# Targets, size and speed, other languages

| Command | Makes |
|---|---|
| `mosaic run` | A window with hot reload. `--target web` serves a page, `--target terminal` runs here |
| `mosaic build --target web` | `dist/` with HTML, CSS and a little JavaScript. Any static server will do |
| `mosaic build` | A program for this machine, without other files |
| `mosaic build --target windows-x64` (`macos-arm64`, `linux-arm64`, `android`, `ios`, …) | A program for another one. Says what is missing on this machine, and how to get it |
| `mosaic build --lib` | A web component, React component or C library from the exported components |

```mosaic
app Notes {
  id = "com.example.notes"
  title = "Notes"
  fidelity = .balanced
  optimize = .size
  targets { web, linux, terminal }
  window Main(title: "Notes", width: 960px, height: 640px, min_width: 320px) { Text("Hello") }
}
```

- **Fidelity**: `.native` follows each platform's fonts and controls, `.balanced` keeps the theme's look and lets the platform draw text, `.exact` gives the same pixels everywhere (on the web: a canvas). `Exact { … }` does that for one part.
- **Optimize**: `.balanced`, `.speed`, `.size`, `.memory`. `mosaic build --explain-size` lists what costs what.
- Differences by platform should be rare: `consume system`, `if system.platform() == "terminal" { … }`. Prefer `self.width`.

## Terminal

The same program runs in a terminal: a cell is 8 by 16 px, colors stay, borders become lines, shadows and small radii go away. Keep `height`s in steps of 16px, make every action reachable by keyboard, and show the keys.

## Speed

- Only code that depends on a changed value runs again. There is nothing to memoize.
- Long lists: `Scroll { Column(lazy: true) { for … key … } }` makes only what is near the visible part. Items that scroll far away are removed with their state, so keep what the user did to an item (expanded, typed, chosen) in the list or a `Set` of ids outside of it.
- Heavy work in a `computed` runs once per change. In a view block it runs with the block.
- `animate`, `enter` and `when` rules don't run program code. Don't animate with `clock.frame()` what they can do.
- For hot loops write a `kernel`: a simple `reference`, and faster versions that are checked against it.

## Other languages

```mosaic
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*"
  func sqlite3_open(path: string, out db: Database) -> int needs { files }
}
```

`mosaic check` compares C declarations with the real header. Mark a function `pure` only if it has no effects. To embed a native view, such as a map, use `platform`.
