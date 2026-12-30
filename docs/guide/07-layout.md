# 7 Layout

Layout decides how large everything is and where it goes. In Mosaic it follows a few rules that are the same on every system. This chapter has all that you need for most screens.

## Who decides

1. A view tells how large it would like to be: a text as wide as its words, a container as large as its children.
2. The container shares out the space that it has.
3. Each child gets its place, along the main axis one after the other, and across it by `align`.

The main axis of a `Row` goes sideways, that of a `Column` down.

| Container | Its children are | Across, they are |
|---|---|---|
| `Row` | side by side | in the middle, `.center` |
| `Column` | below each other | as wide as the column, `.stretch` |
| `Box` | on top of each other | as large as the box, `.stretch` |

`align:` changes the last column for all children, and `align_self:` on a child only for this one. In a `Box`, `align` says both directions: `.top_end` is a corner, and `.start` the middle of the edge where text begins.

If there is space left along the main axis, `justify:` says where: `.end` moves the children to the end, `.center` to the middle, and `.between` puts the space between them.

## Sizes

| `width` or `height` | Means |
|---|---|
| Nothing | As large as what is inside; stretched if the container stretches |
| `320px` | Exactly that |
| `50%` | Half of the container |
| `.fill` | All the space that is left |
| `.hug` | As large as what is inside, never stretched |

`min_width`, `max_width` and the same for heights are limits: a length, a percentage of the container, or `.hug`. `width: 50%, min_width: .hug` is half as wide as the container, but never narrower than what is inside. A percentage needs a container that has a width of its own: `max_width: 85%` of a text in a `Column` that is only as wide as this text breaks every line of it. Then the limit belongs on the `Column`, and `mosaic why` says so. In a `Row`, `min_width: .hug` keeps a label whole while a long text beside it breaks.

On web pages, two limits do something else than in a window. An `Image` with `max_height: 50%` gets narrower there and is seen whole, where a window cuts it at the top and the bottom. With a `width` in px it is cut in both. And in a view with `min_height: .hug` or `max_height: .hug`, a child with `height: 50%` is only as high as what is inside it.

The most useful argument is the short one: `fill: true` takes the space that is left along the main axis, whichever that is, and in a `Box` all of it. If several views fill, they share the space equally, or by weight: beside one with `fill: true`, one with `fill: 2fr` gets twice as much, so two thirds and one third.

A usual screen: something fixed at the top, and below it something that takes the rest and scrolls.

```mosaic
import std.ui.{IconButton}

export component App {
  Column(width: .fill, height: .fill) {
    Row(height: 56px, pad_x: space.lg, gap: space.sm, border_bottom: color.line) {
      Text("Books", font: font.heading, fill: true)
      IconButton(icon: .search, label: "Search", on click {})
      IconButton(icon: .plus, label: "Add a book", on click {})
    }
    Scroll(fill: true) {
      Column(pad: space.lg, gap: space.md) {
        for number in 1..40 { Text("Book $number") }
      }
    }
  }
}
```

![A bar with the title on the left and two icons on the right, below it a list that goes on beyond the edge](screen.png)

- The title fills, so the icons are pushed to the right end. `Spacer()` between two views does the same.
- The `Scroll` fills what the bar leaves. If nothing limited its height, it would be as high as its content, and there would be nothing to scroll. When something above what is seen comes, goes or grows, the `Scroll` moves along, so nobody loses the line that they read. At its start it stays there.

Another usual screen has one thing in the middle. Put a `Scroll` around that too:

```mosaic
import std.ui.{Button, Heading, TextField}

export component App {
  state email = ""

  Scroll(height: .fill) {
    Box(fill: true, align: .center) {
      Column(width: .fill, max_width: 400px, pad: space.xl, gap: space.lg) {
        Heading("Welcome back", level: 1)
        TextField(label: "Email", value: bind email)
        Button(use Primary, on click {}) { "Send me a link" }
      }
    }
  }
}
```

![A title, a field and a blue button in the middle of the window](in-the-middle.png)

The `Box` is as high as the window, and higher if its content needs more. With the `Box` alone, the button would be below the edge of a low window, and nobody could get there.

The same way, a footer lies at the bottom of the window while a page is short, and below everything when it is long:

```mosaic
import std.ui.{Heading}

export component App {
  Scroll(height: .fill) {
    Column(fill: true) {
      Column(fill: true, pad: space.xl, gap: space.md) {
        Heading("Books", level: 1)
        Text("All that is lent, and to whom.")
      }
      Row(pad: space.lg, border_top: color.line) { Text("Made with care") }
    }
  }
}
```

## When space is short

In a `Row` that is too narrow, texts become narrower first and wrap. Sizes in `px` never shrink. So give the text that may be cut `fill: true` and `overflow: .ellipsis`, and leave the rest alone:

