//! `token`, `theme`, `template`, `style`, `asset` and `text`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    warning(
        "asset.font",
        "The font may be missing",
        "The theme names a font that doesn't come with the program, so it is only shown where it happens to be installed. Put the file of the font into the folder `fonts` beside `mosaic.toml`, or use one that is always there, such as `system`.",
        r#"
import std.ui.{Base}

theme Office: Base {
  font { title = Font(family: "Garamont", size: 28px, line: 34px) }
}
"#,
        r#"
import std.ui.{Base}

theme Office: Base {
  font { title = Font(family: "system", size: 28px, line: 34px) }
}
"#,
    ),
    error(
        "motion.part",
        "A motion is for a part of a view, not for one property",
        "`Motions` has a motion for each of four parts: `place` for where a view is painted, `size` for what layout works with, `color` for what it is filled and drawn with, and `opacity`. What belongs to one part moves together, because it is seen as one change. The motion without a name is for all parts that aren't named. A `Motion` by itself is the same for all of them.",
        r#"
import std.style.{Motions}
import std.ui.{Base}

component Panel {
  Box(animate: Motions(motion.settle, background: motion.quick), background: color.surface) { "One" }
}
"#,
        r#"
import std.style.{Motions}
import std.ui.{Base}

component Panel {
  Box(animate: Motions(motion.settle, color: motion.quick), background: color.surface) { "One" }
}
"#,
    ),
    error(
        "style.condition",
        "This is only known in a `when`",
        "Whether the pointer is over a view, or the view is pressed or has the focus, is only known to the rules of its look: `when hovered { set background = color.hover }`. For anything else, listen to the event and keep a state.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save(), opacity: if hovered { 80% } else { 100% }) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save(), when hovered { set opacity = 80% }) { "Save" }
}
"#,
    ),
    warning(
        "style.gap",
        "A `gap` can't be below 0",
        "The space between children counts as 0 where it is below 0, so they don't overlap. Those that should, such as faces, stand in boxes that are narrower than they are: a face of 40px in a `Box` with a `width` of 28px sticks out by 12px, below the next one. For the last one, `pad_end` makes room. In a `Column`, the same goes for the `height`. Only a `Layer` can have a `gap` below 0, and lies over its view then.",
        r#"
import std.ui.{Avatar}

component Faces {
  property names: List<string>
  Row(gap: -12px) {
    for name in names key name { Avatar(name, diameter: 40px) }
  }
}
"#,
        r#"
import std.ui.{Avatar}

component Faces {
  property names: List<string>
  Row(pad_end: space.md) {
    for name in names key name { Box(width: 28px) { Avatar(name, diameter: 40px) } }
  }
}
"#,
    ),
    error(
        "style.limit",
        "A limit isn't a share of the free space",
        "`min_width`, `max_width`, `min_height` and `max_height` are a length, a percentage of the parent, or `.hug` for the size of the content. What takes the space that is left is `width: .fill` or `fill: true`, and a limit beside it says how far that may go.",
        r#"
component Page {
  Text("Hi", min_width: .fill)
}
"#,
        r#"
component Page {
  Text("Hi", width: .fill, min_width: 50%)
}
"#,
    ),
    warning(
        "style.literal",
        "A fixed value where the theme has one",
        "Colors, space, fonts, radii, shadows and motion come from the theme, so that everything fits together and can be changed in one place. Take the token that comes closest. If the value is meant exactly so, write `raw` in front.",
        r#"
import std.ui.{Base}

component Note {
  Text("Hi", pad: 13px, color: color.text_muted)
}
"#,
        r#"
import std.ui.{Base}

component Note {
  Column { Text("Hi", pad: space.md); Text("Hi", pad: raw 13px) }
}
"#,
    ),
    warning(
        "style.never",
        "The rule can never apply",
        "The condition of the `when` can't hold, by itself or together with the one of a `when` around it. So the rule does nothing. Correct the condition, or leave the rule out.",
        r#"
import std.ui.{Base}

component Panel {
  Column(width: .fill, when self.width < 600px {
    set gap = space.sm
    when self.width >= 900px { set gap = space.lg }
  }) { Text("One"); Text("Two") }
}
"#,
        r#"
import std.ui.{Base}

component Panel {
  Column(
    width: .fill,
    when self.width < 600px { set gap = space.sm },
    when self.width >= 900px { set gap = space.lg },
  ) { Text("One"); Text("Two") }
}
"#,
    ),
    warning(
        "style.none",
        "`none` gives no value",
        "Where the value of an argument that every view has, or of a property of a built-in view, is `none`, it counts as not given. So a `set` to `none` does nothing: what an argument or a template says still counts. `max_lines` has `0` for any number of lines. For others, write the condition where the value is given, as in `focus_group: if open { none } else { .vertical }`.",
        r#"
component Story {
  property text: string
  property open: bool = false
  Text(text, max_lines: 3, when open { set max_lines = none })
}
"#,
        r#"
component Story {
  property text: string
  property open: bool = false
  Text(text, max_lines: 3, when open { set max_lines = 0 })
}
"#,
    ),
    warning(
        "style.overridden",
        "The rule never has an effect",
        "Whenever this `set` holds, a stronger one gives the same property another value. Of two rules that hold, the later one wins. So write the general rule first, and the more special one after it.",
        r#"
import std.ui.{Button}

template Calm for Button {
  when hovered && focused { set opacity = 100% }
  when hovered { set opacity = 80% }
}
"#,
        r#"
import std.ui.{Button}

template Calm for Button {
  when hovered { set opacity = 80% }
  when hovered && focused { set opacity = 100% }
}
"#,
    ),
    warning(
        "style.own_name",
        "The name means something of the component, and not the view",
        "In a `when`, `hovered`, `pressed` and `focused` ask the view. But a name of the component comes first, as everywhere. So with a state called `hovered`, the rule follows that state, and the pointer does nothing. Give the state a name of its own.",
        r#"
component Tip {
  state hovered = false
  Text("Hi", when hovered { set opacity = 80% }, on click => hovered = !hovered)
}
"#,
        r#"
component Tip {
  state open = false
  Text("Hi", when hovered || open { set opacity = 80% }, on click => open = !open)
}
"#,
    ),
    error(
        "style.rule_property",
        "The pointer can only change the look",
        "A rule about `hovered`, `pressed`, `focused` and the like changes arguments that every view has. It can't change a property of the component, because the code of the component would then depend on the pointer.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save(), when hovered { set busy = true }) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save(), when hovered { set opacity = 80% }) { "Save" }
}
"#,
    ),
    error(
        "template.cycle",
        "The template uses itself",
        "A template takes over the settings of those that it uses, so it can't use itself, directly or through others.",
        r#"
import std.ui.{Button}

template Calm for Button {
  use Quiet
}

template Quiet for Button {
  use Calm
  set opacity = 80%
}
"#,
        r#"
import std.ui.{Button}

template Calm for Button {
  use Quiet
}

template Quiet for Button {
  set opacity = 80%
}
"#,
    ),
    error(
        "template.duplicate",
        "Two templates have the same name",
        "Templates for different components may share a name, but not those for the same one.",
        r#"
import std.ui.{Button}

template Calm for Button { set opacity = 80% }
template Calm for Button { set background = color.surface }
"#,
        r#"
import std.ui.{Button}

template Calm for Button {
  set opacity = 80%
  set background = color.surface
}
"#,
    ),
    error(
        "template.property",
        "The template can't set this",
        "`set` changes a property of the component that the template is for, or an argument that every view has, and the value has its type.",
        r#"
import std.ui.{Button}

template Calm for Button {
  set colour = color.text_muted
}
"#,
        r#"
import std.ui.{Button}

template Calm for Button {
  set color = color.text_muted
}
"#,
    ),
    error(
        "template.unknown",
        "There is no such template for this component",
        "`use` names a template for this component or for `View`, or a gesture. A template for another component doesn't count.",
        r#"
import std.ui.{Button}

template Calm for Button { set opacity = 80% }

component Note {
  Text("Hi", use Calm)
}
"#,
        r#"
template Calm for View { set opacity = 80% }

component Note {
  Text("Hi", use Calm)
}
"#,
    ),
    error(
        "text.children",
        "This can't stand in a `Text`",
        "A `Text` holds strings, `Span`s, and components whose outermost view is a `Span`, which flow together as one text. A `Span` stands nowhere else. To put a picture next to a text, use a `Row`.",
        r#"
component Saved {
  Text { Icon(.check); "Saved" }
}
"#,
        r#"
import std.ui.{Base}

component Saved {
  Row(gap: space.sm) { Icon(.check); Text("Saved") }
}
"#,
    ),
    error(
        "theme.contrast",
        "The text is hard to read",
        "A color named `on_x` is for text on `x`, and the `text` colors and those of the group `code` are for text on the surfaces. Each pair needs enough contrast to be read by nearly everyone: 4.5 to 1. The message names the nearest color that has enough.",
        r#"
import std.ui.{Base}

theme Sun: Base {
  color {
    accent = #ffd84d
    on_accent = #ffffff
  }
}
"#,
        r#"
import std.ui.{Base}

theme Sun: Base {
  color {
    accent = #ffd84d
    on_accent = #3d2f00
  }
}
"#,
    ),
    warning(
        "theme.contrast_used",
        "A color of the library is hard to read on the theme's ground",
        "A component of the standard library that the program shows uses a color that the theme doesn't give, and it has too little contrast on `surface` of the theme. Such a color is the one of `Base`, which was chosen for another ground. Give it a value, or let the theme extend `Base`, so that it gives all colors that the library uses.",
        r#"
import std.ui.{EmptyState}

theme Clay {
  color {
    surface = #c8c0a0
    text = #1c1a14
    focus = #1c1a14
  }
}

component Inbox { EmptyState(title: "No messages", text: "They come in here") }

app Mail {
  theme = Clay
  window Main(title: "Mail") { Inbox() }
}
"#,
        r#"
import std.ui.{EmptyState}

theme Clay {
  color {
    surface = #c8c0a0
    text = #1c1a14
    text_muted = #3d3a2e
    focus = #1c1a14
  }
}

component Inbox { EmptyState(title: "No messages", text: "They come in here") }

app Mail {
  theme = Clay
  window Main(title: "Mail") { Inbox() }
}
"#,
    ),
    error(
        "theme.cycle",
        "The token needs its own value",
        "Tokens may be made from others in any order, but not in a circle. The message shows the way around.",
        r#"
import std.ui.{Base}

theme Wide: Base {
  space {
    md = space.lg * 0.5
    lg = space.md * 2
  }
}

component Note { Text("Hi", pad: space.md, theme: Wide) }
"#,
        r#"
import std.ui.{Base}

theme Wide: Base {
  space {
    md = 16px
    lg = space.md * 2
  }
}

component Note { Text("Hi", pad: space.md, theme: Wide) }
"#,
    ),
    error(
        "theme.duplicate_token",
        "The token gets two values",
        "A theme gives every token one value. Another value for the dark form is an `if look.dark { … } else { … }`, or stands in a theme that extends this one.",
        r#"
import std.ui.{Base}

theme Wide: Base {
  space {
    md = 16px
    md = 20px
  }
}
"#,
        r#"
import std.ui.{Base}

theme Wide: Base {
  space { md = 20px }
}
"#,
    ),
    warning(
        "theme.high_contrast",
        "This is hard to read for people who want more contrast",
        "People can ask their system for more contrast, and the library has stronger colors for them. A color that a theme sets itself stays as it is, and may not go together with these. Give it another value there, with `if look.high_contrast { … } else { … }`. For everybody else the colors are right.",
        r#"
import std.ui.{Base}

theme Harbor: Base {
  look { dark = true }
  color { on_accent = #ffffff }
}

component Boats {
  Column(theme: Harbor) { Text("Boats") }
}
"#,
        r#"
import std.ui.{Base}

theme Harbor: Base {
  look { dark = true }
  color { on_accent = if look.high_contrast { #101010 } else { #ffffff } }
}

component Boats {
  Column(theme: Harbor) { Text("Boats") }
}
"#,
    ),
    error(
        "theme.missing_token",
        "A theme lacks a token that is used",
        "The library's themes know the tokens of the library. A token of your own needs a value in each of your themes that the program uses. Extend the theme that has it, or name that theme in the `app`.",
        r#"
theme Sea {
  color { brand = #0a5f7a }
}

component Logo { Text("Mosaic", color: color.brand) }

app Mosaic {
  window Main(title: "Mosaic") { Logo() }
}
"#,
        r#"
theme Sea {
  color { brand = #0a5f7a }
}

component Logo { Text("Mosaic", color: color.brand) }

app Mosaic {
  theme = Sea
  window Main(title: "Mosaic") { Logo() }
}
"#,
    ),
    error(
        "theme.lost_tokens",
        "A theme inside of another one loses what that one says",
        "`theme:` puts a whole theme in force. What only the theme around it says doesn't hold in it, so a color or a size would silently be the standard one there. Let the theme for the part extend the one around it, or say all of it in one theme. A theme that gives all of that itself loses nothing, and neither do `Base` and `Base.dark` of the library. The same holds for `Card(theme: Loud)` if the root view of `Card` has a theme itself, because the one of the use takes its place.",
        r#"
import std.ui.{Base}

theme Loud: Base { color { accent = #a02020 } }
theme Roomy: Base { space { md = 40px } }

component Page {
  Column(theme: Loud) {
    Column(theme: Roomy) { Text("Hello", color: color.accent) }
  }
}
"#,
        r#"
import std.ui.{Base}

theme Loud: Base { color { accent = #a02020 } }
theme Roomy: Loud { space { md = 40px } }

component Page {
  Column(theme: Loud) {
    Column(theme: Roomy) { Text("Hello", color: color.accent) }
  }
}
"#,
    ),
    warning(
        "theme.not_dark",
        "The theme for the dark is a light one",
        "`dark_theme` and `terminal_dark_theme` are shown where dark colors are asked for. A theme is light unless it says `look { dark = true }`, or extends one that does. Without it, every color that the theme doesn't set itself has its light form. An app without a `dark_theme` gets the dark form of its own theme.",
        r#"
import std.ui.{Base}

theme Night: Base {
  look { hue = 260.0 }
}

component Hello { Text("Hello") }

app Greeter {
  dark_theme = Night
  window Main(title: "Hello") { Hello() }
}
"#,
        r#"
import std.ui.{Base}

theme Night: Base {
  look { hue = 260.0, dark = true }
}

component Hello { Text("Hello") }

app Greeter {
  dark_theme = Night
  window Main(title: "Hello") { Hello() }
}
"#,
    ),
    error(
        "theme.pair",
        "There is no color for what this stands on",
        "A color named `on_x` is for text on the color `x`, so `x` has to be there. Add it, or give the color another name.",
        r#"
theme Sea {
  color { on_brand = #ffffff }
}
"#,
        r#"
theme Sea {
  color {
    brand = #0a5f7a
    on_brand = #ffffff
  }
}
"#,
    ),
    error(
        "token.no_theme",
        "There is no theme here",
        "The value of a token depends on where a view stands, because themes can change on the way. Constants and services stand nowhere. Read the token in the component.",
        r#"
import std.ui.{Base}

service marks {
  func tint(urgent: bool) -> Color = if urgent { color.danger } else { color.text }
}
"#,
        r#"
import std.ui.{Base}

func tint(urgent: bool) -> Color = if urgent { color.danger } else { color.text }
"#,
    ),
    error(
        "token.unknown",
        "The theme has no such token",
        "The group has no token with this name. The message suggests one that is close. To add one, give it a value in your theme.",
        r#"
import std.ui.{Base}

component Note {
  Text("Hi", color: color.text_mutted)
}
"#,
        r#"
import std.ui.{Base}

component Note {
  Text("Hi", color: color.text_muted)
}
"#,
    ),
];
