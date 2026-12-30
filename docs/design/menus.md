# The menu bar, and settings

Status: design, 30 December 2026. Asked for by the owner. It needs `Command` as it is in `local/both-next`, where views hear the keys of commands.

## What is there today

On macOS every program has the menus that the system expects: *About*, *Services*, *Hide* and *Quit*, and *Window* with *Close*, *Minimize* and *Zoom* (`mosaic_shell/src/apple/macos/menu.rs`). A program can't add anything. A `Command` has a title, a group, an icon, keys, `disabled` and what it does, and shows itself in buttons, menus and the palette.

## What programs write

```mosaic
component Main {
  state notes: List<Note> = []
  state is_choosing = false
  let create = Command("New note", keys: Shortcut("n"), run: () => notes.push(Note()))
  let clear = Command("Delete all", disabled: notes == [], run: () => notes = [])
  let choose = Command("Settings…", keys: Shortcut(","), run: () => is_choosing = true)

  MenuBar(settings: choose) {
    BarMenu("File", [create])
    BarMenu("Edit", [clear])
  }
  NoteList(notes)
  SettingsDialog(bind open: is_choosing)
}
```

`MenuBar` is an ordinary component in the content of a window, because what a menu does is nearly always about the state of a component. An argument of the `app` couldn't reach that.

| Where | What is seen |
| --- | --- |
| macOS, in a window | Nothing in the window. The menus stand in the bar of the system between those of the program and *Window*, while the window has the keyboard. `settings` is in the program's own menu below *About* |
| Windows, Linux, pages | A row of `Menu` buttons where `MenuBar` is, with the arrow keys, Alt and roles that menu bars have there. `settings` is the last item of the first menu |
| Phones | Nothing. All that is in a menu has to be reachable in another way, too. On an iPad with a keyboard, the system shows the same menus |
| Terminals | The row |

`look: .row` shows the row on macOS too, and `look: .system` leaves it out everywhere else, for programs that have buttons for everything.

- **A line between two groups.** Commands with another `group` than the one before have a line between them. Nothing new is needed for this.
- **Menus in menus.** `BarMenu` has children: other `BarMenu`s, after its commands.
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
| 2 | The bar of macOS: `window.menus` as a list of plain values (title, spoken keys, `disabled`, a number) that the shell compares with the last one, and a call back with the number | `std`, `mosaic_shell`, `mosaic_rt`, `mosaic_preview`, tests with a stand-in |
| 3 | *Edit* of the system, and `UIMenuBuilder` on an iPad | `mosaic_shell` |
| 4 | Windows that open later | chapters 15 and 20, all runtimes |

## Considered and rejected

- **`menus = [...]` in the `app`.** It is constant and reaches no component.
- **Making the bar out of all commands on the screen.** Order, names of menus and lines would be nobody's decision, and menus would come and go with the focus.
- **A bar only for macOS.** People would write the same commands twice.
