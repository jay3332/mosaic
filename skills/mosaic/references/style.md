# Style

Look comes from the theme through tokens. `mosaic docs tokens` lists them all.

| Group | Tokens |
|---|---|
| `color` | `surface surface_raised surface_sunken`, `text text_muted text_accent text_danger`, `line line_strong`, `accent on_accent accent_strong accent_soft on_accent_soft`, the same for `danger`, `success` and `warning`, `hover press focus selection scrim`, `data_1` … `data_6` |
| `space` | `xxs 2 · xs 4 · sm 8 · md 12 · lg 16 · xl 24 · xxl 32 · group 48 · section 96` |
| `font` | `caption small body label lead heading title display code`, each with `.bold .semibold .medium .numeric` |
| `radius` | `xs sm md lg xl full` |
| `shadow` | `sm md lg` |
| `motion` | `quick settle enter exit page` |
| `control` | `small height large icon` |

`font.code` shows every character as itself. Other fonts may draw `!=` or `->` as one sign: `font.with(ligatures: false)` stops that.

**Pairs are safe.** `on_x` is readable on `x`, and every `text*` on every `surface*`, in light and dark, also with your own colors. `mosaic tree` reports other combinations that can't be read.

## A theme

A few knobs change the look:

```mosaic
theme Orchard {
  look {
    hue = 140.0          // of grays and backgrounds
    accent_hue = 150.0   // of what stands out
    vividness = 0.9
    tint = 1.4           // how much of the hue the grays have
    roundness = 1.5      // 0 is square
    density = 1.0        // 0.8 for tools, 1.2 for calm pages
    depth = 0.6          // shadows
    title_font = "system_serif"
  }
}

app Garden {
  theme = Orchard        // the dark form is made from it
  window Main { Text("Hello") }
}
```

Single tokens can be set too, `color { accent = oklch(0.62, 0.19, 30.0) }`, and everything made from them follows. Add your own with `space { gutter: px = 20px }`, then `space.gutter`.
One part of a screen can use another theme: `Column(theme: Orchard.dark) { … }`.

## States and variants

```mosaic
template Pill(tint: Color) for Button {
  set radius = radius.full
  set background = tint
  when hovered { set shadow = shadow.md }
  when pressed { set scale = 0.97 }
}

component Filter {
  property name: string
  property active: bool
  event toggle()
  Button(use Pill(if active { color.accent } else { color.surface_raised }), color: if active { color.on_accent } else { color.text }, on click => toggle()) { name }
}
```

- `when` knows `hovered pressed focused focus_visible disabled selected checked`, `self.width < 480px`, `dark` and the component's properties, joined with `&& || !`.
- The call wins over templates, and templates win over the component itself.
- A look used twice is a template. A structure used twice is a component.
- Of the library: `Button(use Primary)`, `Danger`, `Quiet`, `Small`, `Large`.
- `raw` in front of a color or spacing literal says "on purpose". Look for a token first.

## Motion

```mosaic
component Notice {
  property open: bool
  property text: string
  Column(gap: space.sm) {
    if open {
      Text(text, pad: space.md, background: color.accent_soft, color: color.on_accent_soft, radius: radius.md, enter: .slide_up, exit: .fade)
    }
    Box(height: 4px, width: if open { 100% } else { 20% }, background: color.accent, animate: motion.settle)
  }
}
```

- `animate:` moves changes of this view's own size, place and look, `enter:` and `exit:` views that come and go: `.fade .slide_up .slide_down .grow .expand`.
- `motion.quick` for answers to the pointer, `motion.settle`, a spring, for things that move. Lists: `enter: .slide_up.after(30ms * index)` for the first few items only.
- `Transition(…, repeats: .forever)` runs without any code. People who prefer less motion automatically get none.
- What follows the pointer has `animate: if dragging { .instant } else { motion.settle }`, and glides when the finger lets go.
- `animate`, `enter` and `exit` have one motion for everything. Two speeds need two views, one in the other, and the inner one says `with_parent: true` in its `exit`.

## Drawing

A `draw` paints what views can't show, and is used like a component. `mosaic docs Canvas` lists what it can paint.

```mosaic
/// A ring that fills up.
draw Ring(part: Ratio, tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    let line = Stroke(4px, tint, cap: .round)
    canvas.arc(center: size.center, radius: size.shortest / 2 - 2px, start: -90deg, sweep: 360deg * part, stroke: line)
  }
}

component Upload {
  property part: Ratio
  Ring(part: part, tint: color.accent, size: 48px, label: "Uploading")
}
```
