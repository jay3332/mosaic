---
name: mosaic
description: Write, change, test and debug user interfaces in Mosaic (.mos files), for web, desktop, mobile and terminal. Use whenever a task touches .mos files, mosaic.toml or the `mosaic` command.
---

# Mosaic

A language for user interfaces, with one source for the web, native windows and terminals. Everything about a view is written where the view is: there are no style sheets and no class names.

## How to work

If there is no command `mosaic`, ask whether you may install it: `curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh`, or on Windows `irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex`.

1. **Start from what works.** `mosaic new garden --template app` makes a package (or `phone`, `dashboard`, `site`, `terminal`, `tool`, `game`, `library`, and `bare` for a design of its own). For a whole screen, open the one below that is nearest to it, and change it. `mosaic outline` lists the components of a package with their properties and events.
2. **Look it up.** `mosaic docs Button` shows an API, `mosaic docs draw` a word of the language with an example, `mosaic docs pick a date` searches, and `mosaic icons delete` finds icons by meaning.
3. **Check after each edit**: `mosaic check`. `mosaic fix` writes missing imports and makes the other fixes that are certain, `mosaic explain <code>` says more about a message (if a warning is wrong in one place: `@allow(call.unnamed, "why")` in front of it), and `mosaic fmt` formats.
4. **See it**: `mosaic tree src/main.mos --size 390x844,1280x800 --dark both` prints each view with its words, place and size, and lists problems: what is cut off, can't be read, has no name or can't be reached with the keyboard. `src/main.mos:Ask --props '{"name": "Ana"}'` shows one component, and `--after 'click button "Delete"'` does something first, for what comes later, such as an open dialog.
   `mosaic render` takes the same options and makes a picture, `-o out.png`: look at it before you say that something looks good. With `--test "adds a row"`, both show what this test has on the screen at its end, or where it fails: the way to see a state that takes several steps.
   `mosaic try src/main.mos 'type "New item" "Milk"; press enter'` uses the program, and says what each action changed.
   `mosaic why src/main.mos:12 width` says why a view looks as it does, before you guess: what decides a property, what is hidden by that, and how the layout came to a size. `mosaic why App '#save' background --after 'hover #save'` does it for a view with an `id`.
   All of this starts anew each time. A program that runs keeps what is done in it: `mosaic run` shows it to a person, and `mosaic run --hidden` to nobody but you. `mosaic apps` says its number, and `mosaic tree 1`, `mosaic try 1 '…'`, `mosaic render 1 -o out.png` and `mosaic state 1` look at it and use it, also while a person does. It goes on with your edits.
   Never guess how long something takes: `wait text "Saved"`, `wait gone "Loading"` and `wait idle` are actions of `mosaic try`. `mosaic log 1 --since 30s` says what has happened in it, by a person or by you: look at it once first, because a program notes nothing before, and then let the person show you the mistake. Passwords are `•••` everywhere.
5. **Run the tests**: `mosaic test`, or `mosaic test "adds a row"` for those with this in their name. `mosaic prove` tries the promises, each `spec`, in all sizes, texts and themes. `mosaic states src/main.mos:Checkout` lists all states that a component can be in, and out of which nothing leads. When something is slow, `mosaic profile src/main.mos:App 'click button "Add"'` counts the steps by line and function. `mosaic audit` tries the program against WCAG and names what failed, the most important first, with the place, what was measured and what to change; `--json` has all of it under `findings`. What a person has to look at is no task for you: never answer these questions yourself. Say what you didn't try, such as a real browser.
6. **Look at what else has changed**: `mosaic diff` runs your version and the last commit next to each other, and says what looks or works differently. First comes what you didn't touch: those are the accidents. `mosaic diff main --component Card` is about one component since another commit.
7. **Never weaken a `spec` or a `test` to make something pass.** Fix the code. If the test is wrong, say so and leave it for a person.

The server `mosaic mcp` has most of this as tools.

## The language in one example

