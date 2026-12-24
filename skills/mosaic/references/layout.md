# Layout

There are no margins, no `display`, no `position` and no breakpoints file. Containers place their children, `gap` separates them, `pad` is the space inside.

| Container | Children | Default `align` (across) |
|---|---|---|
| `Row` | side by side | `.center` |
| `Column` | from top to bottom | `.stretch`: as wide as the column |
| `Box` | on top of each other; one child is the usual case | `.stretch` |
| `Grid(columns: 3)`, `Grid(columns: .fit(min: 240px))` | in cells | `.stretch` |
| `Flow` | side by side, onto the next line when full | `.center` |
| `Scroll` | may be larger than the view | |

## Sizes

| `width:` / `height:` | Means |
|---|---|
| nothing | As large as its content; stretched when the parent stretches |
| `.hug` | As large as its content, never stretched |
| `.fill`, `2fr` | A share of the free space |
| `320px`, `50%` | Fixed; part of the parent |
| `min_width: max_width:` | Limits. A minimum wins |

`fill: true` in a `Row` or `Column` takes the remaining space along it. It is the most useful argument here:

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
- Rows shrink text, never fixed sizes. Give text in a tight row `overflow: .ellipsis`.
- A window-sized screen: `Column(width: .fill, height: .fill)` with a fixed header and `Scroll(fill: true) { … }` below.
- Long text reads best at `max_width: 640px` or so. `Page(title: …) { … }` does that and the outer padding.

## Different sizes of screens

First let layout do it: `Grid(columns: .fit(min: 260px))` and `Flow` need no conditions. Then ask for the space the component itself has, so it also works in a side panel:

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

For small differences use a rule instead of two trees: `Row(pad: space.xl, when self.width < 480px { set pad = space.lg })`.
`self.width` needs a root whose width doesn't depend on its content (`.fill` or fixed). `SidebarLayout` and `Page` already adapt.

## On top of things

- A badge on a picture: `Box { Image(…)  Badge("New", align_self: .top_end, offset_x: -8px, offset_y: 8px) }`.
- Menus, tooltips, popovers: write them **inside** the view they belong to, behind an `if`: `Button(on click => open = true) { "More"  if open { Menu(on close => open = false) { … } } }`.
- Dialogs, sheets and toasts: anywhere, behind an `if`. They cover the window. Never build one from `Box` and `z`.
- `sticky: .top` keeps a heading visible inside its `Scroll`.

## When it looks wrong

`mosaic tree Component --size 390x800` shows each box and lists what overflows. `mosaic why file.mos:12:5 width` explains how a width came about.

| Symptom | Usual cause |
|---|---|
| Something isn't as wide as expected | The parent is a `Row` or hugs. Add `fill: true` or `width: .fill` |
| Text pushes buttons out | Missing `fill: true` and `overflow: .ellipsis` on the text |
| A `Scroll` doesn't scroll | Its height isn't limited. Use `fill: true` inside a column with a fixed or filling height |
| Children don't line up at the top of a `Row` | `Row` centers; use `align: .start`, or `.baseline` for texts of different sizes |
| A child is stretched | `Column` and `Box` stretch; use `align: .start` on the parent or `align_self: .start` |
