# The menu bar, and settings

Status: steps 1 to 3 are built, 30 December 2026: see [the report](../work/local/menus.md). Asked for by the owner. It needs `Command`, whose keys views hear.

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
