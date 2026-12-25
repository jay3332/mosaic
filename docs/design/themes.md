# Themes

One design for everything that a theme can't do yet: follow the window, follow light and dark, change a part of the window, take a color that somebody has chosen, belong to a package, and be changed in an editor.
It answers [additions 17](additions.md#17-what-five-translated-programs-asked-for) (number 2 under "to be designed"), additions 19 (number 12), and the entries 58, 62, 63 and 64 of the [report about the web site](../work/local/site.md). **Everything here is designed, and nothing is built.** Until it is built, [chapter 10 of the specification](../../spec/src/chapters/10-style.typ) says what holds. Whoever builds a step changes the specification and the skills in the same commit.

| | Part | [Steps](#16-in-which-order) | Size |
| --- | --- | --- | --- |
| [1](#1-five-programs) | Five programs, as they should look | | |
| [2](#2-themes-lie-on-each-other) | Themes lie on each other: the one rule under everything | 1, 2, 4 | medium |
| [3](#3-when-in-a-theme) | `when` in a theme: light and dark, the width of the window, contrast | 1, 2, 4 | medium |
| [4](#4-light-and-dark) | One theme for light and dark. `dark_theme` goes | 1, 3 | small |
| [5](#5-a-theme-for-a-part) | A theme for a part: what it changes, what starts again, layers, animation, the window itself | 1, 2, 4 | medium |
| [6](#6-a-token-for-a-part) | A token for a part: `provide color.accent = project.color { … }` | 5 | large |
| [7](#7-every-pair-can-be-read) | The proof that every pair of colors can be read | 1, 5 | medium |
| [8](#8-the-terminal) | The terminal | 4 | small |
| [9](#9-themes-of-packages) | Themes of packages | 4 | small |
| [10](#10-changes-in-the-library) | Changes in the library: `Dark`, `Light`, `Painted`, `readable_on`, the family of the accent | 3, 5 | medium |
| [11](#11-the-list-of-tokens-and-the-editor) | The list of tokens, and the editor | 7 | medium |

*Small, medium, large* mean what they mean in [`additions.md`](additions.md). Then follow [all messages](#12-messages), [the targets](#13-targets), [what is appended](#14-what-is-appended), [tests](#15-tests), [the steps](#16-in-which-order), [what is not added](#17-not-added) and [decisions to look at](#18-decisions-to-look-at).

**What was tried.** The parts of these programs that exist today went through `mosaic check`. The CSS of this document (`light-dark()` in custom properties, dark in light in dark, `vw` in tokens, a range of widths) ran in Chrome 159; Firefox and Safari weren't there. The numbers about colors were calculated with the formulas of `oklch` for the ranges that are named beside them.

## 1 Five programs

### A page that grows with the window

The web site of Mosaic has six themes for three looks, a `struct` with its sizes, a context for it, and 25 components that `consume sizes`. In place of all that:

```mosaic
theme Site {
  look { hue = 275.0  roundness = 0.0  is_bold: bool = false }
  color {
    surface = if look.is_bold { #edeff4 } else { #ffffff }
    text = #10112a
    accent = #585ade
  }
  size { tile: px = 18px  joint: px = 2px }
  font {
    title = letters(44px, 1.02)
    say: Font = letters(26px, 1.12)
  }
  func letters(size: px, line: float) -> Font = Font(look.font, size: size, line: size * line)

  when dark {
    color {
      surface = if look.is_bold { #161826 } else { #11131f }
      text = #f1f2fa
    }
  }
  when window.width >= 768px {
    size { tile = 20px }
    font { title = letters(68px, 1.02) }
  }
  when window.width >= 1200px {
    size { tile = 24px }
    font { title = letters(80px, 1.02) }
  }
}

/// The first page: wide joints between gray tiles, and sentences that grow with every pixel.
theme First: Site {
  look { is_bold = true }
  size { joint = 4px }
  when window.width >= 768px {
    size { joint = 6px }
    font { say = letters(max(26px, window.width * 2.65%), 1.12) }
  }
}

/// Programs on dark tiles.
theme Ink: Site {
  look { dark = true }
  color { surface = #14152e  surface_raised = #1a1b36  surface_sunken = #101126  text = #ffffff }
}

component Start {
  Column(theme: First, gap: size.joint, background: color.line) {
    Tile { Text("One look, everywhere", font: font.title) }
    Tile { Text("Write it once. It runs on every screen.", font: font.say) }
    Column(theme: Ink) {
      Tile { Text("Text(\"Hello\")", font: font.code) }
    }
  }
}

component Tile {
  property children: View
  Column(pad: size.tile, gap: space.md, background: color.surface) { children }
}
```

No component knows about the window. The dark tile keeps the sizes of the page around it. On the web all of this is CSS: nothing runs when somebody changes the size of the window.

### Projects with their own colors

```mosaic
component ProjectCard {
  property project: Project
  event open()

  provide color.accent = project.color {
    Column(gap: space.md) {
      Column(background: color.accent, color: color.on_accent, radius: radius.lg, pad: space.lg) {
        Text(project.name, font: font.heading)
        Text("${project.open_tasks} open")
      }
      Button("Open", on click => open())
      Text("Details", color: color.text_accent)
    }
  }
}
```

People choose the color, so nobody knows it while the program is built. On `#ffd84d` the text is nearly black, on `#5b3fd6` it is white. The button, the quiet backgrounds, the links and the ring of the focus get the same color, each as light or as dark as it has to be.

### A dark part, and "Same as device"

```mosaic
enum Brightness { case device  case light  case dark }

component App {
  consume settings

  Column(theme: match settings.brightness { case device => none  case light => Light  case dark => Dark }, height: .fill) {
    Hero()
    Examples()
  }
}

component Hero {
  Column(theme: Dark, background: color.surface, radius: radius.lg, pad: space.xl, gap: space.md) {
    Text("Made for the evening", font: font.title)
    Text("Every page follows the light in the room.", color: color.text_muted)
    Button("Start", on click => router.go("/start"))
  }
}
```

`none` is "as it is around". `Dark` changes only that it is dark: the hue, the corners, the fonts and the sizes stay those of the program.

### One program for a window and for a terminal

```mosaic
theme Reader {
  look { hue = 250.0  tint = 0.6 }
  color {
    text_key: Color = oklch(0.47, 0.14, 250.0)
    text_number: Color = oklch(0.47, 0.14, 330.0)
  }
  size { edge: px = 8px }
  when dark {
    color { text_key = oklch(0.80, 0.12, 250.0)  text_number = oklch(0.80, 0.12, 330.0) }
  }
}

/// Lines begin at the edge of a terminal.
theme InTerminal { size { edge = 0px } }

app Reading {
  theme = Reader
  terminal_theme = InTerminal
  window Main(title: "Reading") { Page() }
}
```

`jless` and `glow` write every color twice today, once for each target.

### A package in the colors of the program

```mosaic
import toasts.{Toaster}

theme Paper {
  look { hue = 80.0 }
  color { toast = #fff8e1  on_toast = #3d2f00 }
  radius { toast = 0px }
  when dark {
    color { toast = #3d2f00  on_toast = #fff8e1 }
  }
}
```

`color.toast` belongs to the package `toasts`. `Paper` doesn't extend a theme of the package. It just says another value.

## 2 Themes lie on each other

This is the one rule. All others follow from it.

**At each place in the window, themes lie on each other like sheets of paper. A sheet says some tokens, and leaves the others to the sheets below it.** All sheets at a place are its *pile*.

1. A window begins with the theme of the `app`, the one that this extends, and so on down to `Base`.
2. `theme: T` on a view puts `T` on top. The themes that `T` extends come with it, down to the first one that is there already. If `T` itself is there already, it moves to the top.
3. `provide color.accent = e { … }` puts a sheet with one token on top.
4. The value of a token comes from the highest sheet that says it. In this sheet it is the last entry that holds ([part 3](#3-when-in-a-theme)). If no sheet says it, it is the value of the theme that declares it.
5. A value that is made from other tokens looks for them in all sheets, from the top. So whatever is made from a changed token changes too.

For the first program, on a device with light colors:

| Place | Sheets, the highest first | `size.joint` | `color.surface` |
| --- | --- | --- | --- |
| a page | `Site`, `Base` | 2px | `#ffffff` |
| `theme: First` | `First`, `Site`, `Base` | 4px | `#edeff4`, since `look.is_bold` is true |
| in it `theme: Ink` | `Ink`, `First`, `Site`, `Base` | 4px | `#14152e` |
| in this `theme: Site` | `Site`, `Ink`, `First`, `Base` | 2px | `#11131f`: `Site` says it, and it is dark in `Ink` |
| in this `theme: Base` | `Base`, `Site`, `Ink`, `First` | 2px | that of `Base` in the dark |

(This table was calculated by a small program that follows the five rules.) So "what the theme says holds, and the rest stays as it is" is true for every theme, also for one that is already around. `Base` says every token of the library, so `theme: Base` gives a part the standard look. The site needs that for its samples.

- Rule 5 is what `theme Wide: Sea` does today, now also for sheets that come from different places. Nothing changes for a program that has one theme and no `theme:` on a view.
- What a `theme:` on a view means does change: today it is the whole theme, and forgets what is around it (entry 63).
- **Functions** of a theme are found like tokens, among the sheets that extend the theme in which the function was first declared. So a theme of another package can't replace a function by accident, because it has the same name.
- **Templates**: of all `use … for Button`, that of the highest sheet counts, and the others are left out, as today in a chain.
- **On a component**, `Hero(theme: Compact)` puts the sheet around the whole component, as today. If the outermost view in `Hero` has a theme of its own, that one lies on it.
- A theme is in the pile once, and so is a token that is provided. So there are finitely many piles, also in a component that contains itself, and the compiler knows all of them ([part 13](#13-targets)).
- A theme that adds a token gives its value for all others, as additions 17 (27) decided: rule 4 finds it. Only a token that is declared *without* a value has to be said by somebody. That is new, and works like a context without a default ([additions 11](additions.md#11-contexts-without-a-default)):

  ```mosaic
  theme Painted { color { paint: Color  surface = color.paint } }
  ```

  The type has to be written. A part that needs `color.paint` where no sheet says it is the error `theme.missing_token`. The compiler knows all piles, so nothing can be missing while a program runs.

**Why this way.** CSS variables lie on each other too, but `--soft: color-mix(…, var(--accent))` is worked out where it is written. Who changes `--accent` further inside must write `--soft` again, and nobody says so. In Flutter a `Theme` for a part is a whole one, and one copies the outer one with `copyWith`. Nested themes of web libraries (Radix, Nuxt UI) keep what they don't say, but only for a fixed list of settings.

## 3 `when` in a theme

```mosaic
theme Meadow {
  look { hue = 140.0 }
  space { page: px = 16px }
  when dark { color { surface = #0f1a12 } }
  when window.width >= 768px { space { page = 32px } }
  when window.width >= 768px && dark { color { line = #2c3a2f } }
}
```

**Grammar.** In chapter 3:

```grammar
Theme       = "theme" <same-line> name (":" Path)? ThemeBlock
ThemeBlock  = "{" (";" | Func | ThemeUse | TokenGroup | ThemeWhen)* "}"
ThemeWhen   = "when" <head> Expr "{" (";" | TokenGroup | ThemeWhen)* "}"
Token       = name (TypeNote? "=" Expr | TypeNote)
```

`when` is already a word of the language, and means the same as in a template: while the condition holds, the settings in the block count. A `when` in a `when` holds if both do. A `func` or a `use … for` can't stand in one: a function can ask `if dark`.

**What a theme can ask.** These are names in every value and condition of a theme, and in its `func`s:

| Name | Type | Is |
| --- | --- | --- |
| `dark` | `bool` | `look.dark` at this place, as in a view |
| `high_contrast` | `bool` | whether the person has asked the system for more contrast. New, and also a name in views, beside `dark` and `reduced_motion` |
| `reduced_motion` | `bool` | as in a view |
| `can_hover` | `bool` | as additions 19 decided it |
| `window.width`, `window.height` | `px` | the size of the window, never of the part |

Beside them: tokens, constants, pure functions, `&&`, `||`, `!`. Nothing that is different for each view (`hovered`, `self.width`), no state, no context, no service.

**The type of a condition** is `bool`. `window.width` and `window.height` can be compared with a length that doesn't depend on the window: a constant, or a token such as `size.wide`.

**Order.** In one theme the last entry that holds wins, as in a template. So a plain entry stands above the `when`s, small windows come before large ones, and `style.overridden` warns if a block can never have an effect. Between two themes the higher one wins, whatever its conditions are:

```mosaic
theme Site { size { joint: px = 2px }  when window.width >= 768px { size { joint = 8px } } }
theme First: Site { size { joint = 4px } }
```

In `First` the joint is always 4px, because `First` says it. That is the same rule as for a color that a theme replaces: `accent = #0a5f7a` holds in the light and in the dark.

**New tokens** are declared outside of a `when`, so that the type and the usual value are in one place. In a `when`, an entry has no type: it is that of the declaration.

**Sizes that grow with every pixel.** A length can be made from `window.width` and `window.height` with `+`, `-`, `*` and `/` by fixed numbers, `min`, `max`, `clamp` and `rounded`, and a `Font` or a `Shadow` from such lengths:

```mosaic
theme Site {
  font { display = Font(look.font, size: clamp(window.width * 5%, 40px, 96px), line: clamp(window.width * 5.4%, 44px, 104px)) }
}
```

Other values change only at fixed widths, with `if` or `when`. So a browser can do all of it without a script, and the colors stay a few that can be checked. `look.density = window.width / 1000px` is an error with this help.

**`if` or `when`?** They mean the same. `if dark { … } else { … }` is short for one token that is declared with both values. `when dark { … }` is for several tokens, and for tokens that are declared elsewhere.

**At the edges.**

- `window.width >= 768px` and `window.width < 768px` never hold together, and one of them always does, also at 767.5px in a browser that is zoomed.
- The size of the window is known before the first layout, unlike `self.width`. So nothing is made twice.
- If the window crosses two widths and the system becomes dark in the same moment, that is one change.
- `when dark { look { dark = false } }` asks for its own value: `theme.cycle`.
- An empty `when` is allowed and does nothing.
- On the web, `window.width` contains the scroll bar, as in media queries and `vw`. It already does in code.

**Why this way.** In CSS and in Tailwind a width stands in each rule, or in variables that nobody checks. SwiftUI and Compose have classes of sizes (compact, medium, expanded), and code that chooses values; a designer thinks in the widths of the page at hand. Material and Flutter want a second whole theme for the dark, so every value is written twice, and the two drift apart.

## 4 Light and dark

`look.dark` says whether it is dark at a place, and `dark` is short for it. `Base` declares it without a value: `dark: bool`. **If no sheet says `look.dark`, it is what the system asks for**, or in a terminal whether its background is dark. It is the only token for which nobody has to say anything.

```mosaic
theme Meadow { when dark { color { surface = #0f1a12 } } }   // follows the system
theme Night { look { dark = true } }                         // is always dark
theme Paper { look { dark = false } }                        // is always light, so only this form is checked
```

So every theme follows light and dark, and a part does what is around it. Nobody writes `if dark { MeadowDark } else { Meadow }`.

**`dark_theme` goes, and `terminal_dark_theme` too.** An app has one theme. Only the site uses `dark_theme`, for what `when dark` says shorter. `terminal_dark_theme` was decided in additions 18 (entry 59), because dark was a theme of its own then; the checker, the interpreter and the runtime know it already. If two themes that somebody else has made are to take turns, the outermost view says it, and the window follows ([part 5](#5-a-theme-for-a-part)):

```mosaic
Column(theme: if dark { Midnight } else { Linen }, height: .fill) { … }
```

`T.dark` and `T.light` stay: `Night.light` is `Night` with `Light` on it. [`Dark` and `Light`](#10-changes-in-the-library) are themes of the library that say only this one token.

**Dark in both, but not the same.** The dark tiles of the site are a little lighter on a dark page. In `Ink`, `dark` is always true, so `Ink` can't ask. The page can, because the value of a `provide` belongs to what is around it ([part 6](#6-a-token-for-a-part)):

```mosaic
theme Site { color { ink: Color = #14152e } }
theme Ink: Site { look { dark = true }  color { surface = color.ink  text = #ffffff } }

component Sample {
  property children: View
  provide color.ink = if dark { #1f2145 } else { #14152e } {
    Column(theme: Ink, background: color.surface) { children }
  }
}
```

**High contrast.** `Base` has a `when high_contrast` with stronger texts and lines. A program gets it for every token that it doesn't replace. Every pair is still checked in this form, for 4.5 and 3 as everywhere. In `Base` alone a test wants 7 for texts.

## 5 A theme for a part

```mosaic
theme Compact { look { density = 0.8 } }

component Files {
  Row {
    Sidebar(theme: Compact, width: 240px)
    Preview(fill: true)
  }
}
```

`Compact` says one token. In the sidebar everything has less room, in the light and in the dark, and in every program that uses it.

- **`none` is "as it is around".** `theme:` is a `Theme?` with the default `none`. `theme: if is_small { Compact } else { none }`. There is no other name for it, and `theme: theme` is answered with a fix.
- **The expression after `theme:`** uses the theme around the view. All other arguments of the view, and all views in it, use the new one.
- **A token in a `computed`, in a `func` or in a handler** is that of the place where the component stands, as today.
- **What starts again.** Texts without a color of their own have the inherited one. If a theme or a `provide` changes `color.text`, the inherited `color` starts again with the new `color.text` at this view, or at the outermost views of the block. The same for `font` with `font.body`, and `focus_ring` with `color.focus`. "Changes" is decided while compiling: the sheet says the token, or one from which it is made, in some form. So `Compact` in a card with white text leaves the text white, and `Dark` always begins with its own text color. (Today all three always start again.)
- **The background** isn't painted by a theme: `background: color.surface` does it.
- **The window itself.** If a window has exactly one outermost view, not counting `Layer`s, its `theme` counts for the window too: for the color behind all views, for the scroll bars and whatever else the system draws, and for the background of the terminal. The same goes for a token that is provided around everything. That is how a program lets people choose between light and dark. With several outermost views, the window has the theme of the app.
- **Layers.** A `Layer` belongs to the place where it is written, also if it is shown somewhere else. So a menu, a tooltip or a dialog has the theme of its part, with the tokens that are provided there. Its texts begin with `color.text` and `font.body` of this theme. What is shown by a service in one place, such as toasts, has the theme of that place.
- **Animation.** A new theme is a change of values like any other. Views with `animate` go to their new colors and sizes, all others have them at once. What inherits its color goes along with the view that it has it from. Nothing in the part is made again, so states, texts and scroll positions stay. A size that follows the window and has `animate` runs after the window: leave `animate` away there. A whole part doesn't fade from one theme to the other: no program asked for it.
- **Views that move.** What leaves with `exit` keeps the theme that it had. What is carried to another place (additions 12) keeps it until it is put down. A row that moves to another part has the theme of that part from then on.

**A theme under the pointer** (entry 64). Additions 19 has `self.hovered` and its like for conditions. They work after `theme:` too:

```mosaic
component Entry {
  property title: string
  property hint: string
  event choose()

  provide color.paint = color.accent {
    Column(
      role: .menu_item,
      theme: if self.hovered || self.focused { Painted } else { none },
      background: color.surface_raised,
      pad: space.sm,
      on click => choose(),
    ) {
      Text(title)
      Text(hint, font: font.small, color: color.text_muted)
    }
  }
}
```

[`Painted`](#10-changes-in-the-library) puts a part on the color `color.paint`, with texts that can be read there. Today the hint keeps its gray on the accent, with a contrast of 1.26. On the web this is `.e:hover{…}` and no script. There is no `set theme` in a rule: `if` says it already, and the message has the fix.

**Why this way.** In SwiftUI a sheet doesn't always get the brightness of the view that opens it, and `preferredColorScheme(nil)` doesn't go back to the system for one that is open; programs read the value outside and pass it in. So here what a layer gets is a rule, and "as around" has a name.

## 6 A token for a part

```mosaic
component Note {
  property text: string
  property paper: Color
  event done()

  provide color.paint = paper {
    Column(theme: Painted, background: color.surface, radius: radius.md, pad: space.md, gap: space.sm) {
      Text(text)
      Text("Today", color: color.text_muted, font: font.small)
      Button("Done", on click => done())
    }
  }
}
```

`provide` gives a context to what is in its block. Now it gives a token too. No new word, and nothing new in the grammar.

- **What can be provided**: every token, with a value of its type. `provide look.accent_hue = hue` with a `Hue`, `provide space.page = 8px`, `provide font.body = chosen`.
- **The value** is worked out with the theme around the `provide`, and followed: if `project.color` changes, all views in the block change, and none is made again. `provide color.accent = project.color ?? color.accent` keeps what is around for a project without a color.
- **What is made from it** follows (rule 5 of part 2). In `Base` that is a whole family: see [part 10](#10-changes-in-the-library).
- **Who sees it**: everything in the block, at any depth, in the arguments of the views in the block as well. A token belongs to the place of the view that uses it. (A context belongs to the component, so a component doesn't see a context that it provides itself.) A `computed` of the component still has the token around the component.
- **Several**: blocks in each other. `provide color.paint = a { provide color.on_paint = b { … } }`. The inner one of two for the same token wins. A theme on a view in the block lies higher, so if it says the token, the theme wins.
- **A color that is see-through**: if texts can stand on the token, or on one that is made from it, it is first painted over the `color.surface` around. So the text on it is chosen for what one sees.
- **Not provided**: `look.dark`, since `theme: Dark` says it, and a whole group.
- **In an `app`** a token can't be provided. The theme is the place for it, and the outermost component can do it with what a person has chosen.
- If the block shows nothing, nothing happens. If its views change places or come later, they get it when they come.

This is also the theme editor of a finished program:

```mosaic
component App {
  consume settings

  provide look.hue = settings.hue {
    provide look.density = settings.density {
      Column(height: .fill, background: color.surface) { Pages() }
    }
  }
}
```

**Why this way.** `.tint(color)` in SwiftUI colors controls, but the text on them doesn't follow. Dynamic color in Material makes a whole palette from one color, and the color itself is lost: the project isn't `#ffd84d` any more. Here the exact color stays, and what is around it follows. Themes with parameters, `theme Card(base: Color)`, were asked for too (ports 26): a token of one's own and `provide` do the same, and the theme stays a value without a call.

## 7 Every pair can be read

The promise stays: in every theme that a program can show, `on_x` on `x` and all `text` colors on all surfaces have a contrast of 4.5, and `line_strong` has 3. It is shown while compiling, for more cases than before.

**Known colors.** The compiler knows every pile of themes that a view can stand in. For each pair in each pile it goes through all combinations of what the two colors really ask: `dark`, `high_contrast`, and one width for each range between the numbers that they are compared with. Most pairs ask only `dark`. The message names the case:

```
error[theme.contrast]: `color.text_muted` can't be read well on `color.surface` in `Site` when `dark` and `window.width >= 768px`: the contrast is 3.1, and it needs 4.5
```

A `provide` with a value of constants and tokens, such as `provide color.paint = color.indigo` or the `color.ink` of part 4, is known as well, and is checked like a theme.

**Colors that are only known when the program runs.** For these the *form* of the value has to be a proof. `Color` gets a function beside `readable()`:

```mosaic
/// This color if it can be read on all of `behind`. Otherwise the nearest one with the same hue that can, darker or lighter.
func readable_on(behind: List<Color>, least: float = 4.5) -> Color
```

A pair is proved for every color that `color.accent` can have, if the value in front is

- `color.accent.readable()`, where `color.accent` is what is behind, or
- `e.readable_on([…])`, whatever `e` is, with everything in the list that it can stand on, and with `least` at least as high as it has to be.

What is behind has to be opaque, so a `faded` provided color is no proof. Both always find a color: on every opaque color either white or black has at least 4.58. If there are several colors behind, and one of them depends on what is provided, all of them have to be the same color once tokens are put in, as in [`Painted`](#10-changes-in-the-library). Otherwise one could be light and the other dark: on `#717171` and a gray that is only a little lighter, neither black nor white reaches 4.5. If all of them are known, one try with black and white tells whether there is an answer.

```mosaic
theme Shop { color { accent = #0a5f7a  on_accent = #ffffff } }                    // fine, and wrong with `provide color.accent`
theme Shop { color { accent = #0a5f7a  on_accent = color.accent.readable() } }    // fine for every color
```

The first one gets the error at the `provide`, with the second one as the fix. A program without the `provide` keeps `#ffffff`: whoever doesn't use it pays nothing.

**Numbers** such as `look.hue` have a range from their type, `type Hue = float where self >= 0.0 && self <= 360.0`. For `provide look.hue = …`, the pairs that aren't proved by their form are calculated for 1,024 values between the ends, for the ends, and for every number that the theme compares it with. They have to have 2% more than they need, 4.6 and 3.06, so that what lies between two values has enough too. This is a calculation with a margin, and not a proof for every number. The standard theme has room: for every hue, with a `tint` of 0 to 3, its texts have at least 5.3 and `line_strong` 3.12. For two numbers at once it is a fixed set of 4,096 points. `bool`s and enums are tried completely, a `struct` in its parts. A number without a range, from which colors are made, is the error `theme.range`.

**Colors that a view makes** from a token, such as `background: color.accent.darker(0.1)` below `color.on_accent`: the checker already looks for them. With a provided color it tries 4,096 colors, and an example is an error. This is a search and not a proof. So the library may not have such a case for any of them, which a test holds.

**Why not correct it silently** while the program runs? Then a theme would say `on_accent = #ffffff`, and sometimes be black. Nobody would find out why. CSS has `contrast-color()` for black or white, and nothing that proves it was used.

## 8 The terminal

**In a terminal, `terminal_theme` lies on all other themes, also on those of parts.** Below it always lies `TerminalTheme`, whether the theme extends it or not. So the sheets are

```
InTerminal, TerminalTheme  |  Ink, First, Site, Base
always on top              |  as in a window
```

- The colors and tokens of the program hold, and are written once. The sizes of the controls, the distances and the lines are those of `TerminalTheme`, where a line is 16px high. No theme of a part and no `provide` can make a button 36px high there.
- `terminal_theme` says only what is different in a terminal. Without it, `TerminalTheme` is enough.
- `dark` is whether the background of the terminal is dark, also if that changes. `terminal_dark_theme` isn't needed.
- `window.width` is 8px for each column: `when window.width >= 768px` holds from 96 columns on.
- `high_contrast` and `can_hover` are false. `reduced_motion` is as today.
- The background of the terminal is kept if `color.surface` is as dark or as light as it is, as today. The window follows the theme of its outermost view, so a program can offer "Light" and "Dark" there too.
- A program that is only for terminals gives its theme as `theme`, as `kilo` does, and as `terminal_theme` if it replaces what `TerminalTheme` says. The same theme twice is there once.

**Why this way.** Below the program's theme, `TerminalTheme` would lose against each `space.lg = 20px` that was meant for a window. And `when terminal` in the program's theme would be a second place for the same thing.

## 9 Themes of packages

Additions 19 (58) decided that groups of tokens belong to packages. This is the rest.

- **A token is package, group and name.** Two packages can both have a `color.toast`, and neither notices the other.
- **A file sees** the tokens of `Base`, of its own package, and of the packages that it depends on. The names of groups are names only there.
- **A theme can say every token that its file sees**, without extending the theme that declares it. It may still extend one of the package, `theme Paper: ToastLook`, and that means the same.
- **Without a word from the program**, a token has the value of the theme that declares it, worked out in the pile of the program (rule 4 of part 2). So a package that writes `toast: Color = color.surface_raised` looks like the program at once. That is how packages should do it.
- **What a package shares** is what stands in its exported themes. Tokens of a theme that isn't exported can be used in the package, and nobody else can see them.
- **Pairs** of a package are checked in the program. If `Paper` changes `color.toast` and leaves `on_toast`, the error is in `Paper`.
- **Two packages with the same name.** In a program that sees both, `color.toast` is the error `token.ambiguous`, unless the theme extends one of the two: then it is that one. No program has met this, so there is no longer name for it. Packages should put their name into their tokens, as `toast` and `toast_line` do.
- **Misspelled.** `color { tost = #fff8e1 }` declares a new token. `name.unused` already warns for tokens of the themes that are extended. It now looks at all tokens that the file sees.

**Why this way.** CSS variables of a package are names for the whole page, without types, and one finds them in a readme. In Flutter each package has a class of its own that a program puts into its theme, for the light and for the dark.

## 10 Changes in the library

In `std/ui/theme.mos` and `std/core/style.mos`, each with a test.

**`Dark` and `Light`** take the place of `BaseDark`:

```mosaic
/// Dark colors, and everything else as it is.
export theme Dark { look { dark = true } }
/// Light colors, and everything else as it is.
export theme Light { look { dark = false } }
```

**The family of the accent follows `color.accent`.** Today `accent_soft`, `text_accent`, `focus` and `data_1` are made from `look.accent_hue`, so `provide color.accent` would change the buttons and nothing else. Now only `accent` is made from `look.accent_hue`, and the others from `accent`:

```mosaic
    text_accent: Color =
      like_accent(if dark { plain(0.77, 0.93) } else { plain(0.49, 0.25) }, if dark { 0.13 } else { 0.19 })
        .readable_on([color.surface, color.surface_raised, color.surface_sunken])

  /// How colorful the accent is, 0 to 1. A gray accent has gray links.
  func strength() -> float = look.vividness * (color.accent.chroma / 0.04).clamp(0.0, 1.0)
  /// A color of the same hue as the accent.
  func like_accent(lightness: float, chroma: float) -> Color = oklch(lightness, chroma * strength(), color.accent.hue)
```

`on_accent_soft` ends with `.readable_on([color.accent_soft])` in the same way, so all pairs of the family are proved by their form. Calculated for all 360 hues in light and dark: with a `vividness` of 0.3 or more, no channel of these colors changes by more than 5 of 255. At 0.1 it is up to 14. For 5,832 accents from all over the cube, `text_accent` has at least 5.3 on every surface, so `readable_on` changes nothing in the standard theme.

**`Painted`**: a part on one color. Three programs need it: cards in a color of their own (ports 26), the white on indigo of the site, and the chosen entry of a menu (entry 64).

```mosaic
/// A part that is painted in one color: `provide color.paint = …` around it, and `background: color.surface` on the view with this theme.
export theme Painted {
  color {
    paint: Color
    on_paint: Color = color.paint.readable()
    surface = color.paint
    surface_raised = color.paint
    surface_sunken = color.paint
    text = color.on_paint
    text_muted = color.on_paint.mix(color.paint, 20%).readable_on([color.paint])
    text_accent = color.on_paint
    text_danger = color.on_paint
    text_success = color.on_paint
    text_warning = color.on_paint
    line = color.on_paint.faded(25%)
    line_strong = color.on_paint
    // Away from the color of the text, so that it can still be read under the pointer.
    fill = color.on_paint.readable().faded(12%)
    hover = color.on_paint.readable().faded(12%)
    press = color.on_paint.readable().faded(20%)
    accent = color.on_paint
    accent_soft = color.on_paint.readable().mix(color.paint, 80%)
    on_accent_soft = color.on_paint.readable_on([color.accent_soft])
    chosen = color.on_paint
    on_chosen = color.on_paint.readable()
    focus = color.on_paint
  }
}
```

`paint` has no value, and can't be `color.accent` by itself: in the part, `accent` is made from `paint`, and that would be a circle. `provide color.paint = color.accent` is worked out around the part, so there it is none.

Tried with today's checker for `#2269dc`, `#ffd84d`, `#7c5cff`, `#757575`, black and white, in light and dark: no complaint, also not about colors that the library makes itself.

**The rest.**

- `Color.readable_on` is written in Mosaic, so it is the same everywhere: first the color itself, then for `i` from 1 to 100 this color `i / 100` darker, then as much lighter, and the first one that has enough contrast on all. If none has, black or white, whichever has more on the worst one. For 20,000 pairs of random colors it always found one.
- `look.dark` has no value any more. `BaseDark` goes.
- Types with ranges: `Hue` 0 to 360 for `hue` and `accent_hue`, `Share` 0 to 1 for `vividness`, and for `tint`, `roundness`, `depth` 0 to 3, for `density` 0.5 to 2. What the comments say now, the type says.
- `when high_contrast` in `Base`: `text_muted` is `text`, `line` is `line_strong`, `line_strong` is `text`, `fill` and `track` twice as strong.
- `if look.dark` becomes `if dark` in all of the library, so that people see one way.

## 11 The list of tokens, and the editor

A person moves a slider and the program changes, and at the end the theme in the file is changed.

**The list** is what `mosaic docs tokens --json` gives already, for each theme, with more for each token:

```json
{"name": "size.tile", "package": "site", "type": "px", "kind": "px", "low": null, "high": null,
 "docs": "From the edge of a tile to what is in it.",
 "values": [
   {"when": [], "text": "18px", "value": "18px", "file": "src/theme.mos", "start": 412, "end": 416},
   {"when": ["window.width >= 768px"], "text": "20px", "value": "20px", "file": "src/theme.mos", "start": 731, "end": 735}],
 "uses": [], "used_by": [], "front_of": []}
```

- `low` and `high` come from the type of the token, `where self >= 0.0 && self <= 360.0`. A token without a range gets a field for a number, one with a range gets a slider.
- `kind` chooses the field: `color`, `hue`, `px`, `float`, `bool`, `string`, `font`, `shadow`, `motion`, or the cases of an enum.
- `uses` and `used_by` are the tokens that it is made from, and those that are made from it. `front_of` are the colors that it has to be read on, with the contrast now.

**Trying.** A program that runs under `mosaic run` takes a sheet on top of all others, `{"tokens": [{"name": "look.hue", "when": [], "text": "140.0"}]}`. The text is Mosaic, and is checked and evaluated by the tools. The program answers with nothing. A contrast that is too low is shown beside the slider, with the nearest color that has enough, and the program shows the color all the same.

**Keeping.** `mosaic_tools` makes the edit: if the theme of the app says the token in this case, its value is replaced. Otherwise an entry is added to its group in the theme, or in the `when` with this condition, which is made at the end if it isn't there, in the right order of widths. The result is checked before it is written.

The language server and `mosaic mcp` have the same two functions, `tokens` and `say_token`. The panel itself is written in Mosaic and belongs to the stage that is on the board. `mosaic explore --vary theme.look.hue=…` uses the same sheet and the same edit.

People who use a finished program have `provide`, as in [part 6](#6-a-token-for-a-part).

## 12 Messages

Word for word. "fix" is certain, "maybe" is likely, as `mosaic check` prints them.

| Code | When | Text | Help |
| --- | --- | --- | --- |
| `theme.condition` (error, new) | `when hovered`, `self.width`, `pressed`, … in a theme | "a theme can't ask `hovered`, which is different for each view" | "a theme can ask `dark`, `high_contrast`, `reduced_motion`, `can_hover`, `window.width` and `window.height`". Maybe: "write the rule in the component or in a template: `when hovered { set … }`" |
| | `when window.width > window.height` | "in a theme, `window.width` can only be compared with a fixed length" | "such as `window.width >= 768px`" |
| `theme.window_value` (error, new) | `density = window.width / 1000px` | "`look.density` can't be made from `window.width`, because only lengths, fonts and shadows can grow with the window" | Maybe: "give it a value for each width: `when window.width >= 768px { look { density = … } }`" |
| | `size.a = window.width * (window.width / 1000px)` | "this is more than a browser can do by itself with the width of the window" | "it can add, subtract, multiply and divide by fixed numbers, and `min`, `max`, `clamp` and `rounded`" |
| `theme.new_token` (error, new) | a token that is first given a value in a `when` | "`color.night` is new here, so it needs a value for the time when `dark` doesn't hold" | Maybe: "give it the same value outside of the `when`" (adds the entry above it) |
| `theme.cycle` (error) | `when dark { look { dark = false } }` | "the token `look.dark` needs its own value in `Paper`" | label at `dark`: "it is asked for here" |
| `style.overridden` (warning) | a `when` below which a more general one gives the same token | "this never has an effect: `size.tile` is always set again" | "of two that hold, the later one wins, so the more special one goes last". Maybe: "put it below the other one" |
| `theme.contrast` (error) | a pair in a case | "`color.text` can't be read well on `color.surface` in `Site` when `dark` and `window.width >= 768px`: the contrast is 3.1, and it needs 4.5" | as today. "in the dark form of `Site`" stays where only `dark` is asked |
| | a pair with a provided color | "`color.on_accent` can't be read on every color that `color.accent` can have here, such as `#ffd84d`: the contrast is 1.38, and it needs 4.5" | label at the value in the theme: "it is made for one color". Fix: "choose it by the color behind it" (`color.accent.readable()`), or maybe `e.readable_on([color.accent])` if `e` isn't one color |
| | a provided surface | "nothing can be read on all of `color.surface`, `color.surface_raised` and `color.surface_sunken`, if one of them can have any color" | "to paint a part in one color, write `provide color.paint = …`, and give the view in it `theme: Painted, background: color.surface`" |
| `theme.missing_token` (error) | `theme: Painted` without a `provide` | "`Painted` needs `color.paint`, and nothing around this part says it" | label at the use: "it is used here". Maybe: "provide it: `provide color.paint = color.accent { … }`" |
| `theme.range` (error, new) | `provide look.warmth = x`, colors are made from it, and its type is `float` | "nobody can say whether the colors that are made from `look.warmth` can be read, because it can be any number" | Maybe: "give it a range: `type Warmth = float where self >= 0.0 && self <= 1.0`" |
| `provide.token` (error, new) | `provide color = …` | "`color` is a group of tokens, and one of them can be provided" | "such as `color.accent`" |
| | `provide look.dark = night` | "whether a part is dark is said by its theme" | Maybe: "`theme: if night { Dark } else { Light }`" on the only view in the block |
| `token.unknown` (error) | `provide color.acent = …` | as today | as today |
| `app.provide` (error) | `provide color.accent = …` in `app` | "the colors of an app are in its theme" | Maybe: "write it there: `color { accent = … }`" |
| `app.setting` (error) | `dark_theme = SiteDark` | "an app has one theme, for the light and the dark" | Fix, if `SiteDark` extends the theme of the app and says only `look.dark`: "leave it out". Otherwise maybe: "put what `SiteDark` says into `when dark { … }` of `Site`" (moves it). The same for `terminal_dark_theme` |
| `name.unknown` (error) | `theme: theme` | "there is no name `theme` here" | Maybe: "`none` leaves this part as it is around it" |
| | `BaseDark` | "`BaseDark` is called `Dark` now" | Fix: use `Dark` |
| `style.rule_property` (error) | `when hovered { set theme = Painted }` | "a rule can't set `theme`" | Maybe: "say it after `theme:`: `theme: if self.hovered { Painted } else { none }`". Today's text, "it can't depend on a condition", isn't true |
| `token.ambiguous` (error, new) | a token of two packages | "`color.toast` is a token of `toasts` and of `kitchen`" | "a theme that extends one of theirs means the token of that one" |
| `token.private` (error, new) | a token of a theme that isn't exported | "`color.toast_core` belongs to the package `toasts` alone" | the nearest shared one, if there is one: "`color.toast` is shared" |
| `name.unused` (warning) | `tost = …` | as today | also for tokens of packages that aren't extended |
| `theme.too_many` (error, new) | more than 4,096 piles | "the themes of this program can lie on each other in more than 4,096 ways" | "the longest is `A` in `B` in `C` …" with the places |

`theme.missing_token` gets another page in `mosaic explain`, since what it meant until now can't happen any more. Each new code gets one, with a wrong and a right program.

## 13 Targets

### The compiler

A new pass in `mosaic_ir`, `src/stacks.rs`, which all backends share:

1. *Which piles there are.* For each component, the set of piles that can be around it. It starts with the pile of the window, and with that of the terminal if this is the target, and goes along the calls, slots and routes. A `theme:` adds what every theme that its expression names makes of each pile, a `provide` adds its token. It is the smallest solution, as for `needs(C)` in additions 11. A function that returns a `View` and escapes can be in every pile. For a package without an `app`, `Base` and each exported theme are the window's.
2. *What each token is in each pile*: one expression, in which tokens are put in and constants are worked out. What is left are the six facts of part 3, values of `provide`s, and `if` around them.
3. *What starts again* at the view: color, font, ring.

Two piles with the same expressions for the tokens that a program uses are one. So a program with one theme has one pile, and the output that it has today.

**A bridge**, so that nobody waits for anybody: `stacks::plain(program)` gives the full tables of today, `Theme.values`, one for the light and one for the dark form of each pile. A backend that hasn't moved uses them. It then doesn't follow the width of the window, and refuses `provide` of a token.

### The interpreter

It defines the meaning, so it does exactly part 2. `Level` has a pile: a list of sheets with the values that were provided. A token is worked out when somebody asks, and kept for the pile, the facts that it asked, and the provided values. If a fact changes, only tokens that asked it are asked again, and only views whose token has another value are touched. `usual.tokens`, which `explore` uses, becomes the highest sheet.

### The web

For the first program, with names as in a development build, and shortened:

```html
<html lang="en" data-theme="First"><body class="C">
<div class="m C start">
  <div class="m C tile">…</div>
  <div class="m C" data-theme="Ink"><div class="m C tile">…</div></div>
</div>
```

```css
:root{color-scheme:light dark;--surface:light-dark(#fff,#11131f);--text:light-dark(#10112a,#f1f2fa);--tile:18px;--joint:2px;--say:26px/29.12px system-ui}
@media(width>=768px){:root{--tile:20px}}
@media(width>=1200px){:root{--tile:24px}}
[data-theme=First]{--surface:light-dark(#edeff4,#161826);--joint:4px}
@media(width>=768px){[data-theme=First]{--joint:6px;--say:max(26px,2.65vw)/calc(max(26px,2.65vw)*1.12) system-ui}}
[data-theme=Ink]{color-scheme:dark;--surface:#14152e;--text:#fff;color:var(--text);--ring:var(--focus)}
.tile{padding:var(--tile);background:var(--surface);gap:12px}
```

- **Only what is different.** The rule of a part has the used tokens that are different from those of a pile in which it can stand, and the ones that are made from them. A token that is the same everywhere is written where it is used, as today.
- **Dark** is `light-dark(a,b)` for colors, also inside of shadows and gradients, and `color-scheme` chooses. A custom property isn't worked out before it is used, so `Dark` in `Light` in `Dark` is right without a rule for each (tried in Chrome). `Dark` is `[data-theme=Dark]{color-scheme:dark;color:var(--text);--ring:var(--focus)}`. All browsers have [`light-dark()`](https://web.dev/articles/light-dark) since May 2024, and [`css-mapping.md`](css-mapping.md#where-a-browser-differs) counts on those of the last two years. What isn't a color and asks `dark` is a rule in `@media(prefers-color-scheme:dark)`, and one for `Dark`.
- **The rule `when dark { set background = … }`** of a view becomes `light-dark()` as well. That removes a limit that `CSS.md` names: today it doesn't work for a light part in a dark one without a script.
- **The other facts** are media queries: `(width>=768px)`, `(prefers-contrast:more)`, `(prefers-reduced-motion:reduce)`, `(hover:hover)`. `window.width * 2.65%` is `2.65vw`, `min`, `max`, `clamp` and `rounded` are `min()`, `max()`, `clamp()` and `round()`. The blocks come in the order of the theme, so the later one wins.
- **The name of a pile.** `data-theme` names the pile, not the theme: `First`, `Ink`, and `Ink-2` if `Ink` has other values in another place. If a component can only stand in one pile, the attribute is in the HTML. Otherwise `setTheme(el, theme)` finds it: each pile has a table with what a theme makes of it.
- **The window**: if the outermost view decides for the window, as `Start` does here, the attribute is on `<html>`, and so is `color-scheme`. `setDark` and `data-dark` go away. A choice that is kept in `storage` is read by the same small script before the first frame.
- **`provide`** isn't an element. Each outermost element of the block gets the tokens in its `style`: `style="--accent:#ffd84d;--on-accent:#0b0c0e;--text-accent:light-dark(#745e00,#d1b246);--ring:…"`. That is what is provided and what is made from it, if the program uses it. The runtime gets one function, `given(at, value, tokens)`, and the program one for each token that has to be worked out. `readable()` and `oklch` are in the program only then.
- **One trap.** The value of a `provide` belongs to the brightness *around* the block. If it asks `dark` itself, it is never written as `light-dark()`, because a `Dark` part inside would choose the other side. It is a rule in a media query, or the script writes it. What is made from it *inside* may be `light-dark()`.
- **`theme: if self.hovered { … }`** gives the rule of the pile a second selector, `.e:hover`, if nothing in the view reads a token in code and the pile around is known. Otherwise the script does it.
- **Code** that reads tokens, as in `draw`, has an object for the pile, and a function for each token that asks a fact. It listens only to the media queries that these ask.
- **A page made while building** has the right sizes and colors at every width without a script, because they are in the CSS. Only provided colors are in the HTML itself.

### Native: scene and runtime

- `mosaic_scene`: a `ThemeId` is a pile *at a place*. `define_theme(below, changes, dark, starts)` has only the tokens that differ from the one below, `change_theme` changes some of them, `drop_theme` frees it. `ThemeId` becomes a `u32`: 1,000 rows with their own colors are 1,000 of them with four tokens each. A look-up goes down the chain, at most as many steps as there are piles in each other.
- When a fact changes, the runtime asks the program for the tokens that depend on it, and the scene restyles the views that use one with another value. During a resize that is nothing at all between two widths, unless a length grows with every pixel.
- `mosaic_shell` gives `high_contrast`: "Increase contrast" on Apple's systems, high contrast on Windows and GNOME, the contrast setting of Android from 34 on.
- The terminal: `mosaic_rt` begins with the pile of the terminal. Nothing in `mosaic_tui` changes, except that `Notice::Appearance` changes the fact `dark`, not the theme.

### C

Tables stay static data. Values that aren't constant are made by a function of the program:

```c
typedef struct mos_facts { double width, height; bool dark, high_contrast, reduced_motion, can_hover; } mos_facts;

typedef struct mos_pile {
  const char *name;         // "Ink on First on Site on Base", for tools
  uint32_t below;           // the pile without its highest sheet, or MOS_NO_PILE
  uint8_t starts;           // 1 the color, 2 the font, 4 the ring of the focus begin again
  uint8_t asks;             // the facts that `fill` reads, one bit each in the order above
  uint16_t count;           // how many tokens differ from the pile below
  const uint16_t *tokens;   // which
  const mos_prop *values;   // their values, MOS_FILLED for those that `fill` makes
  void (*fill)(const mos_facts *facts, const void *given, mos_tokens *into);  // or 0
  const uint32_t *on;       // for each theme, and then each `provide` of tokens: the pile with it on top
} mos_pile;

void mos_token_color(mos_tokens *into, uint32_t token, mos_color value);   // and _length, _number, _bool, _font, _shadow, _motion, as for slots
void mos_node_theme(mos_node node, uint32_t theme);                        // as today: a theme, not a pile. | MOS_DARK or | MOS_LIGHT for `T.dark`
void mos_node_give(mos_node node, uint32_t provide, const void *given, size_t size);
```

The library finds the pile when the node is put into its parent, and again when it moves. `mos_app` has `piles`, `pile_count`, `window_pile` and `terminal_pile` in place of `themes`, `light_theme`, `dark_theme` and `terminal_theme`. `mos_surroundings` gets `high_contrast` and `can_hover`.

### The prover

- The facts are the same variables as in the views. So it knows that `size.tile` is 24px whenever `window.width >= 1200px` in the same case, and can prove that a page fits at each width. Lengths are linear in `window.width` between fixed points, which the solver has already.
- Today it tries the app's two themes. Now it tries the piles that the component can stand in.
- A provided token is any value of its type. Of `readable()` and `readable_on` it uses only the contrast that they promise, never the formula. So `v.contrast >= 4.5` is *proved* for a pair of part 7, *refuted* with a color that was run, and *unknown* for colors that a view mixes from a provided one.
- In an example it names what decides: "with `theme: Ink`, `dark`, and `color.paint` = `#757575`".

## 14 What is appended

| Kind | New |
| --- | --- |
| `mosaic_ir` | `Token.package`, `Token.usual: Option<Expr>` (the value of the theme that declares it). `Theme { extends, says: Vec<Said { token, when: Vec<Expr>, value, span }> }` in place of `values`, which `stacks::plain` gives. `Program.stacks: IndexVec<StackId, Stack { sheets: Vec<Sheet>, values, spans, starts, on }>`, `Sheet { Theme(ThemeId), Given(TokenId) }`. `ExprKind::Fact(Fact)` and `ExprKind::Given(TokenId)`, both only in themes. `provide` of a token as a view, beside that of a context. `App.dark_theme` and `App.terminal_dark_theme` go |
| `StyleCond` | `HighContrast`, and `CanHover` of additions 19 |
| `CellKind::Environment` | `high_contrast` |
| `DimensionKind` | `HighContrast`, for `explore` |
| `mosaic_abi`, `PropId` | Nothing. `Theme` stays what it is, and isn't part of styles |
| Scene | `define_theme` with `below` and `starts`, `drop_theme`, `ThemeId(u32)`, `Cond::HighContrast`, the attribute `theme` as a list of conditions with a theme each |
| C | As above, `MOS_INTERFACE` one higher |
| Tools | `--high-contrast` beside `--dark` for `render`, `tree` and `try`; `--dark` sets the fact |

## 15 Tests

Those that would find real mistakes, first:

1. **Random piles.** A generator makes themes with chains, `when`s with and without overlap, values made from tokens, parts in parts, `provide`s, themes that come back further inside. An evaluator of 100 lines that follows part 2 word by word says what each token is. The interpreter, the scene with C, and `getComputedStyle` in a browser have to say the same, at widths of 0, 767, 768, 1199.5, 1200 and 7680px, light and dark.
2. **Dark in light in dark**, with `Base` in one of them, with a menu open in each, and with a shadow and a number that ask `dark`.
3. **The trap**: `provide color.paint = if dark { a } else { b }` with a `Dark` part inside.
4. **A changing pile**: turn the theme of a part on and off, move a row with its key from a light part to a dark one, change the provided color while a menu is open and while a view leaves. States and scroll positions stay, and the views that aren't touched aren't counted as updated.
5. **What starts again**: `Compact` in a card with white text, `Dark` in the same card, `provide look.hue` around a text without a color.
6. **Every accent can be read**: 4,096 colors as `color.accent` and as `color.paint`, gray, black, white and see-through ones too, with all colors that the library mixes, light and dark. The same for `look.hue` with 1,024 values. It runs with the library, not with every program.
7. **The checker's proof against the truth**: take pairs that it calls proved, provide 100,000 random colors, and measure. And break `readable_on` on purpose: the test has to notice.
8. **No script**: the first program built for the web has no JavaScript at all, and the right boxes at three widths. A list of 1,000 projects with own colors is made in at most 1.5 times the time of one without.
9. **Nothing for nothing**: programs without the new things give the same bytes as before on the web, and the same C.
10. **The site**: with three themes in place of six and without `sizes.mos`, the same pictures of all pages at six widths, light and dark.
11. **Terminal**: `jless` and `glow` with their colors written once give the same screens as today, in a light and in a dark terminal. `theme: Base` on a part doesn't make a button higher than a line.
12. **Packages**: two packages with a `color.toast`, a program that sees both, one that replaces a token without extending, one whose own `size` group has a name that the package uses for a property.
13. **Messages**: each row of part 12, and each fix applied gives a program that is right.
14. **Editor**: for each token of `Base` and each case, `say_token` and then the list gives the value that was said, and `mosaic fmt` changes nothing.

## 16 In which order

The lines are a guess, without tests.

| Step | What | Where | Size |
| --- | --- | --- | --- |
| 1 | `when`, facts and `high_contrast` in themes, no `dark_theme`, checks for all cases. The pass `stacks` with the bridge | `mosaic_syntax`, `mosaic_check/src/themes`, `mosaic_ir`, `mosaic_fmt` | medium, 1,400 lines |
| 2 | The interpreter with piles, the evaluator and the generator of test 1 | `mosaic_interp` | medium, 700 |
| 3 | Library: `Dark`, `Light`, types with ranges, high contrast. Site, examples, ports and skills use one theme. The site loses `sizes.mos`, `SiteDark` and `FirstDark`, and `InkDark` after step 5 | `std`, `site`, `examples`, `skills` | medium, more lines go than come |
| 4a | Web: piles as rules, `light-dark()`, media queries, `<html>` | `mosaic_js` | medium, 900 |
| 4b | Scene, runtime, shell, C, terminal | `mosaic_scene`, `mosaic_rt`, `mosaic_c`, `mosaic_shell` | medium, 1,100 |
| 4c | Tokens of packages | `mosaic_check` | small, 250 |
| 5 | `provide` of a token: checker, proof by form, `readable_on`, the family of the accent, `Painted`, then each target | all | large, 1,800 |
| 6 | Prover: facts in tokens, piles, promises of `readable_on` | `mosaic_prove` | small, 300 |
| 7 | List and edits, then the panel in the stage | `mosaic_tools`, `mosaic_lsp` | medium, 700 |
| 8 | `self.hovered` after `theme:`, when that of additions 19 is there | `mosaic_check`, targets | small, 300 |

After 1 and 2, everything with a 4 can be built side by side. 3 can begin when 1 is there, thanks to the bridge, but the site needs 4a for its sizes.

**What it means for work that is going on.** Whoever builds themes of parts now can finish: views with a theme, levels, `use_theme` and what starts again are needed as they are. Three things should be done with this in mind: no full table for each part in the scene or in C, `ThemeId` wider than a byte, and `terminal_dark_theme` not built any further.

## 17 Not added

- **`when self.width` in a theme**, a theme that follows the width of its part. A component does it with a rule. No program asked.
- **Themes with parameters.** A token of one's own and `provide`.
- **A name for the value of a token around the part**, `surface = around.color.accent`. `provide color.paint = color.accent` is worked out around it, and says the same. 
- **`else` after `when`**, `use OtherTheme` in a `when`, and `when terminal`.
- **A way to fade** a whole part from one theme to another.
- **The accent that a person has chosen in the system.** Nobody asked. It would be one more fact.
- **More than two brightnesses.** `Dim` is a theme that extends `Dark`.
- **The size of text that a person has chosen** is number 7 of "What is still missing" in the additions. It fits here as a seventh fact, `text_scale`, which `font` and `control` in `Base` multiply with. It isn't designed in this document.

## 18 Decisions to look at

1. **`dark_theme` and `terminal_dark_theme` go** ([4](#4-light-and-dark)). An app has one theme, and `when dark` is in it. *Recommended.* It takes back a decision of additions 18 that the checker, the interpreter and the runtime have begun to follow. Of all programs, only the site has to change.
2. **A theme on a view lies on what is around it**, and isn't a whole theme any more ([2](#2-themes-lie-on-each-other)). `theme: Base` gives the standard look. *Recommended*, before anything is released: it changes what `theme:` means.
3. **`none` is the name for "as around this"** ([5](#5-a-theme-for-a-part)). *Recommended* over a new word such as `.around`: it works already, and only the message and the guide have to say it.
4. **Colors that people choose are proved by the form of the theme**, with `readable()` and `readable_on`, and never corrected silently ([7](#7-every-pair-can-be-read)). *Recommended.* It costs an author one edit, which `mosaic fix` makes.
5. **Links, soft backgrounds and the ring follow `color.accent`**, not `look.accent_hue` ([10](#10-changes-in-the-library)). *Recommended.* The standard colors move by at most 5 of 255, except for nearly gray accents. A theme that has replaced `accent` alone gets links in that color, which is probably what was meant. Look at the pictures of the library once.
6. **`Painted` with `color.paint`** is a new theme of the library with a pair of its own ([10](#10-changes-in-the-library)). *Recommended*: three programs need it, and it is 20 lines that everybody would get wrong. The name is the part to look at.
7. **High contrast doesn't demand 7 from the themes of programs** ([4](#4-light-and-dark)). *Recommended*: otherwise every theme with a color of its own is an error. `mosaic check --strict` could ask for it later.
8. **In a terminal the terminal's theme wins over themes of parts** ([8](#8-the-terminal)). *Recommended*, because their sizes are meant for windows.
