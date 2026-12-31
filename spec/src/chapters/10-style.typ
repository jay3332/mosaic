#import "../lib/spec.typ": *

= Style, themes and templates <style>

Colors, distances, fonts and motions have names, the tokens. A theme gives them values. Templates give a name to a look, and rules change a look while a condition holds.
Nothing styles a view from elsewhere: everything that can decide a property of a view is in its call, or in a template or theme that is named.

== Tokens <style-tokens>

A #term[token] is a named value in a group, written as `color.accent`. A token stands for the value that it has in the #t[theme in force] at the place where the code is shown (#sec("style-parts")). When the theme changes there, everything that uses the token follows.

- A theme can add tokens to every group, and add other groups. The standard theme `Plain` has the groups `look`, `color`, `font` and `motion`, and `Base`, in `std.ui`, also `space`, `control`, `radius`, `shadow` and `code`.
- A module knows the tokens of `Plain`; those that the themes of its own package declare or extend; those that the themes of its dependencies declare; and those of `Base`, if it imports anything from `std.ui`. A name is a group of tokens where the module knows a token in it. What a module imports never changes which tokens another module knows.
- A name that is a group in any theme of the program or its dependencies is a group everywhere in the program. In a component it wins over a name of the module, but not over a parameter or a `let`. If a member has the name too, `name.x` is the token if the group has an `x`, and otherwise the member is meant (#sec("components-instances")). In a service, and in a function of a module or a type, their own names win.
  If a module has this name too, `name.x` is an item of the module if only the module has an `x`, and a token if only the group has one.
- The first declaration of a token, in the theme from which the others are extended, gives its type: the written one, or that of the value.

Tokens can be used in components, templates, themes, layouts and drawings, and in functions. A function sees the tokens of the place whose code calls it. There is no such place for a constant of a module, and none for a service.

#error-rule("token.unknown")[The module knows no token with the name, or a theme gives a value to one that it can't.]
#error-rule("token.no_theme")[A token is used in a constant or a service, directly or through a function.]

== Themes <style-themes>

A #term[theme] is a list of groups of tokens, functions, and templates that are always used. `theme A: B` extends `B`. Without `: B` a theme extends `Plain`, which has the tokens that every program needs: `look.dark`, `look.high_contrast`, `color.surface`, `color.text`, `color.focus`, `font.body`, `motion.settle`, `motion.enter` and `motion.exit`. `Base`, in `std.ui`, extends `Plain` and is the theme of the components there.

`t: T = e` declares the token $t$, unless a theme that is extended has it already. `t = e` gives a value to a token that a theme that is extended has, or that the module knows, and declares one where there is none. The tokens of the group `look` of `Base`, and its functions, need a theme that extends `Base`.

A theme isn't a copy of the one it extends. The values are found when they are used, among the themes that are in force. These are a list $T_0, T_1, …$ that ends with `Plain`: a theme, the one that it extends, and so on, and where parts of the program have themes of their own (#sec("style-parts")), also those around them.

#algorithm("Value of a token", takes: [the themes in force $T_0, T_1, …$ and a token $t$], gives: [a value])[
  + Take the first $T_i$ in this order that has a value for $t$, and evaluate it.
  + While evaluating it, find every other token in the same way, again starting at $T_0$ and not at $T_i$. Do the same for functions of the theme, among those $T_j$ that extend the theme which has declared the function first, and this one.
]

So a token that is replaced changes everything that is made from it, also in the themes that this one extends:

#infer(
  name: "S-Token",
  $i = min { j | t in op("dom") T_j }$,
  $T_0, T_1, … tack T_i (t) arrow.b.double v$,
  $T_0, T_1, … tack t arrow.b.double v$,
)

In words: a token has the value of its nearest definition, evaluated under all themes that are in force.

