# The menu bar, and settings

Status: steps 1 to 3 are built, 30 December 2026: see [the report](../work/local/menus.md), and step 4 too: see [its report](../work/local/settings-window.md). [The keyboard in the row](#the-keyboard-in-the-row) is built as well, see [its report](../work/local/menu-keys.md). [The guide](../guide/12-screens.md#the-menu-bar-and-settings) says how a program uses them. Asked for by the owner. It needs `Command`, whose keys views hear.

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
| macOS, in a window | Nothing in the window. The menus stand in the bar of the system between those of the program and *Window*, while the window has the keyboard, or another one of the program that has no menus itself, such as the settings. `settings` is in the program's own menu below *About* |
| Windows, Linux, pages | A row of `Menu` buttons where `MenuBar` is, with the arrow keys, Alt and roles that menu bars have there. `settings` is the last item of the first menu |
| Phones | The row, because nothing else is there without a keyboard. On an iPad with one, the system shows the same menus besides: while Command is held, and on newer ones in a bar at the top. A menu whose title the system has too, such as *Edit*, comes first in that one |
| Terminals | The row |

Whoever wants the menus on macOS only, because there are buttons for everything, writes `if system.platform() == "macos" { MenuBar(…) }`.

- **A line between two groups.** Commands with another `group` than the one before have a line between them. Nothing new is needed for this.
- **Menus in menus.** `BarMenu` has `menus`: other `BarMenu`s, after its commands.
- **The Edit menu of macOS.** *Undo*, *Cut*, *Copy*, *Paste* and *Select all* are put at the beginning of a menu with the title "Edit", or in one of their own. They do what the keys do, for the field with the focus. Without them, dictation and emoji can't be reached from the bar.

## Who hears a key

The keys of these commands are heard like those of `commands:` on the view around the whole window: after the fields and after views nearer to the focus. On macOS the system asks the menu bar first, so the shell gives a key to the program before the bar, and to the bar only what no view has used. Otherwise ⌘N in a dialog would do another thing than on Linux.

**In another window**, such as the settings: that window hears a key first, with its fields and all of its commands. What it doesn't use goes to the commands in the `MenuBar` of the first window, on macOS, Windows and Linux. The other commands of the first window hear nothing, and neither does anybody if the window in front has a `MenuBar` itself: then those are the menus of the program now, as in the bar of macOS. A letter that is typed in a field there stays there. What others do, looked up in December 2026:

| | A key in a window beside the main one |
| --- | --- |
| [AppKit](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/EventArchitecture/EventArchitecture.html) | The views of the window in front, then the menu bar |
| Windows | The system leaves it to the program. [MFC](https://learn.microsoft.com/en-us/cpp/mfc/tn021-command-and-message-routing) asks an inner window first and then the one with the menus |
| GTK 4 (`gtk_window_set_application` in its source) | The keys of the application are heard in each of its windows, even before the views there |

So all of them let the menus hear it, and two of three ask the window in front first. The rule is in the scene (`leaves_to_menus` and `key_for_menus`), which knows a bar by its role, also the one on macOS that nobody sees. The bar of macOS itself is only for the pointer: its keys go to the program, whichever window is in front.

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

`settings` is a `Command`, so a program chooses itself what it opens: a window of its own, a dialog or a route. The rest is there: values in `storage`, `SettingsLayout`-like pages out of `Section` and `Field`s, and accents and text size of the user from `system`.

A window of its own is one of the `app`: see [windows that open later](#windows-that-open-later).

## Windows that open later

```mosaic
import std.input.{Command, Shortcut}
import std.ui.{MenuBar}

app Notes {
  window Main { App() }
  window Settings(width: 480px, height: 560px) { SettingsPage() }
}

component App {
  consume window
  let choose = Command("Settings…", keys: Shortcut(","), run: () => window.open(.settings))
  MenuBar(menus: [], settings: choose)
}
```

- **The first window is the program, and the others open when they are asked for.** There is no argument that says "later", so nobody can forget it, and the rule is the same on all targets. Before, all windows opened at the start on desktops, and on phones and pages nobody ever saw the second one. A program that wants two windows at the start calls `window.open` in a `mount`.
- **`window.open(.settings)`** opens the window, or brings it to the front if it is open. There is at most one of each. `window.open("https://…")`, which programs in JavaScript have, is an error that names `window.open_url`.
- **The name is checked.** The function takes an `AppWindow`, a type whose values are the windows of the `app` of the package: `window NoteList` is `.note_list`. Such a value can be compared and handed on, and says nothing else about itself. A name that isn't there is an error with the names that are. A package that is used by others has no windows, so its components take an event or a `Command`. No import of the `app` is needed, and a type with the name `Settings` isn't in the way.
- **A window that nobody opens** is a warning.
- **State** is shared through services, as between any two components: both windows see the same `settings`, `storage` and `toasts`. A window has no parameters. What it is about belongs in a service, which outlives it.
- **Closing** it removes its content and nothing else. Closing the first window ends the program, as before. `window.close()` and `window.closing()` are about the window of the component that calls them.

**Where a program has only one window** (pages, phones, terminals, devices, a program inside another one, and tests), the new window covers the first one: a dialog as large as the window, with its title and a cross at the top. Escape closes it, and Back on Android, which is Escape there; the button of a browser that goes back is about places and closes no dialog either. The focus goes back to where it was. The content is the same component, `window.width` is true in it, and `window.close()` and `window.closing()` are about what covers and not about the program. So every window can be reached on every target, and a program needs no second way.

**A test** sees what a phone shows, because the rendered component has the windows of the `app`, too:

```mosaic
test "the settings have a window" {
  let view = render App()
  view.shortcut(",")
  expect view.has(.dialog, "Settings")
}
```

**The tools.** `mosaic render`, `mosaic tree`, `mosaic why` and `mosaic audit` look at all windows of the `app` as if each was open, also at one that nobody has asked for, because whoever looks wants to miss none. Each has the size that the `app` gives it, unless `--size` says one. `mosaic try` begins with the first window, and another one covers it when a step opens it: the answer has the dialog in it, and `click "Close"` works. `mosaic run file.mos:Component` shows a component alone, which has no other windows, and says so when it asks for one.

**How it is made.** The checker makes a component of the content of each window, as before. Beside the content of the first one, and beside what a test renders, it puts one `WindowCover` of the library for each other window. That is an `if` with a `Layer` in it, so it costs nothing until it is needed. An intrinsic function says whether the system has opened a window; if not, the library notes the window as covering. `WindowCover` provides the service `window` anew for its content, which is how `close` and `closing` know what they are about. So the runtimes for pages, phones and terminals need nothing new.

## Steps

| | What | Where |
| --- | --- | --- |
| 1 | `MenuBar` and `BarMenu` in `std/ui` as a row, for all systems | `std` |
| 2 | The bar of macOS: `await window.menu_choice(menus)` gives the number of what was chosen. The menus are one text, so the C interface has one new function and no new types | `std`, `mosaic_shell`, `mosaic_rt`, `mosaic_preview`, tests with a stand-in |
| 3 | *Edit* of the system (built: all programs have it, and one with a menu "Edit" gets it at the beginning of that), and `UIMenuBuilder` on an iPad (built) | `mosaic_shell` |
| 4 | [Windows that open later](#windows-that-open-later) (built) | chapters 15 and 20, `mosaic_check`, `std`, the desktop parts of `mosaic_interp`, `mosaic_preview` and `mosaic_rt` |

## Considered and rejected

- **`menus = [...]` in the `app`.** It is constant and reaches no component.
- **Making the bar out of all commands on the screen.** Order, names of menus and lines would be nobody's decision, and menus would come and go with the focus.
- **A bar only for macOS.** People would write the same commands twice.
- **`window Settings(open: .later)`.** Without it, a window would go on opening at the start on three targets and nowhere on the others. The word would be needed nearly always.
- **`window.open("/settings")`.** A route has no size and no title, an app without routes would need some, and the `router` is one for all windows. It is the right thing for many windows of one kind, one for each note, and can still come: a text is no `AppWindow`.
- **`window.open(Settings)`**, with the name as it is declared. It would be the only capitalized name that is no type, and collides with a `struct Settings`, which such programs have.
- **A view `Window(title: "Settings", on close => …) { … }`** behind an `if`, like a `Dialog`. It needs no names at all and can have any state. But its views would be in the tree of one window and in the scene, focus and theme of another one; it would vanish with the component that wrote it; and asking again couldn't bring it to the front, because the condition is true already.
- **`settings { SettingsPage() }` in the `app`**, with a menu item that comes by itself, as in SwiftUI. It is only for this one window, and the command would be missing in the palette and in buttons.
- **A compile error on targets with one window.** Every program would need an `if` around the same content.
- **A smaller dialog on wide pages.** `window.width` would be that of the page, so the content would choose the wrong layout.
- **Letters that a program chooses, underlined while Alt is held**, as `&File` elsewhere. Every translation would have to choose them again, and the first letters of five or six titles are rarely the same.
