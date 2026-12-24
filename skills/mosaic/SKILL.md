---
name: mosaic
description: Write, change, test and debug user interfaces in Mosaic (.mos files), for web, desktop, mobile and terminal. Use whenever a task touches .mos files, mosaic.toml or the `mosaic` command.
---

# Mosaic

Mosaic is a language for user interfaces. One source runs as HTML and CSS, as a native program, and in a terminal. Everything about a view is written where the view is: there are no style sheets,
no class names and no selectors. The compiler finds most mistakes, and gives exact fixes.

## How to work

1. **Look before writing.** `mosaic outline` lists a package's components with their properties and events. `mosaic docs <words>` finds library components. Use what exists: the library has buttons, fields, dialogs, menus, tables, charts, calendars, navigation and more.
2. **Write, then check.** `mosaic check --json` after every edit. Apply its fixes with `mosaic fix`. Don't guess at an API: `mosaic docs Button` shows it.
3. **See it.** `mosaic tree App --size 390x844` prints every view with its box and lists problems (overflow, contrast, missing labels). It costs few tokens, so use it often. `mosaic render App --size 390x844,1280x800 --dark both -o /tmp/app.png` gives a picture: look at it before saying that something looks good.
4. **Try it.** `mosaic try App 'type "New item" "Milk"; press enter; click checkbox "Milk"'` shows what each action changed.
5. **Check for accidents.** `mosaic diff` lists what behaves differently since the last commit. Things you didn't mean to change come first.
6. **Never weaken a `spec`, a `test` or a `budget` to make it pass.** Fix the code. If the spec itself is wrong, say so and leave it for a person: `mosaic approve` refuses anyone else.

Tools are also available through MCP (`mosaic mcp`) with the same names.

## The language in one example

```mosaic
struct Item {
  id: int
  text: string
  done: bool = false
}

export component Todo {
  property title: string = "To do"          // input; required when it has no default
  event finish?(count: int)                 // output; `?` means it may be ignored
  state items: List<Item> = []              // owned here, changed by assigning
  state draft = ""
  computed left = items.count_where(i => !i.done)   // always up to date, never assigned

  func add() {
    if draft.trim() == "" { return }
    items.push(Item(id: items.count, text: draft.trim()))
    draft = ""
  }

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    Heading(title, level: 1)
    Row(gap: space.sm) {
      TextField(label: "New item", hide_label: true, value: bind draft, on submit => add(), fill: true)
      Button(use Primary, on click => add()) { "Add" }
    }
    for item in items key item.id {
      Checkbox(label: item.text, value: item.done, on change(v) {
        items = items.map(i => if i.id == item.id { i.with(done: v) } else { i })
        if left == 0 { finish(items.count) }
      })
    }
    if items.is_empty { EmptyState(title: "Nothing to do", icon: .check) } else { Text("$left left", color: color.text_muted) }
  }
}

test "adds an item" {
  let view = render Todo()
  view.find(.text_field, "New item").type("Milk")
  view.find(.button, "Add").click()
  expect view.text.contains("1 left")
}
```

## What trips people up

| Instead of | Write | Why |
|---|---|---|
| `onClick={…}`, `on_click: …` | `on click => save()` or `on click { … }` | Handlers are arguments that start with `on` |
| `width: 320` | `width: 320px` | Dimensions have units. `1.5rem` doesn't exist; use tokens |
| `className`, `style` | arguments: `pad: space.md, background: color.surface_raised` | Every view takes the same look arguments |
| `margin` | `gap` on the container, or `pad` | There are no margins |
| `cond && <A/>`, `cond ? a : b` | `if cond { A() } else { B() }` | `if` and `match` work everywhere, also as values |
| `items.map(i => <Row/>)` | `for i in items key i.id { Row() }` | In views, loop with `for` |
| `useState`, `@State` | `state count = 0`, then `count += 1` | Assigning updates the screen |
| `useEffect` to derive a value | `computed total = …` | No copies to keep in sync |
| `useEffect` to load | `async computed user = load_user(id)`, then `match user` | Reloads when `id` changes, cancels the old call |
| `useEffect` on change | `watch query { … }` | |
| `null`, `undefined`, `nil` | `none`, and `T?` | `x ?? y`, `if let v = x { … }` |
| `'text'` | `"text"` | Single quotes are one character |
| `#3b82f6`, `16px` for a gap | `color.accent`, `space.lg` | Look comes from the theme. `raw #3b82f6` for a deliberate exception |
| `3 / 2.0` with `int`s | `float(a) / float(b)` | Nothing lossy or surprising converts by itself |
| `setTimeout` | `await clock.sleep(300ms)` with `consume clock` | Time is a service, so tests control it |

- A block needs `return` to give a value; `= expression` doesn't.
- The view's own arguments, `on` handlers, `when` rules and `use` templates all go inside the parentheses. Only children go in the braces.
- Braces after a call are children, so `if Card() { … }` is not allowed: conditions can't end in a component.
- Positional arguments come first, and only the first property of a component may be positional: `Text("Hi", color: color.text_muted)`.

## Read when needed

| File | For |
|---|---|
| [references/language.md](references/language.md) | Types, functions, matching, collections, modules |
| [references/layout.md](references/layout.md) | Sizes, rows, grids, scrolling, responsive design, overlays. Read before any screen with more than one column |
| [references/state.md](references/state.md) | State, events, `bind`, services, async, navigation, lifetime |
| [references/style.md](references/style.md) | Themes, tokens, templates, states such as hover, motion |
| [references/components.md](references/components.md) | What the library has, and when to use which |
| [references/input.md](references/input.md) | Keyboard, focus, gestures, drag, accessibility |
| [references/testing.md](references/testing.md) | Tests, fakes, specs, budgets |
| [references/targets.md](references/targets.md) | Web, native, terminal, building, size and speed, calling C, Rust and JavaScript |

To make something look good, use the skill `mosaic-design`. To turn React, SwiftUI, Tailwind or HTML into Mosaic, use `mosaic-port`.
