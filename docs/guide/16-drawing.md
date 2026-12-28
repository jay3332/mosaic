# 16 Drawing

For most screens, the views that you know are enough. When you need a shape that isn't there, draw it. When you need an arrangement that isn't there, lay it out yourself.

## Paint something

A `draw` is a view that paints itself. Here is a ring that shows how much of a book is read:

```mosaic
import std.drawing.{Canvas, Size, Stroke}
import std.ui.{Button}

draw Ring(part: Ratio, tint: Color, track: Color) {
  func paint(canvas: Canvas, size: Size) {
    let radius = size.shortest / 2 - 5px
    canvas.stroke_circle(size.center, radius, Stroke(10px, track))
    if part > 0% {
      canvas.arc(
        size.center,
        radius,
        start: -90deg,
        sweep: 360deg * part,
        stroke: Stroke(10px, tint, cap: .round),
      )
    }
  }
}

export component App {
  state page = 120
  computed part = 1x * (float(page) / 387.0)

  Column(pad: space.xl, gap: space.lg, align: .center) {
    Box(size: 160px, align: .center, role: .image, label: "Page $page of 387") {
      Ring(part: part, tint: color.accent, track: color.surface_sunken, size: 160px)
      Text("${(part * 100.0).round()} %", font: font.title.numeric)
    }
    Button(on click => page = min(page + 20, 387)) { "Read 20 pages" }
  }
}
```

![A thick blue ring, one third closed, with "31 %" in the middle](ring.png)

- What stands in the parentheses of `draw` are its properties. `paint` gets a canvas and the size that the view has been given, so the ring fits into any size.
- What is painted later covers what is there. 0 degrees points to the right, and angles grow clockwise, so -90 is the top.
- When a property changes, it is painted again. You don't have to do anything for that.
- Nobody can hear a drawing. So the `Box` around it says in words what is there.

The canvas can draw lines, circles, arcs, rectangles, text, pictures, and shapes of your own with a `Path`:

```mosaic
import std.drawing.{Canvas, Path, Point, Size, Stroke}
import std.ui.{Base}

draw Waves(tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    var path = Path()
    path.move_to(Point(0px, size.height / 2))
    for i in 0..<4 {
      let x = size.width / 4 * i
      let up = if i % 2 == 0 { 0px } else { size.height }
      path.quad_to(Point(x + size.width / 8, up), Point(x + size.width / 4, size.height / 2))
    }
    canvas.stroke_path(path, Stroke(3px, tint, cap: .round))
  }
}

export component App {
  Column(pad: space.xl) { Waves(tint: color.data_2, height: 48px) }
}
```

![A wavy line from left to right](waves.png)

`cap: .round` rounds the ends of a line, and `join: .round` its corners, which are pointed otherwise. `dash: [6px, 4px]` makes dashes and gaps. Let `dash_offset` grow, and the dashes move along the line.

For numbers over time you need none of this: there are `Chart`, `Sparkline` and `Donut`.

## Many small pictures

A map, a game or a cloud of sparks is made of hundreds of small pictures. They are parts of one large picture, a sheet, and one call paints them all:

```mosaic
import std.binary.{Bytes}
import std.drawing.{Canvas, Rect, Size, Sprite}
import std.ui.{Base}

draw Floor(tiles: List<int>) {
  func paint(canvas: Canvas, size: Size) {
    // Two tiles side by side, a dark and a light one, each with 2 × 2 pixels.
    let row: Bytes = [40, 60, 90, 255, 50, 70, 100, 255, 150, 180, 120, 255, 160, 190, 130, 255]
    let sheet = image.pixels(row.concat(row), width: 4)
    var floor: List<Sprite> = []
    for (i, tile) in tiles.enumerated() {
      let place = Rect(24px * (i % 4), 24px * (i / 4), 24px, 24px)
      floor.push(Sprite(place, part: Rect(2px * tile, 0px, 2px, 2px)))
    }
    canvas.sprites(sheet, floor, smooth: false)
  }
}

export component App {
  Box(pad: space.xl) {
    Floor(tiles: [0, 1, 1, 0, 1, 0, 0, 1], width: 96px, height: 48px)
  }
}
```

