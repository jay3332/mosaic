# Terminal, speed, other languages

Prefer `self.width` to asking for the platform. Where only a terminal needs something, `consume system` and `state in_terminal = system.platform() == "terminal"`.

## Terminal

A cell is 8 by 16 px, colors stay, borders become lines, shadows and small radii go away. Keep heights in steps of 16px, and show the keys. A program that also runs elsewhere needs two heights for what can be pressed: `height: control.target` is 16px in a terminal and 24px in windows and browsers. `mosaic render --terminal` shows it as a terminal does, and `mosaic tree` and `mosaic try` take the same option. A program that is only made for terminals or for the command line is always shown like that. `mosaic new timer --template terminal` makes a program to begin with.

## Speed

- Only what depends on a changed value runs again. There is nothing to memoize.
- Long lists: `Scroll { Column(lazy: true) { for … key … } }` makes only what is near the visible part. Items far away lose their state, so keep what the user did to an item (expanded, typed, chosen) outside of it.
- Put heavy work into a `computed`: it runs once per change. A large value that is only handed on is a `func`, because a `computed` is compared after each change.
- Writing an equal struct or list to a `state` still works out all that reads it. In a loop write `if next != smoke { smoke = next }`.
- `animate`, `enter` and `when` rules don't run program code. Don't animate with `clock.frame()` what they can do.

## Other languages

```mosaic
extern js "marked" version "18" {
  pure func parse(markdown: string) -> string
}

extern c "sqlite3.h" link "sqlite3" {
  type Database = "sqlite3*" close: sqlite3_close_v2 cancel: sqlite3_interrupt
  enum Answer = "int" { case ok = "SQLITE_OK", case busy = "SQLITE_BUSY" }
  func sqlite3_open(path: string, out db: Database?) -> int needs { files }
  func sqlite3_close_v2(db: Database) -> int
  func sqlite3_interrupt(db: Database)
  func sqlite3_busy_timeout(db: Database, ms: int) -> Answer? needs { files }
  func on_change(db: Database, keep changed: (int, string, string, int64) -> void) = "sqlite3_update_hook"
}
```

The cases of an `enum` in a block for C are constants or macros of the header, which has the numbers. `Answer?` gives `none` for a number that no case has, and `Answer` stops the program. `pure` is for functions without effects. `mosaic check` doesn't compare the declarations with the header, so read it. `platform` embeds a native view, such as a map.

- `keep` stands in front of a text, `Bytes`, a list of numbers or a function that C still uses after the call. The program holds it until the handle of the call is closed. Forgetting it for a text is an error that nobody notices.
- A function for C stands for two parameters: the pointer to it, and right behind it the `void *` that C gives back. It may give a number, `bool`, `char` or an optional handle, but not with `keep` or in an `async` call. If the header has no `void *` there, write a small function in C and add it with `sources`.
- For iOS and macOS, a package brings files in Swift: `extern swift "./unlock.swift" { async func ask(reason: string) -> Result<bool, string> }`, or `= "ask(for:)"` for a name with labels. `int` is `Int32` there. Functions, handles and enums can't cross. An `async` function waits for a callback of the system with `withCheckedContinuation`, and makes the program need iOS 15 or macOS 12. It is built with Xcode.
- `cancel:` names the function that ends a running `async` call when its task is cancelled. The program can't call it itself.

Put foreign code behind a `service` with a few functions and types of your own: tests can replace it, and C isn't there on the web. Bytes in a text from C that aren't UTF-8 become U+FFFD.

The other way round, `mosaic build --lib` makes a library for C of what a package exports, and `mosaic build --lib --target web` elements for any page: `Review` in a package `books` is `<books-review title="Emma">`, `is_new` the field `isNew`, `event rate(stars: int)` an event `rate` with the number as `detail`. Exported components can't have `id`, `style`, `hidden` or another name of an HTML element as a property there, nor functions and views. Files of the package (`asset`), `router`, full screen and `shared` are refused for now, with their place. Keys of a `command` are heard while the focus is in the element. `player`, `sounds`, `speech`, `microphone` and `camera` end with the last element that uses them.
