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
| `min_width: max_width:` | Limits: `320px`, `50%` or `.hug`, never `.fill`. A minimum wins. Beside a long text without `fill: true`, the label of a button, badge or switch wraps: `min_width: .hug` keeps it in one line. A percentage of a container that is only as wide as its content is always too little: limit that container |

`fill: true` in a `Row` or `Column` takes the remaining space along it. Views with it share the space equally, and one with `fill: 2fr` gets twice as much:

```mosaic
import std.ui.{Base}

component Header {
  property title: string
  property children: View
  Row(height: 56px, pad_x: space.lg, gap: space.md, border_bottom: color.line) {
    Text(title, font: font.heading, overflow: .ellipsis, fill: true) // takes what the buttons leave
    children
  }
}
```

- A property `children: View` gets what stands in braces after the call. Any other of the type `View` takes one view or braces: `Panel(actions: { Edit() Delete() }) { … }`.
- A `Text { … }` holds strings, `Span`s, and components whose outermost view is a `Span`: `component Term { property word: string; Span(word, underline: true) }`, then `Text { "Read the "; Term("terms") }`. A `Span` takes `color`, `font`, `background` with `radius` for marked words, `underline`, `href` and `on click`, and nothing else that a view takes. A paragraph of one's own takes them as `property children: TextPart` and shows them as `Text(color: color.text_muted) { children }`.
- Push things to the ends with `Spacer()` between them, or `justify: .between`.
- Rows shrink text, never fixed sizes. Give a `Text`, `Heading` or `Link` in a tight row `overflow: .ellipsis`, and `max_lines: 2` if it may have two.
- A `Column(fill: true)` in a `Row` is at least as wide as its longest word. With texts from people, add `min_width: 0px`.
- `Page(title: …) { … }` has the outer padding and is at most 960px wide. `max_width: 720px` is right for forms and settings, and `600px` for long text.

## A window in parts

**What is as high as the window, or as its part of it, has `height: 100%`, and what scrolls in it has `fill: true`.** With `height: .fill` it gets as high as its content inside of a `SidebarLayout` or a `DetailLayout`, and the bar scrolls away with the rest.

- A bar, and what scrolls below it: `Column(width: .fill, height: 100%) { Bar(title: …) { … }; Scroll(fill: true) { … } }`. The same in each column of a `Row(width: .fill, height: 100%)`.
- Such a screen below something else in a column stands in a `Box(fill: true, min_height: 0px) { … }`.
- A page that scrolls: `Scroll(width: .fill, height: 100%) { Page(title: …) { … } }`. In a `SidebarLayout`, `Page` alone.
- Something small in the middle, such as signing in: `Scroll(width: .fill, height: 100%) { Box(fill: true, pad: space.lg, align: .center) { Column(width: .fill, max_width: 360px) { … } } }`.
- A head, columns that scroll, and a foot: `Grid(columns: [200px, 1fr], rows: [.hug, 1fr, .hug], width: .fill, height: 100%) { … }`. A `Scroll` in the row with `1fr` scrolls. A child with `column_span: .all` goes across.
- Parts as wide as the window: for each, a `Column(width: .fill, align: .center)` with the ground, and in it a `Column(width: .fill, max_width: 1080px, pad_x: space.lg)`.
- Messages that come in at the bottom, as in a chat: `Scroll(fill: true, stick_to_end: true)`.
- Going to a place: `state place: ScrollPosition = .start`, `Scroll(position: bind place)`, and in a handler `place = .item("prices", align: .start)`, `.end`, `.start` or `.at(y: 400px)`. The name is the `id` of a view in the `Scroll`. `place.at_end`, `place.at_start` and `place.offset.y` say where it is now. Content that is loaded later is waited for. Without a state, `position: .at(y: 480px)` is only where it begins.
- An item of a `Column(lazy: true)` that is far away isn't there, so `.item` waits for it. Use `.at` if all rows have the same height.

[`screens/`](../screens) has them in full.