- Values may use other tokens in any order, constants, pure functions and the theme's functions. They can't use members, contexts or services.
- The `func`s of a theme can be called only in that theme and in themes that extend it. A theme that declares a function with the same name and type replaces it.
- A replaced token keeps its type: the new value must fit.
- A token that is not in `Plain` has a value in every theme: where none of the themes in force defines it, that of the theme that adds the token, evaluated under those in force. So libraries can have tokens. In two cases that is most likely a mistake, and an error, if the project itself adds the token: when a theme of the project has no value for it, and when the `app` sets no `theme`.
- The themes that the program uses are the light and the dark one of the app, every theme whose name stands in an expression, and the `dark` and `light` forms of all these if the program uses them.
- A theme is one of tests if only tests, `explore`s and what these alone use name it, and the `app` doesn't set it. In a package without an `app`, everything that the package exports counts as used by the program. A theme of tests is checked together with what these tests and `explore`s show, and says nothing about other code.

#error-rule("theme.cycle")[A token needs its own value, in a theme that the program uses.]
#error-rule("theme.missing_token")[Code uses a token that a theme of the project adds, and a theme of the project that the program uses has no value for it, or the `app` sets no `theme`.]
#error-rule("theme.duplicate_token")[A theme gives a token a value twice.]

#example[
```mosaic
import std.ui.{Base}

theme Orchard: Base { look { hue = 140.0 } }

theme Night: Orchard {
  look { dark = true }
  color { accent = tone(0.6, 0.2) }
}
```
Under `Orchard`, `color.surface` has the hue 140, though only `Base` says how it is made. Under `Night` it is dark as well, and `color.on_accent` fits the new accent.]

=== Light and dark <style-dark>

The name of a theme is a value of the type `Theme`. For a theme $T$, `T.dark` is a theme that extends $T$ and sets only `look.dark = true`. `T.light` does the same with `false`.

A program has a light theme and a dark one. `theme` in `app` names the first, and is `Plain` without it, or `TerminalTheme` in a terminal. `dark_theme` names the second, and is `theme.dark` without it, or `theme` itself if that or a theme that it extends says `look.dark`: `look { dark = false }` is a theme that is always light. The dark one is in force while the system or the user asks for dark colors.
The value `dark`, in conditions and expressions, is `look.dark` of the theme in force.

*More contrast.* While the person asks the system for more contrast, `look.high_contrast` is `true` in all themes, whatever a theme says, and the tokens that are made from it follow. Otherwise it is what the theme says, and `false` in `Plain`. It changes while the program runs, as between light and dark. A page asks for `(prefers-contrast: more)`. A terminal and a device have no such setting.

=== The theme of a part <style-parts>

At every place, themes lie on each other, and all of them together are the #term("theme in force")[theme in force]. In a window, these are the program's light or dark theme and those that it extends. The universal argument `theme` puts another one on them:

- `theme: T` in the call of a view or component puts $T$ on top for it, for all of its own code, and for everything that is shown inside. The themes that $T$ extends come with it, down to the first one that is in force already. If $T$ itself is already in force, it moves to the top.
- What $T$ and the themes that come with it don't say, stays as it is around the call.
- The other arguments and the block of this call use $T$ too. The expression after `theme:` itself uses the theme around the call.
- Whether the part is dark is said by the first theme that has a value for `look.dark`, as for every token. So a $T$ that doesn't say it is dark in a dark window. `T.dark` and `T.light` say it, and so does a `BaseDark` that is given as `theme`. If $T$ is `none`, nothing changes.
- If the root of a component has a `theme` of its own, and its call too, the one of the root lies on that of the call.
- `render C() with { theme: T }` in a test is about the window: it has $T$ and what $T$ extends, and nothing below.
- The computed values of a component use the theme that is in force where the component is, not that of the view that reads them. A function uses the theme of the code that calls it.
- `theme` can only be an argument. A template or rule can't set it, because it depends on the theme which templates there are.

#example[In `Compact`, distances are smaller. The rest, such as the red of `Warning`, is that of the place where the list is.
```mosaic
import std.ui.{Base}

theme Warning: Base { color { accent = #b3261e } }
theme Compact: Base { space { md = 6px } }

component Files {
  property names: List<string>
  Column(theme: Compact, gap: space.md) {
    for name in names { Text(name, color: color.accent) }
  }
}

component Lost {
  property names: List<string>
  Column(theme: Warning) { Files(names) }
}
```]

