# 2 Views

Whatever is on the screen is a **view**: a text, a picture, a button, a row of buttons. Views stand inside of other views, and so a screen is made. In this chapter we make a card for a book. It can't do anything yet.

## Below and beside each other

`Column` puts its children below each other, `Row` side by side. `gap` is the space between them.

```mosaic
import std.ui.{Badge}

export component App {
  Column(pad: space.xl, gap: space.md) {
    Text("The Dispossessed", font: font.title)
    Text("Ursula K. Le Guin", color: color.text_muted)
    Row(gap: space.sm) {
      Badge("Novel")
      Badge("1974")
    }
  }
}
```

![A title, the name of the author in gray below it, and two small labels side by side](book.png)

`space.md` and `color.text_muted` are names of the theme. They come with whatever a file imports from `std.ui`.

`pad` is the space between the edge of a view and what is inside. `gap` and `pad` are all there is: a view has no space *around* itself, because that is for the view that holds it to decide.

The third container is `Box`, which puts its children on top of each other. With one child, it is a frame for it.

## Arguments

An argument is written `name: value`. The first one often needs no name, because it is clear what it is: `Text("Novel")` says the same as `Text(text: "Novel")`.

Every view takes the same arguments for its look and its place:

| For | Arguments |
|---|---|
| Size | `width`, `height`, `size` for both, `min_width`, `max_width` and so on |
| Space inside | `pad`, or for some sides only `pad_x`, `pad_y`, `pad_top` … |
| Surface | `background`, `border`, `radius` for round corners, `shadow`, `opacity` |
| Text in it | `color`, `font`, `text_align` |

`color`, `font` and `text_align` also hold for everything inside. All others are only for the view itself.

So a card needs no special component. It is a `Column` with a background, a border and round corners:

```mosaic
import std.ui.{Base}

export component App {
  Box(width: .fill, height: .fill, align: .center, background: color.surface_sunken) {
    Row(
      width: 420px,
      pad: space.lg,
      gap: space.lg,
      background: color.surface_raised,
      border: color.line,
      radius: radius.lg,
      shadow: shadow.sm,
    ) {
      Box(width: 72px, height: 104px, radius: radius.sm, align: .center, background: color.accent_soft) {
        Icon(.book_open, size: 28px, color: color.on_accent_soft)
      }
      Column(gap: space.xs, fill: true) {
        Text("The Dispossessed", font: font.heading)
        Text("Ursula K. Le Guin", color: color.text_muted)
        Text("Two worlds, one physicist, and a wall that keeps both of them in.", max_lines: 3)
      }
    }
  }
}
```

![A white card with round corners on a gray ground: on the left a blue field with an open book, on the right title, author and a sentence](book-card.png)

This card uses no component of `std.ui`, only its colors and distances. They belong to its theme `Base`, so that is what the file imports.

When arguments don't fit on one line, `mosaic fmt` gives each its own. A line has 110 columns, and every character counts as one, also a wide one such as `名`.

`fill: true` means: take the space that is left. The picture is 72 pixels wide, so the column of texts gets the rest. [Chapter 7](07-layout.md) says exactly who gets how much.

## Parts of a text

Text with braces holds strings and `Span`s, which have a color, a font, a link or a background of their own. They flow together as one text and break into lines like one:

```mosaic
import std.ui.{Base}

component Found {
  Text {
    "The "
    Span("dispossessed", background: color.selection, radius: radius.xs)
    " return, says "
    Span("Le Guin", font: font.body.semibold)
    "."
  }
}
```

A background is only as high as the letters, and each line has its own piece of it.

## Units

Numbers for sizes have a unit. `72px` is a length, `50%` a part of something, `300ms` a time, `90deg` an angle. They are different kinds of things, and Mosaic doesn't let you mix them up: `width: 72` is a mistake, and so is `72px + 300ms`. What makes sense works: `2 * 72px` is `144px`.

A pixel here is not a dot of the display. It is the same size to the eye on every screen, and text and lines are as sharp as the display allows.

## Icons and pictures

`Icon(.book_open)` draws one of about 2,200 icons. `mosaic icons delete` lists those that have to do with deleting. An icon has the color and roughly the size of a text, and `size:` changes that. For a button that leads back there is `.arrow_back`, which points the other way in languages that are written from right to left. `.arrow_left` always points left. A program that lets people choose an icon gets a list of all of them with `import std.icons.{icons}`.

`Image` shows a picture, `Image(asset("cover.jpg"), label: "A desert under two moons")` one that comes with your program. The `label` is for people who can't see the picture: a program on their device reads it to them. If a picture is only decoration, say that: `label: .decorative`. Mosaic asks for one or the other.

Some things have a face without a picture: `Avatar(name: "Ursula K. Le Guin")` draws a circle with initials.

## Choose the right one

You could make a button out of a `Box` and a text. But then you also have to think of the keyboard, of blind people, of how it looks while it is pressed, and of the dark theme. `Button` has done that. So look first whether there is something: `mosaic docs` with any words, or this short list.

| You want | Use |
|---|---|
| A title | `Heading("Books")` |
| A small label | `Badge("New")` |
| Something to press | `Button`, `IconButton`, `Link` |
| Something to fill in | `TextField`, `NumberField`, `AmountField` for prices and weights, `CodeField` for a code from a message, `Checkbox`, `Switch`, `Select`, `ChipField` for several, `DateField`, `DateRangeField`, `ColorField` |
| A frame around things that belong together | `Card` |
| A note that stands out | `Callout("Only two left")` |
| A text in Markdown, such as the answer in a chat | `Markdown(answer)`, after `import std.markdown.{Markdown}` at the top of the file |
| A list, a table, folders | `RowList`, `RowGroup`, `Table`, `Tree` |
| A list that a finger pulls down to get what is new | `PullToRefresh` |
| Cards or pictures to go through sideways | `Carousel` |
| Something in front of everything | `Dialog`, `Sheet`, `Menu`, `Popover`, `Tooltip` |
| A question before unsaved work is lost | `UnsavedChanges` |

Our card is shorter with `Card`:

```mosaic
import std.ui.{Badge, Card, Heading}

export component App {
  Box(width: .fill, height: .fill, align: .center, background: color.surface_sunken) {
    Card(width: 420px) {
      Heading("The Dispossessed")
      Text("Ursula K. Le Guin", color: color.text_muted)
      Row(gap: space.sm) {
        Badge("Novel")
        Badge("In stock", tone: .success)
      }
      "Two worlds, one physicist, and a wall that keeps both of them in."
    }
  }
}
```

![A card with a heading, the author, a gray and a green label, and a sentence](book-library.png)

The last line shows a shortcut. A text alone between views becomes a `Text`.

## Plain views

Without an import there are `Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Spacer`, `Text`, `Span`, `TextInput`, `Image`, `Icon`, `Layer` and `Router`, and distances and colors that you write out: `pad: 16px`, `background: #fff7e0`. They have no design. A `TextInput` is a place to type without a border, and a `Box(role: .button)` is only its text. That is where a design of your own begins. `mosaic new shop --template bare` starts there.

---

[Your first program](01-first-program.md) · [Contents](README.md) · Next: [State](03-state.md)
