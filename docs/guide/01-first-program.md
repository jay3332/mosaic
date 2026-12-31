# 1 Your first program

Mosaic is a language for what people see and touch: windows, pages, buttons, lists, charts. You write one program, and it runs in a browser, as a program of its own on a computer or phone, and in a terminal.

This guide begins with one line of text on the screen and ends with a finished app. You don't need to know another language for interfaces. If you come from React or SwiftUI, read this chapter and the next, then the page for you: [from React](from-react.md), [from SwiftUI](from-swiftui.md).

## Get the tool

Everything is done with one command, `mosaic`. On Linux and macOS, this installs it:

```sh
curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex
```

It is written into a folder of your own, and needs no administrator.

Then make a program and go into its folder:

```sh
mosaic new hello
cd hello
```

There are two files in it that you work with. `mosaic.toml` has the name of the program. `src/main.mos` is the program, and files with Mosaic in them always end in `.mos`.

## The smallest program

Open `src/main.mos` and replace what is there with this:

```mosaic
export component App {
  Text("Hello, world")
}
```

![The words "Hello, world" in the upper left corner of an empty window](hello.png)

A **component** is a piece of interface with a name. This one is called `App`, and it shows one thing: a `Text`. `export` makes it visible outside of the file. A program without other instructions shows its component `App`.

`Text` is a component too. It comes with Mosaic, in the *standard library*, and is one of about a dozen plain ones that every file knows. What stands in the parentheses are its **arguments**: they say which text, which color, how large. The quotes around `"Hello, world"` make it a piece of text and not a name.

Now start it:

```sh
mosaic run
```

A window opens. Leave it open, change the words in the file, and save. The window follows. With `mosaic run --target web` the same program opens in your browser, and with `mosaic run --target terminal` it stays in the terminal.

## In the middle

A lonely text in a corner looks lost. Put it into a `Box` that fills the window and keeps what is inside in the middle:

```mosaic
import std.ui.{Heading}

export component App {
  Box(width: .fill, height: .fill, align: .center) { Heading("Hello, world", level: 1, color: color.accent) }
}
```

![The same words, large and blue, in the middle of the window](hello-center.png)

There are four new things here, and you will see them in every program:

- **`import` fetches what a file needs.** `Heading` is a text that looks like a title. It lives in `std.ui`, the part of the library that has a design: buttons, fields, dialogs, tables. You don't have to know where something lives. Write its name, and the editor or `mosaic fix` writes this line.
- **Braces hold what is inside.** `Box` has the text as its *child*. Its own arguments come before, in parentheses.
- **A dot begins a choice.** `width` can be `.fill`, among others, and `align` can be `.center`. The word alone would look for something of yours with that name, so the dot says: one of the choices that belong here.
- **`color.accent` comes from the theme.** You ask for "the color that stands out" and not for a blue of your own. Then everything fits together, and can change together. [Chapter 8](08-look.md) is about that.

## When something is wrong

Write `Txt` in place of `Text`, and ask what Mosaic thinks of it:

```sh
mosaic check
```

```
error[name.unknown]: there is no name `Txt` here
 --> src/main.mos:3:5
3 |     Txt("Hello, world", font: font.title, color: color.accent)
  |     ^^^
maybe: use `Text`
3 +     Text("Hello, world", font: font.title, color: color.accent)

1 error in hello, 1 file
```

You read what is wrong, where it is, and often how it would be right. "maybe" says that you have to decide. When only one correction is possible, it says "fix", and `mosaic fix` makes all of those at once. `mosaic check --watch` stays and checks again each time you save: many people leave it open beside the editor. Behind each kind of mistake is a longer text with examples, here with `mosaic explain name.unknown`.

In Visual Studio Code, the [extension](../../editors/vscode/README.md) underlines mistakes while you write, and its *Mosaic: Open Preview* shows the program beside its source, also before you save.

Three more commands are good to know from the first day:

- `mosaic fmt` puts spaces and line breaks where they belong. There is one style, so nobody has to think about it.
- `mosaic docs button` shows how a component is used. It finds things by what they do as well: `mosaic docs pick a date`.
- `mosaic share src/main.mos` prints a link that opens this file in the [playground](https://jay3332.github.io/mosaic/play/), for whoever should see it. The program is in the link itself, so it is sent nowhere else.

---

[Contents](README.md) · Next: [Views](02-views.md)
