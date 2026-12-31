# 19 Ship it

`mosaic run` is for you. `mosaic build` makes something for others.

`mosaic build` makes pages for the web, apps for the system that you are on, for phones and, with the right tools, for other systems, and programs for terminals. All of it is being tested. `mosaic bench` is being written.

## Describe the program

```mosaic
import std.ui.{EmptyState, Page}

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

`id` is a name that no other program in the world has. Take a web address of yours and turn it around. Phones and computers use it to know that a new version belongs to the old one, so don't change it later. What `storage` and `files` keep belongs to it, too, in a browser as well: with another `id`, a program finds nothing of what it has kept. Without the line it is `app.` and the name of the package.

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
| `mosaic build --target device` | The C of the program for the project of a small board: see [below](#on-a-small-device) |
| `mosaic build` | All targets of the `app` that can be built on this computer |

An installed `mosaic` makes pages, and programs for the system that it runs on, for which it needs a C compiler. For other systems and phones, Rust builds a part of it first: install it with `cargo install --git https://github.com/jay3332/mosaic mosaic_cli`.

The first build for a system compiles that part, which takes one to two minutes, and later ones take seconds. While you try things out, `mosaic build --develop` needs about half of the time for the first one. Its programs are large, so don't give them to others.

A page whose `app` has an `icon` can also be installed: on phones from the browser's menu, on computers from its address bar. It then has its own window and stands among the other apps. The icon has to be an SVG, or a square PNG at least 192 pixels wide.