#example[The name of the song is painted in the colors of `Night`, also when the app is light. The line around it has the color of the app's theme, because `line` is a value of `Player`.
```mosaic
import std.ui.{Base}

theme Night: Base { look { dark = true } }

component Player {
  property song: string
  computed line = color.line
  Column(theme: Night, background: color.surface, border: line) {
    Text(song)
  }
}
```]

=== The direction of a part <style-direction>

`direction: d` in the call of a view or component does the same with the writing direction (#sec("layout-extents")): a quotation in Arabic runs from right to left on a page in English, and code from left to right everywhere. `d` is a `TextDirection`, or `none`, which changes nothing.

- $d$ is in force for the view, for all of its own code and for everything that is shown inside, layers included. The nearest one counts.
- `direction` in the other arguments and in the block of this call is $d$, and so it is in every component inside. The expression after `direction:` itself reads the direction around the call.
- The computed values and functions of a component read the direction where the component is, not that of the view that uses them.
- The languages of texts, numbers and dates stay what they are.
- `direction` can only be an argument, for the same reason: what the code in a view reads must be known where the view is written.

#example[The quotation begins at the right, with its line at the right of it. `Heart` asks which way it runs, and gets `.right_to_left`.
```mosaic
import std.ui.{Base}

component Heart {
  Text(if direction == .right_to_left { "right" } else { "left" })
}

component Quotation {
  property words: string
  Column {
    Text("Somebody has written:")
    Row(direction: .right_to_left, border_start: color.line, pad_start: space.md) {
      Text(words)
      Heart()
    }
  }
}
```]

=== Templates of a theme <style-theme-templates>

`use T(…) for C` in a theme applies a template to every use of the component $C$ while the theme is in force. It is weaker than everything written in a call of $C$, and stronger than what $C$ sets itself.
The first of the themes in force that has a `use` for $C$ counts, and the others are left out. If it has several for $C$, all of them count, as in a call: the last one is the strongest.

== Contrast <style-contrast>

A theme that the program uses must have readable colors. In a theme of tests, only the colors that these tests show must be. The following pairs of tokens are checked, if the theme or one that it extends has a value for both. The name of a group is left out where it is `color`:

#table(
  columns: (1fr, 1fr, auto),
  table.header[Color in front][Color behind][At least],
  [`on_`$x$], [$x$], [4.5],
  [`text`, and each `text_`$x$], [`surface`, and each `surface_`$x$], [4.5],
  [each color of the group `code` that `Base` has], [`surface`, and each `surface_`$x$], [4.5],
  [`line_strong` and `focus`], [`surface`, and each `surface_`$x$], [3],
)

The contrast of two colors is defined as in WCAG 2.2. For a color with the channels $r$, $g$ and $b$ from 0 to 255, the luminance is

$ L = 0.2126 thin l(r) + 0.7152 thin l(g) + 0.0722 thin l(b), quad l(c) = cases(c\/3294.6 & "if" c <= 10, ((c\/255 + 0.055)\/1.055)^2.4 & "otherwise") $

and the contrast of two colors is $(L_1 + 0.05) \/ (L_2 + 0.05)$, where $L_1 >= L_2$. $3294.6 = 255 dot.c 12.92$.

If a color isn't opaque, it is first painted over what is behind it. The color behind is painted over `surface`, and `surface` over white, or over black in a dark theme.

#error-rule("theme.contrast")[A pair has less contrast than it needs. The diagnostic names the nearest color with the same hue that has enough.]
#error-rule("theme.high_contrast", severity: "warning")[All pairs have the contrast that they need, but not while `look.high_contrast` is `true` for the person, in a theme that the program declares.]
#error-rule("theme.contrast_used", severity: "warning")[A component of the standard library that the program shows uses a color that the theme doesn't give, and it has too little contrast on `surface` of the theme.]
#error-rule("theme.pair")[There is a color token `on_`$x$, but no $x$.]

