# Targets, size and speed, other languages

| Command | Makes |
|---|---|
| `mosaic run` | A window with hot reload. `--target web` serves a page, `--target terminal` runs here |
| `mosaic build --target web` | `dist/` with HTML, CSS and a little JavaScript, for any static server |
| `mosaic build` | A program for this machine, in one file |
| `mosaic build --target windows-x64` (`macos-arm64`, `linux-arm64`, `android`, `ios`, …) | One for another machine. Says what is missing here, and how to get it |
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

- **Fidelity**: `.native` has each platform's fonts and controls, `.balanced` the theme's look with text drawn by the platform, `.exact` the same pixels everywhere (on the web: a canvas), as `Exact { … }` does for one part.
- **Optimize**: `.balanced`, `.speed`, `.size`, `.memory`. `mosaic build --explain-size` lists what costs what.
- Prefer `self.width` to asking for the platform: `consume system`, `if system.platform() == "terminal" { … }`.

## Terminal

A cell is 8 by 16 px, colors stay, borders become lines, shadows and small radii go away. Keep heights in steps of 16px, and show the keys.

## Speed

- Only what depends on a changed value runs again. There is nothing to memoize.
- Long lists: `Scroll { Column(lazy: true) { for … key … } }` makes only what is near the visible part. Items far away lose their state, so keep what the user did to an item (expanded, typed, chosen) outside of it.
- Put heavy work into a `computed`: it runs once per change. A large value that is only handed on is a `func`, because a `computed` is compared after each change.
- Writing an equal struct or list to a `state` still works out all that reads it. In a loop write `if next != smoke { smoke = next }`.
- `animate`, `enter` and `when` rules don't run program code. Don't animate with `clock.frame()` what they can do.
- For hot loops there is `kernel`: a simple `reference`, and faster versions that are checked against it.

## Other languages

```mosaic
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close_v2
  func sqlite3_open(path: string, out db: Database?) -> int needs { files }
  func sqlite3_close_v2(db: Database) -> int
}
```

`mosaic check` compares C declarations with the real header. `pure` is for functions without effects. `platform` embeds a native view, such as a map.

Put foreign code behind a `service` with a few functions and types of your own: tests can replace it, and C isn't there on the web. A text from C that isn't UTF-8 stops the program.