## Different sizes of screens

`Grid(columns: .fit(min: 260px))` and `Flow` need no conditions. A grid has as many columns as fit, also with fewer children, and then the line ends with a hole. `.fill(min: 260px)` leaves out the empty ones, so three cards share the whole line. `most: 3` in either is the greatest number of columns. In a `Page` on a wide window, `min: 340px` gives two columns, `240px` three and `200px` four: take the one that fits the number of children. A child with `column_span: .all` is the whole line, and any other number above 1 is a mistake here, because nobody knows how many columns there are.

Otherwise ask for the space the component itself has, so it also works in a side panel:

```mosaic
import std.ui.{Base}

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
`self.width` needs a root whose width doesn't depend on its content (`.fill` or fixed), and what the component shows doesn't count for the width around it: in a parent with `width: .hug` it gets none. `SidebarLayout`, `DetailLayout` and `Page` already adapt.

What is in one place on a phone and in another on a desktop is decided once, in the component around both, and given to them as a property. Look at the widths between the usual ones, too.

`mosaic docs layout` shows how to write a container of your own, for what none of these can place.

## On top of things

- A badge on a picture: `Box { Image(…); Badge("New", align_self: .top_end, offset_x: -8px, offset_y: 8px) }`. `%` in an offset is of the view's own size (`width: 50%` is of the parent): `offset_x: -50%` centers it on a point, `Offset(-8px, 100%)` is both together.
- Menus, tooltips, popovers: **inside** the view they belong to, behind an `if`: `Button(on click => open = true) { "More"; if open { Menu(on close => open = false) { … } } }`.
- Dialogs and sheets: anywhere, behind an `if`. Never build one from `Box` and `z`.
- `sticky: .top` keeps a heading visible inside its `Scroll`. It needs a `background` and `z: 1`, or what goes by shows. In a `Row(align: .start)`, a column that stays beside a long one needs `height: .hug`.
- Something that covers the whole window, such as a photo: `Layer(modal: true, on dismiss => close()) { Column(width: .fill, fill: true, min_height: 0px, background: color.surface) { … } }`.
- A `Scroll` cuts off everything that reaches out of it: the ring of the focus (give it 4px of `pad`), shadows, and what is being dragged.
- Messages from `toasts` lie at the bottom, over the buttons there. Where these matter, as on a phone, say what happened in the row itself: "Removed. Put back".
- What lies in front takes every press, also where it is empty, as in a `Column` that only arranges buttons over a map. Make each panel a child of the outermost `Box`, with its own `align_self`, `offset_x` and `offset_y`.
- A cover, `Box(width: .fill, height: .fill, …)`, makes the `Box` around it as high as the window. Give that one `height: .hug`.

## When it looks wrong

`mosaic tree` lists what is cut off, with a cure, and `mosaic why src/main.mos:12 width` says how a view came to its size. What they don't say:

| Symptom | Usual cause |
|---|---|
| A card or a box is as high as the window | A view fills when something in it does. Take `fill: true` out of it, or give the card `height: .hug` |
| Something isn't as wide as expected | The parent is a `Row` or hugs. Add `fill: true` or `width: .fill` |
| A `Scroll` doesn't scroll, or everything does | A height that isn't limited. See "A window in parts". `clip: true` alone doesn't limit it, `fill: true, min_height: 0px` does |
| Children of a `Row` don't line up at the top | It centers; use `align: .start`, or `.baseline` for texts of different sizes |
| The cells of a `Grid` are narrower than its columns | `align: .top_start` and the like are places in the cell. `.start`, `.center`, `.end` and `.baseline` only move them up or down |
| A child is stretched | `align: .start` on the `Column` or `Box`, or `align_self: .start` |
| Something in a `Card` with a height isn't in its middle | Give the height to a column in it: `Card { Column(min_height: 240px, justify: .center, align: .center) { … } }` |
| Something `sticky` scrolls away | What it stands in is no higher than itself, or it is as high as that: give it `height: .hug` |