```mosaic
import std.ui.{Badge}

export component App {
  Column(pad: space.lg, gap: space.md, width: 300px) {
    Row(gap: space.md) {
      Icon(.book_open)
      Text("The Strange Case of Dr Jekyll and Mr Hyde and Other Tales", fill: true, overflow: .ellipsis)
      Badge("Lent")
    }
    Row(gap: space.md, align: .start) {
      Icon(.book_open)
      Text("The Strange Case of Dr Jekyll and Mr Hyde and Other Tales", fill: true)
      Badge("Lent")
    }
  }
}
```

![The same row twice in a narrow place: first the title ends in dots, then it wraps onto three lines](short-of-space.png)

`fill: true` alone makes nothing narrower than its longest word, so a long name or address can push the rest out of the row. With `min_width: 0px` it gets narrower, and the word breaks.

Without `fill: true`, everything in the row gives away some of its width. Then the words of a `Button`, `Badge`, `Switch`, `Checkbox`, `RadioGroup`, `MenuButton` or `Link` wrap as well, because of a long text beside them. `min_width: .hug` keeps them in one line:

```mosaic
import std.ui.{Button}

export component App {
  Column(pad: space.lg, gap: space.md, width: 300px) {
    Row(gap: space.md) {
      Text("The Strange Case of Dr Jekyll and Mr Hyde")
      Button(on click {}) { "Give it back" }
    }
    Row(gap: space.md) {
      Text("The Strange Case of Dr Jekyll and Mr Hyde")
      Button(min_width: .hug, on click {}) { "Give it back" }
    }
  }
}
```

In the first row the button has two lines, and in the second one only the title has more. If both don't fit in a narrow window, use a `Flow` in place of the `Row`.

If something doesn't fit at all, it sticks out at the end. It is never cut silently, and `mosaic tree` tells you about it.

## In cells

`Grid` puts its children into columns. `columns: 3` makes three equal ones. `.fit(min: 160px)` makes as many as there is room for, each at least that wide, which is right for a phone and a large display alike:

```mosaic
import std.ui.{Base}

const titles = ["Kindred", "Dune", "Emma", "Beloved", "Middlemarch", "The Dispossessed"]

export component App {
  Grid(columns: .fit(min: 160px), gap: space.lg, pad: space.lg) {
    for title in titles {
      Column(gap: space.sm) {
        Box(aspect: 0.7, radius: radius.md, background: color.accent_soft, align: .center) {
          Text(title.initials(), font: font.title, color: color.on_accent_soft)
        }
        Text(title, font: font.label, overflow: .ellipsis)
      }
    }
  }
}
```

![Six book covers with initials in three columns, each with its title below](cover-grid.png)

`aspect: 0.7` makes the height follow from the width: the width is 0.7 times the height, as with a book.

On a wide window two books would leave most of the line empty. That is right for books, which should all be of one size. Where a few things should share the whole line, write `.fill(min: 160px)`. Both take a limit, such as `.fit(min: 160px, most: 4)`. A child with `column_span: .all` covers the line, as a heading between the covers would.

People can make all text larger, and some need it twice as large. `font` and `control` grow with it, and a length such as `160px` doesn't. So where a cell has to have room for its words, measure them: `.fit(min: font.label.longest_word("Middlemarch") + 2 * space.lg)`. `mosaic render --text-scale 2` shows what it looks like.

A list of columns, `columns: [120px, 1fr, 2fr]`, gives each its own width. `fr` is a share of what is left, so the third is twice as wide as the second. `rows:` does the same for heights: with `rows: [.hug, 1fr, .hug]`, the middle row takes what the first and the last leave, and a `Scroll` in it scrolls. For things of different widths that should simply flow onto the next line, such as labels, there is `Flow`.

## Another screen, another layout

First let layout do it: `.fit`, `Flow` and `max_width` need no conditions. When a narrow place needs a different arrangement, ask how much space the component *itself* has:

```mosaic
import std.ui.{Heading}

component BookPage {
  property title: string
  property children: View

  if self.width >= 640px {
    Row(width: .fill, pad: space.xl, gap: space.xl, align: .start) {
      cover(title, 240px)
      Column(fill: true, gap: space.md) { children }
    }
  } else {
    Column(width: .fill, pad: space.lg, gap: space.lg) {
      cover(title, 160px)
      children
    }
  }
}

func cover(title: string, width: px) -> View =
  Box(
    width: width,
    aspect: 0.7,
    align_self: .start,
    align: .center,
    radius: radius.md,
    background: color.accent_soft,
  ) {
    Text(title.initials(), font: font.display, color: color.on_accent_soft)
  }

export component App {
  BookPage(title: "The Dispossessed") {
    Heading("The Dispossessed", level: 1)
    Text("Ursula K. Le Guin, 1974", color: color.text_muted)
    Text("Two worlds, one physicist, and a wall that keeps both of them in.")
  }
}
```

![A large cover on the left, and title, author and text beside it](book-page.png)

`self.width` is the width of the component, and not that of the window. So the page also does the right thing in a narrow part of a large window. It can only be asked if it doesn't depend on what is inside: here the width is `.fill` in both cases.

