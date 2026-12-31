# Style

Look comes from the theme through tokens. `mosaic docs tokens` says what each is for.

| Group | Tokens |
|---|---|
| `color` | `surface surface_raised surface_sunken`, `text text_muted text_accent text_danger text_success text_warning`, `line line_strong mark mark_on fill track track_filled`, `accent on_accent accent_strong accent_soft on_accent_soft`, the same for `danger`, and without `_strong` for `success` and `warning`, `chosen on_chosen`, `hover press focus focus_edge selection scrim`, `data_1` … `data_6` |
| `space` | `xxs 2 · xs 4 · sm 8 · md 12 · lg 16 · xl 24 · xxl 32 · group 48 · section 96`, and `row 12` above and below what is in a row |
| `font` | `caption small body label lead subheading heading title display code`, each with `.bold .semibold .medium .numeric` |
| `code` | `word name type text number comment sign plain`, the colors of programs in `Code(…, language: "swift")` |
| `radius` | `xs sm md lg xl full` |
| `shadow` | `sm md lg`, and `focus`, a ring drawn inside |
| `motion` | `quick settle enter exit page` |
| `control` | `small 28 · height 36 · large 44 · icon 16 · target 24 · track 24 · entry 32 · line 40 · bar 56` |

**Pairs are safe.** `on_x` is readable on `x`, and every `text*` on every `surface*`, in light and dark, also with your own colors. For others: `back.readable()` is white or black, and `color.accent.readable_on([color.surface])` the nearest color that can be read there.

## A theme

```mosaic
import std.style.{oklch}
import std.ui.{Base}

theme Orchard: Base {
  look {
    hue = 140.0 // of grays and backgrounds
    accent_hue = 150.0 // of `color.accent`, and links and rings follow that
    vividness = 0.9
    tint = 1.4 // how much of the hue the grays have
    roundness = 1.5 // 0 is square
    density = 1.0 // 0.8 for tools, 1.2 for calm pages
    depth = 0.6 // shadows
    title_font = "system_serif"
  }
  color { accent = oklch(0.62, 0.19, 30.0) } // what is made from it follows
  space { gutter: px = 20px } // one of your own, `space.gutter`
}

app Garden {
  theme = Orchard // the dark form is made from it
  window Main {
    Column(pad: space.gutter) { "Hello" }
  }
}
```

`theme: T` at a view gives this part all of `T`, and nothing of the theme around it. So `T` extends that one, `theme Compact: Orchard { space { md = 8px } }`, or it is `Base`. Otherwise it is the error `theme.lost_tokens`. For a part that is always light or dark, write `Orchard.light` or `Orchard.dark`.

## States and variants

```mosaic
import std.ui.{Button}

template Pill(tint: Color) for Button {
  set radius = radius.full
  set background = tint
  when hovered { set shadow = shadow.md }
  when pressed { set scale = 0.97 }
}

component Filter {
  property name: string
  event toggle()
  Button(use Pill(color.accent), color: color.on_accent, on click => toggle()) { name }
}
```

- `when` stands in templates and in the arguments of a view. It knows `hovered pressed focused focus_visible disabled selected checked`, `self.width < 480px`, `dark` and the component's properties, joined with `&& || !`.
- People can ask their system for more contrast. The colors of the library follow by themselves. A theme with colors of its own answers with `if look.high_contrast { … } else { … }`.
- The call wins over templates, and templates win over the component itself.
- A look used twice is a template. A structure used twice is a component. Of the library: `Button(use Primary)`, `Danger`, `Quiet`, `Small`, `Large`.
- Under the pointer, something neutral gets `color.hover` over its own ground, and something filled gets `…_strong`. Pressed is `color.press`.
- `color.fill` is the ground of marks, tracks and wells. It shows on every surface, and `surface_sunken` doesn't. The chosen one of a few things in such a well has `color.chosen` and `color.on_chosen`.
- What touches the edge of a `Scroll` or a card draws its ring inside: `when focus_visible { set focus_ring = color.focus_edge; set shadow = shadow.focus }`. For a board or a grid that fills the window and takes the keys, that is `Box(use FocusInside, …)`.
- `raw` in front of a color or spacing literal says "on purpose". Look for a token first.

## Motion

```mosaic
import std.ui.{Base}

component Notice {
  property open: bool
  property text: string
  Column(gap: space.sm) {
    if open {
      Text(
        text,
        pad: space.md,
        background: color.accent_soft,
        color: color.on_accent_soft,
        enter: .slide_up,
        exit: .fade,
      )
    }
    Box(height: 4px, width: if open { 100% } else { 20% }, background: color.accent, animate: motion.settle)
  }
}
```

- `animate:` moves changes of this view's own size, place and look, `enter:` and `exit:` views that come and go: `.fade .slide_up .slide_down .grow .expand`.
- A way of your own: `enter: Transition(opacity: 0%, offset_y: 100%)`, where `100%` is the height of the view itself, so never a number like `420px`.
- `motion.quick` for answers to the pointer, `motion.settle` for things that move. Lists: `enter: .slide_up.after(30ms * index)` for the first few items only.
- `Transition(…, repeats: .forever)` runs without any code. People who prefer less motion automatically get none.
- What follows the pointer has `animate: if dragging { .instant } else { motion.settle }`, and glides when the finger lets go.
- A motion for each part: `animate: Motions(motion.settle, color: motion.quick)`, also as `motion:` of a `Transition`. The parts are `place` (offsets, scale, rotate, order), `size` (width, height, pad, gap, radius), `color` (with borders and shadow) and `opacity` (with blur). Never the name of a property.
- `motion.quick.after(100ms)` starts later, `motion.settle.length` is how long it takes, `steps(8, 800ms)` jumps.

## Drawing

A `draw` paints what views can't show, and is used like a component: `Ring(part: 40%, size: 48px, label: "Uploading")`. `mosaic docs draw` has it in full, and `mosaic docs Canvas` lists what it can paint.

- Shapes that should touch need whole pixels, `let left = (size.width / 10.0 * i).rounded()`, or a line shows between them.
- `font.body.measure("Total", width: 200px)` says how wide and high a `Text` would be, and in how many lines, before it is there. `canvas.measure` does it inside of a `draw`. `font.body.longest_word(name)` is the width at which no word is broken: `min_width: min(font.body.longest_word(name), 160px)`. On a page, a view that asks for either waits for the script. `WholeWords(name, face: font.body, most: 160px) { … }` keeps words whole without it.
- Text isn't exactly twice as wide at twice the size: measure and paint it at one size, and scale.
