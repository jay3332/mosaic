# Themes

One design for everything that a theme can't do yet: follow the window, follow light and dark, change a part of the window, take a color that somebody has chosen, belong to a package, and be changed in an editor.
It answers [additions 17](additions.md#17-what-five-translated-programs-asked-for) (number 2 under "to be designed"), additions 19 (number 12), and the entries 58, 62, 63 and 64 of the [report about the web site](../work/local/site.md). **Everything here is designed, and nothing is built.** Themes that lie on each other are planned for 0.2.0. In 0.1.0 a `theme:` on a view is a whole theme, and one that would lose something of the theme around it is the error `theme.lost_tokens`: see [what 0.1.0 does](#what-010-does). Until the rest is built, [chapter 10 of the specification](../../spec/src/chapters/10-style.typ) says what holds. Whoever builds a step changes the specification and the skills in the same commit.

| | Part | [Steps](#16-in-which-order) | Size |
| --- | --- | --- | --- |
| [1](#1-five-programs) | Five programs, as they should look | | |
| [2](#2-themes-lie-on-each-other) | Themes lie on each other: the one rule under everything | 1, 2, 3 | medium |
| [3](#3-when-in-a-theme) | `when` in a theme: light and dark, the width of the window, contrast | 4 | medium |
| [4](#4-light-and-dark) | One theme for light and dark. `dark_theme` goes | 3 | small |
| [5](#5-a-theme-for-a-part) | A theme for a part: what it changes, what starts again, layers, animation, the window itself | 3 | medium |
| [6](#6-a-token-for-a-part) | A token for a part: `provide color.accent = project.color { … }` | 5 | large |
| [7](#7-every-pair-can-be-read) | The proof that every pair of colors can be read | 3, 4, 5 | medium |
| [8](#8-the-terminal) | The terminal | 3 | small |
| [9](#9-themes-of-packages) | Themes of packages | 6 | small |
| [10](#10-changes-in-the-library) | Changes in the library: `Dark`, `Light`, `Painted`, `readable_on`, the family of the accent | 0, 3 | medium |
| [11](#11-the-list-of-tokens-and-the-editor) | The list of tokens, and the editor | 8 | medium |

*Small, medium, large* mean what they mean in [`additions.md`](additions.md). Then follow [all messages](#12-messages), [the targets](#13-targets), [what is appended](#14-what-is-appended), [tests](#15-tests), [the steps](#16-in-which-order), [what is not added](#17-not-added) and [decisions to look at](#18-decisions-to-look-at).

**What was tried.** The parts of these programs that exist today went through `mosaic check`. The CSS and the small script of this document ran in Chrome 159; Firefox and Safari weren't there. The numbers about colors were calculated with the formulas of `oklch`, for the ranges that are named beside them.

## 1 Five programs

### A page that grows with the window

The web site of Mosaic has six themes for three looks, a `struct` with its sizes, a context for it, and 25 components that `consume sizes`. In place of all that:

```mosaic
theme Site {
  look { hue = 275.0, roundness = 0.0, is_bold: bool = false }
  color {
    surface = if look.is_bold { #edeff4 } else { #ffffff }
    text = #10112a
    accent = #585ade
  }
  size { tile: px = 18px, joint: px = 2px }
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
  color { surface = #14152e, surface_raised = #1a1b36, surface_sunken = #101126, text = #ffffff }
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
import std.ui.{Button}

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
import std.ui.{Button}

enum Brightness { case device, case light, case dark }

component App {
  consume looks

  Column(theme: match looks.saved.brightness { case device => none, case light => Light, case dark => Dark }, height: .fill) {
    Hero()
    Examples()
  }
}

component Hero {
  consume router

  Column(theme: Dark, background: color.surface, radius: radius.lg, pad: space.xl, gap: space.md) {
    Text("Made for the evening", font: font.title)
    Text("Every page follows the light in the room.", color: color.text_muted)
    Button("Start", on click => router.push("/start"))
  }
}
```

`none` is "as it is around". `Dark` changes only that it is dark: the hue, the corners, the fonts and the sizes stay those of the program. The service `looks` is in [part 6](#6-a-token-for-a-part).

### One program for a window and for a terminal

```mosaic
import std.ui.{Page}

theme Reader {
  look { hue = 250.0, tint = 0.6 }
  color {
    text_key: Color = oklch(0.47, 0.14, 250.0)
    text_number: Color = oklch(0.47, 0.14, 330.0)
  }
  size { edge: px = 8px }
  when dark {
    color { text_key = oklch(0.80, 0.12, 250.0), text_number = oklch(0.80, 0.12, 330.0) }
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
  color { toast = #fff8e1, on_toast = #3d2f00 }
  radius { toast = 0px }
  when dark {
    color { toast = #3d2f00, on_toast = #fff8e1 }
  }
}
```

`color.toast` belongs to the package `toasts`. `Paper` doesn't extend a theme of the package. It just says another value.

## 2 Themes lie on each other

This is the one rule. All others follow from it.

**At each place in the window, themes lie on each other like sheets of paper. A sheet says some tokens, and leaves the others to the sheets below it.** All sheets at a place are its *pile*.

1. A window begins with the theme of the `app`, below it the one that this extends, and so on down to `Plain`, which has the nine tokens that every program needs.
2. `theme: T` on a view puts `T` on top. The themes that `T` extends come with it, down to the first one that is there already. If `T` itself is there already, it moves to the top.
3. `provide color.accent = e { … }` puts a sheet with one token on top.
4. The value of a token comes from the highest sheet in which an entry for the token holds. In this sheet it is the last one that holds. ("Holds" is about [`when`](#3-when-in-a-theme). An entry outside of a `when` always holds.) If there is none, it is the value in the theme that declares the token.
5. A value that is made from other tokens looks for them in the whole pile, from the top. So whatever is made from a changed token changes too.

For the first program, on a narrow window of a device with light colors:

| Place | Sheets, the highest first | `size.joint` | `color.surface` |
| --- | --- | --- | --- |
| a page | `Site`, `Base` | 2px | `#ffffff` |
| `theme: First` | `First`, `Site`, `Base` | 4px | `#edeff4`, since `look.is_bold` is true |
| in it `theme: Ink` | `Ink`, `First`, `Site`, `Base` | 4px | `#14152e` |
| in this `theme: Site` | `Site`, `Ink`, `First`, `Base` | 2px | `#11131f`: `Site` says it, and it is dark in `Ink` |
| in this `theme: Base` | `Base`, `Site`, `Ink`, `First` | 2px | that of `Base` in the dark |

"What the theme says holds, and the rest stays as it is" is true for every theme, also for one that is already around. `Base` says every token of the library, so `theme: Base` gives a part the standard look. Only `look.dark` it doesn't say ([part 4](#4-light-and-dark)).

- Nothing changes for a program that has one theme and no `theme:` on a view.
- What a `theme:` on a view means does change: today it is the whole theme, and forgets what is around it (entry 63).
- **Functions** of a theme are found like tokens, among the sheets that extend the theme in which the function was first declared. So a theme of another package can't replace a function by accident, because it has the same name.
- **Templates**: of all sheets with a `use … for Button`, the highest one counts. `Base` says for every component of the library which template it has, also if it is none, so `theme: Base` takes the program's templates away.
- **On a component**, `Hero(theme: Compact)` puts the sheet around the whole component, as today. If the outermost view in `Hero` has a theme of its own, that one lies on it.
- **A token is declared once**, with its type, in one theme of a package. All others only give it a value. (Today two themes that don't know each other can both write `tile: px = …`.)
- A theme is in the pile once, and so is a token that is provided. So there are finitely many piles, also in a component that contains itself, and the compiler knows all of them ([part 13](#13-targets)).
- **A token without a value** has to be said by somebody. That is new, and works like a context without a default ([additions 11](additions.md#11-contexts-without-a-default)). The type has to be written:

  ```mosaic
  theme Card { color { paper: Color, surface = color.paper } }
  ```

  A part that needs `color.paper` where nobody says it is the error `theme.missing_token`. The compiler knows all piles, so nothing can be missing while a program runs. For every other token rule 4 finds a value, as additions 17 (27) decided.

### What 0.1.0 does

There is no pile yet: `theme: T` puts all of `T` in force, and nothing of the theme around it. So that no program relies on that, the checker refuses a `theme:` where a pile would give another value for a token, another function or another template (`theme.lost_tokens`). What to write instead is a theme that extends the one around it, `theme Roomy: Loud`, or one theme that says all of it. Where nothing is lost, everything comes from the same theme with both rules, so such a program means the same in 0.2.0, with these exceptions:

- **Light and dark.** In 0.1.0 `Column(theme: Roomy)` is light in a dark window if `Roomy` doesn't say `look.dark`. In a pile it is dark, like the window. Who wants it light writes `Roomy.light`, which is light with both rules.
- **`BaseDark` for a part.** In 0.1.0 it is the whole look of the library in the dark. By rule 2 it would be only a sheet that says `dark`, and leave the accent of the program. So that programs keep their meaning, `BaseDark` has to bring `Base` to the top in 0.2.0, as `Base.dark` does.
- **A token of the program in a theme of the library.** `Base` can't say `color.tile`, so in it 0.1.0 has the value of the theme that declares the token. A pile has that of the theme around, which can be another one. That isn't reported.
- **Where the checker can't know what is around**: a theme from a property or a state, a view that a list holds, what only a test renders, and a component inside of itself. In a terminal, what `TerminalTheme` says and a theme for a window doesn't.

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

`when` means the same as in a template: while the condition holds, the settings in the block count. A `when` in a `when` holds if both do. A `func` or a `use … for` can't stand in one: a function can ask `if dark`.

**What a theme can ask.** These six *facts* are names in every value and condition of a theme, and in its `func`s:

| Name | Type | Is |
| --- | --- | --- |
| `dark` | `bool` | `look.dark` at this place, as in a view |
| `high_contrast` | `bool` | whether the person has asked the system for more contrast. New, and also a name in views, beside `dark` and `reduced_motion` |
| `reduced_motion` | `bool` | as in a view |
| `can_hover` | `bool` | as additions 19 decided it |
| `window.width`, `window.height` | `px` | the size of the window, never of the part |

Beside them: tokens, constants, pure functions, `&&`, `||`, `!`. Nothing that is different for each view (`hovered`, `self.width`), no state, no context, no service.

**The type of a condition** is `bool`. `window.width` and `window.height` can be compared with a length that is known while building: a constant, or a token such as `size.wide` that is neither made from the window nor provided.

**Order.** In one theme the last entry that holds wins. So a plain entry stands above the `when`s, small windows come before large ones, and `style.overridden` warns if a block can never have an effect. Between two themes the higher one wins, whatever its conditions are:

```mosaic
theme Site { size { joint: px = 2px }; when window.width >= 768px { size { joint = 8px } } }
theme First: Site { size { joint = 4px } }
```

In `First` the joint is always 4px, because `First` says it. That is the same rule as for a color that a theme replaces: `accent = #0a5f7a` holds in the light and in the dark.

**New tokens** are declared outside of a `when`, so that the type and the usual value are in one place. In a `when`, an entry has no type.

**Sizes that grow with every pixel.** A length can be made from `window.width` and `window.height` with `+`, `-`, `*` and `/` by fixed numbers, `min`, `max`, `clamp` and `rounded`, and a `Font` or a `Shadow` from such lengths:

```mosaic
import std.num.{clamp}
import std.ui.{Base}

theme Site: Base {
  font { display = Font(look.font, size: clamp(window.width * 5%, 40px, 96px), line: clamp(window.width * 5.4%, 44px, 104px)) }
}
```

Other values change only at fixed widths, with `if` or `when`. So a browser can do all of it without a script, and the colors stay a few that can be checked.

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

So every theme follows light and dark, and a part does what is around it. Nobody writes `if dark { MeadowDark } else { Meadow }`, and nobody needs a `MeadowDark`: [`Dark` and `Light`](#10-changes-in-the-library) are themes of the library that say only this one token. `T.dark` and `T.light` stay: `Night.light` is `Night` with `Light` on it.

**`dark_theme` goes, and `terminal_dark_theme` too.** An app has one theme. If two themes that somebody else has made are to take turns, the outermost view says it, and the window follows ([part 5](#5-a-theme-for-a-part)):

```mosaic
Column(theme: if dark { Midnight } else { Linen }, height: .fill) { … }
```

**The theme of the program isn't its light form.** Today a program that offers "Light" and "Dark" writes `case light => Harbor`, with `Harbor` as the theme of the app. With this design `Harbor` is around already and doesn't say that it is light, so on a dark device "Light" would do nothing. The warning `theme.needless` finds it, and `Light` is the fix. These programs have to change in the same commit as the meaning: `uptime` (`frame.mos`, `page_screen.mos`), `drawing_board`, `sonner`, the site, and the tutorial `01-timer`.

**Dark in both, but not the same.** The dark tiles of the site are a little lighter on a dark page. In `Ink`, `dark` is always true, so `Ink` can't ask. The page can, because the value of a `provide` belongs to what is around it ([part 6](#6-a-token-for-a-part)):

```mosaic
theme Site { color { ink: Color = #14152e } }
theme Ink: Site { look { dark = true }; color { surface = color.ink, text = #ffffff } }

component Sample {
  property children: View
  provide color.ink = if dark { #1f2145 } else { #14152e } {
    Column(theme: Ink, background: color.surface) { children }
  }
}
```

**High contrast.** `Base` has a `when high_contrast` with stronger texts and lines. A program gets it for every token that it doesn't replace. Every pair is still checked in this form, for 4.5 and 3 as everywhere. In `Base` and `Painted` alone a test wants 7 for texts, as far as the color behind allows it.

Until `when` is there, themes ask for it with a token, `look.high_contrast`, in the same way as for `look.dark`. That is built: see [high-contrast](../work/local/high-contrast.md). `Base` has colors for it. A `when high_contrast` can later be written on top of it.

## 5 A theme for a part

```mosaic
import std.ui.{Base}

theme Compact: Base { look { density = 0.8 } }

component Files {
  Row {
    Sidebar(theme: Compact, width: 240px)
    Preview(fill: true)
  }
}
```

`Compact` says one token. In the sidebar everything has less room, in the light and in the dark, and in every program that uses it.

**`none` is "as it is around".** `theme:` is a `Theme?` with the default `none`. `theme: if is_small { Compact } else { none }`. There is no other name for it, and `theme: theme` is answered with a fix.

**Which theme counts where**

- The expression after `theme:` uses the theme around the view. All other arguments of the view, and all views in it, use the new one.
- A `computed`, a `let` outside of the view and a handler belong to the place of their component. A function belongs to the place of the code that calls it:

  ```mosaic
  import std.ui.{Base}

  func tone(is_late: bool) -> Color = if is_late { color.danger } else { color.text }

  component Badge {
    property is_late: bool
    computed outside = tone(is_late)

    Row(theme: Dark, background: color.surface, gap: space.sm) {
      Text("Here", color: tone(is_late))    // the color in the dark part
      Text("There", color: outside)         // the color around `Badge`: `provide.outer` warns
    }
  }
  ```

  It is hardly ever meant so. The warning comes if a `computed` asks a token that a `theme:` or a `provide` of the same component changes, and is used in a view inside. Who means it writes `let outer = color.line` in front of the view, as for contexts. The arguments of the view with the `theme:` get no warning: a border in the color from around is often meant.

**What starts again.** Texts without a color of their own have the inherited one. If a theme changes `color.text`, the inherited `color` starts again at this view with the new `color.text`. The same goes for `font` with `font.body`. If a `provide` changes it, it starts again at the outermost views of the block. "Changes" is decided while compiling: the sheet says the token, or one from which it is made. So `Compact` in a card with white text leaves the text white, and `Dark` always begins with its own text color. (Today it always starts again.)

**The ring of the focus** lies outside of a view, on what is around it. So a view with `theme:` keeps the ring that it has from around, and `color.focus` of the new theme is for the views *in* it. The white text of a dark card is right on the card, and its white ring would be lost on a white page. In a `provide`, the outermost views have the new ring already.

**The background** isn't painted by a theme: `background: color.surface` does it. A `theme: Dark` that forgets it has light texts on a light page. The compiler doesn't know what a part stands on, and `mosaic check` says it when it paints ([additions 19](additions.md), 49).

**The window itself.** What is behind all views, the scroll bars, whatever else the system draws, and the background of a terminal have the pile of the *deciding view*. It is found from the outermost component inward, through components, `provide`s, `if`, `match` and routes, as long as exactly one view is shown there (`Layer`s don't count). Its `theme` and all tokens that are provided on the way count for the window. If another route shows another view, that one decides from then on. If several are shown, the window has the theme of the app. That is how a program lets people choose between light and dark.

**Layers.** A `Layer` belongs to the place where it is written, also if it is shown somewhere else. So a menu, a tooltip or a dialog has the pile of its part, with the tokens that are provided there. Its texts begin with `color.text` and `font.body` of this pile. (Additions 19 says "with the looks of texts of the window". That becomes "of its own theme".) There is one exception: **a layer doesn't lie on the paint**, so [`Painted`](#10-changes-in-the-library), and every theme that extends it, isn't in the pile of a layer. The menu of a yellow note is a menu like all others:

```mosaic
import std.ui.{Button, MenuButton, MenuItem}

component Note {
  property text: string
  property paper: Color
  event done()
  event archive()

  provide color.paint = paper {
    Column(theme: Painted, background: color.surface, radius: radius.md, pad: space.md, gap: space.sm) {
      Text(text)
      Text("Today", color: color.text_muted, font: font.small)
      Row(gap: space.sm) {
        Button("Done", on click => done())
        MenuButton(label: "More") { MenuItem("Archive", on click => archive()) }
      }
    }
  }
}
```

What a service shows in one place, such as toasts, has the theme of that place.

**Animation.** A new theme is a change of values like any other. Views with `animate` go to their new colors and sizes, all others have them at once. What inherits its color goes along with the view that it has it from. Nothing in the part is made again, so states, texts and scroll positions stay. A size that follows the window and has `animate` runs after the window: leave `animate` away there. A whole part doesn't fade from one theme to the other: no program asked for it.

**Views that move.** What leaves with `exit` keeps the theme that it had. What is carried to another place (additions 12) keeps it until it is put down. A row that moves to another part has the theme of that part from then on.

**A choice of looks.** A theme is a value: it can be in a list, a property or a state. Each sample here shows its look, and not what the chosen one says about it:

```mosaic
import std.style.{Theme}
import std.ui.{Base}

struct Choice { name: string, theme: Theme }
theme Sepia: Base { look { hue = 75.0, tint = 2.5 } }
const choices: List<Choice> = [Choice("Sepia", Sepia), Choice("Night", Night)]

component Reader {
  state chosen = 0
  computed is_night = dark

  Column(theme: choices[chosen].theme, height: .fill, background: color.surface) {
    Row(role: .radio_group, label: "Look", gap: space.sm, theme: if is_night { Base.dark } else { Base.light }) {
      for (i, choice) in choices.enumerated() {
        Box(
          theme: choice.theme,
          background: color.surface,
          role: .radio,
          checked: i == chosen,
          label: choice.name,
          on click => chosen = i,
        ) { "Aa" }
      }
    }
    Pages()
  }
}
```

`Base` starts all tokens again. It doesn't say whether it is dark, so the program does: `is_night` is a `computed`, so it has the brightness around the component, which is that of the device.

**Which themes can be at a place?** The compiler has to know them. It follows names, `if`, `match` and `none`, and through every `let`, `computed`, constant and function that is made of these. For anything else, such as `choice.theme`, a property or a state, it takes all themes that stand as a value somewhere in the program. That is always enough, and at most a few rules more than needed.

**A theme under the pointer** (entry 64). Additions 19 has `self.hovered` and its like for conditions. They work after `theme:` too:

```mosaic
import std.ui.{Base}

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

Today the hint keeps its gray on the accent, with a contrast of 1.26. On the web this is `.e:hover{…}` and no script. There is no `set theme` in a rule: `if` says it already, and the message has the fix.

**Why this way.** In SwiftUI a sheet doesn't always get the brightness of the view that opens it, and `preferredColorScheme(nil)` doesn't go back to the system for one that is open; programs read the value outside and pass it in. So here what a layer gets is a rule, and "as around" has a name.

## 6 A token for a part

`provide` gives a context to what is in its block. Now it gives a token too. No new word, and nothing new in the grammar. This program lets a person choose the look of everything:

```mosaic
import std.json
import std.ui.{Density, Hue, Slider}

struct Looks {
  hue: Hue = 230.0
  density: Density = 1.0
  brightness: Brightness = .device
}

service looks {
  consume storage
  state saved: Looks = json.decode<Looks>(storage.get("looks") ?? "{}").or(Looks())

  func save(next: Looks) {
    saved = next
    storage.set("looks", json.encode(next))
  }
}

component App {
  consume looks

  provide look.hue = looks.saved.hue {
    provide look.density = looks.saved.density {
      Column(height: .fill, background: color.surface) { Pages() }
    }
  }
}

component LookSettings {
  consume looks

  Slider(
    label: "Color",
    value: looks.saved.hue,
    low: 0.0,
    high: 360.0,
    on change(v) => looks.save(looks.saved.with(hue: v.clamp(0.0, 360.0))),
  )
}
```

- **What can be provided**: every token, with a value of its type. Numbers of the library have [types with a range](#10-changes-in-the-library), such as `Hue`, so a number that a person has typed is clamped once, where it comes in.
- **The value** is worked out with the pile around the `provide`, and followed: if `project.color` changes, all views in the block change, and none is made again. `provide color.accent = project.color ?? color.accent` keeps what is around for a project without a color.
- **What is made from it** follows (rule 5 of part 2). For the accent that is a whole family: see [part 10](#10-changes-in-the-library).
- **Who sees it**: everything in the block, at any depth, in the arguments of the views in the block as well. A token belongs to the place of the view that uses it. (A context belongs to the component, so a component doesn't see a context that it provides itself.) A `computed` of the component still has the token around it, and `provide.outer` warns.
- **Several**: blocks in each other. The inner one of two for the same token wins. A theme on a view in the block lies higher, so if it says the token, the theme wins.
- **A color that is see-through**: if texts can stand on the token, or on one that is made from it, it is first painted over the `color.surface` around. So the text on it is chosen for what one sees.
- **Not provided**: `look.dark`, since `theme: Dark` says it; a whole group; and a token that decides a width in a `when`, since a browser needs to know it before.
- **In an `app`** a token can't be provided. The theme is the place for it, and the outermost component can do it with what a person has chosen.
- If the block shows nothing, nothing happens. If its views change places or come later, they get it when they come.

**Why this way.** `.tint(color)` in SwiftUI colors controls, but the text on them doesn't follow. Dynamic color in Material makes a whole palette from one color, and the color itself is lost: the project isn't `#ffd84d` any more. Here the exact color stays, and what is around it follows. Themes with parameters, `theme Card(base: Color)`, were asked for too (ports 26): a token of one's own and `provide` do the same, and the theme stays a value without a call.

## 7 Every pair can be read

The promise stays: what a program can show has a contrast of 4.5 for `on_x` on `x` and for all `text` colors and those of `code` on all surfaces, and of 3 for `line_strong` on surfaces. New is 3 for `focus` on surfaces. It is shown while compiling, for more cases than before.

**Which pairs, in which piles**

- In the pile of the window: every pair, whether it is used or not, as today. For a package without an `app`, `Base` and each exported theme count as the window's.
- In the pile of a part or of a `provide`: a pair counts if some view that can stand in this pile uses the color in front, and some view the one behind. A `Text` without a color uses `color.text`, and whatever can have the focus uses `color.focus`. A function counts for the view that calls it.

So a program with a token `text_done` of its own can put a part in `Painted`, as long as nothing in this part is written in `text_done`. If something is, the error is right: a green text on a note in any color can't be read. The fix is in the token:

```mosaic
import std.style.{oklch}

theme Board {
  color {
    text_done: Color = (if dark { oklch(0.80, 0.15, 154.0) } else { oklch(0.48, 0.12, 154.0) }).readable_on([color.surface])
  }
}
```

**Known colors.** For each pair in each pile the compiler goes through all combinations of what the two colors really ask: `dark`, `high_contrast`, and one width for each range between the numbers that they are compared with. Most pairs ask only `dark`. The message names the case:

```
error[theme.contrast]: `color.text_muted` can't be read well on `color.surface` in `Site` when `dark` and `window.width >= 768px`: the contrast is 3.1, and it needs 4.5
```

A `provide` with a value of constants and tokens, such as `provide color.paint = color.danger` or the `color.ink` of part 4, is known as well, and is checked like a theme.

**Colors that are only known when the program runs.** For these the *form* of the value has to be a proof. `Color` gets a function beside `readable()`:

```mosaic
/// This color if it can be read on all of `behind`. Otherwise the nearest one with the same hue that can, darker or lighter.
func readable_on(behind: List<Color>, least: float = 4.5) -> Color
```

A pair is proved for every color that can be provided, if the value in front is

- `x.readable()`, where `x` is what is behind, or
- `e.readable_on([…])`, whatever `e` is, with the color behind in the list, and with `least` at least as high as it has to be.

`readable_on` can only keep its promise if some color can be read on everything in the list. That is certain in two cases:

1. **All colors in the list are the same one**, once tokens are put in, as in [`Painted`](#10-changes-in-the-library). On every opaque color either black or white has at least 4.58.
2. **No color in the list depends on a provided `Color`.** Then they are known for each case, or for each number that is tried (see below), and one look at black and at white tells whether there is an answer. So `provide look.hue` around everything and `provide color.accent` in a card work together: the links ask three surfaces, which depend on the hue and not on the accent.

Everything else is an error. One color in the list could be light and the other dark: on `#717171` and a gray that is only a little lighter, neither black nor white reaches 4.5. What is behind has to be opaque, so a `faded` provided color is no proof.

```mosaic
import std.ui.{Base}

theme Shop: Base { color { accent = #0a5f7a, on_accent = #ffffff } }                    // fine, and wrong with `provide color.accent`
theme Shop { color { accent = #0a5f7a, on_accent = color.accent.readable() } }    // fine for every color
```

The first one gets the error at the `provide`, with the second one as the fix. A program without the `provide` keeps `#ffffff`: whoever doesn't use it pays nothing.

**Numbers** such as `look.hue` have a range from their type, `type Hue = float where self >= 0.0 && self <= 360.0`. The pairs that aren't proved by their form are calculated for 1,024 values between the ends, for the ends, and for every number that the theme compares it with. They have to have 2% more than they need, 4.6 and 3.06, so that what lies between two values has enough too. This is a calculation with a margin, and not a proof for every number. The standard theme has room: for every hue, with a `tint` of 0 to 3, its texts have at least 5.3, `line_strong` 3.12, and `focus` 3.6. For two numbers at once it is a fixed set of 4,096 points. `bool`s and enums are tried completely, a `struct` in its parts. A number without a range, from which colors are made, is the error `theme.range`.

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
- `dark` is whether the background of the terminal is dark, also if that changes.
- `window.width` is 8px for each column: `when window.width >= 768px` holds from 96 columns on.
- `high_contrast` and `can_hover` are false. `reduced_motion` is as today.
- The background of the terminal is kept if `color.surface` is as dark or as light as it is, as today. The window follows its deciding view, so a program can offer "Light" and "Dark" there too.
- A program that is only for terminals gives its theme as `theme`, as `kilo` does, and as `terminal_theme` if it replaces what `TerminalTheme` says. The same theme twice is there once.

**Why this way.** Below the program's theme, `TerminalTheme` would lose against each `space.lg = 20px` that was meant for a window. And `when terminal` in the program's theme would be a second place for the same thing.

## 9 Themes of packages

Additions 19 (58) decided that groups of tokens belong to packages. This is the rest.

- **A token is package, group and name.** Two packages can both have a `color.toast`, and neither notices the other.
- **A file sees** the tokens of `Plain`, those that the themes of its package declare or extend, those that the themes of its dependencies declare, and those of `Base` if it imports anything from `std.ui`. The names of groups are names only there.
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
import std.style.{oklch}
import std.ui.{Base}

    text_accent: Color =
      like_accent(if dark { plain(0.77, 0.93) } else { plain(0.49, 0.25) }, if dark { 0.13 } else { 0.19 })
        .readable_on([color.surface, color.surface_raised, color.surface_sunken])
    /// The ring around what has the keyboard focus.
    focus: Color = like_accent(if dark { 0.72 } else { 0.58 }, if dark { 0.15 } else { 0.19 })
      .readable_on([color.surface, color.surface_raised, color.surface_sunken], least: 3.0)

  /// How colorful the accent is, 0 to 1. A gray accent has gray links.
  func strength() -> float = look.vividness * (color.accent.chroma / 0.04).clamp(0.0, 1.0)
  /// A color of the same hue as the accent.
  func like_accent(lightness: float, chroma: float) -> Color = oklch(lightness, chroma * strength(), color.accent.hue)
```

`on_accent_soft` ends with `.readable_on([color.accent_soft])` in the same way, so all pairs of the family are proved by their form. Calculated for all 360 hues in light and dark: no channel of these colors changes by more than 5 of 255, and with a `vividness` below 0.3 by up to 14. For 5,832 accents from all over the cube, `text_accent` has at least 5.3 and `focus` at least 3.5 on every surface, so `readable_on` changes nothing in the standard theme.

**A button keeps the color of its words** under the pointer. `accent_strong` is always darker today. On a middle color with black words, the words would turn white when the pointer comes. So it goes away from its text, and `danger_strong` too:

```mosaic
    accent_strong: Color = away(color.accent, from: color.on_accent)
    on_accent_strong: Color = color.on_accent.readable_on([color.accent_strong])

  /// A little further away from the text that stands on it.
  func away(back: Color, from: Color) -> Color = if from.lightness > back.lightness { back.darker(0.05) } else { back.lighter(0.05) }
```

For 6,000 random accents the text keeps its color, and has at least 5.5 on `accent_strong`. With the blue accent of `Base` nothing changes. A gray one, which is nearly white in the dark, gets a little lighter in place of darker.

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
  when high_contrast { color { text_muted = color.on_paint, line = color.on_paint } }
}
```

A part whose color is always the same needs no `provide`: `theme Promise: Painted { color { paint = #5b3fd6 } }`.

`paint` has no value, and can't be `color.accent` by itself: in the part, `accent` is made from `paint`, and that would be a circle. `provide color.paint = color.accent` is worked out around the part, so there it is none.

Tried with today's checker for `#2269dc`, `#ffd84d`, `#7c5cff`, `#757575`, black and white, in light and dark: no complaint, also not about colors that the library makes itself.

**The rest.**

- `Color.readable_on` is written in Mosaic, so it is the same everywhere: first the color itself, then for each `i` from 1 to 100 this color `i / 100` darker, and `i / 100` lighter. The first one that has enough contrast on all is taken. (Both in turn, so that a white that is a little too weak becomes white, and not black.) If none has, black or white, whichever has more on the worst one. With an empty list it is the color itself.
- `look.dark` has no value any more. `BaseDark` goes.
- Types with ranges, exported beside `Base` and imported like it from `std.ui`:

  | Type | From, to | For |
  | --- | --- | --- |
  | `Hue` | 0 to 360 | `hue`, `accent_hue` |
  | `Share` | 0 to 1 | `vividness` |
  | `Strength` | 0 to 3 | `tint`, `roundness`, `depth` |
  | `Density` | 0.5 to 2 | `density` |

  A program that has a type of this name keeps its own, as with every name of the library.
- `when high_contrast` in `Base`: `text_muted` is `text`, `line` is `line_strong`, `line_strong` is `text`, `fill` and `track` twice as strong.
- `if look.dark` becomes `if dark` in all of the library, so that people see one way.

## 11 The list of tokens, and the editor

A person moves a slider and the program changes, and at the end the theme in the file is changed.

**The list** is what `mosaic docs tokens --json` gives already, for each theme, with more for each token:

```json
{"name": "size.tile", "package": "site", "type": "px", "kind": "px", "low": null, "high": null,
 "docs": "From the edge of a tile to what is in it.",
 "values": [
   {"when": [], "text": "18px", "value": "18px", "counts": false, "file": "src/theme.mos", "start": 412, "end": 416},
   {"when": ["window.width >= 768px"], "text": "20px", "value": "20px", "counts": true, "file": "src/theme.mos", "start": 731, "end": 735}],
 "uses": [], "used_by": [], "front_of": []}
```

- `values` has one entry for each `when`, and one for each branch of an `if` or a `match` that asks a fact. So `if dark { a } else { b }` gives two, `["dark"]` and `["!dark"]`, each with the place of its branch.
- `counts` marks the one that is seen now.
- `low` and `high` come from the type of the token. A token without a range gets a field for a number, one with a range gets a slider.
- `kind` chooses the field: `color`, `hue`, `px`, `float`, `bool`, `string`, `font`, `shadow`, `motion`, or the cases of an enum.
- `uses` and `used_by` are the tokens that it is made from, and those that are made from it. `front_of` are the colors that it has to be read on, with the contrast now.

**Trying.** A program that runs under `mosaic run` takes a sheet on top of all others, `{"tokens": [{"name": "look.hue", "when": [], "text": "140.0"}]}`. The text is Mosaic, and is checked and evaluated by the tools. A contrast that is too low is shown beside the slider, with the nearest color that has enough, and the program shows the color all the same.

**Keeping.** `mosaic_tools` makes the edit, `say_token(theme, token, when, text)`. Its promise: **afterwards the token has this value whenever `when` holds, and in all other cases the value that it had.** The panel passes the `when` of the entry that counts now, so a color that is changed while it is dark leaves the light one alone. If an entry or a branch stands for exactly these cases, its text is replaced. Otherwise an entry is added in a `when` with this condition, which is made if it isn't there, behind all others that can hold together with it. `when: []` means every case: one plain entry stays, and the others of this token go. The result is checked before it is written.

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
| `theme.duplicate_token` (error) | a type for a token that another theme of the package declares, and that this one doesn't extend | "`size.tile` is declared in `Site` already" | Fix: "leave out the type" |
| `theme.cycle` (error) | `when dark { look { dark = false } }` | "the token `look.dark` needs its own value in `Paper`" | label at `dark`: "it is asked for here" |
| `theme.needless` (warning, new) | `theme: Harbor` where `Harbor` is already on top in every pile that this place can have | "`Harbor` is already around this part, so this changes nothing" | Maybe: "`Light` makes it light". Maybe: "`none` leaves this part as it is around it" |
| `provide.outer` (warning, of additions 11) | a `computed` with a token that a `provide` or a `theme:` of this component changes, used in a view inside | "`mark` has the `color.accent` from outside of this `provide`, because a `computed` belongs to the place of its component" | Maybe: "write the value here" (puts the expression in place of the name). "If it is meant: `let outer = color.accent` in front of the block" |
| `style.overridden` (warning) | a `when` below which a more general one gives the same token | "this never has an effect: `size.tile` is always set again" | "of two that hold, the later one wins, so the more special one goes last". Maybe: "put it below the other one" |
| `theme.contrast` (error) | a pair in a case | "`color.text` can't be read well on `color.surface` in `Site` when `dark` and `window.width >= 768px`: the contrast is 3.1, and it needs 4.5" | as today. "in the dark form of `Site`" stays where only `dark` is asked. In the pile of a part: "in `Painted` on `Site`", with a label at a view that uses the color in front |
| | a pair with a provided color | "`color.on_accent` can't be read on every color that `color.accent` can have here, such as `#ffd84d`: the contrast is 1.38, and it needs 4.5" | label at the value in the theme: "it is made for one color". Fix: "choose it by the color behind it" (`color.accent.readable()`), or maybe `e.readable_on([color.accent])` if `e` isn't one color |
| | a list of `readable_on` that neither of the two cases of part 7 covers | "nothing can be read on all of `color.surface`, `color.surface_raised` and `color.surface_sunken`, if one of them can have any color" | "to paint a part in one color, write `provide color.paint = …`, and give the view in it `theme: Painted, background: color.surface`" |
| `theme.missing_token` (error) | `theme: Painted` without a `provide` | "`Painted` needs `color.paint`, and nothing around this part says it" | label at the use: "it is used here". Maybe: "provide it: `provide color.paint = color.accent { … }`" |
| | `Painted` in a list of themes, and `theme: choice.theme` | the same | label at `choice.theme`: "it can be `Painted`, which stands as a value in line 12" |
| `theme.range` (error, new) | `provide look.warmth = x`, colors are made from it, and its type is `float` | "nobody can say whether the colors that are made from `look.warmth` can be read, because it can be any number" | Maybe: "give it a range: `type Warmth = float where self >= 0.0 && self <= 1.0`" |
| `provide.token` (error, new) | `provide color = …` | "`color` is a group of tokens, and one of them can be provided" | "such as `color.accent`" |
| | `provide look.dark = night` | "whether a part is dark is said by its theme" | Maybe: "`theme: if night { Dark } else { Light }`" on the only view in the block |
| | `provide size.wide = …`, and a theme has `when window.width >= size.wide` | "`size.wide` decides a width in `Site`, so it has to be known while building" | label at the `when`: "it is asked here" |
| `token.unknown` (error) | `provide color.acent = …` | as today | as today |
| `app.provide` (error) | `provide color.accent = …` in `app` | "the colors of an app are in its theme" | Maybe: "write it there: `color { accent = … }`" |
| `app.setting` (error) | `dark_theme = SiteDark` | "an app has one theme, for the light and the dark" | Fix, if `SiteDark` extends the theme of the app and says only `look.dark`: "leave it out". Otherwise maybe: "put what `SiteDark` says into `when dark { … }` of `Site`" (moves it, from step 4a on). The same for `terminal_dark_theme` |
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

A new pass in `mosaic_ir`, `src/stacks.rs`, which the checker, the prover and all backends share:

1. *Which piles there are.* For each component, and for each view in it, the set of piles that can be around it. It starts with the pile of the window, or with that of the terminal if this is the target, and goes along the calls, slots and routes. A `theme:` adds what every theme that can be there ([part 5](#5-a-theme-for-a-part)) makes of each pile, a `provide` adds its token, and a `Layer` takes `Painted` and its family out. It is the smallest solution, as for `needs(C)` in additions 11. A function that returns a `View` and escapes can be in every pile. For a package without an `app`, `Base` and each exported theme are the window's.
2. *What a `provide` puts there.* If its value is known while building, worked out in the pile around, the sheet has this value. Otherwise the sheet says only "given", and all `provide`s of this token share it. A value that needs what the same `provide` has given further out, as in a component that contains itself, counts as given. So there are finitely many sheets.
3. *What each token is in each pile*: one expression, in which tokens are put in and constants are worked out. What is left are the six facts of part 3, given values, and `if` around them. `dark` is left only where no sheet says `look.dark`, and is then the fact of the device.
4. *What starts again*: color, font, and the ring for what is inside.

Two piles with the same expressions for the tokens that a program uses are one, unless a template differs. So a program with one theme has one pile, and the output that it has today. What a backend asks:

```rust
stacks.window                    // the pile of the window. `terminal` in a terminal
stacks.on(pile, theme)           // the pile with this theme on top, and the same for a `provide`
stacks.layer(pile)               // the pile of a layer in it
stacks.value(pile, token)        // the expression
stacks.table(pile, facts)        // all values, for a backend that wants a table
stacks.template(pile, component) // of the highest sheet with a `use` for it
```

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
:root{color-scheme:light dark;--surface:light-dark(#fff,#11131f);--text:light-dark(#10112a,#f1f2fa);--tile:18px;--joint:2px;--say:26px/29.12px system-ui;--ring:light-dark(#6267e7,#8e9aff)}
@media(width>=768px){:root{--tile:20px}}
@media(width>=1200px){:root{--tile:24px}}
[data-theme=First]{--surface:light-dark(#edeff4,#161826);--joint:4px}
@media(width>=768px){[data-theme=First]{--joint:6px;--say:max(26px,2.65vw)/calc(max(26px,2.65vw)*1.12) system-ui}}
[data-theme=Ink]{color-scheme:dark;--surface:#14152e;--text:#fff;color:var(--text)}
[data-theme=Ink]>*{--ring:#8e9aff}
.tile{padding:var(--tile);background:var(--surface);gap:12px}
```

- **Only what is different.** The rule of a part has the used tokens that are different from those of a pile in which it can stand, and the ones that are made from them. A token that is the same everywhere is written where it is used, as today.
- **Dark** is `light-dark(a,b)` for colors, also inside of shadows and gradients, and `color-scheme` chooses. A custom property isn't worked out before it is used, so `Dark` in `Light` in `Dark` is right without a rule for each. All browsers have [`light-dark()`](https://web.dev/articles/light-dark) since May 2024, and [`css-mapping.md`](css-mapping.md#where-a-browser-differs) counts on those of the last two years. What isn't a color and asks `dark` is a rule in `@media(prefers-color-scheme:dark)`, and one for `Dark`.
- **The rule `when dark { set background = … }`** of a view becomes `light-dark()` as well. That removes a limit that `CSS.md` names: today it doesn't work for a light part in a dark one without a script.
- **The other facts** are media queries: `(width>=768px)`, `(prefers-contrast:more)`, `(prefers-reduced-motion:reduce)`, `(hover:hover)`. `window.width * 2.65%` is `2.65vw`, `min`, `max`, `clamp` and `rounded` are `min()`, `max()`, `clamp()` and `round()`. The blocks come in the order of the theme, so the later one wins. Lengths from the window share their code with [the cases of a page](websites.md).
- **The name of a pile.** `data-theme` names the pile, not the theme: `First`, `Ink`, and `Ink-2` if `Ink` has other values in another place. If a component can only stand in one pile, the attribute is in the HTML. Otherwise `setTheme(el, theme)` finds it: each pile has a table with what a theme makes of it.
- **The ring** is `outline-color:var(--ring)`, as today. A part sets it for its children, `[data-theme=Ink]>*`, so its own ring is that of the place around. The color is written out there and isn't `var(--focus)`, because a child can be a part of its own.
- **`provide`** isn't an element. Each outermost element of the block gets the tokens in its `style`: `style="--accent:#ffd84d;--on-accent:#0b0c0e;--text-accent:light-dark(#745e00,#d1b246);--ring:…"`. That is what is provided and what is made from it, if the program uses it. The runtime gets one function, `given(at, value, tokens)`, and the program one for each token that has to be worked out. `readable()` and `oklch` are in the program only then. A view with a `theme:` that makes something else of a given token gets that in the same way. If the ring *inside* of an element depends on what is given, as in `Painted`, the element has it as `--ring-in`, and the rule is `[data-theme=Painted]>*{--ring:var(--ring-in)}`. An element with given tokens that can have the focus itself has its own `--ring` in its `style` too.
- **A layer** stands in the document inside of its part, so it inherits the properties of a painted one. It has a `data-theme` of its own, with a rule for all that `Painted` changes. Given tokens that `Painted` has replaced are written into its `style` again.
- **One trap.** The value of a `provide` belongs to the brightness *around* the block. If it asks `dark`, itself or through a token (`provide color.ink = color.accent`), it is never written as `light-dark()`, because a `Dark` part inside would choose the other side. It is a rule in a media query, or the script writes it. What is made from it *inside* may be `light-dark()`.
- **`theme: if self.hovered { … }`** gives the rule of the pile a second selector, `.e:hover`, if nothing in the view reads a token in code and the pile around is known. Otherwise the script does it.
- **Code** that reads tokens, as in `draw`, has an object for the pile, and a function for each token that asks a fact. It listens only to the media queries that these ask.
- **A page made while building** has the right sizes and colors at every width without a script, because they are in the CSS. Only provided colors are in the HTML itself.
- **The window**: if a view decides for the window, as `Start` does here, the attribute is on `<html>`, and so is `color-scheme`, and tokens that are provided around it are in its `style`. `setDark` and `data-dark` go away.

**No flash.** What a person has chosen has to be there before the first frame, whatever it is called and wherever the program keeps it. So the page remembers what the window *looked like*, and knows nothing about `storage`. If the pile of the window, or what is given around everything, isn't what the page was built with, the runtime writes both down, and takes them away when they are the same again. One script in the head puts them back:

```html
<script>try{let e=document.documentElement,l=JSON.parse(localStorage["mosaic.look:"+(e.dataset.theme||"")]);e.dataset.theme=l[0];e.style=l[1]}catch{}</script>
```

- The key has the name of the pile that the page was built with. A page with this script always has a `data-theme`, and in a release build the names of piles have the hash of the style sheet in them. So what an older build has written is never used.
- Both the script and the writing are in the program only if the deciding view has a `theme:` that isn't always the same, or a `provide` with a given value around it.
- The first visit shows what the file has, "as on the device", until the program has read its settings. So does the first visit of a page that has another pile in its file.
- The script is the same on all pages, so a strict `Content-Security-Policy` needs one hash for it.

### Native: scene and runtime

- `mosaic_scene`: a `ThemeId` is a pile *at a place*. `define_theme(below, changes, dark, starts)` has only the tokens that differ from the one below, `change_theme` changes some of them, `drop_theme` frees it. `ThemeId` becomes a `u32`: 1,000 rows with their own colors are 1,000 of them with four tokens each. A look-up goes down the chain, at most as many steps as there are piles in each other.
- `start_again` takes color and font for the node itself, and the ring only for its children.
- When a fact changes, the runtime asks the program for the tokens that depend on it, and the scene restyles the views that use one with another value. During a resize that is nothing at all between two widths, unless a length grows with every pixel.
- `mosaic_shell` tells `high_contrast` already, on every system. `mosaic_rt` has to pass it on.
- The terminal: `mosaic_rt` begins with the pile of the terminal. Nothing in `mosaic_tui` changes, except that `Notice::Appearance` changes the fact `dark`, not the theme.

### C

Tables stay static data. Values that aren't constant are made by a function of the program:

```c
typedef struct mos_facts { double width, height; bool dark, high_contrast, reduced_motion, can_hover; } mos_facts;

typedef struct mos_pile {
  const char *name;         // "Ink on First on Site on Base", for tools
  uint32_t below;           // a pile that has all other values, or MOS_NO_PILE
  uint32_t layer;           // the pile of a layer in it, mostly itself
  uint8_t starts;           // 1 the color, 2 the font begin again, 4 the ring for what is inside
  uint8_t asks;             // the facts that `fill` reads, one bit each in the order above
  uint16_t count;           // how many tokens differ from it
  const uint16_t *tokens;   // which
  const mos_prop *values;   // their values, MOS_FILLED for those that `fill` makes
  void (*fill)(const mos_facts *facts, const void *const *given, mos_tokens *into);  // or 0. One `given` for each `provide` around, the outermost first
  const uint32_t *on;       // for each theme, and then each `provide` of tokens: the pile with it on top
} mos_pile;

void mos_token_color(mos_tokens *into, uint32_t token, mos_color value);   // and _length, _number, _bool, _font, _shadow, _motion, as for slots
void mos_node_theme(mos_node node, uint32_t theme);                        // as today: a theme, not a pile. | MOS_DARK or | MOS_LIGHT for `T.dark`
void mos_node_give(mos_node node, uint32_t provide, const void *given, size_t size);
```

The library finds the pile when the node is put into its parent, and again when it moves. `mos_app` has `piles`, `pile_count`, `window_pile` and `terminal_pile` in place of `themes`, `light_theme`, `dark_theme` and the two for the terminal. `mos_surroundings` gets `high_contrast` and `can_hover`.

### The prover

- The facts are the same variables as in the views. So it knows that `size.tile` is 24px whenever `window.width >= 1200px` in the same case. Lengths are linear in `window.width` between fixed points, which the solver has already.
- **Fonts that grow with the window** aren't linear: the lines of a text break elsewhere at each width. In each case the prover takes such a font between its smallest and its largest size, and so the widths of words and the heights of lines. Then a rule about the layout is *proved* or *unknown*, and *refuted* only with a width at which a run shows it. The same goes for `rounded`.
- Today it tries the app's two themes. Now it tries the piles that the component can stand in.
- A provided token is any value of its type. Of `readable()` and `readable_on` it uses only the contrast that they promise, never the formula. So `v.contrast >= 4.5` is *proved* for a pair of part 7, *refuted* with a color that was run, and *unknown* for colors that a view mixes from a provided one.
- In an example it names what decides: "with `theme: Ink`, `dark`, and `color.paint` = `#757575`".

## 14 What is appended

| Kind | New |
| --- | --- |
| `mosaic_ir` | `Token.package`, `Token.usual: Option<Expr>` (the value of the theme that declares it). `Theme { extends, says: Vec<Said { token, when: Vec<Expr>, value, span }> }` in place of `values`. `Program.stacks: Stacks`, with `Stack { sheets: Vec<Sheet>, values, spans, templates, starts, on, layer }` and `Sheet { Theme(ThemeId), Known(TokenId, ProvideId), Given(TokenId) }`. `ExprKind::Fact(Fact)` and `ExprKind::Given(TokenId)`, both only in themes. `provide` of a token as a view, beside that of a context. `App.dark_theme` and `App.terminal_dark_theme` go |
| `StyleCond` | `HighContrast`, and `CanHover` of additions 19 |
| `CellKind::Environment` | `high_contrast` |
| `DimensionKind` | `HighContrast`, for `explore` |
| `mosaic_abi`, `PropId` | Nothing. `Theme` stays what it is, and isn't part of styles |
| Scene | `define_theme` with `below` and `starts`, `drop_theme`, `ThemeId(u32)`, `Cond::HighContrast`, the attribute `theme` as a list of conditions with a theme each |
| C | As above, `MOS_INTERFACE` one higher with each step that changes it |
| Tools | `--high-contrast` beside `--dark` for `render`, `tree` and `try`; `--dark` sets the fact |

## 15 Tests

Those that would find real mistakes, first:

1. **Random piles.** A generator makes themes with chains, `when`s with and without overlap, values made from tokens, parts in parts, layers in them, `provide`s, themes that come back further inside, and themes from a list. An evaluator of 100 lines that follows part 2 word by word says what each token is. The interpreter, the scene with C, and `getComputedStyle` in a browser have to say the same, at widths of 0, 767, 768, 1199.5, 1200 and 7680px, light and dark.
2. **Dark in light in dark**, with `Base` in one of them, with a menu open in each, and with a shadow and a number that ask `dark`.
3. **The trap**: `provide color.paint = if dark { a } else { b }` with a `Dark` part inside, and the same through a token: `provide color.ink = color.accent { Column(theme: Ink) { … } }`.
4. **A changing pile**: turn the theme of a part on and off, move a row with its key from a light part to a dark one, change the provided color while a menu is open and while a view leaves. States and scroll positions stay, and the views that aren't touched aren't counted as updated.
5. **What starts again**: `Compact` in a card with white text, `Dark` in the same card, `provide look.hue` around a text without a color.
6. **The ring**: a painted card and a dark one that can be clicked, on a light and on a dark page, with a button in each and with one directly in the other. The ring of the card has 3 against the page, that of the button 3 against the card.
7. **Every accent can be read**: 4,096 colors as `color.accent` and as `color.paint`, gray, black, white and see-through ones too, with all colors that the library mixes, light and dark. `on_accent` and `on_accent_strong` are always the same color. The same for `look.hue` with 1,024 values, with and without a provided accent in it. It runs with the library, not with every program.
8. **The checker's proof against the truth**: take pairs that it calls proved, provide 100,000 random colors, and measure. And break `readable_on` on purpose: the test has to notice.
9. **Tokens of one's own in a part**: a program with `text_done` and a `Painted` part that doesn't use it has no error. With one text in `text_done` in this part, also through a function, it has one, at this text.
10. **Light on a dark device**: `uptime`, `drawing_board`, `sonner` and the choice of looks in part 5, each with all choices on a light and on a dark device.
11. **No script**: the first program built for the web has no JavaScript at all, and the right boxes at three widths. A list of 1,000 projects with own colors is made in at most 1.5 times the time of one without.
12. **No flash**: the program of part 6 as a page made while building, with the script of the program held back for a second. The first picture has the hue and the brightness of the last visit. After a new build, that of the file.
13. **Nothing for nothing**: programs without the new things give the same bytes as before on the web, and the same C.
14. **The site**: with three themes in place of six and without `sizes.mos`, the same pictures of all pages at six widths, light and dark.
15. **Terminal**: `jless` and `glow` with their colors written once give the same screens as today, in a light and in a dark terminal. `theme: Base` on a part doesn't make a button higher than a line.
16. **Packages**: two packages with a `color.toast`, a program that sees both, one that replaces a token without extending, one whose own `size` group has a name that the package uses for a property.
17. **Messages**: each row of part 12, and each fix applied gives a program that is right.
18. **Editor**: for each token of `Base`, `Site` and the themes of the generator, and for each case: after `say_token` the token has the new value in this case, and in all others the value from before. `mosaic fmt` changes nothing.

## 16 In which order

Each step leaves everything working. The meaning changes in one step only, the third, and until then no picture changes. Lines are a guess, without tests.

| Step | What | Crates | Size |
| --- | --- | --- | --- |
| 0 | The library alone, in the language of today: `readable_on`, the family of the accent, `accent_strong`, types with ranges, the pair of `focus` | `std`, `mosaic_check` | small, 200 |
| 1 | The pass `stacks` **with the meaning of today**: a pile is one whole theme, light or dark, and `on(pile, theme)` is that theme. `table` gives what `Theme.values` gives now | `mosaic_ir` | small, 400 |
| 2a | The interpreter asks `stacks` | `mosaic_interp` | small, 200 |
| 2b | The web: rules for piles, `light-dark()` | `mosaic_js` | medium, 500 |
| 2c | Scene, runtime and C: piles with what differs from the one below, `ThemeId` as `u32` | `mosaic_scene`, `mosaic_rt`, `mosaic_c` | medium, 700 |
| 2d | The checker and the prover ask `stacks` for the piles that they check | `mosaic_check`, `mosaic_prove` | small, 200 |
| 3 | **The meaning of part 2**, in one commit: piles, tokens without a value, `Dark`, `Light` and `Painted`, one theme for an app, the deciding view, layers, the ring, the terminal's theme on top, pairs by use, `theme.needless`, no flash. With it `std`, the ports of part 4, the site, the tutorial, the specification and the skills | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, a little in each backend, `mosaic_lsp` | medium, 900 |
| 4a | `when`, facts and `high_contrast` in themes, checks for all cases; the interpreter; the generator of test 1. A build for a target that isn't there yet gets an error at the `when`. In `std`: high contrast, and `if dark` | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_lsp`, `std` | medium, 1,200 |
| 4b | The same for the web. Then the site loses `sizes.mos` | `mosaic_js` | medium, 400 |
| 4c | The same for native and the terminal | `mosaic_scene`, `mosaic_rt`, `mosaic_c` | medium, 500 |
| 5a | `provide` of a token: checker, proof by form, `provide.outer`, interpreter | `mosaic_check`, `mosaic_ir`, `mosaic_interp` | medium, 900 |
| 5b, 5c | The same for the web, and for native. Then the site loses `InkDark` | as 4b, 4c | medium, 500 each |
| 6 | Tokens of packages | `mosaic_check` | small, 250 |
| 7 | Prover: facts in tokens, fonts that grow, piles, promises of `readable_on` | `mosaic_prove` | medium, 600 |
| 8 | List and edits, then the panel in the stage | `mosaic_tools`, `mosaic_lsp`, `mosaic_mcp` | medium, 700 |
| 9 | `self.hovered` after `theme:`, when that of additions 19 is there | `mosaic_check`, `mosaic_ir`, each backend | small, 300 |

**Side by side**

- 0 and 1 don't touch each other. 2a to 2d can all be built at once after 1.
- 3 needs all of 2, since it changes the meaning for all targets at the same moment. One person does it.
- After 3, two lines can go on at once: 4 (first a, then b and c side by side) and 6. 5 comes after 4a, and 5b and 5c after 4b and 4c, because they change the same files.
- 7 begins after 5a, 8 after 4a, 9 after 3. They don't touch each other.

**What it means for work that is going on.** Whoever builds themes of parts now can finish: views with a theme, levels, `use_theme` and what starts again are needed as they are, except for [the ring](#5-a-theme-for-a-part). Three things should be done with this in mind: no full table for each part in the scene or in C, `ThemeId` wider than a byte, and `terminal_dark_theme` not built any further.

## 17 Not added

- **`when self.width` in a theme**, a theme that follows the width of its part. A component does it with a rule. No program asked.
- **Themes with parameters.** A token of one's own and `provide`.
- **A name for the value of a token around the part**, `surface = around.color.accent`. `provide color.paint = color.accent` is worked out around it, and says the same.
- **A setting for what a layer gets.** A program that wants a painted menu writes `theme: Painted` in it: the provided `color.paint` is still there.
- **`else` after `when`**, `use OtherTheme` in a `when`, and `when terminal`.
- **A way to fade** a whole part from one theme to another.
- **The accent that a person has chosen in the system.** Nobody asked. It would be one more fact.
- **More than two brightnesses.** `Dim` is a theme that extends `Dark`.
- **The size of text that a person has chosen** is number 7 of "What is still missing" in the additions. It fits here as a seventh fact, `text_scale`, which `font` and `control` in `Base` multiply with. It isn't designed in this document.

## 18 Decisions to look at

1. **A theme on a view lies on what is around it**, and isn't a whole theme any more ([2](#2-themes-lie-on-each-other)). `theme: Base` gives the standard look. *Recommended*, before anything is released: it changes what `theme:` means. Four programs and a tutorial that offer "Light" with the app's own theme have to say `Light`, and a warning finds the others ([4](#4-light-and-dark)).
2. **`dark_theme` and `terminal_dark_theme` go** ([4](#4-light-and-dark)). An app has one theme, and `when dark` is in it. *Recommended.* It takes back a decision of additions 18 that the checker, the interpreter and the runtime have begun to follow.
3. **`none` is the name for "as around this"** ([5](#5-a-theme-for-a-part)). *Recommended* over a new word such as `.around`: it works already, and only the message and the guide have to say it.
4. **Colors that people choose are proved by the form of the theme**, with `readable()` and `readable_on`, and never corrected silently ([7](#7-every-pair-can-be-read)). *Recommended.* It costs an author one edit, which `mosaic fix` makes.
5. **In a part, only pairs that its views use are checked**, in the window all of them ([7](#7-every-pair-can-be-read)). *Recommended*: otherwise each token of one's own would be an error in every painted part. What a program can show is still proved.
6. **Links, soft backgrounds and the ring follow `color.accent`**, not `look.accent_hue` ([10](#10-changes-in-the-library)). *Recommended.* The standard colors move by at most 5 of 255, except for nearly gray accents. A theme that has replaced `accent` alone gets links in that color, which is probably what was meant. Look at the pictures of the library once.
7. **`Painted` with `color.paint`** is a new theme of the library ([10](#10-changes-in-the-library)), and the only one that doesn't go on into menus and dialogs ([5](#5-a-theme-for-a-part)). *Recommended*: three programs need it, and it is 25 lines that everybody would get wrong. The name is the part to look at.
8. **A page remembers what it looked like last** in the browser's `localStorage`, under a key of its own ([13](#the-web)). *Recommended* over a script that reads the program's own settings: that one would have to know their key and their form. A site that may store nothing without asking has to know of it. It holds colors and sizes, and is written only if the window looks different from the file.
9. **High contrast doesn't demand 7 from the themes of programs** ([4](#4-light-and-dark)). *Recommended*: otherwise every theme with a color of its own is an error. `mosaic check --strict` could ask for it later.
10. **In a terminal the terminal's theme wins over themes of parts** ([8](#8-the-terminal)). *Recommended*, because their sizes are meant for windows.
