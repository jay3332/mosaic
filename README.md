<h1 align="center">
    <img src="/branding/banner.png" alt="Mosaic" />
</h1>
<p align="center">
    A language for user interfaces. One program for the web, desktop, phones and terminals.
</p>

```mosaic
import std.ui.{Avatar, Button}

component InviteRow {
  property person: Person
  event invite()

  Row(pad: space.lg, gap: space.md, radius: radius.md, when hovered { set background = color.hover }) {
    Avatar(name: person.name, diameter: 40px)
    Text(person.name, fill: true, min_width: 48px, overflow: .ellipsis)
    Button(use Primary, on click => invite()) { "Invite" }
  }

  spec {
    given self.width in 320px..7680px
    assert forall v in self.children { v.left >= self.left + 16px && v.right <= self.right - 16px }
    assert forall t in self.texts { t.width >= t.natural_width || t.overflow is .ellipsis }
  }
}
```

Mosaic compiles to small HTML, CSS and JavaScript for browsers, and through C to native programs. It is made for people, and for coding agents that work with them: whatever a program promises is code that the compiler can check, and everything on the screen can be asked for as text.

> [!IMPORTANT]
> This is a new language with the name of an old one. The first Mosaic is on the branch [`legacy`](https://github.com/jay3332/mosaic/tree/legacy). The new one is being built in the open. Its command checks, corrects, formats and tests programs, runs them in a window or a terminal, and builds them for the web and for your own computer: see [Where things stand](#where-things-stand).

## Why another one

**It checks what others leave to screenshots.** Claims about an interface are part of the language, like the `spec` above: nothing sticks out, and no text is cut without a sign, at any width and for any name. The compiler proves them, or answers with an example where they fail and a change that repairs it.

**The same everywhere, as much as you want.** How a program behaves is defined once, by an interpreter that every compiled version is tested against. How it looks is a choice: `.native` follows each platform, `.balanced` looks the same up to fonts and rounding, `.exact` is the same down to the pixel, on the web too.

**Nothing at run time that isn't needed.** There is no virtual DOM. The compiler knows which text or color depends on which value and updates only that. You choose what counts most: `--optimize speed`, `size` or `memory`.

**Looks right from the start.** Controls, color themes and spacing come with the standard library, with light and dark, keyboard use, screen readers and contrast done. They are written in Mosaic, so any of them can be changed or replaced.

**No hidden inputs.** Time, chance, files, the network and shared state are declared where they are used. That makes programs easy to test and to replay.

**Mistakes come with the fix.** Diagnostics have edits that can be applied by an editor, an agent or `mosaic fix`. Habits from other languages, such as `class`, `=>` after `case` or `useState`, are recognized and translated.

## Where things stand

| | |
| --- | --- |
| Checking and formatting | **Works.** `mosaic check` finds mistakes, `mosaic fix` corrects what is certain, `mosaic fmt` formats. The whole library and all examples pass |
| Running | **Works.** `mosaic run` shows a program in a window, with `--target web` in a browser, or with `--target terminal` in the terminal, and every change of the files at once. Windows were tried on Linux only |
| Seeing without a window | **Works.** `mosaic render` makes a picture, `mosaic tree` writes what is on the screen as text, and `mosaic try` uses the program and says what changed. All of them also take a program that runs in a window or in a terminal, which `mosaic apps` lists with its number. `mosaic log` says what has happened in it |
| Tests | **Works.** `mosaic test` runs the tests of a program, on a screen that nobody sees and with a clock that waits for nothing |
| Looking things up | **Works.** `mosaic docs`, `outline`, `icons` and `explain` |
| Editors | **Works.** Colors for VS Code, Neovim, Helix, Zed and Sublime Text, and a language server, `mosaic lsp`. VS Code also shows a program beside its source while it is written |
| Coding agents | **Works.** A server, `mosaic mcp`, [skills](skills), and `mosaic tree`, `render` and `try` to see what they made |
| Packages | **Works.** They come from Git repositories |
| Language | **Done.** [Designed](docs/design/language.md) and [formally specified](spec): grammar, types, execution, layout, proofs |
| Layout, text, painting | **Done.** Layout gives the same results as Chromium for 60,000 random trees. Painting is done on the processor and with Metal; other graphics cards are being tested |
| Windows | **Being tested**, on Linux, macOS and Windows |
| Web | **Being tested.** `mosaic build --target web` makes HTML, CSS and JavaScript from most examples, also with packages from npm. With `--lib`, single components become elements for any other page |
| Native programs | **Being tested.** `mosaic build` makes an app for the system that you are on, or a program for terminals, from most examples, and `--lib` a library for C and others |
| Other languages | **Being tested.** `mosaic bind` writes the declarations for a library in C or a package from npm |
| Proofs | **Being tested.** `mosaic prove` tries what a `spec` promises in all sizes, texts and themes, and shows an example where it doesn't hold |
| iPhone, Android | **Being tested.** `mosaic build --target ios` makes a project for Xcode, and `--target android` an `.apk` and an `.aab` |

## Finding your way

| | |
| --- | --- |
| [`docs/design/`](docs/design) | How the language works and why. Start with [`language.md`](docs/design/language.md) |
| [`spec/`](spec) | The formal specification, with models that check it |
| [`std/`](std) | The standard library, in Mosaic |
| [`examples/`](examples) | Programs, from a counter to a mail client |
| [`skills/`](skills) | What a coding agent should read first |
| [`editors/`](editors) | Highlighting and editor support |
| [`packages-list/`](packages-list) | What belongs into the repository with the list of packages |
| [`crates/`](crates) | The compiler and the runtimes. [`architecture.md`](docs/design/architecture.md) says what is where |
| [`bench/`](bench) | Measurements against other tools, with their method |
| [`docs/work/`](docs/work) | Who works on what at the moment |

```sh
curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh
mosaic new garden --template app
cd garden
mosaic run
mosaic docs button
```

This is for Linux and macOS. On Windows, in PowerShell: `irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex`. To build it yourself, `cargo install --path crates/mosaic_cli` needs Rust 1.90 or newer.

The branch `main` always builds, and its finished parts pass their tests. Parts that are being written are in it too. They are the ones that the table above says so of, and their tests can fail.

## License

[MIT](LICENSE), all of it. A few things come from others and keep their own licenses, which stand next to them: the fonts Inter, JetBrains Mono, Source Sans 3, Noto and Amiri (SIL Open Font License), the [Lucide icons](std/icons/LICENSE) (ISC and MIT), and tables of the [Unicode](crates/mosaic_text/src/unicode/LICENSE-UNICODE) character database, in `mosaic_text` and `mosaic_base`, and of its [Common Locale Data Repository](crates/mosaic_locale/data/LICENSE-UNICODE), in `mosaic_locale`.
