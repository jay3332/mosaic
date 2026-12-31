# 8 Look

You have used `color.accent` and `space.lg` since the first chapters. These names are **tokens**, and a **theme** gives them their values. The theme that comes with Mosaic is made with care: every text is readable, light and dark. In this chapter you make your own out of it.

## Tokens

| Group | Tokens |
|---|---|
| `color` | `surface`, `surface_raised`, `surface_sunken` for grounds; `text`, `text_muted`, `text_accent`, `text_danger`, `text_success`, `text_warning` for texts; `line`; `fill` for quiet marks and tracks; `accent`, `danger`, `success`, `warning`, each with `on_…` and `…_soft` |
| `space` | `xxs`, `xs`, `sm`, `md`, `lg`, `xl`, `xxl`, `group`, `section`: from 2 to 96 pixels |
| `font` | `caption`, `small`, `body`, `label`, `lead`, `subheading`, `heading`, `title`, `display`, `code` |
| `control` | `small`, `height`, `large`: how high buttons and fields are |
| `radius`, `shadow` | `sm`, `md`, `lg` and some more |
| `motion` | `quick`, `settle`, `enter`, `exit`, `page` |

`on_accent` is the color of what stands *on* `accent`, `on_accent_soft` on `accent_soft`, and so on. All texts can be read on all surfaces. If you stay with these pairs, you can't make a text that nobody can read.

`mosaic docs tokens` shows all of them with their values.

## Your own theme

A few settings change everything at once:

```mosaic
import std.ui.{Base, Button, Card, Heading, Page, Progress}

theme Library: Base {
  look {
    hue = 80.0
    accent_hue = 25.0
    tint = 1.8
    roundness = 0.5
    title_font = "system_serif"
  }
}

app Books {
  title = "Books"
  theme = Library
  window Main(title: "Books", width: 480px, height: 400px) { Home() }
}

component Home {
  Page(title: "Tonight", subtitle: "Two chapters, then sleep") {
    Card {
      Heading("The Dispossessed")
      Text("Page 112 of 387", color: color.text_muted)
      Progress(label: "Read so far", value: 29%)
    }
    Row {
      Button(use Primary, on click {}) { "Continue" }
    }
  }
}
```

![A page on a warm, light ground with a title in a font with serifs, a card with a bar, and a dark red button](library-theme.png)

- `hue` is the direction of the colors on a circle: 25 is red, 80 yellow, 150 green, 260 blue. `accent_hue` is the same for buttons, links and whatever else should stand out. If you know the color, write `color { accent = #0a5f7a }`, and the others follow it.
- `: Base` says from which theme yours is made. Without it, a theme begins with nearly nothing: a ground, a text, a ring around what has the keyboard, and one font. Then every name in it is your own.
- `tint` says how much color there is in grounds and grays, `vividness` how strong the accent is.
- `roundness`, `density` and `depth` change corners, space and shadows. 1 is normal.

`app` describes the program as a whole: its title, its windows, its theme. We didn't need it so far, because a program without it shows the component `App`. `Page` is a column from the library for all of a screen, with a title.

**Dark comes for free.** Whoever has set their computer to dark gets the dark form of your theme. It is calculated from the same settings. If you want to decide more, make a theme that begins with yours, `theme Night: Library { look { dark = true, hue = 260.0 } }`, and give it to the app with `dark_theme = Night`. Without `dark = true` it would be a light one. The argument `theme: Night` at a view gives it to this part of the screen alone. There it is the whole theme and takes nothing from the one around it. So it has to begin with that one, as `Night` does with `Library`, or say all that it says. Otherwise something of your look would be lost there, and `mosaic check` tells you what. In 0.2.0 themes will lie on each other, and a theme for a part will only have to say what is different. If a part should be light on a dark computer too, write `Library.light`, which stays right then. A theme that says `look { dark = false }` or `look { dark = true }` itself is always so, whatever the computer is set to.

**Larger text for whoever needs it.** Many people set the texts of their phone or computer larger. Your texts and controls follow that by themselves, up to twice their size and while the program runs. Titles grow less, because they are large already. Fonts and heights that you take from the theme grow by themselves, `font.body` and `control.height`. A height that you have written in pixels stays as it is, and then a large text doesn't fit into it. So give what has text in it a `min_height` and not a `height`, or no height at all. `mosaic render --text-scale 2` shows your program with the largest texts, and names each one that is cut off, sticks out or breaks in the middle of a word. On pages the browser makes everything larger. If a program can't be shown larger, such as a game board that fills the window, write `text_scale = 1` in the `app`. Do that only when there is no other way, since people who need large text can't read it then.

**More contrast for whoever asks for it.** Systems have a setting for people who can't see faint texts and lines. While it is on, the colors of the library are stronger: words stand out at least 7 to 1 from what is behind them, and edges 4.5 to 1. A color that your theme sets itself stays as it is. If you want another one there, ask for it: `text_muted = if look.high_contrast { color.text } else { color.text.mix(color.surface, 35%) }`. Views can ask for `look.high_contrast` too. `mosaic check` looks at the colors of your theme in this form as well, and warns if one can't be read there.