== Templates <style-templates>

A #term[template] is a named list of settings for one component. `template Primary for Button { … }` declares it, and `Button(use Primary)` applies it.

- After `for` stands a component, or `View`. A template for a component can set its properties and universal arguments. A template for `View` can set universal arguments, and can be used on every view. What it sets is always the universal argument, also if the component has a property with the same name.
- Its body holds `set p = e`, `when c { … }` and `use` of other templates for the same component or for `View`. It can't contain handlers.
- It may have parameters, with defaults, like a function. Its expressions see the parameters, the properties of the component by their names, tokens, and names of the module. They don't see the component that uses the template.
- Templates for different components may have the same name. An import brings all of them. `use N` on a call of $C$ means the first of these: the template $N$ for $C$ that the module declares or imports; the exported one of the module that declares $C$; the template $N$ for `View` of the module; the exported one for `View` of the module that declares $C$. For a component of the standard library, that module is its public module. So `Button(use Primary)` needs only the import of `Button`. What $C$ is made of doesn't matter.
- A required property counts as given only if it is an argument of the call. A template can't replace that.

#error-rule("template.unknown")[`use` names no template for the component or for `View`, and no gesture.]
#error-rule("template.property")[`set` names neither a property of the component nor a universal argument, or it names `theme` or `direction`. A value that doesn't fit is a `type.mismatch`.]
#error-rule("template.cycle")[A template uses itself, directly or through others.]
#error-rule("template.duplicate")[A module declares two templates with the same name for the same component.]

== Conditions <style-conditions>

