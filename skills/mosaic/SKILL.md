---
name: mosaic
description: Write, change, test and debug user interfaces in Mosaic (.mos files), for web, desktop, mobile and terminal. Use whenever a task touches .mos files, mosaic.toml or the `mosaic` command.
---

# Mosaic

One source runs as HTML and CSS, as a native program, and in a terminal. Everything about a view is written where the view is: there are no style sheets and no class names. The compiler finds most mistakes, and gives exact fixes.

## How to work

1. **Start from a screen that works.** For a whole screen, open the one below that is nearest to it, and change it. For parts, `mosaic outline` lists a package's components with their properties and events. `mosaic docs <words>` finds what the library has: fields, dialogs, menus, tables, charts, navigation and more. Don't guess: `mosaic docs Button` shows an API, and `mosaic docs draw` a word of the language.
2. **Write, then check.** `mosaic check --json` after every edit. `mosaic fix` applies its fixes, and `mosaic explain <code>` says more about a message.
3. **See it.** `mosaic tree App --size 390x844` prints every view with its box and lists problems (overflow, contrast, missing labels). Use it often. `mosaic render App --size 390x844,1280x800 --dark both -o /tmp/app.png` gives a picture: look at it before saying that something looks good.
4. **Try it.** `mosaic try App 'type "New item" "Milk"; press enter; click checkbox "Milk"'` shows what each action changed.
5. **Check for accidents.** `mosaic diff` lists what behaves differently since the last commit, first what you probably didn't mean to change.
6. **Never weaken a `spec`, a `test` or a `budget` to make it pass.** Fix the code. If the spec itself is wrong, say so and leave it for a person.

`mosaic mcp` offers the same as tools.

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

| Instead of | Write |
|---|---|
| `onClick={…}`, `on_click: …` | `on click => save()` or `on click { … }`, inside the parentheses |
| `width: 320`, `1.5rem` | `width: 320px`. Dimensions have units |
| `className`, `style` | arguments, the same for every view: `pad: space.md, background: color.surface_raised` |
| `margin` | `gap` on the container, or `pad` |
| `cond && <A/>`, `cond ? a : b` | `if cond { A() } else { B() }`, also as a value |
| `items.map(i => <Row/>)` | `for i in items key i.id { Row() }` |
| `useState`, `@State` | `state count = 0`, then `count += 1` updates the screen |
| `useEffect` to derive a value | `computed total = …` |
| `useEffect` to load | `async computed user = load_user(id)`, then `match user`. It reloads when `id` changes |
| `useEffect` on change | `watch query { … }` |
| `null`, `undefined`, `nil` | `none`, and `T?`: `x ?? y`, `if let v = x { … }` |
| `'text'` | `"text"`. Single quotes are one character |
| `t("cart.title")`, `NSLocalizedString`, files of keys | `"Your cart"`. The text is the key, and `languages/de.toml` has the translation |
| `"€$price"`, `toLocaleString`, date formatters | `price.money("EUR")`, `n.text()`, `day.text(.long)`, `names.listed()`, which know the person's language |
| `#3b82f6`, `16px` for a gap | `color.accent`, `space.lg`. `raw #3b82f6` is a deliberate exception |
| `setTimeout` | `await clock.sleep(300ms)` with `consume clock`, so that tests control time |

- A block needs `return` to give a value; `= expression` doesn't.
- Arguments, `on` handlers, `when` rules and `use` templates go inside the parentheses, children in the braces. So conditions can't end in a component: `if Card() { … }`.
- Only the first property of a component may be positional: `Text("Hi", color: color.text_muted)`.
- Without a dot, a word in a pattern is a case only at the top of an arm: `case failed(e)`. Elsewhere it is a new name, and a case has its dot: `if let .failed(e) = load`.
- A state called `selected`, `hovered`, `pressed`, `focused`, `disabled` or `checked` changes what `when selected` means. Call it `chosen` or `is_open`.

## Whole screens

Each file in `screens/` is a program with a test. They have no look of their own beyond the library: that comes from the theme.

| File | Shows |
|---|---|
| [landing.mos](screens/landing.mos) | A theme and an `app`, a bar, parts as wide as the window, prices, questions |
| [signup.mos](screens/signup.mos) | A few fields in the middle, mistakes said at the right moment, an answer of the server |
| [form.mos](screens/form.mos) | A long form: a date, a choice without an answer yet, what is missing, the focus goes to the first mistake |
| [dashboard.mos](screens/dashboard.mos) | A sidebar, the one number that matters with its chart, a table that is a list on phones |
| [workspace.mos](screens/workspace.mos) | A tool: a sidebar, a list to choose from, details beside it, a field that sends with Enter |
| [settings.mos](screens/settings.mos) | Groups of rows with switches and choices, a question before something is deleted |
| [article.mos](screens/article.mos) | A page to read: a theme with a serif, lines of the right length, a picture, contents that lead to the parts |
| [checkout.mos](screens/checkout.mos) | A form with the order beside it, which stays in sight, and above it on phones |

## Read when needed

| File | For |
|---|---|
| [language.md](references/language.md) | Types, functions, matching, collections, modules |
| [layout.md](references/layout.md) | Sizes, rows, grids, scrolling, responsive design, overlays. Read before any screen with more than one column |
| [state.md](references/state.md) | State, events, `bind`, services, async, navigation |
| [style.md](references/style.md) | Themes, tokens, templates, hover, motion, drawing |
| [components.md](references/components.md) | What the library has, and when to use which |
| [input.md](references/input.md) | Keyboard, focus, drag, gestures, accessibility |
| [testing.md](references/testing.md) | Tests, fakes, specs, budgets |
| [translating.md](references/translating.md) | More than one language: `languages/de.toml`, `Words`, forms for numbers. Read before translating |
| [targets.md](references/targets.md) | Web, native, terminal, size and speed, calling C, Rust and JavaScript |

To make something look good, use the skill `mosaic-design`. To turn React, SwiftUI, Tailwind or HTML into Mosaic, use `mosaic-port`.