An installed page also opens what the `app` names in `schemes` and `file_types`, as [chapter 12](12-screens.md#opened-from-outside) shows, without a line more. Chrome and Edge do this on computers, and ask the person first. Others don't yet, so have another way too, such as a button that opens a file. `mosaic build` tells you if a scheme has another name in browsers, or none.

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

Every Mosaic program also runs in a terminal, over a slow connection too: `mosaic run --target terminal`. Eight pixels are one column there and sixteen one line. Colors and lines stay, shadows go away. A terminal also has a theme of its own, `terminal_theme`: see [chapter 8](08-look.md#your-own-theme). If your program can be used with the keyboard alone, it is ready for this. `mosaic render --terminal` and `mosaic tree --terminal` show it as it is there. A program with `targets { terminal }`, or one for the command line, is always shown like that.

## On a small device

A microcontroller has no system, little memory, and often a small display that somebody touches. `mosaic build --target device` writes a folder with C for one: the program, its letters and icons, and everything below them. It becomes a part of the project of your board, whatever that is made with. `device/board.h` in this folder says what the board has to bring: the time, a way to send finished lines to the display, and what was touched. No real board has been tried yet.

`mosaic build` also says how much memory the program needs at least, about. It runs the program on your computer for this, until it waits for the first touch, and counts. So a small dialog that opens later needs more, and only a chip can say how much its stack takes.

You need no board to begin:

```sh
mosaic run counter.mos --target device --size 320x240
```

A window shows what the display would, with its 16 bits for each pixel. The same C as on the board paints it, so GCC or Clang has to be installed. The mouse is the finger. Tab, Shift+Tab, Enter, Escape, the arrows and letters are what a board with buttons, a knob or a keyboard can send. When you save a change, the program begins anew with it. `mosaic render --target device` makes a picture instead.

A device can do less than a computer. Pictures, `blur`, `rotate`, a `draw`, `http` and files are errors there, each with its place in your program. So are some texts, such as prices, `.compact()` and `.ago()`. Numbers, percentages, dates and times are written in the languages of your program. A device has no clock on the wall, so it doesn't know what day it is. `random` needs a hint of the board, `mcu_random`, or else its first numbers are the same after each start. Of a text field, only the end can be changed.

## Small or fast

`optimize` says what counts most: `.balanced`, `.speed`, `.size` or `.memory`. Only what you use is part of the program. `mosaic build --explain-size` lists what costs how much.

### Pages with little JavaScript

A page has a script only if something can happen on it. Texts, pictures, colors, rows and links need none: a browser can do all that alone. So a page that only shows something is HTML and CSS, and so is a site of several places in which nothing but links leads from one to the next. What scrolls up and down inside of a page still needs one: browsers let keys scroll a `Scroll` only after a press in it. One that goes sideways, as around a wide table, needs none: Tab gets to it, and the arrow keys move it. Give it a `label`, so that a screen reader can say what it is. A `Table` passes its own on.

If you want it to stay that way, say so:

```sh
mosaic build --target web --max-script 0
```

As soon as something needs a script, nothing is built, and you see what it is:

```text
error: the script of the page has 3.7 kB, and `--max-script` allows none
Why there is a script
  the state `count` in src/main.mos:5:9
  `on click` of `Button` in src/main.mos:7:5
What is largest in it
  what all programs have           2.6 kB
  std/ui/buttons.mos               310 B
  the runtime for clicks           262 B
  src/main.mos                     215 B
```

With a size such as `--max-script 12.5kB`, a script may be there, but not a larger one. `max_script = "12.5 kB"` in `mosaic.toml` does the same for every build, so you notice the day on which a script grows. `--explain-size` says what the script consists of, and what in your program or in the library asks for each part. It also says what a word of yours would leave out: a `Table` can show thousands of rows, and the page has what that takes unless the list is known to be short or you write `lazy: false`. `work.js`, which programs with `in_background` have, doesn't count: a page loads it only when the first such work begins.

Programs are fast without much thought, because only what depends on a change is done again. If something is slow anyway:

1. Measure. `mosaic profile App 'click button "Add"'` shows how many steps the start and each action take, which lines and functions they are in, and what runs again in views although nothing comes of it. A step is a call or a round of a loop. Steps are the same each time, so you can compare them before and after a change. `mosaic why App --updates 'click button "Add"'` shows which views are updated and why.
2. Is a list long? Then `Column(lazy: true)` in a `Scroll`, as in [chapter 6](06-lists.md).
3. Is something calculated in the middle of a view? Make a `computed` of it, so it is only done again when what it reads has changed.
4. Is it really a calculation over many numbers, such as a filter for pictures? That is what a `kernel` is for: a simple formula, and a fast version that is checked against it. See [section 15 of the language](../design/language.md#15-kernels).

## Ask for a standard

`mosaic check` warns about much that keeps people out: texts that are hard to read, a control that is too small, something that can only be dragged. If a contract or a law asks for WCAG, the standard for this, say so in `mosaic.toml`:

```toml
[standards]
wcag = "2.2 AA"
```

Then these warnings are errors, and nobody ships with one by accident. `mosaic explain access.contrast` names the criterion that a message belongs to, and who can decide it. No tool can decide all of them: whether a text says what a picture shows, a person has to judge.

## Before you give it away

- `mosaic check`, `mosaic test` and `mosaic prove`.
- `mosaic audit` goes through every criterion of WCAG: what is wrong, what holds, and what a person has to look at. It tries the program at its start and at the end of each test, wide and narrow, light and dark, with large text, with more space between lines, letters and words, with the pointer and with the Tab key. It also looks for what flashes, and for messages that no screen reader says. What is only advice, such as a table that takes 200 presses of Tab, breaks nothing. A picture that takes long to compute isn't looked at, and in a program that computes in every frame only a part of the way with Tab is tried. The answer says so: `not tried`. It writes the questions for a person into the file `audit.md` in your package: write `yes` or `no` behind `Answer:`, with your name and the day. An answer counts until what it is about changes. Keep the file with your code, and `mosaic audit --complete` fails while a question is open.
- `mosaic tree --size 320,1280x800 --dark both`, and once more with `--text-scale 2`. It lists what people will have trouble with in a narrow window, in the dark, and with a text twice as large.
- Try it once with the keyboard alone.
- `mosaic diff` shows what behaves differently since the last version. At the top are things that changed although you didn't touch them.

---

[Other languages](18-other-languages.md) · [Contents](README.md) · Next: [A finished app](20-finished-app.md)
