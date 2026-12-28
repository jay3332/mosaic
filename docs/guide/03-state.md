# 3 State

The card of the last chapter never changes. A program becomes one when it remembers something, and shows it.

## Remember a number

```mosaic
import std.ui.{Button}

export component App {
  state page = 1

  Column(pad: space.xl, gap: space.lg, align: .start) {
    Text("You are on page $page", font: font.heading)
    Row(gap: space.sm) {
      Button(on click => page += 10) { "Ten pages" }
      Button(use Primary, on click => page += 1) { "One page" }
    }
  }
}
```

![The words "You are on page 1", with two buttons below](page-counter.png)

`state page = 1` is something that the component remembers. It begins with 1. When it changes, everything on the screen that depends on it changes too. You don't tell the text to update, and you can't forget to.

`on click => page += 1` says what happens when somebody presses the button. `on` begins every **handler**, `click` is the event, and what follows the arrow is done. `page += 1` is short for `page = page + 1`.

In a text, `$page` is replaced by the value of `page`. For anything longer than a name, use braces: `"${page + 1} is next"`.

> **If you know React:** `state` is like `useState`, but you assign to it, and the new value is there in the next line. There are no lists of dependencies, no stale values in handlers, and nothing to memoize.
>
> **If you know SwiftUI:** `state` is `@State`.

## What follows from it

A book has a number of pages, and you want to know how much is left. You could remember that too, and change it with every click. Don't: two things that must agree will disagree one day. Say how it is *calculated*:

```mosaic
import std.ui.{Button, Progress}

const pages = 387

export component App {
  state page = 1
  computed left = pages - page
  computed part = Ratio.of(page, pages)

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    Text(if left == 0 { "Finished!" } else { "$left pages to go" }, font: font.heading)
    Progress(label: "Read so far", value: part)
    Row(gap: space.sm) {
      Button(disabled: page == 1, on click => page = 1) { "Start again" }
      Button(use Primary, disabled: left == 0, on click => page = min(page + 10, pages)) { "Read ten pages" }
    }
  }
}
```

![The words "386 pages to go", a bar that is almost empty, and two buttons, the first of them gray](page-progress.png)

- `const` is a value that never changes. It stands outside of the component, because it belongs to nobody in particular.
- `computed` is a value that follows from others. It is always right, and it is only calculated when something in it has changed.
- `if … { … } else { … }` gives one of two values. It works wherever a value is needed.
- `disabled: left == 0` turns the button off when there is nothing left to read. `==` asks whether two things are equal.
- `min(page + 10, pages)` is the smaller of two numbers, so the last click doesn't go past the end.
- `Ratio.of(page, pages)` is the share that has been read, such as `50%`, which is what a bar wants. `page / pages` would be 0 until the last page, because a division of two whole numbers gives a whole number. [The next chapter](04-values.md) has more about numbers.

The rule of thumb: **remember as little as possible, calculate the rest**.

## More than one step

Handlers can do several things, in braces. If two of them do the same, give it a name with `func`:

```mosaic
import std.ui.{Button}

const pages = 387

export component App {
  state page = 1
  state days = 0

  func read(count: int) {
    page = min(page + count, pages)
    days += 1
  }

  Column(pad: space.xl, gap: space.lg, align: .start) {
    Text("Page $page after $days days", font: font.heading)
    Row(gap: space.sm) {
      Button(disabled: page == pages, on click => read(10)) { "A few pages" }
      Button(disabled: page == pages, on click => read(60)) { "A long evening" }
      Button(
        use Quiet,
        on click {
          page = 1
          days = 0
        },
      ) { "Start again" }
    }
  }
}
```

![The words "Page 1 after 0 days" and three buttons](page-days.png)

`count: int` is what the function wants to be told: a whole number that it calls `count`. A function inside of a component can read and change its state.

## Text that somebody writes

A text field shows a value and tells you when it changes. `bind` connects it with a state in both directions:

```mosaic
import std.ui.{TextField}

export component App {
  state title = ""
  computed is_ready = title.trim() != ""

  Column(pad: space.xl, gap: space.lg, max_width: 480px) {
    TextField(label: "Title", value: bind title, placeholder: "What are you reading?")
    if is_ready { Text("You are reading “$title”.") }
  }
}
```

![A field with the label "Title" and a gray question in it](title-field.png)

As soon as you type, the sentence appears, and it goes away when the field is empty. `if` between views decides whether something is there at all. `title.trim()` is the title without spaces around it, and `!=` means "is not".

`bind title` is short for two arguments: `value: title, on change(new) => title = new`. The first one shows the state, the second one changes it.

## Where state lives

Each state belongs to the component that declares it. Nobody else can change it. It is made when the component appears, and forgotten when it goes away. In [chapter 5](05-components.md) components talk to each other, and in [chapter 10](10-shared-state.md) a state belongs to the whole program and survives its end.

---

[Views](02-views.md) · [Contents](README.md) · Next: [Values and functions](04-values.md)
