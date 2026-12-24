# Stars for others to use

At the end of this tutorial you have stars that ask for a rating, from 0 to 5 and with halves. They work with a mouse, a finger, the keyboard and a screen reader, in light and in dark, and they lie in a package that other programs can use.

Plan about an hour and a half. Three chapters of the guide help before: [State](../../docs/guide/03-state.md), [Components](../../docs/guide/05-components.md) and [Input](../../docs/guide/09-input.md).

The library already has a component `Rating`. Use that one when whole stars are enough. We build our own because it is a good way to see how the library is made: with the same language, and with nothing that you couldn't write. When you are done, compare yours with [the source of `Rating`](../../std/ui/panes.mos).

## Draw one star

Make a program and start it:

```sh
mosaic new stars
cd stars
mosaic run
```

Replace what is in `src/main.mos` with this:

```mosaic
export component App {
  Row(pad: space.xl, gap: space.sm) {
    Star(part: 0%, size: 44px)
    Star(part: 50%, size: 44px)
    Star(part: 100%, size: 44px)
  }
}

/// One star, of which `part` is filled.
draw Star(part: Ratio) {
  func paint(canvas: Canvas, size: Size) {
    let outline = outline_in(size)
    canvas.stroke_path(outline, Stroke(1.5px, color.line_strong))
    canvas.save()
    canvas.clip(Rect(0px, 0px, size.width * part, size.height))
    canvas.fill_path(outline, color.accent)
    canvas.stroke_path(outline, Stroke(1.5px, color.accent))
    canvas.restore()
  }
}

/// Ten corners around the middle, in turn far from it and near.
func outline_in(size: Size) -> Path {
  var path = Path()
  for i in 0..<10 {
    let distance = size.shortest * if i % 2 == 0 { 0.42 } else { 0.2 }
    let angle = 36deg * i - 90deg
    let corner = Point(size.width / 2 + distance * angle.cos(), size.height * 0.53 + distance * angle.sin())
    if i == 0 { path.move_to(corner) } else { path.line_to(corner) }
  }
  path.close()
  return path
}
```

You see three stars: an empty one, a half one and a full one.

`draw` makes a view that you paint yourself ([Drawing](../../docs/guide/16-drawing.md)). `outline_in` walks once around the middle, 36 degrees at a time. A corner far from the middle is a point of the star, and one near to it lies between two points.

`paint` first draws the outline in gray. Then `clip` allows paint only in the left part of the view, and the same star is painted again in color. So any part of a star can be filled, not only a half. `save` and `restore` make sure that the limit ends there.

## Put five in a row

A rating is a number, such as 4.3. A component turns it into five stars. Add it, and use it in `App`:

```mos
export component App {
  Column(pad: space.xl, gap: space.md) {
    Stars(value: 4.3)
    Stars(value: 3.5, large: true)
    Stars(value: 0.0)
  }
}

/// Shows a rating, such as the mean of many.
component Stars {
  /// From 0 to 5.
  property value: float
  /// A place of 44 px for each star instead of 20 px, which is enough for a finger.
  property large: bool = false

  Row {
    for i in 0..<5 {
      Star(part: 1x * (value - float(i)).clamp(0.0, 1.0), size: if large { 44px } else { 20px })
    }
  }
}
```

The stars have the numbers 0 to 4. Of the rating 4.3, the first star gets 4.3 less 0. That is more than a star can hold, so `clamp` makes it 1. The last one gets 4.3 less 4, which is 0.3, and is filled by about a third. `1x *` makes a `Ratio` of the number, because `part` asks for one.

`value` is a [property](../../docs/guide/05-components.md): `Stars` is told what to show, and remembers nothing. `large` has a default, so you only write it where you need it.

## Press them

Now a second component, for asking. We don't add this to `Stars`, because a list of restaurants shows many ratings and asks for none. `StarField` uses `Stars` and adds a label, a press and words. This is the whole program so far:

```mosaic
export component App {
  state food = 0.0

  Page(title: "How was your dinner?") { StarField(label: "Food", value: bind food) }
}

/// Shows a rating, such as the mean of many.
component Stars {
  /// From 0 to 5.
  property value: float
  /// A place of 44 px for each star instead of 20 px, which is enough for a finger.
  property large: bool = false

  Row {
    for i in 0..<5 {
      Star(part: 1x * (value - float(i)).clamp(0.0, 1.0), size: if large { 44px } else { 20px })
    }
  }
}

/// Asks for a rating in steps of a half.
component StarField {
  /// What is rated.
  property label: string
  /// From 0, which is no rating yet, to 5.
  property value: float
  event change(value: float)

  Column(gap: space.xs) {
    Text(label, font: font.label)
    Row(gap: space.sm) {
      Stars(
        value: value,
        large: true,
        label: label,
        cursor: .pointer,
        on click(p) => change(rating_at(p.position.x / p.view_size.width)),
      )
      Text(in_words(value), font: font.small.numeric, color: color.text_muted)
    }
  }
}

/// The rating at a place between the start of the stars and their end, rounded up to a half.
func rating_at(part: float) -> float = float((10.0 * part).ceil()) / 2.0

func in_words(value: float) -> string {
  if value == 0.0 { return "No stars yet" }
  let number = if value == value.floored() { "${value.round()}" } else { value.fixed(1) }
  return "$number of 5 stars"
}

/// One star, of which `part` is filled.
draw Star(part: Ratio) {
  func paint(canvas: Canvas, size: Size) {
    let outline = outline_in(size)
    canvas.stroke_path(outline, Stroke(1.5px, color.line_strong))
    canvas.save()
    canvas.clip(Rect(0px, 0px, size.width * part, size.height))
    canvas.fill_path(outline, color.accent)
    canvas.stroke_path(outline, Stroke(1.5px, color.accent))
    canvas.restore()
  }
}

/// Ten corners around the middle, in turn far from it and near.
func outline_in(size: Size) -> Path {
  var path = Path()
  for i in 0..<10 {
    let distance = size.shortest * if i % 2 == 0 { 0.42 } else { 0.2 }
    let angle = 36deg * i - 90deg
    let corner = Point(size.width / 2 + distance * angle.cos(), size.height * 0.53 + distance * angle.sin())
    if i == 0 { path.move_to(corner) } else { path.line_to(corner) }
  }
  path.close()
  return path
}
```

Press on the left half of the third star, and the words say "2.5 of 5 stars".

