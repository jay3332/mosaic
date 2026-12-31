# The guide

Learn Mosaic from the first line to a finished app. The chapters build on each other, and each takes ten to twenty minutes. All programs are complete: copy one into `src/main.mos`, and try it.

> **What exists today.** `mosaic help` lists what works. You can check and format your programs, test them with `mosaic test`, and run them with `mosaic run` in a window or in a terminal, where every change of a file shows at once. `mosaic render` makes a picture, `mosaic tree` writes the same as text, `mosaic try` uses a program and says what changed, `mosaic why` explains why something looks as it does, `mosaic diff` says what behaves differently since the last commit, and `mosaic build` makes pages, apps for the system that you are on and for phones, and programs for terminals, which are being tested. `mosaic prove` tries what a `spec` promises in all sizes, texts and themes. `mosaic run --target web` shows a page that follows its source. Next come `bench`, `approve` and `check --strict`.
>
> In place of pictures, many chapters show a screen as text, as `mosaic tree` writes it.

**Do you come from somewhere else?** Read the first two chapters, then [from React](from-react.md), [from SwiftUI](from-swiftui.md), [from Flutter and Jetpack Compose](from-flutter-and-compose.md), or [from Vue and Svelte](from-vue-and-svelte.md).

## Begin

1. [Your first program](01-first-program.md): get the tool, show something, change it
2. [Views](02-views.md): text, pictures, buttons, rows and columns
3. [State](03-state.md): what changes, and what follows from it
4. [Values and functions](04-values.md): numbers, texts, lists, structs and enums
5. [Components](05-components.md): pieces of your own, with properties, events and slots
6. [Lists and choices](06-lists.md): show many things, move them, choose one

## Make it good

7. [Layout](07-layout.md): who gets how much space, on every screen
8. [Look](08-look.md): colors, fonts, styles and themes, in the light and in the dark
9. [Input](09-input.md): fields, forms, keys, fingers and focus
10. [Shared state](10-shared-state.md): services, storage and contexts
11. [Time and network](11-async.md): waiting, loading, failing
12. [Screens](12-screens.md): routes, dialogs, the menu bar, settings and windows
13. [Motion](13-motion.md): what moves, appears and goes away

## Make it right

14. [Tests](14-tests.md): try a component without hands
15. [Promises](15-specs.md): prove that nothing sticks out and nobody gets stuck

## Go further

16. [Drawing](16-drawing.md): shapes and arrangements of your own
17. [Files and packages](17-packages.md): larger programs, and what others have made
18. [Other languages](18-other-languages.md): C, Rust, JavaScript, and parts of other systems
19. [Ship it](19-shipping.md): one program for all systems
20. [A finished app](20-finished-app.md): a reading list, from the first file to the last
21. [The command line](21-command-line.md): tools without a window, with words, pipes and exit codes

## Into a program that you have

A part of an existing program can be the first one in Mosaic. Each of these pages stands alone:

1. [Into React](into-react.md): a page in a frame, also for Vue, Svelte and others
2. [Into SwiftUI](into-swiftui.md): a page that comes with the app, on iOS and macOS
3. [Into Android](into-android.md): the same for Compose and for views
4. [Into Qt](into-qt.md): a widget around a library for C, on Linux, macOS and Windows

## Beside the guide

- `mosaic docs` explains every component, every function and every word of the language, with examples.
- [The language](../design/language.md) has every rule. The [specification](../../spec) says the same exactly.
- [`examples/`](../../examples) are larger programs to read.
- [`skills/`](../../skills) teaches Mosaic to programs that write code. `mosaic skills --install .` puts it into your project, and `mosaic mcp` gives them documentation and checks.

---

If you change a chapter, run `python3 docs/guide/check.py --format`. It checks and formats every program, and looks for links that lead nowhere.
