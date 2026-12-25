# Layout

There are no margins and no positions. Containers place their children, `gap` separates them, `pad` is the space inside.

| Container | Children | `align`, across |
|---|---|---|
| `Row` | side by side | `.center` |
| `Column` | from top to bottom | `.stretch` |
| `Box` | on top of each other, or just one | `.stretch` |
| `Grid(columns: 3)`, `Grid(columns: .fit(min: 240px))` | in cells | `.stretch` |
| `Flow` | side by side, onto the next line when full | `.center` |
| `Scroll` | may be larger than the view | |

## Sizes

| `width:` / `height:` | Means |
|---|---|
| nothing | As large as the content; stretched when the parent stretches |
| `.hug` | The same, never stretched |
| `.fill`, `2fr` | A share of the free space |
| `320px`, `50%` | Fixed; part of the parent |
| `min_width: max_width:` | Limits. A minimum wins |

`fill: true` in a `Row` or `Column` takes the remaining space along it:

```mosaic
component Header {
  property title: string
  property children: View
  Row(height: 56px, pad_x: space.lg, gap: space.md, border_bottom: color.line) {
    Text(title, font: font.heading, overflow: .ellipsis, fill: true)   // takes what the buttons leave
    children
  }
}
```

- Push things to the ends with `Spacer()` between them, or `justify: .between`.
- Rows shrink text, never fixed sizes. Give a `Text`, `Heading` or `Link` in a tight row `overflow: .ellipsis`, and `max_lines: 2` if it may have two.
- A `Column(fill: true)` in a `Row` is at least as wide as its longest word. With texts from people, add `min_width: 0px`, or one long word pushes the buttons out.
- A window-sized screen: `Column(width: .fill, height: .fill)` with a fixed header and `Scroll(fill: true) { … }` below.
- Everything in a `Column` that isn't a `Scroll` keeps the height of its content, with `clip: true` too, and pushes what is below it out. `min_height: 0px` lets it get lower.
- `Page(title: …) { … }` has the outer padding and is at most 960px wide. `max_width: 720px` is right for forms and settings, and `600px` for long text: 75 letters of `font.body` are about 550px.

## Different sizes of screens

`Grid(columns: .fit(min: 260px))` and `Flow` need no conditions. A grid has as many columns as fit, also with fewer children, and then the line ends with a hole. In a `Page` on a wide window, `min: 340px` gives two columns, `240px` three and `200px` four: take the one that fits the number of children. A `min` wider than the grid still gives one column, which is as wide as the grid.

Otherwise ask for the space the component itself has, so it also works in a side panel:

```mosaic
component ProductPage {
  property photo: image
  property name: string
  property children: View

  if self.width >= 720px {
    Row(width: .fill, gap: space.xl, align: .start) {
      Image(photo, label: name, width: 45%, aspect: 1.0, radius: radius.lg)
      Column(fill: true, gap: space.lg) { children }
    }
  } else {
    Column(width: .fill, gap: space.lg) {
      Image(photo, label: name, aspect: 1.5, radius: radius.lg)
      children
    }
  }
}
```

For small differences use a rule instead of two trees: `Row(width: .fill, pad: space.xl, when self.width < 480px { set pad = space.lg })`.
`self.width` needs a root whose width doesn't depend on its content (`.fill` or fixed). `SidebarLayout`, `DetailLayout` and `Page` already adapt.

What is in one place on a phone and in another on a desktop is decided once, in the component around both, and given to them as a property. `self.width < 640px` in two components are two questions. Look at the widths between the usual ones, too.

**A window in parts.** These four cover nearly every screen, and [`screens/`](../screens) has them in full:

- A page that scrolls: `Scroll(width: .fill, height: .fill) { Page(title: …) { … } }`. In a `SidebarLayout`, `Page` alone, which scrolls by itself.
- A bar, and what scrolls below it: `Column(width: .fill, height: .fill) { Bar(title: …) { … }  Scroll(fill: true) { … } }`. Inside a `SidebarLayout` or a `DetailLayout`, the column has `height: 100%`: with `.fill` it gets as high as its content, and everything scrolls. The same holds for a `SplitPane` there.
- Something small in the middle, such as signing in: in the `Scroll`, `Column(width: .fill, min_height: self.height, justify: .center, align: .center) { Column(width: .fill, max_width: 360px) { … } }`.
- Parts as wide as the window: for each, a `Column(width: .fill, align: .center)` with the ground, and in it a `Column(width: .fill, max_width: 1080px, pad_x: space.lg)`.

## A layout of your own

When no container fits: `arrange` places the children and gives the size of the whole.

```mosaic
/// Puts each child into the column that is the shortest so far.
layout Masonry(columns: int, gap: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    let width = (limits.width - gap * (columns - 1)) / columns
    var ends = List.filled(columns, 0px)
    for child in children {
      let i = ends.index_of_min()
      child.place(x: (width + gap) * i, y: ends[i], width: width)
      ends[i] += child.height + gap       // the height is known once it is placed
    }
    return Size(limits.width, ends.max() - gap)
  }
}
```

It is used like a component: `Masonry(columns: 3, gap: space.md) { … }`.

## On top of things

- A badge on a picture: `Box { Image(…)  Badge("New", align_self: .top_end, offset_x: -8px, offset_y: 8px) }`.
- Menus, tooltips, popovers: **inside** the view they belong to, behind an `if`: `Button(on click => open = true) { "More"  if open { Menu(on close => open = false) { … } } }`.
- Dialogs and sheets: anywhere, behind an `if`. Never build one from `Box` and `z`.
- Something that covers the whole window, such as a photo: `Layer(modal: true, on dismiss => close()) { Column(width: .fill, fill: true, min_height: 0px, background: color.surface) { … } }`.
- `sticky: .top` keeps a heading visible inside its `Scroll`. It needs a `background`, or what goes by below it shows through. In a `Row(align: .start)`, a column that stays beside a long one needs `height: .hug`, and room at its top with `pad_top`.
- A `Scroll` cuts off everything that reaches out of it: the ring of the focus (give it 4px of `pad`), shadows, and what is being dragged.
- Messages from `toasts` lie at the bottom, over the buttons there. Where these matter, as on a phone, say what happened in the row itself: "Removed. Put back".
- What lies in front takes every press, also where it is empty. Make a box for messages as small as the message. That is true for a `Column` that only arranges buttons over a map or a drawing, too: make each panel a child of the outermost `Box`, with its own `align_self`, `offset_x` and `offset_y`.
- A cover, `Box(width: .fill, height: .fill, …)`, makes the `Box` around it as high as the window. Give that one `height: .hug`.

## When it looks wrong

`mosaic tree Component --size 390x800` lists what overflows. `mosaic why file.mos:12:5 width` explains how a width came about.

| Symptom | Usual cause |
|---|---|
| A card or a box is as high as the window | A view fills when something in it does. Take `fill: true` out of it, or give the card `height: .hug` |
| Something isn't as wide as expected | The parent is a `Row` or hugs. Add `fill: true` or `width: .fill` |
| A `Scroll` doesn't scroll | Its height isn't limited. `fill: true` in a column with a fixed or filling height |
| Children of a `Row` don't line up at the top | It centers; use `align: .start`, or `.baseline` for texts of different sizes |
| The cells of a `Grid` are narrow or cut off | `align: .start` in a `Grid` is for both directions. Leave it out |
| A child is stretched | `align: .start` on the `Column` or `Box`, or `align_self: .start` |
| Something in a `Card` with a height isn't in its middle | Give the height to a column in it: `Card { Column(min_height: 240px, justify: .center, align: .center) { … } }` |
| Something `sticky` scrolls away | What it stands in is no higher than itself, or it is as high as that: give it `height: .hug` |