**A terminal has a theme of its own.** Programs also run [in a terminal](19-shipping.md#in-a-terminal), where a line is as high as 16 pixels and a button is one line. So `theme` changes nothing there. Make one from the library's `TerminalTheme`, `theme InTerminal: TerminalTheme { look { hue = 80.0 } }`, and write `terminal_theme = InTerminal` into the app. A terminal with a dark background takes `terminal_dark_theme`, if you give one.

You can also set single tokens, and add new ones:

```mosaic
import std.style.{oklch}
import std.ui.{Base}

theme Library: Base {
  look { hue = 80.0 }
  color {
    accent = oklch(0.5, 0.14, 25.0)
    cover: Color = oklch(0.85, 0.06, 60.0)
    on_cover: Color = oklch(0.3, 0.05, 60.0)
  }
  space { shelf: px = 20px }
}

app Books {
  theme = Library
  window Main { Home() }
}

component Home {
  Row(pad: space.shelf, gap: space.shelf) {
    for title in ["Emma", "Dune", "Kindred"] {
      Box(width: 96px, aspect: 0.7, align: .center, radius: radius.sm, background: color.cover) {
        Text(title, color: color.on_cover)
      }
    }
  }
}
```

![Three covers in a light brown, with their titles in dark brown](own-tokens.png)

`oklch(lightness, strength, hue)` describes a color the way that people see it: two colors with the same lightness look equally light. `#8a3b2e` works too. If a pair of colors, like `cover` and `on_cover`, is too similar to read, `mosaic check` says so and proposes the nearest color that isn't.

If you write a color, a distance or a font in the middle of a program, `mosaic check` warns you, because no theme can change it there. When you do it on purpose, put `raw` in front: `background: raw #ffd700`. In an `if`, it can stand in the branch that needs it: `if gold { raw #ffd700 } else { color.surface }`.

## Your own font

Put the file of a font into a folder `fonts` beside `mosaic.toml`. Its family is then there under its name, in `mosaic run`, on pages and in apps, on every computer:

```mosaic
import std.ui.{Base}

theme Library: Base {
  look { title_font = "Source Sans 3" }
}
```

A `.ttf`, `.otf` or `.woff2` works everywhere, and one of them is enough. `mosaic build` leaves out the letters that your program never shows, and says so if it can't know them, because people can type for example: then all of them stay. Look at the license of a font before you give it away with your program: most of them want their text beside it. Put it into the same folder, and pages and programs take it along.

## Under the pointer

`when` changes arguments as long as something is true:

```mosaic
import std.ui.{Base}

component Cover {
  property title: string
  property chosen: bool
  event click()

  Box(
    width: 96px,
    aspect: 0.7,
    align: .center,
    radius: radius.md,
    background: color.accent_soft,
    border: Border(.clear, 2px),
    cursor: .pointer,
    selected: chosen,
    animate: motion.quick,
    when hovered { set shadow = shadow.md },
    when pressed { set scale = 0.97 },
    when selected { set border = Border(color.accent, 2px) },
    on click,
  ) { Text(title, font: font.label, color: color.on_accent_soft) }
}

export component App {
  state chosen = "Dune"

  Row(pad: space.xl, gap: space.lg) {
    for title in ["Emma", "Dune", "Kindred"] {
      Cover(title: title, chosen: title == chosen, on click => chosen = title)
    }
  }
}
```

![Three blue covers. The one in the middle has a strong blue edge](covers.png)

`hovered`, `pressed`, `focused`, `disabled`, `selected` and `checked` are there for every view. You can ask for the width with `self.width < 480px`, for a dark theme with `dark`, and combine all of them with `&&` (and), `||` (or) and `!` (not). When two rules change the same thing, the later one wins.

If your component has a property or a state with one of these names, `when` means that one. For `property selected: bool` that is what you want. But don't call a state `hovered`: then nobody asks for the pointer any more, and `mosaic check` warns you.

To change something *inside* of a card while the pointer is on the card, ask the component: `Text(title, color: if self.hovered { color.accent } else { color.text })`. `self.hovered`, `self.pressed` and `self.focused` are about all of it.

`animate: motion.quick` lets the changes happen softly instead of at once.

## The same look twice

If you write the same arguments for the second time, make a **template** of them:

```mosaic
import std.ui.{Button}

template Pill for Button {
  set radius = radius.full
  set height = control.small
  set font = font.small.medium
}

template Tag(tint: Color) for Button {
  use Pill
  set color = tint
  set border = Border(tint)
}

export component App {
  Column(pad: space.xl, gap: space.lg, align: .start) {
    Row(gap: space.sm) {
      Button(use Pill, on click {}) { "Novels" }
      Button(use Pill, on click {}) { "Essays" }
    }
    Row(gap: space.sm) {
      Button(use Tag(color.text_danger), on click {}) { "Overdue" }
      Button(use Tag(color.text_accent), on click {}) { "New" }
    }
  }
}
```

![Two rows of small round buttons, the second one with a red and a blue one](pills.png)

`use Primary` on a button is just that: a template from the library. Others are `Quiet`, `Danger`, `Small` and `Large`, and you can use several at once: `Button(use Danger, use Small, …)`. If two set the same thing, the later one wins.

What you write at a view itself wins over its templates, and templates win over what the component does by itself. A template can also be the rule for a whole theme: `use Pill for Button` in a theme makes all buttons round.

**Template or component?** The same *look* is a template. The same *structure*, with the same children, is a component.

## Good looks for people without a designer

- Use a few sizes of text on a screen, three or so. Make things less important with `color.text_muted` before you make them smaller.
- Put what belongs together close together: `space.sm` within a group, `space.xl` between groups.
- One `Primary` button per screen. If everything stands out, nothing does.
- Space separates better than lines, and lines better than frames.

---

[Layout](07-layout.md) · [Contents](README.md) · Next: [Input](09-input.md)