- A `Sprite` says where it goes, and which `part` of the sheet it is, in pixels of the sheet. It can also be `mirrored`, and have a `rotate`, an `opacity` and a `tint`, which colors a white picture.
- No line shows between tiles that lie side by side, however large they are on the screen.
- `smooth: false` keeps the pixels of a small picture sharp when it is enlarged. Leave it out for photos.

In a real program the sheet is a file: `asset("tiles.png")`.

## Follow a finger

Together with `drag`, a drawing becomes something to draw on:

```mosaic
import std.drawing.{Canvas, Path, Point, Size, Stroke}
import std.ui.{Button}

draw Lines(lines: List<List<Point>>, tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    for line in lines {
      var path = Path()
      for (i, point) in line.enumerated() {
        if i == 0 { path.move_to(point) } else { path.line_to(point) }
      }
      canvas.stroke_path(path, Stroke(4px, tint, cap: .round, join: .round))
    }
  }
}

export component App {
  state lines: List<List<Point>> = []

  Column(pad: space.lg, gap: space.md) {
    Box(
      height: 240px,
      background: color.surface_raised,
      border: color.line,
      radius: radius.md,
      cursor: .crosshair,
      on drag(d) {
        if d.phase is .started {
          lines.push([d.start])
        } else if lines.count > 0 {
          lines[lines.count - 1].push(d.position)
        }
      },
    ) { Lines(lines: lines, tint: color.text) }
    Row {
      Button(disabled: lines.is_empty, on click => lines = []) { "Clear" }
    }
  }
}
```

![A white field with a drawing of a book in a few lines, and a button "Clear"](sketch.png)

## How large a text will be

A drawing with words in it often needs to know how much room they take. Every font can say it, also outside of a drawing:

```mosaic
import std.drawing.{Canvas, Point, Rect, Size}
import std.ui.{Base}

/// Words with a bubble that fits around them.
draw Bubble(words: string, letters: Font, tint: Color, ink: Color) {
  func paint(canvas: Canvas, size: Size) {
    let room = letters.measure(words)
    canvas.fill_rect(Rect(0px, 0px, room.width + 24px, room.height + 16px), tint, radius: 12px)
    canvas.text(words, at: Point(12px, room.height), font: letters, color: ink)
  }
}

export component App {
  Column(pad: space.lg) {
    Bubble(
      words: "See you at eight",
      letters: font.body,
      tint: color.accent,
      ink: color.on_accent,
      height: 48px,
    )
  }
}
```

`letters.measure(words, width: 200px)` answers for a text that is broken into lines, with `width`, `height` and `lines`. It is the same as what a `Text` with this font and width takes, to the pixel. Don't guess from the number of letters, and don't measure at one size and multiply: letters have different widths, and they don't grow evenly.

## An arrangement of your own

`layout` is for places that rows, columns and grids can't describe. This one fills columns of cards like a wall of books: the next card always goes where there is most room.

```mosaic
import std.drawing.{Children, Limits, Size}
import std.ui.{Card}

layout Shelves(columns: int, gap: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    let width = (limits.width - gap * (columns - 1)) / columns
    var heights = List.filled(columns, 0px)
    for child in children {
      let i = heights.index_of_min()
      child.place(x: (width + gap) * i, y: heights[i], width: width)
      heights[i] += child.height + gap
    }
    return Size(limits.width, heights.max() - gap)
  }
}

const quotes = [
  "Call me Ishmael.",
  "It is a truth universally acknowledged, that a single man in possession of a good fortune, must be in want of a wife.",
  "All happy families are alike.",
  "It was the best of times, it was the worst of times, it was the age of wisdom, it was the age of foolishness.",
  "Marley was dead: to begin with.",
]

export component App {
  Column(pad: space.lg) {
    Shelves(columns: 3, gap: space.md) {
      for quote in quotes {
        Card { Text(quote) }
      }
    }
  }
}
```

![Five cards of different heights in three columns, without holes between them](shelves.png)

`arrange` places each child with `child.place`, after which its height is known, and gives back how large the whole is. A child that isn't placed isn't shown.

---

[Promises](15-specs.md) · [Contents](README.md) · Next: [Files and packages](17-packages.md)