For a small difference a rule is enough: `Column(width: .fill, pad: space.xl, when self.width < 480px { set pad = space.lg })`.

`self.height` is its height. With it a component can show as many rows as fit.

What a component shows has no say in a size that it asks for. Otherwise the rows would hold it as high as it was, and their number would stay when the window gets lower. So it takes the room that there is. In a view with `width: .hug`, which is as wide as what is in it, a component that asks for `self.width` gets nothing, and `mosaic check` says so.

## One component decides

Each component asks for its *own* width, and that is another one than that of the component around it. So two components with the same limit don't switch at the same moment.

Say that a button belongs into the head of a wide window, and below the text of a narrow one. `Head` shows it `if self.width >= 640px`, and `App` `if self.width < 640px`. At 500px the button is below, and at 760px in the head. At 700px there is none: `App` is 700px wide and leaves the button to the head, but the head stands inside of `pad`, 48px on each side, so it is only 604px wide and leaves the button to `App`. Nothing warns, because each of the two is right about itself.

Let one component decide, and tell the other:

```mosaic
import std.ui.{Button, Heading}

component Head {
  property has_button: bool
  event add()

  Row(width: .fill, gap: space.md) {
    Heading("Books", fill: true)
    if has_button {
      Button(use Primary, on click => add()) { "Add a book" }
    }
  }
}

export component App {
  state count = 0
  computed is_wide = self.width >= 640px

  Column(width: .fill, pad: space.group, gap: space.lg) {
    Head(has_button: is_wide, on add => count += 1)
    Text("$count books")
    if !is_wide {
      Button(use Primary, on click => count += 1) { "Add a book" }
    }
  }
}
```

![The title "Books" with a blue button on the right, and below it "0 books"](one-decides.png)

Now there is one button at every width. The rule: `self.width` is for what a component does with its own room. As soon as two parts of a screen have to agree, one of them asks, and the others are told by a property, or by a [`context`](10-shared-state.md#a-value-for-a-part-of-the-screen) if they are far apart.

## In front of others

Since a `Box` puts its children on top of each other, a mark on a picture is easy: the picture first, then the mark with its own place.

```mosaic
import std.ui.{Badge}

export component App {
  Box(pad: space.xl) {
    Box(size: 160px) {
      Box(radius: radius.md, background: color.accent_soft)
      Badge("New", tone: .success, align_self: .top_end, offset_x: -8px, offset_y: 8px)
    }
  }
}
```

![A blue square with a green label "New" in its upper right corner](mark.png)

`offset_x` and `offset_y` move a view without moving anything else. In `%` they are parts of the view's *own* size, and not of what it is in: with `offset_y: -50%` the label above would sit half on the edge of the picture, however large its text is. `Offset(-8px, 50%)` adds a length to a part. Menus and dialogs don't need this: they come to the front by themselves, as [chapter 12](12-screens.md) shows.

Things in a row overlap when each stands in a `Box` that is narrower than itself. What is too wide sticks out at the end, and the next one covers that. A `gap` can't be below `0px`.

```mosaic
import std.ui.{Avatar}

export component App {
  Row(pad: space.xl) {
    for name in ["Ana Ruiz", "Ben Okoro", "Mei Lin"] {
      Box(width: 28px) { Avatar(name, diameter: 40px) }
    }
  }
}
```

## Why is it like that?

When something isn't where you expected it, don't guess:

- `mosaic tree` prints every view with its place and size, and lists what sticks out, overlaps, or can't be read.
- `mosaic why src/main.mos:12:5 width` explains how one width came about, step by step: how large the view is by itself, how much room is free, what its share of that is, and which limit counts.

| What you see | Usual reason |
|---|---|
| Something is narrower than you want | It stands in a `Row`, or in something that hugs. Add `fill: true` |
| Text pushes a button out | The text needs `fill: true`, and `overflow: .ellipsis` or `min_width: 0px` |
| A `Scroll` doesn't scroll | It stands in another `Scroll`, in a `Grid` or in a `Flow`, which let it be as high as its content. Give it a `height` |
| Views that fill are as wide as they should be, but a text in one wraps | The `Row` is only as wide as its content. For equal parts, each as wide as the widest, write `Grid(columns: 2, width: .hug)` |
| Something is wider than you want | `Column` and `Box` stretch. Add `align: .start` to them, or `align_self: .start` to the child |
| At some widths, something is missing or there twice | Two components ask for `self.width`. [One decides](#one-component-decides), and tells the other |

> **If you know CSS:** a `Row` is a flexbox, and sizes always include padding and border. There are no margins, no `position` and no `display`. **If you know SwiftUI:** a `Column` is a `VStack` that stretches its children, and `fill: true` is `.frame(maxWidth: .infinity)` along the axis.

---

[Lists and choices](06-lists.md) · [Contents](README.md) · Next: [Look](08-look.md)
