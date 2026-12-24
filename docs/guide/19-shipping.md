# 19 Ship it

`mosaic run` is for you. `mosaic build` makes something for others.

## Describe the program

```mosaic
app Shelf {
  id = "com.example.shelf"
  title = "Shelf"
  fidelity = .balanced
  optimize = .size
  targets { web, macos, windows, linux, ios, android }
  window Main(title: "Shelf", width: 960px, height: 640px, min_width: 320px) { Home() }
}

component Home {
  Page(title: "Shelf") { EmptyState(title: "No books yet", icon: .book_open) }
}
```

![An empty page with the title "Shelf"](ship.png)

`id` is a name that no other program in the world has. Take a web address of yours and turn it around. Phones and computers use it to know that a new version belongs to the old one, so don't change it later.

## Build

| Command | Makes |
|---|---|
| `mosaic build --target web` | A folder `dist` with HTML, CSS and a little JavaScript. Any web server can deliver it |
| `mosaic build` | A program for the system that you are on: one file, nothing else needed |
| `mosaic build --target windows-x64` | One for another system: `macos-arm64`, `linux-x64`, `ios`, `android` and others |

If something is missing on your computer for a system, you read what it is and how to get it. `mosaic doctor` says it for all of them at once.

## The same everywhere?

A program can look like the system that it runs on, or the same on all of them. `fidelity` decides:

| | |
|---|---|
| `.native` | The fonts and controls of each system. For programs that should feel at home |
| `.balanced` | Your theme everywhere, with letters drawn by the system. The usual choice |
| `.exact` | The same pixels everywhere. For charts, games and drawings. On the web, everything is on a canvas then |

If only one part has to be exact, put it into `Exact { … }`.

What a program *does* is the same in all three, on all systems.

If you must know on what you are running, `system.platform()` says so. You need it rarely. Ask for the width with `self.width` rather than for a phone, because windows on large screens can be narrow too.

## In a terminal

Every Mosaic program also runs in a terminal, over a slow connection too: `mosaic run --target terminal`. Eight pixels are one column there and sixteen one line. Colors stay, round corners and shadows go away. If your program can be used with the keyboard alone, it is ready for this.

## Small or fast

`optimize` says what counts most: `.balanced`, `.speed`, `.size` or `.memory`. Only what you use is part of the program. `mosaic build --explain-size` lists what costs how much.

Programs are fast without much thought, because only what depends on a change is done again. If something is slow anyway:

1. Measure. `mosaic bench` shows how long a frame takes, and `mosaic why App --updates 'click button "Add"'` which views are updated and why.
2. Is a list long? Then `Column(lazy: true)` in a `Scroll`, as in [chapter 6](06-lists.md).
3. Is something calculated in the middle of a view? Make a `computed` of it, so it is only done when something has changed.
4. Is it really a calculation over many numbers, such as a filter for pictures? That is what a `kernel` is for: a simple formula, and a fast version that is checked against it. See [section 15 of the language](../design/language.md#15-kernels).

## Before you give it away

- `mosaic check --strict`, `mosaic test` and `mosaic prove`.
- Try it once with the keyboard alone, once in the dark, once as narrow as it goes, and once with a text twice as large: `mosaic run --text-scale 2`.
- `mosaic diff` shows what behaves differently since the last version. At the top are things that changed although you didn't touch them.

---

[Other languages](18-other-languages.md) · [Contents](README.md) · Next: [A finished app](20-finished-app.md)