- **Who remembers the rating?** `App` does, in `food`. `StarField` only says `change(…)` when a person wants another one. With `bind food`, `App` gives the value and takes the change in one go ([Changing something for the parent](../../docs/guide/05-components.md#changing-something-for-the-parent)).
- **Where was the press?** `p.position` is a place in the view and `p.view_size` its size, so the first by the second is a part of the whole width. `rating_at` cuts this width into ten halves and rounds up: whoever presses on a half gets it.
- **Why `label: label`?** Whatever can be pressed needs a name for people who don't see it. Leave this line out, and `mosaic check` asks for it.
- **Why the words?** Between 3.5 and 4 stars there is little to see. The words say it, also to people who can't tell the two colors apart.

`Stars` declares no `label`, no `cursor` and no `click`. Every view takes these, and what you give to a component goes to the view that it consists of.

## Slide, and use keys

A finger covers the star that it presses. It should be able to slide until the words are right, and only then let go. So `drag` takes the place of `click`. Change `StarField`:

```mos
/// Asks for a rating in steps of a half. Slide to the start, or press Home, to take it back.
component StarField {
  /// What is rated.
  property label: string
  /// From 0, which is no rating yet, to 5.
  property value: float
  event change(value: float)

  /// What a finger shows until it lets go.
  state held: float? = none
  computed shown = held ?? value

  /// Asks for a rating, unless it is there already.
  func rate(to: float) {
    let rating = to.clamp(0.0, 5.0)
    if rating != value { change(rating) }
  }

  func slide(d: Drag) {
    match d.phase {
      case started | moved => held = rating_at(d.x_ratio)
      case cancelled => held = none
      case ended {
        held = none
        rate(rating_at(d.x_ratio))
      }
    }
  }

  /// Whether the key was for the stars.
  func use_key(k: Key) -> bool {
    if k.is(.home) {
      rate(0.0)
    } else if k.is(.end) {
      rate(5.0)
    } else if let number = int.parse(k.text), k.is(.character) && number <= 5 {
      rate(float(number))
    } else {
      return false
    }
    return true
  }

  Column(gap: space.xs) {
    Text(label, font: font.label)
    Row(gap: space.sm) {
      Stars(
        value: shown,
        large: true,
        label: label,
        focusable: true,
        cursor: .pointer,
        radius: radius.sm,
        on drag(d) => slide(d),
        on increment => rate(value + 0.5),
        on decrement => rate(value - 0.5),
        on key(k) => use_key(k),
      )
      Text(in_words(shown), font: font.small.numeric, color: color.text_muted)
    }
  }
}
```

A `drag` begins with the press, so a short press still works. While the finger moves, the stars follow it, but only `held` changes. The event comes once, when the finger is lifted. A program that sends the rating over the network then sends one, and not ten. `cancelled` comes when the press turns out to be something else, for example when the finger scrolls the page. Then nothing has happened.

Now put the mouse aside. With `focusable: true`, Tab leads to the stars, and a ring shows that they have the focus.

- The arrow keys give `increment` and `decrement`, half a star more or less. Screen readers send the same two, so both are done at once.
- `use_key` adds Home, End and the digits 0 to 5. It answers whether it had a use for the key. A key that it doesn't want goes on to the views around it.

There is one more reason to leave `click`. Enter on a view with the focus counts as a click in its middle. For a button that is right. Here it would give two and a half stars that nobody asked for.

## Say it in words

What does a person hear who can't see the stars? So far, that there is something called "Food". A screen reader also has to say what it is, and which value it has now. Then we write down how that should sound, as a test. Here is the whole program with both:

```mosaic
export component App {
  state food = 0.0

  Page(title: "How was your dinner?") { StarField(label: "Food", value: bind food) }
}

/// Shows a rating, such as the mean of many.
component Stars {
  /// From 0 to 5.
  property value: float
  /// A place of 44 px for each star instead of 20 px, which is enough for a finger.
  property large: bool = false

  Row(role: .image, label: in_words(value)) {
    for i in 0..<5 {
      Star(part: 1x * (value - float(i)).clamp(0.0, 1.0), size: if large { 44px } else { 20px })
    }
  }
}

/// Asks for a rating in steps of a half. Slide to the start, or press Home, to take it back.
component StarField {
  /// What is rated.
  property label: string
  /// From 0, which is no rating yet, to 5.
  property value: float
  event change(value: float)

  /// What a finger shows until it lets go.
  state held: float? = none
  computed shown = held ?? value

  /// Asks for a rating, unless it is there already.
  func rate(to: float) {
    let rating = to.clamp(0.0, 5.0)
    if rating != value { change(rating) }
  }

  func slide(d: Drag) {
    match d.phase {
      case started | moved => held = rating_at(d.x_ratio)
      case cancelled => held = none
      case ended {
        held = none
        rate(rating_at(d.x_ratio))
      }
    }
  }

  /// Whether the key was for the stars.
  func use_key(k: Key) -> bool {
    if k.is(.home) {
      rate(0.0)
    } else if k.is(.end) {
      rate(5.0)
    } else if let number = int.parse(k.text), k.is(.character) && number <= 5 {
      rate(float(number))
    } else {
      return false
    }
    return true
  }

  Column(gap: space.xs) {
    Text(label, font: font.label, hidden: true)
    Row(gap: space.sm) {
      Stars(
        value: shown,
        large: true,
        role: .slider,
        label: label,
        value_now: shown,
        value_max: 5.0,
        value_text: in_words(shown),
        focusable: true,
        cursor: .pointer,
        radius: radius.sm,
        on drag(d) => slide(d),
        on increment => rate(value + 0.5),
        on decrement => rate(value - 0.5),
        on key(k) => use_key(k),
      )
      Text(in_words(shown), font: font.small.numeric, color: color.text_muted, hidden: true)
    }
  }
}

/// The rating at a place between the start of the stars and their end, rounded up to a half.
func rating_at(part: float) -> float = float((10.0 * part).ceil()) / 2.0

func in_words(value: float) -> string {
  if value == 0.0 { return "No stars yet" }
  let number = if value == value.floored() { "${value.round()}" } else { value.fixed(1) }
  return "$number of 5 stars"
}

/// One star, of which `part` is filled.
draw Star(part: Ratio) {
  func paint(canvas: Canvas, size: Size) {
    let outline = outline_in(size)
    canvas.stroke_path(outline, Stroke(1.5px, color.line_strong))
    canvas.save()
    canvas.clip(Rect(0px, 0px, size.width * part, size.height))
    canvas.fill_path(outline, color.accent)
    canvas.stroke_path(outline, Stroke(1.5px, color.accent))
    canvas.restore()
  }
}

/// Ten corners around the middle, in turn far from it and near.
func outline_in(size: Size) -> Path {
  var path = Path()
  for i in 0..<10 {
    let distance = size.shortest * if i % 2 == 0 { 0.42 } else { 0.2 }
    let angle = 36deg * i - 90deg
    let corner = Point(size.width / 2 + distance * angle.cos(), size.height * 0.53 + distance * angle.sin())
    if i == 0 { path.move_to(corner) } else { path.line_to(corner) }
  }
  path.close()
  return path
}

test "is read aloud once, with its name and value" {
  let view = render StarField(label: "Food", value: 3.5)
  expect view.spoken == ["Food, slider, 3.5 of 5 stars"]
}

test "a press gives stars" {
  let view = render StarField(label: "Food", value: 0.0)
  view.find(.slider, "Food").click()
  expect view.events == [.change(2.5)]
}

test "a finger that slides says only where it ends" {
  let view = render StarField(label: "Food", value: 1.0)
  view.find(.slider, "Food").drag(by: Point(80px, 0px))
  view.find(.slider, "Food").drag(by: Point(-200px, 0px))
  expect view.events == [.change(4.5), .change(0.0)]
}

test "works with keys" {
  let view = render StarField(label: "Food", value: 3.0)
  view.find(.slider, "Food").focus()
  view.press(.right)
  view.press(.left)
  view.press(.end)
  view.type("4")
  expect view.events == [.change(3.5), .change(2.5), .change(5.0), .change(4.0)]
}
```

- **A role for each use.** `Stars` that only show a rating are one picture, called "4.3 of 5 stars". In `StarField` they are a slider. What you give when you use a component wins over what the component says about itself, so the same `Stars` can be both.
- **A name and a value.** `label` is the name, and `value_text` is what is read as the value. `value_now` and `value_max` say the same in numbers.
- **Not twice.** The two texts are there for the eyes. With `hidden: true` they are still seen, but no longer read, because the slider already says the same.

`view.spoken` is what a screen reader reads, one line for each thing ([For everybody](../../docs/guide/09-input.md#for-everybody)). `view.find(.slider, "Food")` finds the stars in the same way as such a person does: if your test finds them, they can too.

`click()` presses in the middle, so it gives 2.5 stars. `drag` begins in the middle as well. The stars are 220 px wide, so 80 px further is in the ninth of the ten halves.

In the last test, each key begins from 3 again, although the key before asked for something else. Nobody is there who takes the change: `value` belongs to the parent, and here the parent is the test. [Tests](../../docs/guide/14-tests.md#what-a-component-says) says more about events.

## Give the stars a color of their own

So far the stars have the color of buttons. In a form with a button they should look different, and a program should be able to choose their color. So we need a token that Mosaic doesn't have yet. Put this at the top of the file, in place of `App`:

```mos
theme StarLook {
  color {
    star: Color = if look.dark { oklch(0.8, 0.15, 85.0) } else { oklch(0.64, 0.14, 70.0) }
  }
}

app Dinner {
  title = "Dinner"
  theme = StarLook
  window Main(title: "Dinner", width: 560px, height: 640px, min_width: 320px) { Review() }
}

component Review {
  state food = 0.0

  Page(title: "How was your dinner?") { StarField(label: "Food", value: bind food) }
}
```

In `Star`, write `color.star` in the two places where `color.accent` stands.

A theme takes over everything that Mosaic's own has, and adds or changes what stands in it ([Your own theme](../../docs/guide/08-look.md#your-own-theme)). `star` has a type, because it is new. The three numbers of `oklch` are how light the color is, how strong, and its hue. In the dark, the same color has to be lighter to stand out as much, and `look.dark` says when that is.

Since this token belongs to the theme and not to the drawing, somebody else can change it later without touching your component.

## Turn them off

When the form is sent, the stars should stay but no longer change. Let `Review` ask two things, and have a button:

```mos
component Review {
  state food = 0.0
  state service = 0.0
  state is_sent = false
  computed is_ready = food > 0.0 && service > 0.0

  Page(title: "How was your dinner?") {
    Column(gap: space.xl) {
      StarField(label: "Food", value: bind food, disabled: is_sent)
      StarField(label: "Service", value: bind service, disabled: is_sent)
      if is_sent {
        Row(gap: space.sm, live: .polite) {
          Stars(value: (food + service) / 2.0)
          Text("Thank you. The kitchen will read it tonight.", fill: true)
        }
      } else {
        Row {
          Button(use Primary, disabled: !is_ready, on click => is_sent = true) { "Send" }
        }
      }
    }
  }
}
```

`disabled` is something that every view has. You didn't write a property for it, and nothing in `slide` or `use_key` has to ask for it: in a view that is disabled, no press and no key arrives, and Tab passes it by.

Only the look is still yours to decide. In `StarField`, the `Column` gets a rule, and the `Stars` get another one:

```mos
  Column(gap: space.xs, when disabled { set opacity = 50% }) {
```

```mos
        cursor: .pointer,
        radius: radius.sm,
        when disabled { set cursor = .not_allowed },
```

`live: .polite` belongs to the thanks. A screen reader reads them when they appear, without being asked. The small stars beside them are the first component again, now with the mean of both ratings.

Add a test, so that this stays:

```mos
test "nothing happens while it is disabled" {
  let view = render StarField(label: "Food", value: 3.0, disabled: true)
  expect view.find(.slider, "Food").disabled
  view.find(.slider, "Food").click()
  expect view.events.is_empty
}
```

## Promise that it fits

You don't know where others will put your stars: into a wide window, a narrow column, beside a very long word. Tests try a few cases. A `spec` makes a promise for all of them, and `mosaic prove` looks for a case that breaks it ([Specs](../../docs/guide/15-specs.md)). Write this at the end of `StarField`, behind the `Column`:

```mos
  spec {
    given self.width in 240px..7680px
    given value in 0.0..5.0
    assert fits(self)
    assert forall v in self.descendants where v.role is .slider {
      v.width >= 5 * 44px && v.height >= 44px && v.label == label && v.reachable_by_keyboard
    }
    assert color.star.contrast(color.surface) >= 3.0
    assert color.star.contrast(color.surface_raised) >= 3.0
  }
```

`given` says when the promises hold, and each `assert` is one:

1. Nothing sticks out, and no text is cut off without a sign.
2. The slider is large enough for a finger, 44 px for each star. It has a name and can be reached with the keyboard.
3. The stars stand out from the ground, with a contrast of at least 3 to 1. That is what the rules for the web (WCAG) ask of parts of controls. For its own text colors, Mosaic checks the contrast without being asked. It can't know what `star` is for, so we say it.

The first promise is broken. Five stars need 220 px. In a column of 240 px, 20 px are left for the gap and the words, and "stars" alone is wider than that. That isn't far from what a small phone has left between its margins.

The correction is one word. Where the stars and the words stand side by side, write `Flow` instead of `Row`:

```mos
    Flow(gap: space.sm) {
```

A `Flow` puts its children side by side as long as there is room, and continues on the next line when there isn't. In a wide window nothing looks different.

## Look at it in many forms

Whether something fits can be proved. Whether it is beautiful can't. For that, `explore` shows many forms of a component beside each other. It stands on its own, behind `StarField`:

```mos
explore StarField {
  vary theme.color.star in [oklch(0.64, 0.14, 70.0), oklch(0.6, 0.2, 25.0), oklch(0.55, 0.17, 295.0)]
  across value in [0.0, 3.5]
  across self.width in [240px, 480px]
}
```

`mosaic explore` makes one picture of it. `vary` lists the forms to choose from: stars in amber, red and violet. `across` lists where each of them has to look good: without a rating and with one, narrow and wide. For each form you see the edit that would make it the real one.

Nothing in your program changes, and an `explore` never becomes a part of what you ship. It can stay in the file for the next time that somebody asks how the stars would look in red.

## Give it away

Everything is in one file, and half of it is about a dinner. Others only need the stars. Move them into `src/stars.mos`, and leave the dinner in `src/main.mos`. Some things are new:

- `export` stands before `Stars`, `StarField` and `StarLook`. What isn't exported, such as `Star` and `rating_at`, stays your own business, and you can change it at any time.
- `//!` at the top describes the whole file, and `///` the thing below it. In both, an example helps more than a sentence.
- In `src/main.mos`, a theme of its own builds on yours. That is what a program that uses your stars would do.
- Two more tests: the rating stops at both ends, and the form can be sent when both ratings are there.

```toml mosaic.toml
name = "stars"
version = "1.0.0"
```

```mosaic src/stars.mos
//! Stars that show a rating from 0 to 5, and stars that ask for one.
//!
//! The filled stars have the color `color.star`. The theme `StarLook` gives it a value, so extend that one, or add the token to yours.

/// The color of filled stars, beside everything that the theme of Mosaic has.
export theme StarLook {
  color {
    star: Color = if look.dark { oklch(0.8, 0.15, 85.0) } else { oklch(0.64, 0.14, 70.0) }
  }
}

/// Shows a rating, such as the mean of many.
///
/// ```mosaic
/// Stars(value: 4.3)
/// ```
export component Stars {
  /// From 0 to 5.
  property value: float
  /// A place of 44 px for each star instead of 20 px, which is enough for a finger.
  property large: bool = false

  Row(role: .image, label: in_words(value)) {
    for i in 0..<5 {
      Star(part: 1x * (value - float(i)).clamp(0.0, 1.0), size: if large { 44px } else { 20px })
    }
  }
}

/// Asks for a rating in steps of a half. Slide to the start, or press Home, to take it back.
///
/// ```mosaic
/// StarField(label: "Food", value: bind food)
/// ```
export component StarField {
  /// What is rated.
  property label: string
  /// From 0, which is no rating yet, to 5.
  property value: float
  event change(value: float)

  /// What a finger shows until it lets go.
  state held: float? = none
  computed shown = held ?? value

  /// Asks for a rating, unless it is there already.
  func rate(to: float) {
    let rating = to.clamp(0.0, 5.0)
    if rating != value { change(rating) }
  }

  func slide(d: Drag) {
    match d.phase {
      case started | moved => held = rating_at(d.x_ratio)
      case cancelled => held = none
      case ended {
        held = none
        rate(rating_at(d.x_ratio))
      }
    }
  }

  /// Whether the key was for the stars.
  func use_key(k: Key) -> bool {
    if k.is(.home) {
      rate(0.0)
    } else if k.is(.end) {
      rate(5.0)
    } else if let number = int.parse(k.text), k.is(.character) && number <= 5 {
      rate(float(number))
    } else {
      return false
    }
    return true
  }

  Column(gap: space.xs, when disabled { set opacity = 50% }) {
    Text(label, font: font.label, hidden: true)
    Flow(gap: space.sm) {
      Stars(
        value: shown,
        large: true,
        role: .slider,
        label: label,
        value_now: shown,
        value_max: 5.0,
        value_text: in_words(shown),
        focusable: true,
        cursor: .pointer,
        radius: radius.sm,
        when disabled { set cursor = .not_allowed },
        on drag(d) => slide(d),
        on increment => rate(value + 0.5),
        on decrement => rate(value - 0.5),
        on key(k) => use_key(k),
      )
      Text(in_words(shown), font: font.small.numeric, color: color.text_muted, hidden: true)
    }
  }

  spec {
    given self.width in 240px..7680px
    given value in 0.0..5.0
    assert fits(self)
    assert forall v in self.descendants where v.role is .slider {
      v.width >= 5 * 44px && v.height >= 44px && v.label == label && v.reachable_by_keyboard
    }
    assert color.star.contrast(color.surface) >= 3.0
    assert color.star.contrast(color.surface_raised) >= 3.0
  }
}

explore StarField {
  vary theme.color.star in [oklch(0.64, 0.14, 70.0), oklch(0.6, 0.2, 25.0), oklch(0.55, 0.17, 295.0)]
  across value in [0.0, 3.5]
  across self.width in [240px, 480px]
}

/// The rating at a place between the start of the stars and their end, rounded up to a half.
func rating_at(part: float) -> float = float((10.0 * part).ceil()) / 2.0

func in_words(value: float) -> string {
  if value == 0.0 { return "No stars yet" }
  let number = if value == value.floored() { "${value.round()}" } else { value.fixed(1) }
  return "$number of 5 stars"
}

/// One star, of which `part` is filled.
draw Star(part: Ratio) {
  func paint(canvas: Canvas, size: Size) {
    let outline = outline_in(size)
    canvas.stroke_path(outline, Stroke(1.5px, color.line_strong))
    canvas.save()
    canvas.clip(Rect(0px, 0px, size.width * part, size.height))
    canvas.fill_path(outline, color.star)
    canvas.stroke_path(outline, Stroke(1.5px, color.star))
    canvas.restore()
  }
}

/// Ten corners around the middle, in turn far from it and near.
func outline_in(size: Size) -> Path {
  var path = Path()
  for i in 0..<10 {
    let distance = size.shortest * if i % 2 == 0 { 0.42 } else { 0.2 }
    let angle = 36deg * i - 90deg
    let corner = Point(size.width / 2 + distance * angle.cos(), size.height * 0.53 + distance * angle.sin())
    if i == 0 { path.move_to(corner) } else { path.line_to(corner) }
  }
  path.close()
  return path
}

test "a press gives stars" {
  let view = render StarField(label: "Food", value: 0.0)
  view.find(.slider, "Food").click()
  expect view.events == [.change(2.5)]
}

test "a finger that slides says only where it ends" {
  let view = render StarField(label: "Food", value: 1.0)
  view.find(.slider, "Food").drag(by: Point(80px, 0px))
  view.find(.slider, "Food").drag(by: Point(-200px, 0px))
  expect view.events == [.change(4.5), .change(0.0)]
}

test "works with keys" {
  let view = render StarField(label: "Food", value: 3.0)
  view.find(.slider, "Food").focus()
  view.press(.right)
  view.press(.left)
  view.press(.end)
  view.type("4")
  expect view.events == [.change(3.5), .change(2.5), .change(5.0), .change(4.0)]
}

test "stops at both ends" {
  let view = render StarField(label: "Food", value: 5.0)
  view.find(.slider, "Food").focus()
  view.press(.right)
  view.press(.end)
  expect view.events.is_empty
}

test "is read aloud once, with its name and value" {
  let view = render StarField(label: "Food", value: 3.5)
  expect view.spoken == ["Food, slider, 3.5 of 5 stars"]
}

test "nothing happens while it is disabled" {
  let view = render StarField(label: "Food", value: 3.0, disabled: true)
  expect view.find(.slider, "Food").disabled
  view.find(.slider, "Food").click()
  expect view.events.is_empty
}
```

```mosaic src/main.mos
//! A place to look at the stars: a form after a dinner. Programs that use the package don't get it.

import stars.{StarField, StarLook, Stars}

theme Bistro: StarLook {
  look {
    hue = 60.0
    accent_hue = 30.0
    tint = 1.5
  }
}

app Dinner {
  title = "Dinner"
  theme = Bistro
  window Main(title: "Dinner", width: 560px, height: 640px, min_width: 320px) { Review() }
}

component Review {
  state food = 0.0
  state service = 0.0
  state is_sent = false
  computed is_ready = food > 0.0 && service > 0.0

  Page(title: "How was your dinner?") {
    Column(gap: space.xl) {
      StarField(label: "Food", value: bind food, disabled: is_sent)
      StarField(label: "Service", value: bind service, disabled: is_sent)
      if is_sent {
        Row(gap: space.sm, live: .polite) {
          Stars(value: (food + service) / 2.0)
          Text("Thank you. The kitchen will read it tonight.", fill: true)
        }
      } else {
        Row {
          Button(use Primary, disabled: !is_ready, on click => is_sent = true) { "Send" }
        }
      }
    }
  }
}

test "sends when both are rated" {
  let view = render Review()
  expect view.find(.button, "Send").disabled
  view.find(.slider, "Food").click()
  view.find(.slider, "Service").click()
  view.find(.button, "Send").click()
  expect view.text.contains("Thank you")
  expect view.has(.image, "2.5 of 5 stars")
  expect view.find(.slider, "Food").disabled
}
```

`Bistro` changes the colors of buttons and grounds, and takes `color.star` as it is.

Now read your package as a stranger would: `mosaic docs StarField` shows your comment, the example, the properties and the event, and `mosaic outline` shows all files at a glance. What you miss there, others will miss too.

Put the folder into a repository and give the commit a tag, `v1.0.0` ([Give something away](../../docs/guide/17-packages.md#give-something-away)). Another program then names it in its `mosaic.toml`:

```toml
[dependencies]
stars = { git = "https://github.com/ana/stars", version = "1.0" }
```

It uses the stars like a file of its own. `src/main.mos` doesn't get in its way, because the `app` of a package that is used doesn't count.

```mos
import stars.{StarField, StarLook}

theme Cafe: StarLook {
  color { star = if look.dark { oklch(0.78, 0.14, 25.0) } else { oklch(0.6, 0.2, 25.0) } }
}
```

With `theme = Cafe` in its `app`, the stars of that program are red.

## Go on

- **Take a rating back with a press.** Many people press once more on the last star to take it away. In `slide`, the case `ended` can ask whether the finger has stayed where it was, with `d.offset`, and whether the rating is already there. Then it calls `rate(0.0)`. Write the test first. See [Pointer](../../docs/guide/09-input.md#pointer).
- **Show what a press would give.** While the mouse is above the stars, they could already be filled up to it. `on pointer_move` tells you where it is and `on hover` when it has gone, and `held` has shown you how to keep a value for a while. See [Pointer](../../docs/guide/09-input.md#pointer).
- **Other languages.** "3.5 of 5 stars" is English. Give both components a property `words: (float) -> string = in_words`, and use it wherever `in_words` stands now. A program can then bring its own sentences. See [Components](../../docs/guide/05-components.md).
