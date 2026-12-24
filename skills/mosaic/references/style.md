# Style

Look comes from the theme through tokens. `mosaic docs tokens` lists all with their values.

| Group | Tokens |
|---|---|
| `color` | `surface surface_raised surface_sunken`, `text text_muted text_accent text_danger`, `line line_strong`, `accent on_accent accent_strong accent_soft on_accent_soft`, the same for `danger`, `success` and `warning`, `hover press focus selection scrim`, `data_1` … `data_6` |
| `space` | `xxs 2 · xs 4 · sm 8 · md 12 · lg 16 · xl 24 · xxl 32 · group 48 · section 96` |
| `font` | `caption small body label lead heading title display code`, each with `.bold .semibold .medium .numeric` |
| `radius` | `xs sm md lg xl full` |
| `shadow` | `sm md lg` |
| `motion` | `quick settle enter exit page` |
| `control` | `small height large icon` |

**Pairs are safe.** `on_x` is readable on `x`, and every `text*` on every `surface*`, in light and dark. The compiler checks it for your own colors too. Other combinations are up to you, and `mosaic tree` reports the ones that can't be read.

## A theme

Change the look with a few knobs instead of listing colors:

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

Set single tokens where the knobs aren't enough: `color { accent = oklch(0.62, 0.19, 30.0) }`. Everything made from a token follows it.
Add your own: `space { gutter: px = 20px }`, then `space.gutter`.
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

- `when` conditions: `hovered pressed focused focus_visible disabled selected checked`, `self.width < 480px`, `dark`, and the component's own properties, joined with `&& || !`.
- What is written at the call wins over templates, and templates win over the component itself.
- A style used twice is a template. A structure used twice is a component.
- Library variants: `Button(use Primary)`, `Danger`, `Quiet`, `Small`, `Large`.
- `raw` in front of a color or spacing literal says "on purpose". Rare in good code.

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

- `animate:` moves changes of this view's own size, place and look. `enter:` and `exit:` are for views that come and go: `.fade .slide_up .slide_down .grow .expand`.
- Short for answers to the pointer (`motion.quick`), springs for things that move (`motion.settle`). Lists: `enter: .slide_up.after(30ms * index)` for the first few items only.
- `Transition(…, repeats: .forever)` runs without any code. People who prefer less motion automatically get none.
