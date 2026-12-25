# 19 Ship it

`mosaic run` is for you. `mosaic build` makes something for others.

`mosaic build` makes pages for the web, apps for the system that you are on, for phones and, with the right tools, for other systems, and programs for terminals. All of it is being tested. `mosaic bench`, `why` and `diff` are being written.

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

`targets` are the systems on which it should run. `mosaic check` warns you if something can't work on one of them, such as a map that exists only for the web.

## Build

| Command | Makes |
|---|---|
| `mosaic build --target web` | A folder `dist` with HTML, CSS and a little JavaScript. Any web server can deliver it |
| `mosaic build --target macos` | An app and a disk image to give away. On a Mac |
| `mosaic build --target windows`, or `linux` | A program for that system. On another one it needs a compiler for it: `brew install mingw-w64` or `zig` on a Mac |
| `mosaic build --target ios` | A project for Xcode with the finished program in it, for the simulator, your phone and the App Store. On a Mac |
| `mosaic build --target android` | An `.apk` to try and an `.aab` for Google Play. Needs the NDK of Android Studio |
| `mosaic build --target terminal` | One file that runs in a terminal, with nothing else needed |
| `mosaic build` | All targets of the `app` that can be built on this computer |

An installed `mosaic` makes pages, and programs for the system that it runs on, for which it needs a C compiler. For other systems and phones, Rust builds a part of it first: install it with `cargo install --git https://github.com/jay3332/mosaic mosaic_cli`.

If something is missing on your computer for a system, you read what it is and how to get it. `mosaic doctor` says it for all of them at once.

## The same everywhere?

A program can look like the system that it runs on, or the same on all of them. `fidelity` decides:

| | |
|---|---|
| `.native` | The fonts and controls of each system. For programs that should feel at home |
| `.balanced` | Your theme everywhere, with letters drawn by the system. The usual choice |
| `.exact` | The same pixels everywhere. For charts, games and drawings. On the web, everything is on a canvas then |

For one part alone, `Exact { … }` is planned. What a program *does* is the same in all three, on all systems.

If you must know on what you are running, `system.platform()` says so. You need it rarely. Ask for the width with `self.width` rather than for a phone, because windows on large screens can be narrow too.

## In a terminal

Every Mosaic program also runs in a terminal, over a slow connection too: `mosaic run --target terminal`. Eight pixels are one column there and sixteen one line. Colors and lines stay, shadows go away. A terminal also has a theme of its own, `terminal_theme`: see [chapter 8](08-look.md#your-own-theme). If your program can be used with the keyboard alone, it is ready for this.

## Small or fast

`optimize` says what counts most: `.balanced`, `.speed`, `.size` or `.memory`. Only what you use is part of the program. `mosaic build --explain-size` lists what costs how much.

Programs are fast without much thought, because only what depends on a change is done again. If something is slow anyway:

1. Measure. `mosaic bench` shows how long a frame takes, and `mosaic why App --updates 'click button "Add"'` which views are updated and why.
2. Is a list long? Then `Column(lazy: true)` in a `Scroll`, as in [chapter 6](06-lists.md).
3. Is something calculated in the middle of a view? Make a `computed` of it, so it is only done again when what it reads has changed.
4. Is it really a calculation over many numbers, such as a filter for pictures? That is what a `kernel` is for: a simple formula, and a fast version that is checked against it. See [section 15 of the language](../design/language.md#15-kernels).

## Before you give it away

- `mosaic check`, `mosaic test` and `mosaic prove`.
- `mosaic tree --size 320,1280x800 --dark both`, and once more with `--text-scale 2`. It lists what people will have trouble with in a narrow window, in the dark, and with a text twice as large.
- Try it once with the keyboard alone.
- `mosaic diff` shows what behaves differently since the last version. At the top are things that changed although you didn't touch them.

---

[Other languages](18-other-languages.md) · [Contents](README.md) · Next: [A finished app](20-finished-app.md)
