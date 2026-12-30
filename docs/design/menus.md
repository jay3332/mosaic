# The menu bar, and settings

Status: steps 1 to 3 are built, 30 December 2026: see [the report](../work/local/menus.md). [The keyboard in the row](#the-keyboard-in-the-row) is built too, see [its report](../work/local/menu-keys.md). Asked for by the owner. It needs `Command`, whose keys views hear.

## What was there before

On macOS every program had the menus that the system expects: *About*, *Services*, *Hide* and *Quit*, and *Window* with *Close*, *Minimize* and *Zoom* (`mosaic_shell/src/apple/macos/menu.rs`). A program can't add anything. A `Command` has a title, a group, an icon, keys, `disabled` and what it does, and shows itself in buttons, menus and the palette.

## What programs write

```mosaic
component Main {
  state notes: List<Note> = []
  state is_choosing = false
  let create = Command("New note", keys: Shortcut("n"), run: () => notes.push(Note()))
  let clear = Command("Delete all", disabled: notes == [], run: () => notes = [])
  let choose = Command("Settings…", keys: Shortcut(","), run: () => is_choosing = true)

  MenuBar(menus: [BarMenu("File", [create]), BarMenu("Edit", [clear])], settings: choose)
  NoteList(notes)
  SettingsDialog(bind open: is_choosing)
}
```

`MenuBar` is an ordinary component in the content of a window, because what a menu does is nearly always about the state of a component. An argument of the `app` couldn't reach that. `BarMenu` is a struct and not a view, so that the same list can become views or the menus of the system.

| Where | What is seen |
| --- | --- |
| macOS, in a window | Nothing in the window. The menus stand in the bar of the system between those of the program and *Window*, while the window has the keyboard. `settings` is in the program's own menu below *About* |
| Windows, Linux, pages | A row of `Menu` buttons where `MenuBar` is, with the arrow keys, Alt and roles that menu bars have there. `settings` is the last item of the first menu |
| Phones | The row, because nothing else is there without a keyboard. On an iPad with one, the system shows the same menus besides: while Command is held, and on newer ones in a bar at the top. A menu whose title the system has too, such as *Edit*, comes first in that one |
| Terminals | The row |

Whoever wants the menus on macOS only, because there are buttons for everything, writes `if system.platform() == "macos" { MenuBar(…) }`.

- **A line between two groups.** Commands with another `group` than the one before have a line between them. Nothing new is needed for this.
- **Menus in menus.** `BarMenu` has `menus`: other `BarMenu`s, after its commands.
- **The Edit menu of macOS.** *Undo*, *Cut*, *Copy*, *Paste* and *Select all* are put at the beginning of a menu with the title "Edit", or in one of their own. They do what the keys do, for the field with the focus. Without them, dictation and emoji can't be reached from the bar.

## Who hears a key

The keys of these commands are heard like those of `commands:` on the view around the whole window: after the fields and after views nearer to the focus. On macOS the system asks the menu bar first, so the shell gives a key to the program before the bar, and to the bar only what no view has used. Otherwise ⌘N in a dialog would do another thing than on Linux.

**Behind a dialog** these commands can't be chosen in the bar of macOS either, nor on an iPad: they are grey while keys wouldn't reach them, because a layer that takes the window is in front. That is one question to the scene, `hears_keys_at`, about the view of the `MenuBar`. The menus of the system stay: *Edit*, *Window*, and *About* to *Quit*. A command of the program with the keys of one of the system, such as its own *Undo*, does there what the system's does, for the field in the dialog.

## The keyboard in the row

What others do, looked up in December 2026:

| | F10 | Alt alone | Alt with a letter |
| --- | --- | --- | --- |
| Windows | To the first title, and back | The same | Opens the menu with that underlined letter |
| GTK 4 | To the first title | Underlines the letters, and nothing else | Opens it |
| Qt | Nothing of its own | To the first title and back, on Windows only | Opens it. Escape leads to the title, and once more to where the keyboard was |
| Firefox and VS Code, on Windows and Linux (known, not looked up) | To the first title | To the first title and back | Opens it |
| [ARIA practices](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/) | Nothing | Nothing | Nothing. Down opens a menu with its first entry, Up with its last one, a letter goes to a title |

So here, in windows on Windows and Linux and in terminals:

- **F10**, or **Alt** that is pressed and let go with nothing in between, brings the keyboard to the first title. The same again, or Escape, brings it back to where it was, also to nothing. A command of the program with F10 comes first, and Alt still works then. Terminals don't hear Alt alone.
- **Alt with a letter** opens the menu whose title begins with it. With two of them, the same key goes from one to the next. No letters are underlined: it is always the first one. Assistive technology hears the key with the title. Everything in the program that uses the key comes first.
- **Escape** in a menu leads to its title, and from there back. Whoever chooses something is back at once, so that typing goes on.
- The scene does this for the first view with `role: .menu_bar` that keys can reach, so it is the same in native programs and in `mosaic run`, and std needs no code for it. Behind a dialog nothing happens.

**On pages** F10 and Alt stay with the browser: they open its own menus on Windows and Linux, and Alt with a letter does different things in each. Tab leads into the row. What happens inside of the row is the same everywhere, as in the ARIA practices: with a key, a menu opens at its first entry, or with Up at its last one, and a letter opens the menu that begins with it. The arrow keys lead from one menu to the next, also out of a menu inside another. Titles without room, on a phone or with large text, go on in a second row.

## Settings

`settings` is a `Command`, so a program chooses itself what it opens: a dialog, a route, or later a window of its own. The rest is there: values in `storage`, `SettingsLayout`-like pages out of `Section` and `Field`s, and accents and text size of the user from `system`.

**A window of its own** needs windows that open when they are asked for, and close without ending the program: `window Settings(open: .later, width: 480px) { SettingsPage() }`, and `window.show(.settings)`. That is [additions 10](additions.md#what-is-still-missing), *several windows*: first a level for each window in chapter 15. It isn't part of the first step.

## Steps

| | What | Where |
| --- | --- | --- |
| 1 | `MenuBar` and `BarMenu` in `std/ui` as a row, for all systems | `std` |
| 2 | The bar of macOS: `await window.menu_choice(menus)` gives the number of what was chosen. The menus are one text, so the C interface has one new function and no new types | `std`, `mosaic_shell`, `mosaic_rt`, `mosaic_preview`, tests with a stand-in |
| 3 | *Edit* of the system (built: all programs have it, and one with a menu "Edit" gets it at the beginning of that), and `UIMenuBuilder` on an iPad (built) | `mosaic_shell` |
| 4 | Windows that open later | chapters 15 and 20, all runtimes |

## Considered and rejected

- **`menus = [...]` in the `app`.** It is constant and reaches no component.
- **Making the bar out of all commands on the screen.** Order, names of menus and lines would be nobody's decision, and menus would come and go with the focus.
- **A bar only for macOS.** People would write the same commands twice.
- **Letters that a program chooses, underlined while Alt is held**, as `&File` elsewhere. Every translation would have to choose them again, and the first letters of five or six titles are rarely the same.