`when c { set p = e }` is a #term[rule]. It can stand in the arguments of a call and in a template. While $c$ holds, the settings in the block apply.
A rule may contain further rules and `use`. They apply while all conditions around them hold.
The value of a `set` is computed only while the conditions of the program around it hold, so what they say is known in it (#sec("types-facts")).

$c$ is a pure expression of the type `bool`. These names mean something in it that can't be read elsewhere:

#table(
  columns: (auto, 1fr),
  table.header[Name][Holds while],
  [`hovered`], [a pointer that can hover is over the view (#sec("input-hit"))],
  [`pressed`], [the view or something in it is pressed (#sec("input-controls"))],
  [`focused`], [the view or something in it has the keyboard focus (#sec("input-focus"))],
  [`focus_visible`], [the view itself has the keyboard focus, and got it by a key or before anything was pressed (#sec("input-focus"))],
  [`disabled`], [the view, or one around it, is disabled],
  [`selected`], [the view's property `selected` is `true`],
  [`checked`], [the view's property `checked` is `.on`],
  [`carried`], [the view is on its way to another place (#sec("input-carry"))],
  [`targeted`], [what is on its way, also from another program, would go to the view if it were let go now (#sec("input-carry"))],
)

All of these are about the built-in view that the rule ends up on. For something in a `Layer`, "in it" ends at the layer.
They can be combined with `&&`, `||`, `!` and parentheses, among themselves and with other expressions of the type `bool`, but not used in any other way.

`dark`, `reduced_motion`, `can_hover`, `direction`, `window.width`, `window.height`, `window.visible`, `window.active`, `window.full_screen`, `self.width` and `self.height` are ordinary values. `direction` is a `TextDirection`, the writing direction in force (#sec("style-direction")). `can_hover` is `false` where the main pointer is a finger, and in a terminal; a finger is never over a view, so `hovered` is `false` for it. `window.visible` and `window.active` say whether somebody looks at the window, and `window.full_screen` whether it fills the screen (#sec("apps-windows")). They can be used in conditions and in every other expression of a component.

`self.hovered`, `self.pressed` and `self.focused` are ordinary values too, of the type `bool`. They say what `hovered`, `pressed` and `focused` are for the root view of the component, so they ask whether the pointer, a press or the focus is somewhere in it. While the component has no root view, they are `false`. A text can change with the card that it stands in:

```mosaic
import std.ui.{Base}

component Card {
  property title: string
  Column(pad: space.md, background: color.surface) {
    Text(title, color: if self.hovered { color.accent } else { color.text })
    if self.hovered || self.focused { Text("Open") }
  }
}
```

`self.focus_visible` and the like don't exist. A template has none of them, because there `hovered` asks the same.

*Names.* In a rule in arguments, names mean the same as in the arguments around it: `self` is the component where the rule is written. In a template for $C$, `self` and the names of properties are those of $C$.
A name is looked up in this order: a parameter, `let` or bound name, then a property or other member, then the names in the table. So a component with a property `selected` uses that one.

*What rules can set.* A rule whose condition uses a name from the table can only set properties of the root view, because the component's own code can't depend on the pointer. Other rules can also set properties of the component.

#error-rule("style.condition")[A name of the table is used outside a condition, compared, or passed on.]
#error-rule("style.own_name", severity: "warning")[`hovered`, `pressed` or `focused` in the condition of a rule is a parameter, a bound name or a member of the component, and not the name of the table.]
#error-rule("style.rule_property")[A rule that depends on `hovered` or the like sets a property that isn't a universal argument or a property of a built-in view, or any rule sets `theme` or `direction`.]

#example[`self.width` is the width of `Toolbar`, not that of the `Row`.
```mosaic
import std.ui.{Base}

component Toolbar {
  property busy: bool = false
  Row(
    width: .fill, pad: space.md, opacity: 100%,
    when self.width < 480px { set pad = space.sm },
    when busy && !hovered { set opacity = 60% },
  ) { "Tools" }
}
```]

== Precedence <style-precedence>

Several sources can give a value to the same property $p$ of a view. This section says which one counts. It needs no other rule: neither the place in a file nor the time of a change matters.

*Calls.* The view is a built-in view $n$. Its own call is $k_1$. If it is the root view of a component, that component's call is $k_2$. If that call is itself the root view of another component, the call of that one is $k_3$, and so on.
The last one, $k_m$, is the strongest: what a component is given wins over what it does itself.

#algorithm("Value of a property", takes: [a property $p$ and a view with the calls $k_1, ..., k_m$], gives: [a value])[
  + For each call from $k_m$ down to $k_1$:
    + Look for a value in the call (below). If the component of $k_i$ takes $p$ for itself, only the templates for `View` count here. If there is a value, it is the result.
    + If $k_i$ isn't $k_1$ and the component has a `semantics` that sets $p$, that is the result.
  + If the property is inherited, the result is the value for $p$ of the view around this one. For content in a `Layer`, that is the view where the layer is written. For the outermost view it is the value of the window.
  + Otherwise the result is the property's default.
]

#algorithm("Value in a call", takes: [a property $p$ and a call $k$], gives: [a value, or nothing])[
  + Go through the rules in the arguments, the last one first. If the condition holds and the block gives $p$ a value, that is the result.
  + If an argument gives $p$ a value, that is the result.
  + Go through the templates in the arguments, the last `use` first. For each, look for a value in the template's body. If there is one, that is the result.
  + Look in the templates that the theme uses for the component of $k$, the last `use` first.
]

#algorithm("Value in a body or block", takes: [a property $p$ and the body of a template or rule], gives: [a value, or nothing])[
  + Go through its rules, the last one first. If the condition holds and the block gives $p$ a value, that is the result.
  + If there is a `set` for $p$, the last one gives the result.
  + Go through its templates, the last `use` first, and look in the body of each.
]

In words: outer before inner, arguments before templates, later before earlier, and in the same place a rule before a plain value.

*`none`.* A value that is `none` counts as not given, so the next weaker one counts. A rule with `set max_lines = none` doesn't lift a limit that an argument gives; `set max_lines = 0` does, and so does `max_lines: if open { none } else { 1 }`.
This is about universal arguments and properties of built-in views. For a property that a component declares itself, `none` is a value like any other.

#error-rule("style.none", severity: "warning")[A `none` that is written out does nothing: as the value of a `set` for a universal argument or a property of a built-in view, or as such an argument when a template of the same call gives a value.]

#note[A plain argument beats every rule of a template. `Button(use Primary, background: color.danger)` looks the same under the pointer. To keep the effect, write a rule next to the argument, or give the template a parameter.]

*Arguments that stand for several properties.* In one list of arguments, one body or one block, the more specific name wins, wherever it stands. An edge or corner that a name doesn't mention gets nothing from it.

#table(
  columns: (1fr, 1.6fr),
  table.header[Name][Stronger ones],
  [`size`], [`width`, `height`],
  [`pad`], [`pad_x` and `pad_y`, and before those `pad_start`, `pad_end`, `pad_top`, `pad_bottom`],
  [`border`], [`border_x` and `border_y`, and before those `border_start`, `border_end`, `border_top`, `border_bottom`],
)

Between two sources the order above counts, not how specific a name is: `pad` in a call wins over `pad_top` of the root view. A `pad` or `radius` gives a value to all four edges or corners.

*Not by precedence.* `disabled` is true for a view if it is true for the view or for one around it. `opacity`, `scale`, `rotate` and `blur` apply to what is painted, so they act on everything inside as well, but not on a `Layer` that is written inside.

*The window.* The outermost values of the inherited properties are `color: color.text`, `font: font.body`, `text_align: .start` and `focus_ring: color.focus`. Behind all views the window is filled with `color.surface`.
At a view with a `theme`, the inherited `color`, `font` and `focus_ring` start again with these values, taken from this theme. Its background isn't painted by that alone.
A `focus_ring` that can't be seen isn't inherited (#sec("input-focus")).

*Borders.* Each edge is painted in the color and style of its own `Border`. Where two edges with different ones meet, the corner is divided along the line from the outer to the inner corner.

#example[
```mosaic
import std.ui.{Button}

template Quiet for Button {
  set background = .clear
  when hovered { set background = color.hover }
}
template Wide for Button {
  use Quiet
  set pad_x = space.xl
}
component Example {
  Button(use Wide, pad: space.sm, on click => print("")) { "Go" }
}
```
For `pad_start`: the call's `pad` gives `space.sm`, before `Wide` is asked. For `background`: neither the call nor `Wide` has a value of its own, so the rule in `Quiet` counts while the pointer is over the button, and otherwise its `set`.]

== Literals <style-literals>

Colors, distances, corners, fonts, shadows and motions belong into tokens, so that a theme can change them. A value that is written out is pointed out:

#error-rule("style.literal", severity: "warning")[A literal value is given to a property for which the module knows a token that `Plain` doesn't have, and has no `raw` in front. Tokens of `Base` don't count in a package with themes of its own, if none of them extends `Base`.]

The rule is about arguments and `set`s for `background`, `color`, `border` and its edges, `focus_ring`, `scrim`, `caret_color`, `selection_color`, `placeholder_color`, `pad` and its edges, `gap`, `line_gap`, `radius`, `font`, `shadow` and `animate`.

- An expression is #term("literal value")[a literal value] if it contains no token and no name other than those of types and functions of the standard library, and is or contains a color literal, a length other than `0px`, a duration, or a call that makes a `Color`, `Font`, `Shadow` or `Motion`.
- For `if` and `match` in an argument, this is asked of each branch, and for a `Border`, of its color only.
- `raw e` has the value of `e`. The whole expression is then left alone. `raw` in front of something that isn't a literal value is allowed.
- In an `if`, `match` or block that is the whole argument or value of a `set`, `raw` can also stand in front of the value of a branch, and of a branch in that one. Only that value is then left alone, so in `pad: if wide { raw 7px } else { 3px }` the `3px` is pointed out.

`.clear`, `.off`, `0px`, and sizes such as `width: 320px` need no `raw`. Values in a theme don't either, because this is where they belong.