```mosaic
import std.ui.{Button, Checkbox, EmptyState, Heading, TextField}

struct Item {
  id: int
  text: string
  done: bool = false
}

export component Todo {
  property title: string = "To do" // input; required when it has no default
  event finish?(count: int) // output; `?` means it may be ignored; `finish != none`: somebody listens
  state items: List<Item> = [] // owned here, changed by assigning
  state draft = ""
  computed left = items.count_where(i => !i.done) // always up to date, never assigned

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
    for (i, item) in items.enumerated() key item.id {
      Checkbox(
        label: item.text,
        value: item.done,
        on change(v) {
          items[i].done = v
          if left == 0 { finish(items.count) }
        },
      )
    }
    if items.is_empty {
      EmptyState(title: "Nothing to do", icon: .check)
    } else {
      Text("$left left", color: color.text_muted)
    }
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
| `onClick={…}`, `on_click: …` | `on click => save()` or `on click { … }`, inside the parentheses. Children go into the braces |
| `className`, `style`, `margin` | arguments, the same for every view: `pad: space.md, background: color.surface_raised`, and `gap` on the container |
| `320`, `16px` for a gap, `#3b82f6` | `320px`, `space.lg`, `color.accent`. `raw #3b82f6` is a deliberate exception |
| `cond ? a : b`, `cond && <A/>` | `if cond { a } else { b }`, `if cond { A() }` |
| `items.map(i => <Row/>)` | `for i in items key i.id { Row() }` |
| `[...xs, x]`, `a + b` for lists | `xs.push(x)` changes the list, `a.concat(b)` makes one of both |
| `useEffect` to derive, to load, on change | `computed total = …`, `async computed user = load_user(id)` with `match user`, `watch query { … }` |
| `null`, `undefined` | `none`, and `T?`: `x ?? y`, `if let v = x { … }` |
| `t("cart.title")`, `NSLocalizedString`, files of keys | `"Your cart"`. The text is the key, and `languages/de.toml` has the translation |
| `"€$price"`, `toLocaleString`, date formatters | `price.money("EUR")`, `n.text()`, `day.text(.long)`, `names.listed()`, which know the person's language |
| `setTimeout` | `await clock.sleep(300ms)` with `consume clock`, so that tests control time |
| `text-align: center` | `text_align: .center` on the `Text`. `align` is for the children of a container |

- The plain views such as `Row`, `Text` and `Box` need no import, and everything else of the library does. Write the names, and `mosaic fix` writes the lines.
- A component has one root view. A `Dialog` behind an `if` and `Toasts()` stand in it, as the last ones of a `Column`.
- Nothing scrolls by itself, and what doesn't fit is cut off: `Scroll(width: .fill, height: 100%) { Page(title: …) { … } }`. Only in a `SidebarLayout` does `Page` scroll.
- A block needs `return` to give a value, `= expression` doesn't.
- A state called `selected`, `hovered`, `pressed`, `focused`, `disabled` or `checked` changes what `when selected` means. Call it `chosen` or `is_open`.

## Whole screens

Programs with a test each, in `screens/`. Their look comes from the theme.

| File | Shows |
|---|---|
| [landing.mos](screens/landing.mos) | A theme and an `app`, a bar, parts as wide as the window, prices, questions |
| [signup.mos](screens/signup.mos) | A few fields in the middle, mistakes said at the right moment, an answer of the server |
| [form.mos](screens/form.mos) | A long form: a date, a choice without an answer yet, what is missing |
| [dashboard.mos](screens/dashboard.mos) | A sidebar, the one number that matters with its chart, a table that is a list on phones |
| [workspace.mos](screens/workspace.mos) | A tool: a sidebar, a list to choose from, details beside it, a field that sends with Enter |
| [settings.mos](screens/settings.mos) | Groups of rows with switches and choices, a question before something is deleted |
| [article.mos](screens/article.mos) | A page to read: a theme with a serif, a picture, contents that lead to the parts |
| [checkout.mos](screens/checkout.mos) | A form with the order beside it, which stays in sight, and above it on phones |

## Read when needed

If you may not open these files, `docs` has them too: the tool with the words `references/state.md`, or `mosaic docs references/state.md`.

| File | For |
|---|---|
| [language.md](references/language.md) | Types, texts for people, functions, matching, collections, modules |
| [layout.md](references/layout.md) | Sizes, scrolling, different screens, overlays. Read it before any screen with more than one column |
| [state.md](references/state.md) | State, events, `bind`, services, loading, addresses |
| [style.md](references/style.md) | Themes, tokens, templates, hover, motion, drawing |
| [components.md](references/components.md) | What the library has, and when to use which |
| [input.md](references/input.md) | Keyboard, focus, carrying things to other places, drag, accessibility |
| [testing.md](references/testing.md) | Tests and fakes |
| [translating.md](references/translating.md) | More than one language: `languages/de.toml`, `Words`, forms for numbers. Read before translating |
| [targets.md](references/targets.md) | Terminal, speed, calling C, Rust, Swift and JavaScript |

To make something look good, use the skill `mosaic-design`. To turn React, SwiftUI, Tailwind or HTML into Mosaic, use `mosaic-port`.
