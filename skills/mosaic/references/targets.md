# Terminal, speed, other languages

Prefer `self.width` to asking for the platform. Where only a terminal needs something, `consume system` and `state in_terminal = system.platform() == "terminal"`.

## Terminal

A cell is 8 by 16 px, colors stay, borders become lines, shadows and small radii go away. Keep heights in steps of 16px, and show the keys. A program that also runs elsewhere needs two heights for what can be pressed: `height: control.target` is 16px in a terminal and 24px in windows and browsers. `mosaic new timer --template terminal` makes a program to begin with.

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
  type Database = "sqlite3*" close: sqlite3_close_v2
  enum Answer = "int" { case ok = "SQLITE_OK", case busy = "SQLITE_BUSY" }
  func sqlite3_open(path: string, out db: Database?) -> int needs { files }
  func sqlite3_close_v2(db: Database) -> int
  func sqlite3_busy_timeout(db: Database, ms: int) -> Answer? needs { files }
}
```

The cases of an `enum` in a block for C are constants or macros of the header, which has the numbers. `Answer?` gives `none` for a number that no case has, and `Answer` stops the program. `pure` is for functions without effects. `mosaic check` doesn't compare the declarations with the header, so read it. `platform` embeds a native view, such as a map.

Put foreign code behind a `service` with a few functions and types of your own: tests can replace it, and C isn't there on the web. A text from C that isn't UTF-8 stops the program.
