# 9 Input

People use programs with a mouse, a finger, a keyboard, their voice, or a device that reads the screen to them. If you use the components of the library, all of that works. This chapter is about forms, keys, and what to think of when you make something of your own.

## A form

```mosaic
struct Draft {
  title: string = ""
  author: string = ""
  pages: int = 200
  genre: string? = none
  is_owned: bool = true
}

export component App {
  state draft = Draft()
  state tried = false
  computed title_error = if draft.title.trim() == "" { "Every book has a title" } else { "" }

  func save() {
    tried = true
    if title_error != "" { return }
    print("Saved ${draft.title}")
  }

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    TextField(
      label: "Title",
      value: bind draft.title,
      error: if tried { title_error } else { "" },
      on submit => save(),
    )
    TextField(label: "Author", value: bind draft.author, hint: "First name first", on submit => save())
    NumberField(label: "Pages", value: bind draft.pages, low: 1, high: 5000)
    Select(
      label: "Genre",
      options: ["Novel", "Essay", "Poetry"],
      name: genre => genre,
      value: draft.genre,
      on change(genre) => draft.genre = genre,
    )
    Checkbox(label: "I have it at home", value: bind draft.is_owned)
    Row(justify: .end) {
      Button(use Primary, on click => save()) { "Save" }
    }
  }
}
```

![A form with the fields title, author, pages and genre, a box to check, and a blue button](book-form.png)

- One `struct` holds all of the form. `bind draft.title` changes only this part of it.
- The error is `computed`, so it is always up to date. It is shown only after the first try, because nobody likes to be corrected before they have begun.
- A label stands above its field and stays. A `placeholder` goes away as soon as somebody types, so it can't replace the label.
- `print` writes something for you to read, where you started the program.

## Pointer

`on click` works on every view. There are more events:

| Event | Happens |
|---|---|
| `click`, `double_click`, `long_press` | The view is pressed: once, twice, for half a second |
| `context_menu` | With the right button, or a long press |
| `hover(inside)` | The pointer comes or goes |
| `drag(d)` | Something is pressed and moved |
| `drop(items)` | Files or text are dropped on it |
| `focus`, `blur` | The keyboard comes to it, or leaves |
| `appear`, `resize(size)` | It is on the screen for the first time, or has another size |

What is in parentheses comes with the event. Leave it out when you don't need it.

A `drag` tells where the pointer is, also as a part of the view. That is enough for a slider of your own:

```mosaic
component PageSlider {
  property page: int
  property pages: int
  event page_change(page: int)
  computed part = 1x * (float(page) / float(pages))

  func go(to: int) { page_change(to.clamp(1, pages)) }

  Box(
    role: .slider,
    label: "Page",
    value_text: "$page of $pages",
    height: 32px,
    align: .start,
    focusable: true,
    cursor: .pointer,
    on drag(d) => go((float(pages) * d.x_ratio).round()),
    on key(k) {
      if k.is(.right) {
        go(page + 1)
      } else if k.is(.left) {
        go(page - 1)
      } else {
        return false
      }
      return true
    },
  ) {
    Box(width: 100%, height: 8px, radius: radius.full, background: color.surface_sunken)
    Box(width: part, height: 8px, radius: radius.full, background: color.accent)
  }
}

export component App {
  state page = 80
  Column(pad: space.xl, gap: space.md, max_width: 480px) {
    Text("Page $page", font: font.heading.numeric)
    PageSlider(page: bind page, pages: 612)
  }
}
```

![The words "Page 80" above a bar that is a little filled](page-slider.png)

`d.x_ratio` is 0 at the start of the view and 1 at its end. The rest is for people without a mouse, and the next two sections explain it.

## Keyboard

One view has the **focus**, and gets what is typed. Tab goes to the next one, in the order of your program. Everything with an `on click` can have the focus, and reacts to Enter and Space.

`on key(k)` gets each key. `k.is(.right)` asks for a key by its name, and `k.shortcut("s")` for Command+S on a Mac and Control+S elsewhere. The handler gives `true` when it has used the key. Otherwise the key goes on to the view around it. So shortcuts for the whole program belong to its outermost view:

```mosaic
export component App {
  state books = ["Emma", "Dune", "Kindred"]
  state chosen = 0

  Column(
    width: .fill,
    height: .fill,
    pad: space.xl,
    gap: space.xs,
    focusable: true,
    autofocus: true,
    on key(k) {
      if k.is(.down) {
        chosen = min(chosen + 1, books.count - 1)
      } else if k.is(.up) {
        chosen = max(chosen - 1, 0)
      } else if k.shortcut("n") {
        books.push("New book ${books.count + 1}")
      } else {
        return false
      }
      return true
    },
  ) {
    for (i, book) in books.enumerated() key book {
      Row(
        pad: space.sm,
        radius: radius.sm,
        background: if i == chosen { color.accent_soft } else { .clear },
        color: if i == chosen { color.on_accent_soft } else { color.text },
      ) { Text(book) }
    }
    Text("Arrow keys choose, Ctrl+N adds one", font: font.caption, color: color.text_muted)
  }
}
```

![Three titles below each other, the first one on a blue ground, and a small gray line about keys](book-keys.png)

- `focus_group: .vertical` on a container makes a list one stop for Tab, and the arrow keys go through what is inside. Menus and tabs of the library do that.
- `focus.to("name")` moves the focus to the view with `id: "name"`, for instance to the first field with a mistake. `focus` is a service: write `consume focus` in the component, as in [the next chapter](10-shared-state.md).
- The ring around what has the focus is there for a reason. Don't take it away.

## For everybody

About one person in six has a disability, and everybody has one sometimes: a broken arm, bright sun, a child asleep. Mosaic insists on the most important things and does others by itself.

- **Everything that can be pressed has a name.** It is the text inside, or `label: "Close"`. A button with only an icon and no name is a mistake, and the program isn't built.
- **Pictures have a `label`,** or say `label: .decorative`.
- **`role` says what something is,** when it isn't a button: `role: .slider`, `role: .tab`, `role: .list`. Library components have the right ones.
- **`live: .polite`** on a text that changes by itself, such as "3 results", has it read aloud.
- **Color is never the only sign.** Beside the red there is a word or an icon.
- **What works with the pointer works with the keyboard.** `mosaic tree` lists what doesn't.

To hear what a person hears who can't see the screen, look at `view.spoken` in a [test](14-tests.md).

## Gestures of your own

`drag` and `long_press` are enough most of the time. For anything else, a `gesture` describes step by step what counts:

```mosaic
gesture SwipeAway(distance: px = 80px) {
  event done()
  state from: Point = .zero

  when idle {
    on pointer_down(p) {
      from = p.position
      go pressed
    }
  }
  when pressed {
    on pointer_move(p) {
      if (p.position.x - from.x).abs() > 10px {
        claim()
        go moving
      }
    }
    on pointer_up => go idle
  }
  when moving {
    on pointer_up(p) {
      if (p.position.x - from.x).abs() > distance { done() }
      go idle
    }
  }
}

export component App {
  state books = ["Emma", "Dune", "Kindred"]

  Column(pad: space.xl, gap: space.sm, max_width: 400px) {
    for book in books key book {
      Row(
        use SwipeAway(on done => books.remove_where(b => b == book)),
        pad: space.sm,
        gap: space.sm,
        background: color.surface_raised,
        radius: radius.md,
      ) {
        Text(book, fill: true)
        IconButton(
          use Small,
          icon: .x,
          label: "Remove $book",
          on click { books.remove_where(b => b == book) },
        )
      }
    }
  }
}
```

![Three titles on white fields, each with a small cross](swipe.png)

It is a small machine with **phases**. The first one, `idle`, is where it waits. `go` changes to another. In `pressed` it isn't clear yet whether this becomes a click or a swipe. When the finger has moved ten pixels to the side, it is a swipe: `claim()` takes the press for this gesture alone, so nothing scrolls and no click follows.

There is a button with a cross, too. Not everybody can swipe, and nobody can see that it is possible.

---

[Look](08-look.md) · [Contents](README.md) · Next: [Shared state](10-shared-state.md)
