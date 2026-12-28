# Motion, completed

What designers draw for interfaces today, and what phones do by themselves, written in a line or two. **Everything here is designed, and nothing is built.** It answers [additions.md](additions.md) 17 (to be designed, 4) and 18 (to be designed, 8 to 10), and the entries 28, 30, 73, 74 and 99 of [`local/ports.md`](../work/local/ports.md). What isn't said here stays as it is in chapter 9 of the specification.

[Five programs](#five-programs) · [The rules in one page](#the-rules-in-one-page) · [1 Parts](#1-a-motion-for-each-part) · [2 Loops](#2-loops) · [3 Coming and going](#3-coming-and-going) · [4 One after another](#4-one-after-another) · [5 Drawings, layouts, numbers](#5-own-drawings-layouts-and-numbers) · [6 Fingers](#6-the-speed-of-a-finger) · [7 Shared views](#7-shared-views-on-their-way) · [8 Scrolling](#8-scrolling-as-the-clock) · [9 Colors](#9-colors-that-run) · [10 Less motion](#10-less-motion) · [11 Tests](#11-tests-that-look-at-a-moment) · [12 Targets](#12-what-each-target-does) · [13 What is appended](#13-what-is-appended) · [14 Prover](#14-specs-and-the-prover) · [15 Messages](#15-messages) · [16 Tests of the runtimes](#16-tests-of-the-runtimes) · [17 Order](#17-order-and-size) · [Decisions](#decisions-to-look-at) · [Left out](#what-is-left-out)

## Five programs

New words are `Motions`, `loop`, `Loop`, `stagger`, `runs`, `numbers`, `landing`, `CountingText`, and `after` and `length` of a motion. Everything else exists or is decided in [additions.md](additions.md).

### A stack of toasts

A toast comes from below the edge. Its place is slow, its opacity quick, and it can be thrown away.

```mosaic
import std.style.{Motions}
import std.ui.{Base}

component ToastCard {
  property text: string
  /// 0 is in front.
  property index: int
  event close()
  state pushed = 0px
  state held = false

  Row(
    z: -index,
    pad: space.lg,
    radius: radius.lg,
    background: color.surface,
    shadow: shadow.lg,
    offset_x: pushed,
    offset_y: -14px * index,
    scale: 1.0 - 0.05 * float(index),
    opacity: if index < 3 { 100% } else { 0% },
    animate: if held { .instant } else { Motions(motion.settle, opacity: motion.quick) },
    enter: Transition(offset_y: 100%, runs: .with_parent),
    exit: Transition(
      opacity: 0%,
      offset_x: if pushed > 0px { 100% } else { 0% },
      motion: motion.settle,
      runs: .with_parent,
    ),
    drag_axis: .horizontal,
    on drag(d) {
      held = d.phase is .started | .moved
      if held {
        pushed = max(d.offset.x, 0px)
      } else if d.phase is .ended && d.landing.x > d.size.width / 2 {
        close()
      } else {
        pushed = 0px
      }
    },
  ) { text }
}
```

Today this takes two boxes inside each other, a state `arrived` with `await clock.frame()`, and a speed computed by hand ([`sonner/src/card.mos`](../../examples/ports/sonner/src/card.mos)).

### A card that becomes a page

```mosaic
import std.ui.{Photo}

component PhotoCard {
  property photo: Photo
  consume router
  Column(
    role: .button,
    label: photo.title,
    radius: radius.lg,
    background: color.surface,
    clip: true,
    shared: "card ${photo.id}",
    on click => router.push("/photo/${photo.id}"),
  ) {
    Image(photo.picture, label: .decorative, width: .fill, height: 160px, shared: "picture ${photo.id}")
    Text(photo.title, font: font.label, pad: space.md, shared: "title ${photo.id}")
  }
}

component PhotoPage {
  property photo: Photo
  Column(size: .fill, background: color.surface, shared: "card ${photo.id}") {
    Image(photo.picture, label: photo.title, width: .fill, height: 420px, shared: "picture ${photo.id}")
    Column(pad: space.xl, gap: space.md, stagger: 40ms) {
      Text(photo.title, font: font.display, shared: "title ${photo.id}")
      Text(photo.story, enter: .slide_up)
      Text(photo.place, color: color.text_muted, enter: .slide_up)
    }
  }
}
```

The card leaves its list, so the scroll doesn't cut it. The picture is cropped anew at every size. The title grows as letters grow, never wider than high. Going back in the middle turns around in the middle.

### A ring and a number that count up

```mosaic
import std.drawing.{Canvas, Size, Stroke}
import std.style.{spring}
import std.ui.{Base}

const from_zero = Transition(numbers: 0%, motion: spring(60.0, 20.0), runs: .in_sight)

draw Ring(share: Ratio, ink: Color, track: Color) {
  func paint(canvas: Canvas, size: Size) {
    let radius = size.width / 2 - 7px
    canvas.stroke_circle(size.center, radius: radius, stroke: Stroke(14px, track))
    canvas.arc(size.center, radius: radius, start: -90deg, sweep: 360deg * share, stroke: Stroke(14px, ink, cap: .round))
  }
}

component Goal {
  property steps: float
  Box(size: 180px, align: .center) {
    Ring(
      share: 1x * (steps / 8000.0),
      ink: color.accent,
      track: color.line,
      size: 100%,
      animate: motion.settle,
      enter: from_zero,
    )
    CountingText(steps, font: font.title, animate: motion.settle, enter: from_zero)
  }
}
```

Both start at 0 when somebody sees them, and move on when `steps` changes. There is no loop over `clock.frame()`, and `steps` has its final value at once.

### A row pushed out of a list

```mosaic
import std.style.{Motions}
import std.ui.{Base}

component CartRow {
  property name: string
  event remove()
  state pushed = 0px
  state held = false

  Row(
    role: .list_item,
    label: name,
    pad: space.lg,
    background: color.surface,
    offset_x: pushed,
    animate: if held { .instant } else { motion.settle },
    exit: Transition(
      offset_x: -100%,
      collapse: true,
      motion: Motions(motion.settle, size: motion.settle.after(150ms)),
    ),
    drag_axis: .horizontal,
    on drag(d) {
      held = d.phase is .started | .moved
      if held {
        pushed = min(d.offset.x, 0px)
      } else if d.phase is .ended && d.landing.x < -d.size.width / 2 {
        remove()
      } else {
        pushed = 0px
      }
    },
  ) { name }
}
```

Let go, the row flies on as fast as the finger was. 150ms later the others close the gap. Today: a gesture that measures speed, and `clock.sleep(250ms)` before `remove()` ([`jetsnack/src/swiping.mos`](../../examples/ports/jetsnack/src/swiping.mos)).

### A page that shows itself bit by bit

```mosaic
import std.style.{linear}
import std.ui.{Card}

const glow = gradient([#ff5f6d, #ffc371, #47cacc, #ff5f6d], angle: 90deg, repeats: .forever)

component Landing {
  event start()
  Scroll(fill: true) {
    Column(pad: space.xl, gap: space.xl) {
      Column(stagger: 80ms, gap: space.md) {
        Text("Plan a week in a minute", font: font.display, color: glow, width: .hug, enter: .slide_up)
        Text("Everybody sees the same plan.", enter: .slide_up)
        Button(
          border: Border(glow, width: 2px),
          loop: Loop(run: [0%, 100%], motion: linear(4s)),
          enter: .slide_up,
          on click => start(),
        ) { "Start" }
      }
      Image(asset("week.png"), label: "A week", enter: Transition(scale: 0.85, runs: .by_scroll))
      Grid(columns: 3, gap: space.lg, stagger: 60ms) {
        for title in ["Share", "Repeat", "Print"] key title {
          Card(enter: .slide_up.with(runs: .in_sight)) { title }
        }
      }
    }
  }
}
```

The top comes line by line, color runs along the border of the button, the picture grows while it is scrolled into sight, and the cards come one after another once somebody sees them.

## The rules in one page

You say what is true. Motion is only in what is painted: cells, handlers and assertions never see it.

| What happens | What you write | Its clock |
| --- | --- | --- |
| Something changes | `animate` | time |
| A view comes or goes | `enter`, `exit` | time; with `runs`, being seen, or the scroll |
| Something never stops, or plays a few times | `loop` | time |
| One thing is in two places | `shared` | time |
| Several start together | `stagger` on what holds them; `.after(…)` for one | time |
| A finger lets go | nothing: a spring takes over the speed | time |
| A drawing of one's own | `animate` for its arguments, a parameter `time` for what never stops | time |

**How they add up.** Each number of a view is worked out in this order, so all of them can run at once:

1. its own value, on the way that `animate` gives it,
2. with `enter` or `exit`: opacity and scale multiplied, offset and rotation added,
3. with `loop`: in the same way,
4. with the distance to its old place, for `animate` among siblings and for `shared`.

**The parts.** Everything that moves belongs to one of four parts. That is all there is to remember for `Motions`:

| Part | What belongs to it |
| --- | --- |
| `place` | `offset_x`, `offset_y`, `scale`, `rotate`, the way to another place among siblings, the way of `shared`, the position of a `Scroll`; place, turn and size of an object in 3D |
| `size` | `width`, `height` and their limits, `pad`, `gap`, `line_gap`, the widths of borders, `radius`, `collapse`, the size on the way of `shared`; the arguments of a `draw`, a `layout` and a `CountingText`, except colors |
| `color` | `background`, `color`, the color of borders, `shadow`; colors and paints that a `draw` or a `layout` gets, and those of a material |
| `opacity` | `opacity`, `blur`, `backdrop_blur` |

`size` is for sizes that the program sets. A size that changes because the content did changes at once, as today: [left out](#what-is-left-out).

## 1 A motion for each part

```mosaic
animate: motion.quick                                          // everything, as today
animate: Motions(motion.settle, color: motion.quick)           // colors quick, the rest settles
enter: Transition(opacity: 0%, scale: 0.9, motion: Motions(place: spring(300.0, 18.0), opacity: motion.quick))
```

```mosaic
export struct Motions {
  /// For the parts that aren't named.
  all: Motion? = none
  place: Motion? = none
  size: Motion? = none
  color: Motion? = none
  opacity: Motion? = none

  const instant: Motions = Motions(.instant)
  /// The same, but every part starts later.
  func after(delay: Duration) -> Motions
}
```

1. `animate` has the type `Motions`, and `Transition.motion` the type `Motions?`. The list of conversions gets `Motion → Motions`, which is `Motions(v)`. So everything written today keeps its meaning. `Motions` has static functions `curve` and `spring` with the parameters of the cases of `Motion`, so `.instant`, `.curve(…)` and `.spring(…)` work in both.
2. A part without a motion takes `all`. Without `all`, it is what counts when nothing is written: `.instant` for `animate`, `motion.enter` or `motion.exit` for a transition.
3. **When things change in the middle**, each part goes by the rule of today, for itself: the new motion starts at the value that is shown, a spring keeps the speed of each number, and a motion that runs isn't changed by a new `animate`.
4. The checker writes `Motions(m)` for a `Motion`, as it writes a `Border` for a `Color`: the IR has no conversion of its own for it. For `animate` it takes one with the same motion for all parts apart again, so a token stays a token in a style, and a program with one motion compiles to what it did before. `motion.settle` and the other tokens of the library stay a `Motion`.
5. A theme can hold them: `motion { toast: Motions = Motions(spring(300.0, 30.0), opacity: ease(200ms)) }`.

`Motion` gets three things:

- `.after(d)`: the same motion with `d` more delay. `Transition.after(d)` adds as well now; until today it replaced the delay.
- `.length: Duration`: from the start to the end, with the delay. For a spring, the time until less than 0.001 of the way is left, for good. `.instant` has 0ms. It is written in Mosaic, in `std/core/style.mos`: the functions that it needs give the same bits on every target, so no generator has to know it.
- A case `steps(count: int, duration: Duration, delay: Duration = 0ms)`, with a function `steps(8, 800ms)` like `linear(…)`: `p(t) = floor(count · t / duration) / count`, and 1 at the end. With `count < 1` it is `.instant`. It has no speed to hand on.

**Rejected.** A motion for each property, as in CSS and Framer: 30 names, and half of the lists forget one, so `background` and `border_color` drift apart. Four parts are what people mean. Material has two kinds of motions, too: springs for what moves in space, and others for color and fading.

## 2 Loops

A `loop` goes through a list of looks again and again. No code of the program runs.

```mosaic
// A bar of a spinner, from strong to faint, then at once strong again. Each bar is at another place of the round
Box(background: color.text, loop: Loop(opacity: [100%, 15%], motion: linear(1.2s), delay: 100ms * i - 1.2s))
// Turning, and turning in eight steps
Icon(.loader_circle, loop: Loop(rotate: [0deg, 360deg], motion: linear(900ms)))
Icon(.loader, loop: Loop(rotate: [0deg, 360deg], motion: steps(8, 800ms)))
// Breathing: there and back is written as it is
Box(loop: Loop(opacity: [100%, 45%, 100%], motion: ease_in_out(900ms)))
// A field that shakes each time the password was wrong
TextInput(label: "Password", loop: Loop(offset_x: [0px, -8px, 8px, -4px, 0px], motion: ease(60ms), again: attempts))
// A line of news, written twice, that runs through and stands still while somebody points at it
Row(loop: Loop(offset_x: [0%, -50%], motion: linear(30s), paused: self.hovered || self.focused)) { … }
```

```mosaic
import std.style.{Motion}

export struct Loop {
  /// How each value gets to the next one.
  motion: Motion
  opacity: List<Ratio> = []
  /// A part in `%` is of the view itself.
  offset_x: List<Distance> = []
  offset_y: List<Distance> = []
  scale: List<float> = []
  rotate: List<deg> = []
  /// How far the colors of gradients have run.
  run: List<Ratio> = []
  /// Before it starts. Below 0, it is as if it had started earlier.
  delay: Duration = 0ms
  /// How many rounds it plays. `none` is without end.
  times: int? = none
  /// Plays when this number changes, and not before.
  again: int? = none
  /// Stands still, and goes on from there.
  paused: bool = false
}
```

1. `loop: Loop? = none` is an argument of every view. It starts in the first frame of the view, also on a new screen.
2. `motion` is for each way from one value to the next. With `n` values there are `n - 1` ways, and one round takes `n - 1` times the `length` of the motion. A `delay` in the motion is a pause before each way. The same value twice is a pause as long as a way.
3. After the last value comes the first, at once. To come back gently, write the first value at the end.
4. The values are added to the view's own or multiplied with them, as in a transition: `[100%, 15%]` on a view with `opacity: 50%` goes from 50% to 7.5%.
5. A list that is shorter stays at its last value until the round is over. An empty one changes nothing. One value alone is a look that stands.
6. `delay`: before it has passed, the view has the first values. With `delay: -300ms`, it begins as if 300ms were over.
7. `times: n` plays `n` rounds, and then the view has its own look.
8. With `again`, nothing plays when the view comes. Whenever the number changes, `times` rounds play, or one if there is no `times`. If it changes while they play, the round that runs is finished, and then they begin anew. Several changes in one round are one.
9. `paused: true` stops the time of this loop, and `false` lets it go on from there. What moves for longer than 5s beside something to read needs this ([WCAG 2.2.2](https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide)).
10. If `loop` gets another value, apart from `again` and `paused`, it starts anew with its `delay`. If it becomes `none`, the numbers go from where they are to the view's own, with the motions of `animate`.
11. If a round takes no time, or no list has two values, it doesn't run.
12. Nothing is worked out while nobody can see the view. It goes on where it would be by then.

**What goes away.** `Transition.repeats`: it always ended at the usual look, so nothing could go from strong to faint, and a view that came gently couldn't also pulse. The checker rewrites the five places that use it. `Repeat` stays, for [gradients](#9-colors-that-run).

**Rejected.** `from` and `to` with a flag for back and forth: a list says both, and a shake too. Percentages for each value, as in CSS: a pause is a value written twice. A function that starts it, as `animate()` in Framer: `again` is a number that the program has anyway.

## 3 Coming and going

`Transition` loses `repeats` and `with_parent`, gets two fields, and `Distance` and `Motions` as types:

```mosaic
import std.style.{Motions}

export struct Transition {
  opacity: Ratio = 100%
  offset_x: Distance = 0px
  offset_y: Distance = 0px
  scale: float = 1.0
  rotate: deg = 0deg
  collapse: bool = false
  /// How much of its value each number has that a `draw`, a `layout` or a `CountingText` gets.
  numbers: Ratio = 100%
  motion: Motions? = none
  delay: Duration = 0ms
  /// What makes it run.
  runs: Cue = .alone
}

export enum Cue {
  /// When this view comes or goes, and not everything around it with it.
  case alone
  /// Also when it comes or goes together with its surroundings.
  case with_parent
  /// `enter` only: as soon as somebody can see it.
  case in_sight
  /// The scroll moves it, not the time.
  case by_scroll
}
```

1. **Parts in `%` are of the view itself**: `offset_y: 100%` is once its own height, whatever that is. So a sheet needs no `420px`, and a row leaves by `-100%`. Everything in a transition says how the view differs from itself. (`offset_x: 50%` as an argument of a view stays a part of the parent, [additions.md](additions.md) 4.) The size is that of the moment, so it is right after a change of the window too.
2. `.alone` and `.with_parent` are what `with_parent: false` and `true` were. `.in_sight` and `.by_scroll` are in [8](#8-scrolling-as-the-clock).
3. **What leaves goes on.** An `exit` starts at the look of the moment and, if it is a spring, at the speed of the moment: that of `animate`, of an `enter` that wasn't over, or of a finger ([6](#6-the-speed-of-a-finger)). The `offset_x` of the view and that of the `exit` are one movement for this.
4. **What turns around doesn't wait.** If a view leaves while its `enter` still runs, or comes back while its `exit` does, `delay`, `after` and `stagger` don't count.
5. **`numbers: 0%`** lets a ring and a number start from 0. Every number that [can move](#5-own-drawings-layouts-and-numbers) and that the call names is multiplied, also in a list and in a `Point`; colors, and parameters left at their defaults, stay. In an `exit` it is where they end. It belongs to the part `size` and needs no `animate`.
6. `collapse` belongs to the part `size`. So a row can fly out first and close its gap later. A view that waits for its `size` keeps its room meanwhile.
7. The view is gone when its last part is at its end.
8. `exit` is worked out once more when the view leaves, with the states as they are then ([additions.md](additions.md) 18). So a toast knows which way it was pushed.
9. The `scale` of a `Layer` keeps its corner or edge at its anchor still ([additions.md](additions.md) 19). So `enter: .grow` lets a menu grow out of its button, also when it opens upwards.

## 4 One after another

**Several views: `stagger`** on what holds them.

```mosaic
Column(stagger: 40ms) {
  for hit in hits key hit.id { Row(enter: .slide_up, exit: .fade) { hit.title } }
}
```

1. **Who takes turns.** `stagger: Duration = 0ms` is an argument of every view. Go inwards from it: on each way, the first view whose `enter` starts in this frame takes a turn, in the order in which they are written. The first one starts at once, the second one `stagger` later, and so on, each with its own `delay` added. The same holds for `exit`, counted by itself.
2. **It also runs when the container itself comes.** For the views that take turns, `.alone` counts as `.with_parent` when they enter: whoever writes `stagger` wants to see it. What is inside of them follows the usual rules. It doesn't hold for `exit`: a page that goes doesn't wait for its lines.
3. **Only views that can be seen count.** The others are at their usual look at once, or gone at once with `exit`. So a row that is added alone, at place 50, doesn't wait.
4. **Nobody waits longer than 1s** because of a `stagger`. What would come later comes then, all together.
5. A `stagger` inside another one takes one turn of the outer one, and its views count on from there.
6. A negative `stagger` counts as 0ms. Views that change places move together, as today.

**One view after another: `after` and `length`.** A motion knows how long it takes, so no event and no timer is needed:

```mosaic
// The old text fades first, then the new one comes
Box {
  match step {
    case name => NameStep(exit: .fade, enter: .fade.after(motion.exit.length))
    case address => AddressStep(exit: .fade, enter: .fade.after(motion.exit.length))
  }
}
```

If something changes in the middle, everything turns around from where it is. A chain of callbacks waits for an end that never comes.

**Rejected.** `.after(30ms * index)`, as the guide shows today: a row that is added at place 50 waits 1.5s. `when: "beforeChildren"` and `mode="wait"` of Framer: two words with rules of their own for a delay. A timeline as in After Effects or GSAP: it owns the views from outside, so it breaks when one isn't there.

## 5 Own drawings, layouts and numbers

**`animate` moves the arguments** of a call of a `draw` or a `layout`, as it moves the engine's own.

1. These arguments move: `float`, `float32`, `Ratio`, `px`, `deg`, `Color`, `Paint`, `Point`, `Size`, and a `List` of one of them if it has as many items as before. All others, `int` too, have their new value at once, in the first frame of the motion.
2. They mix by the table of chapter 9. `paint`, `pixel` and `arrange` get the numbers of the moment. The program sees nothing: the state behind has its final value.
3. A spring that swings goes a little beyond both ends, so `share` can be 103% for a moment. If the type of a parameter has a condition and the number between doesn't fulfill it, the function gets the new value instead. With `type Share = Ratio where self >= 0% && self <= 100%`, a `share: Share` is never more.
4. A `layout` with moving arguments is laid out in every frame, like a view whose `width` moves. What only paints should be a `draw`.
5. If the call is the outermost view of a component, the `animate` given to the component counts, as for every argument.

**`time`, for what never stops.** `paint` and `pixel` can take one more parameter, the last:

```mosaic
import std.drawing.{Point, Size}

draw Aurora(low: Color, high: Color) {
  func pixel(at: Point, size: Size, time: Duration) -> Color {
    let x = at.x / size.width
    let wave = (x * 6.0 + time / 1s).sin() * 0.1
    return low.mix(high, 1x * (at.y / size.height + wave).clamp(0.0, 1.0))
  }
}
```

It is the time since the view came. A `draw` with it is painted in every frame in which somebody can see it, and only then. In a test and with less motion it is 0s, so 0s should be a good picture. A program that has a clock of its own, such as a player, goes on passing it as an argument. A `layout` has no `time`.

**A number that counts: `CountingText`**

```mosaic
export intrinsic component CountingText {
  property value: float
  /// How it writes a number. It is also asked for the numbers between.
  property format: (float) -> string = n => n.fixed(0)
}
```

1. It is a `Text` with `format(value)`, with the arguments of a `Text`, one line, and digits of equal width. With `animate`, or an `enter` with `numbers`, it paints `format` of the number on its way.
2. It takes the room of the final text from the beginning, so nothing around it moves. A longer text on the way sticks out, as `text_align` says.
3. Its text for tests, specs and assistive technology is the final one. Nobody hears 40 numbers.
4. `format` is pure. The checker says so where it isn't.

**Rejected.** A value that moves, as `animateFloatAsState` in Compose or `Animatable` in SwiftUI: then code could read half-finished numbers, a test would depend on the time, and a component would run again in each frame. Numbers inside of any `Text`: a string has no way between two values.

## 6 The speed of a finger

Nothing to write. `animate: if held { .instant } else { motion.settle }` is all, as in chapter 9.

1. If a value was changed with `.instant` during the last 100ms, it has a speed: the distance between the first and the last value that it was given in that time, divided by the time from the first of them until now. A single change has none, so a jump is not a throw. A finger that rested before it was lifted has almost none.
2. A spring that starts then starts with this speed. A curve starts as always: it can't have a speed. So what follows a finger ends with a spring such as `motion.settle`, also in its `exit`.
3. This holds for every number that moves, whoever changed it: a drag, a gesture, a wheel, a loop over `clock.frame()`. The speed is that of the value, not of the finger. If the view follows a finger only half as far, it is half as fast.
4. It holds for `animate`, for `exit` and for `shared`. More than 30,000 per second counts as 30,000.

**`Drag.landing: Point`** is where the movement would come to rest if it slid on like a page that was flicked: `offset + velocity · 0.5s`. `d.landing.x > d.size.width / 2` is true for a slow push over the middle and for a short quick flick. Pages go to the nearest one, and at most one further:

```mosaic
let pages_on = (d.landing.x / d.size.width).round().clamp(-1, 1)
page = (page - pages_on).clamp(0, pages.count - 1)
```

0.5s is how long the speed of a page still carries it on Apple's systems, where it loses 0.2% each millisecond. It is the same number on all targets, because a decision must not depend on the system.

**Rejected.** A word for it, as in Framer and Compose: it is forgotten in most programs, and then every throw stops for a moment. SwiftUI takes the speed over by itself since 2023, but only from its own gestures. A minimum speed and a minimum distance in place of `landing`: two numbers for each program to choose.

## 7 Shared views on their way

Two views with the same name in `shared` are one thing in two places. New is: both may be there, nothing is stretched, and no scroll cuts what leaves it.

**Which two are linked.**

1. As today: one goes, and in the same frame another one with its name comes.
2. **New: one comes while another one with its name is there.** This is a page in a `Layer` over its list. The newer one travels from the place of the older one. As long as it is there, the older one keeps its box and its state, but isn't painted and is [`inert`](additions.md#17-what-five-translated-programs-asked-for): nobody can press it, focus it or hear it, and `find` doesn't find it. If it had the focus, the newer one gets it, if it can, and gives it back. When the newer one goes, the older one travels back. So `if router.path != address { … }` around a card isn't needed any more.
3. **A name with nothing worked out in it**, such as `"line"` in a component `Tabs`, is one thing in each of the `Tabs`. So rule 2 doesn't hold between two views that come from the same place in the program: the line of the `Tabs` in a dialog doesn't take the line of those behind it. `"card ${id}"` is the same thing wherever it stands.
4. Of several, the nearest one is linked: the one whose first common parent with the new view is deepest, and of equal ones the last one made. So two `Tabs` that change in the same frame each keep their line. (Today it is the last one removed, wherever it was.)
5. If the older place can't be seen, because it is scrolled away or in a part that isn't shown, nothing is linked: `enter` and `exit` run as for any other view. The same if one of the boxes has no size.
6. If it turns around in the middle, or a third one comes, it travels on from where the thing is now, with its speed. Of three, the last one made is there.

**What it looks like.** The box goes from the old rectangle to the new one: its middle with the part `place` of the new view's `animate`, its width and height with `size`. A part that is `.instant` takes `motion.settle`. On the way:

| What | How |
| --- | --- |
| Background, border, corners, shadow, `color`, `opacity` | They go from the old values to the new ones, as if the one view had changed. A corner of 12px is round at every size, a border has its width |
| A `Text` to a `Text` | The letters of the new one, with its lines, larger or smaller by one factor: from the ratio of the two font sizes to 1. The first line starts on the baseline of the old one, and is held where `text_align` says. If the characters or the lines differ, the old text fades out while the new one fades in, both by the same factor |
| An `Image` to an `Image` | The new picture fills the box of the moment by its `fit`. So it is cropped differently, never stretched. Until it is loaded, the old picture fills the box, by the new `fit` and also after the way is over; then the new one fades in with the part `opacity` |
| An `Icon`, a `draw` | Drawn for the size of the moment |
| What is inside and not shared itself | Laid out once, for the end. Painted from the top start corner, larger or smaller by one factor: the width of the moment by the final one. The old contents fade out, the new ones fade in, with the part `opacity`. The box cuts both |
| What is inside and shared | Travels by itself, in front of what it is in |

**Where it is painted.** At the place of the new view in the tree, as today: what comes later covers it, and a `Scroll` around both places cuts it. **It is lifted only if it has to leave something:** if a `Scroll`, a view with `clip` or a `Layer` is around one of the two places and not around the other. Then:

- It is in front of everything in its window. If one of the places is in a layer, it is in front of this layer too, and if both are, of both. Layers in front of that stay in front, so a toast is never covered.
- The opacity, scale and offsets of the views around it don't count, and nothing cuts it, with one exception. If its old or its new place is partly out of sight, each side of it is cut by a length that goes from what is cut there to what is cut here, with the progress of `size`, between 0 and 1. So nothing jumps at the start or the end, and what is completely visible in both places is never cut in between.

A pill that slides behind the words of a switch therefore only needs its own option to be painted first:

```mosaic
for option in options key option {
  let here = option == chosen
  Box(z: if here { -1 } else { 0 }, role: .radio, label: option, checked: here, on click => chosen = option) {
    if here { Box(background: color.accent_soft, radius: radius.sm, shared: "pill") }
    Text(option, pad: space.sm)
  }
}
```

**What else holds.** The new view is there from the first frame: it can be pressed where it is painted, has its focus and state, and its place in the layout is kept empty. If its place moves meanwhile, because a page scrolls, the end of the way moves along. The rest of the new page uses `enter` with `.with_parent`, or a `stagger`.

**Rejected.** A container that has to be put around both, as `SharedTransitionLayout` in Compose, or `LayoutGroup` in Framer to keep two lists of tabs apart: the name and its place in the program are enough. `matchedGeometryEffect` of SwiftUI changes only the frame, so texts wrap anew all the time; Compose recommends the scaling for texts, and so do we. Lifting always: a pill would cover the words, and a toast would be covered. The View Transitions of browsers: they show pictures of the old and the new page, which can't be pressed and jump to the end when interrupted.

## 8 Scrolling as the clock

**`runs: .in_sight`** for an `enter`: it waits until somebody can see the view.

1. The view has the look of the transition until a quarter of its area is visible, or until it fills a quarter of the window. Then it runs, once. It doesn't run back. It also runs when something in it gets the focus, and everything that waits is at its usual look when the page is printed.
2. What counts is its box at rest, cut by all scrolls and clips around it. The layout has its room from the beginning, and search, focus and assistive technology find it.
3. If it is visible in the first frame, it runs then.
4. With a `stagger` around it, those that come into sight in the same frame take their turns.
5. In a lazy list, an item that was removed and comes again is new, and runs again.

**`runs: .by_scroll`**: the scroll is the clock, and back is back.

1. `enter`: the progress is 0 when the view touches the edge where it comes in, at the end of the visible part, and 1 when all of it is inside, or when it fills the visible part. `exit`: 0 when it touches the edge at the start, 1 when nothing of it is left. In between it has its usual look.
2. It is about the innermost `Scroll` around the view, along its axis (the vertical one with `.both`), and about the box at rest. `sticky` doesn't count.
3. The progress is even. `motion`, `delay` and `numbers` mean nothing here, and a `stagger` doesn't count it.
4. The view has no `exit` of its own then: removed, it is gone at once.
5. Without a `Scroll` around it, or if everything fits, it has its usual look. Something at the very start of the content is inside already, and something at the very end reaches 1 only if there is room below it.

**Everything else that depends on the scroll is an expression**, as it is today: a header that shrinks from 240px to 64px, a picture that goes half as fast, a line that shows how far somebody has read.

```mosaic
state position: ScrollPosition = .start
…
Scroll(position: bind position, fill: true) { … }
Box(height: max(240px - position.offset.y, 64px), background: color.surface)
Box(height: 3px, width: position.progress, background: color.accent)
```

This runs a handler for each step of the scroll, also on the web. For simple expressions the compiler could make a scroll timeline of CSS later, without a change for programs.

**Rejected.** A place in the scroll for each look, as `animation-range` in CSS or `useTransform` in Framer: with positions, `clamp` says it already. A function that gets a number for the edge, as `scrollTransition` of SwiftUI: `enter` and `exit` are the words for the two edges.

## 9 Colors that run

1. **`Border.color`, `Stroke.color`, and the `color` of a `Text` or an `Icon`** can be a `Paint`, such as a `gradient`. So can the `color` of a component whose outermost view is always one of these, such as `Heading`. Everywhere else `color` is one color, because it is inherited, and a gradient never is.
2. The gradient lies
   - for a border, over the box with its border, so it runs around all sides. If only one edge has it, one sees the strip at this edge;
   - for a `Text`, over its box without the `pad`. A short title in a wide column shows only the first colors; with `width: .hug` it shows all;
   - for an `Icon`, over its box.
3. Lines under and through a text have the color of the first stop. A `Span` has one color, and one with a color of its own keeps it. An emoji becomes a shape filled with the gradient.
4. `linear`, `radial` and `conic` get `repeats: Repeat = .once`, and so does `gradient(…)`. Before the first and after the last stop: `.once` keeps the color of the end, `.forever` begins again, `.back_and_forth` turns back. The length is that from the first stop to the last one. If that is 0, it is `.once`.
5. Two paints mix if they also have the same `repeats`. A `Color` and a gradient mix: the color counts as a gradient with this color at each stop. The same holds for `background`. (Until now this jumped.)
6. **`run`** in a `Loop` moves the colors of all gradients that the view itself sets, in its background, border and color. With `run: 100%`, they look as before: a `conic` one has turned once, a repeating one has moved on by its length, or by twice of it with `.back_and_forth`. For `.once`, it is one length too, and the color at the end follows: `[-100%, 100%]` lets a light band come in at one side and go out at the other.

```mosaic
// A light that goes over a text while something is being worked out
const shine = gradient([#7a7a85, #ffffff, #7a7a85], angle: 90deg)
Text("Thinking…", color: shine, width: .hug, loop: Loop(run: [-100%, 100%], motion: linear(1.6s)))
```

A border with a gradient is always `.solid`. A picture as a color or border works too, because it is a `Paint`; it doesn't run.

**Rejected.** A gradient that is inherited: nobody could say whether it lies over the parent or over each text. An angle that the program changes: code in every frame. A component `GlowBorder`: the next wish is a text. Modes named after CSS or Skia (`TileMode.Mirror`): `Repeat` has the three words already.

## 10 Less motion

While `reduced_motion` is on, one sentence holds: **only opacity changes gradually, everything else has its final value at once.** For what is new:

| What | With less motion |
| --- | --- |
| Parts | Only `opacity` counts, without blur |
| `loop` | Only its `opacity` runs. The other lists, and `run`, stand at the view's own look |
| `enter`, `exit`, `.in_sight` | Only their opacity. `collapse` and `numbers` at once |
| `stagger` | 0ms: all fade together |
| `shared` | Nothing travels. `enter` and `exit` run like any others |
| `.by_scroll` | The usual look, always |
| Arguments of a `draw` or `layout`, `CountingText`, the speed of a finger | The final value at once |
| `time` | 0s |

That the opacity of a loop goes on is new: until now nothing repeated. Then a `Skeleton` still breathes, and `Spinner` says `if reduced_motion { Loop(opacity: [100%, 35%, 100%], …) }`. A sign that stands still looks as if the program were stuck.

## 11 Tests that look at a moment

As today, motion takes no time in a test, and loops stand at the view's own look. A test that wants to see it says so. `Cart` shows the rows of the fourth program in a list:

```mosaic
import std.drawing.{Point}
import std.test.{TestClock}

test "a row that is thrown flies on" {
  let clock = TestClock()
  let view = render Cart() with { clock, motion: true } at (390px, 844px)
  let row = view.find(.list_item, "Tea")
  row.drag(by: Point(-120px, 0px), over: 80ms)
  clock.advance(48ms)
  expect row.shown.box.x < -150px
  expect view.matches_picture("row-in-the-middle")
  view.settle()
  expect !view.has(.list_item, "Tea")
}
```

1. `motion: true` in `with` needs a `clock` that the test can move. **Time passes only in `clock.advance`, `drag(over:)` and `settle`.** There is a frame every 16ms and one at the end, and timers of the program run between them in the order of their times. So results are the same on every machine. Everywhere else, a motion that isn't over doesn't count as a reason for a frame: "run until idle" of chapter 19 would never end otherwise. Views that repeat their motion get a frame only at the end of an `advance`: where they are follows from the time alone, and a spinner would make each `advance(1h)` render 225,000 frames. `test.motion` says where the clock is missing, or isn't a `TestClock`. It may stand after the `with` of the test itself.
2. `found.shown: Shown` is what is painted now: `box: Rect` in the window with every offset, scale and way in it (the box around it, if it is turned), `opacity: Ratio` multiplied with all around it, `scale: float`, `rotate: deg`. `bounds` stays the box at rest; conditions about widths hold there as they do at the moment, because to know what they are at rest would take a layout for each one that depends on another. A view that is leaving is still found by a `Found` that the test already has, but not by `find`.
3. `view.settle()` lets time pass until nothing moves except loops and `time`. After 10s the test fails with `test.waits` and names what still moves.
4. `drag(by:, over: Duration = 0ms)`: the finger takes this long, in even steps, and is lifted at the end. With `0ms` it has no speed.
5. `view.matches_picture` paints the moment.

## 12 What each target does

`mosaic_scene` has the meaning: the interpreter, native programs, the terminal and `.exact` on the web use it. The DOM backend must show the same (see [16](#16-tests-of-the-runtimes)).

**Scene.** Everything is in `src/motion/`.

- `values.rs`: `motion_of(ix, PropId::Animate)` becomes `motion_of(ix, part)`, and `PropId::part()` in the ABI says which one. `Going` in `comings.rs` runs one `Flight` for each part that has another motion, instead of one.
- A new file `loops.rs`. It takes over what `comings.rs` does for `repeats`, and gives an `Extra`, which gets `run`.
- `Extra` is worked out for `by_scroll` after layout and after each scroll, from a list of the views that have it. It needs no frame of its own.
- Stagger: all that starts in a frame is known in `after_layout`. For each view that starts, go up to the first container with a `stagger`; if another view that starts lies between, it takes no turn. Sort by tree order, leave out what can't be seen, add the delays.
- Speed: a view with `animate` that got a value with `.instant` keeps a small `input::Track` for this property until 100ms have passed. A view without `animate` or `exit` keeps nothing.
- Shared: `Gone` in `places.rs` also gets the parents, for rule 4, and a map from each name to the views that have it, for rule 2. The older view gets the flag of `inert` and isn't painted. A way has a rectangle and corners in place of `stretch`: the painter paints a plate (background, border, corners, shadow for the box of the moment), old contents, new contents. It does this at the place in the tree, or for lifted ones at the end of their window or layer; hit tests ask in the same order.
- Gradients: the four border colors and `Color` take a `Color` or a `Paint`, as `Background` does in `look.rs`. `Color` hands on only a color; a paint stays at its node.
- Arguments: `Scene::set_moving(node, &[Moving])` gives the values of a call, as numbers, colors and paints. They get tracks like properties. `Canvas::moved()` and `ArrangeCx::moved()` give those of the moment, in the same order. `Scene::set_ticking(node)` asks for a frame while the node can be seen, and `Canvas::time()` gives its age.

**Native C.** Nothing but handing over. The generated `paint` copies its arguments, puts the moved values in, and runs the code of today. The compiler knows from the call whether an `animate`, or an `enter` or `exit` with `numbers`, can be there. If not, it generates what it does today.

**Terminal.** The same scene in cells: offsets, sizes and ways are rounded to cells when painted. `scale` has no effect. `rotate` turns loading icons, arrows and chevrons by choosing another character, as today, so a `loop` with it turns a `Spinner`. Opacity and colors mix with what is behind. A gradient gives each cell the color of its middle. A `Text` that travels has one size, so its place moves and its color changes. A terminal without true color counts as `reduced_motion`, as today.

**Web.** What comes out, and what it costs in script. The sizes are goals, compressed, to be measured when built:

| What | Script |
| --- | --- |
| Parts of `animate`, constant loops, `paused` by hover or focus, gradients, `.with_parent` and `stagger` on the first screen | none |
| `.by_scroll` | none in Chrome 115, Safari 26 and Firefox 159; 0.4 kB in others, loaded only there |
| A `loop` that depends on a state, with `again`, `times` or an end | 0.3 kB |
| `.in_sight` | 0.3 kB |
| `stagger` for views that come later | 0.1 kB more in `motion.js` |
| Speed of a finger | 0.3 kB |
| Moving arguments, `time`, `CountingText` | 0.7 kB |
| `shared` | about 1 kB more than today |

*Parts.* One declaration. The one for `all` comes first, later ones win:

```css
.a{transition:all .33s linear(0,.0465,…,1),background .12s cubic-bezier(.16,1,.3,1),border-color .12s cubic-bezier(.16,1,.3,1),color .12s cubic-bezier(.16,1,.3,1),box-shadow .12s cubic-bezier(.16,1,.3,1)}
```

*Everything that comes, goes and loops* uses `translate`, `rotate` and `scale`, and no longer `transform`, with `animation-composition:add` or `composite:'add'`. Then offsets and angles add and scales multiply, as the rules say, and a view that turns still comes from below (both tried). The code in `css/motion.rs` that takes the rotation of the view back out of the way goes. The product of opacities goes through `--fade`, as today.

*Loops.* The easing of a frame counts until the next one, which is exactly "a motion for each way". Pauses and springs are frames and `linear(…)` too:

```css
@keyframes b{0%{opacity:1}50%{opacity:.45}100%{opacity:1}}
.b{animation:b 1.8s cubic-bezier(.65,0,.35,1) infinite}
@media(prefers-reduced-motion:no-preference){.c{animation:c .9s linear infinite}}   /* rotate */
.n:hover,.n:focus-within{animation-play-state:paused}                              /* paused: self.hovered || self.focused */
```

A negative `delay` is `animation-delay:-300ms`. A loop that is taken away jumps in CSS (tried), and one that plays `again` has to be started. These two go through the script.

*Stagger.* `animation-delay:min(var(--i)*80ms,1s)`, with `style="--i:2"` in the HTML of the first screen. When a page is made in advance nobody knows what will be visible, so all count there. `sibling-index()` isn't in all browsers that we support, and counts siblings and not views that enter. For later ones, `playNow` in `motion.js` already has all that start in a frame.

*In sight.* The page has the normal animation, so without a script everything is there. When the script starts, it sets the animations of all views that aren't in sight to 0 and pauses them. An `IntersectionObserver` or a `focusin` lets them play, and `beforeprint` finishes them all.

*By scroll.*

```css
@media(prefers-reduced-motion:no-preference){
.d{animation:d 1s linear both;animation-timeline:view();animation-range:entry}}
```

For an `exit`: `forwards` and `exit`. The duration means nothing but must not be 0 in Firefox. `clip` is `overflow:clip`, which is no scroll container, so `view()` finds the right one. Browsers without it get the same rule with `animation-play-state:paused;animation-delay:calc(var(--p)*-1s)`, and the script sets `--p` (tried). So there is one set of frames.

*Gradients.*

```css
@property --run{syntax:"<number>";inherits:false;initial-value:0}
.e{position:relative;border:2px solid transparent}
.e::before{content:"";position:absolute;inset:-2px;padding:2px;border-radius:inherit;pointer-events:none;
  background:conic-gradient(from calc(45deg + var(--run)*360deg),…);animation:run 4s linear infinite;
  mask:linear-gradient(#000 0 0) content-box exclude,linear-gradient(#000 0 0)}
.t{background:linear-gradient(90deg,…) content-box;background-clip:text;color:transparent}
.i{background:linear-gradient(90deg,…);mask:url("data:image/svg+xml,…") center/100% no-repeat}
```

- `--run` isn't inherited, so its animation stands at each box that uses it: at `::before` for the border, at the element for the background.
- One edge: `padding` and `inset` only at this edge.
- These need one more element: a border with a gradient on an `Image`, a `TextInput`, a `Scroll` or a view with `clip`, because `::before` would be missing, cut away or scrolled away there. The element is around the view and holds the ring (tried with a `Scroll`; `ViewCss::around` exists). And a `Text` with a gradient and a `background` of its own.
- `background-clip:border-area` would do without the mask, but Firefox [doesn't have it](https://caniuse.com/wf-background-clip-border-area). Two backgrounds with `padding-box` and `border-box` fail over a background that lets something through.
- `.forever` is `repeating-linear-gradient`. For `.back_and_forth` the stops stand there twice, the second time turned around. A linear gradient that runs has `calc(20% + var(--run)*80%)` at its stops.
- CSS doesn't mix two gradients (tried). If a gradient changes under `animate`, its angle and the colors and places of its stops become registered properties, `@property --c0{syntax:"<color>";…}`, which the transition for `all` or `background` names. This repairs `background` too, which jumps on the web today although chapter 9 says that it mixes.

*Moving arguments.* No mathematics in the script: the browser has it. Two animations without an effect are the clock:

```js
const clock = canvas.animate(null, { duration, easing, delay, fill: 'both' })   // easing: 'linear(…)' or 'cubic-bezier(…)'
clock.effect.getComputedTiming().progress                                         // in each frame; 1.3 when a spring swings (tried)
```

One gives how much of the way is done, the other how far each unit of speed has moved a number, as `Moment` in `curve.rs`. So a list of 200 numbers needs two animations and not 200. For a `pixel` function, the numbers are uniforms. A `layout` arranges in the frame, a `CountingText` sets its text; its element has the final text invisibly inside for its width, and the moving one is `aria-hidden`.

*Speed.* The compiler marks views whose `animate` depends on a state. For them the script remembers the values of the last 100ms and gives the first `transitionrun` after it the speed, with what `speedAlong` does today for interrupted springs.

*Shared.* One way for both cases (all of it tried): an empty copy of the new element keeps the place in the layout, and the element itself leaves the flow, moves with `translate`, and really changes its `width` and `height`.

- Not lifted: `position:absolute` in its parent. The parents up to the common one get `.way>*{isolation:isolate}` for this time. Otherwise the browser paints what moves in front of everything that stands, and the order isn't that of the tree.
- Lifted: `popover="manual"` and `position:fixed`, as a carried view does ([additions.md](additions.md) 12). It isn't cut by the scroll, the opacity of its surroundings doesn't touch it, it keeps the focus and can be pressed on its way. Layers in front of it are hidden and shown again in the same step. They keep their focus, their scroll and their running animations; only `toggle` events come, which the script doesn't use. This is also how `z` of a `Layer` orders them, and it needs what [additions.md](additions.md) 17 has decided: a modal layer isn't a `<dialog>` with `showModal`.

A box with contents is painted by three elements: a plate, which is a copy without contents; the new contents and the old ones, with `scale`, `clip-path` and `opacity`. An `<img>` changes its real size, and `object-fit` crops it. A text only gets `translate` and `scale`. An `Icon` with `shared` always has the form of two elements, `<div>` and `<svg>`, because an `<svg>` can't be a popover. All frames are computed at the start, about 30 points each, so nothing runs in between. When the window changes its size, all travellers land at once.

**How much it costs when it runs.** Opacity, `translate`, `scale`, `rotate` and `clip-path` don't need layout or painting on the web. `size`, `color`, `run` and the plate do, for this one view. The skill says: move `place` and `opacity`, and `size` only where neighbors must follow.

## 13 What is appended

Numbers are in compiled programs: append, never reorder. `MOS_INTERFACE` goes up by one.

| Where | New |
| --- | --- |
| `PropId` | `Loop` (Loop, Meaning), `Stagger` (F32 in ms, Meaning), `SharedAt` (I32, Meaning): the place in the program of a `shared` name with nothing worked out in it, 0 for any other |
| Kinds of old properties | The four border colors and `Color` go from `Color` to `Paint`, whose first case is a color, so a plain one costs what it does today. `Animate` holds a `Motion` or a `Motions`. No second property for one thing: rules, tokens, tracks and mixing work as they are |
| `PropId::part()` | `Place`, `Size`, `Color`, `Opacity`, for each property with `animatable`. A test demands one |
| `ValueKind` | `Loop` |
| `mosaic_abi` enums | `Cue`: `alone` 0, `with_parent` 1, `in_sight` 2, `by_scroll` 3. `Repeat` stays as it is |
| `mosaic_ir` | `Ty` and constants of `Motions`, `Loop`, `Cue`; `Motion.steps`; in a call of a `draw` or `layout`, `moving: Vec<ParamId>`, empty if nothing can move them; in a `draw`, `wants_time: bool`; the intrinsic `CountingText` |
| `mosaic.h`, types | `mos_motion` gets the case `MOS_MOTION_STEPS`. In `mos_transition`, `with_parent` becomes `uint8_t runs`, `repeats` goes, `motion` becomes a `mos_motions`, and `offset_x_part`, `offset_y_part` and `numbers` come. `mos_paint` gets `uint8_t repeats` for the three gradients, `mos_stroke` a `mos_paint` in place of its color. New: `mos_motions`, `mos_loop`, `mos_moving { uint8_t kind; union { double number; mos_color color; mos_paint paint; } as; }` |
| `mosaic.h`, functions | `mos_set_motions`, `mos_set_loop`, `mos_node_moving(node, const mos_moving *, count)`, `mos_node_ticking(node)`, `mos_canvas_moved(canvas) -> const mos_moving *`, `mos_canvas_time(canvas)`, `mos_limits_moved(node)` for `arrange`, `mos_node_counting(node, mos_str (*text)(void *cx, double value), void *cx)` |
| `mosaic_scene` | `set_moving`, `set_ticking`, `shown(node)`, `is_moving()`. `Host` gets `counting(node, value) -> String` with a default |
| Library | `Motions`, `Loop`, `Cue`, `Shown`, `CountingText`; `landing` is a `computed` of `Drag` and needs nothing below |
| Specification | Chapter 9: the section on motion. Chapter 4: one line in the conversions. Chapter 11: the parameter `time`. Chapter 13: speed and `landing`. Chapter 19: `motion: true`, `shown`, `settle`, `over`. The appendix of properties: a column with the part |

Grammar: nothing changes. All of it are arguments, structs and enums.

**One typing rule is new.** An argument `color` takes a `Paint` like `background` does. After the types are known, the checker looks at each one that isn't a plain `Color`: the view must be a `Text` or an `Icon`, or a component whose outermost views are all one of these. The passes in `comps/rules` go through the outermost views already.

## 14 Specs and the prover

Assertions are about rest, as [proving.md](proving.md) says. So the prover ignores `animate`, `enter`, `exit`, `loop`, `stagger` and `runs`, and all of these give the same proof with and without them. What is new to it:

1. **Numbers between.** In `paint`, `pixel`, `arrange` and `format` of a call that can move, each moving argument is any finite number of its type that fulfills the type's condition, and not only one that the program gives. A list has the same length as given. This is only about whether the function can stop the program. Boxes are still those of the final values.
2. **`contrast`** of a text with a gradient is the least that any place of it can have. For two neighboring stops each channel lies between those of the two, so the brightness lies between that of the lowest and that of the highest channels. The stops themselves are the examples that are replayed.
3. **`CountingText`** has the text `format(value)`, and its width.
4. **An older view with the same `shared` name** (rule 2 in [7](#7-shared-views-on-their-way)) keeps its box and counts as one with `opacity: 0%` and `inert: true`.
5. What travels overlaps others. No assertion sees it.

## 15 Messages

Errors stop the build. Each has the fix in brackets as an edit.

| Code | When, and what it says |
| --- | --- |
| `motion.repeats` (error) | `repeats` in a `Transition`: "A transition runs once. What goes on and on is a `loop`." [`loop: Loop(rotate: [0deg, 360deg], motion: linear(900ms))`, made from the look; with `.back_and_forth`, the look stands in the middle] |
| `motion.with_parent` (error) | "`with_parent: true` is now `runs: .with_parent`." [that] |
| `motion.part` (error) | `Motions(background: …)`: "`background` belongs to the part `color`. The parts are `place`, `size`, `color` and `opacity`." [`color:`]. The same for all properties that move, and for `Motion(…)` with named parts |
| `motion.numbers` (error) | `numbers` on another view: "A `Box` has no numbers to count. `numbers` is for a `draw`, a `layout` and `CountingText`." [removed; on a `Text`, a hint to `CountingText`] |
| `motion.in_sight` (error) | `.in_sight` or `.by_scroll` with `collapse`: "The view has no size before it runs, so it can never come into sight. Use `opacity` or `scale`." `.in_sight` in an `exit`: "Only `enter` can wait to be seen." |
| `style.color_gradient` (error) | A gradient for the `color` of another view: "A gradient colors one text or one icon. Give it to the `Text`." For a `Span`: "A part of a text has one color. A gradient goes on the whole `Text`." |
| `test.motion` (error) | `motion: true` without a `TestClock`: "To look at a moment, the test has to move the time." [`let clock = TestClock()`, `with { clock, motion: true }`] |
| `motion.loop_values` (warning) | Lists that differ in length: "`opacity` has 2 values and `offset_x` has 3. After its last one, `opacity` stays at 15%." [the value written once more]. Only lists with one value: "A loop needs two values or more to go from one to the next." |
| `motion.loop_time` (warning) | A constant `motion` that takes no time: "This loop has no time to run in. Give its `motion` a duration." |
| `motion.loop_end` (warning) | With `times` or `again`, the last value isn't the usual one: "After the last round the view jumps from 8px to 0px. Add `0px` at the end." [that] |
| `motion.by_scroll` (warning) | `motion`, `delay` or `numbers` with `.by_scroll`: "The scroll moves it, so `motion` has no effect." [removed]. While running in development, without a `Scroll` around it: "There is no `Scroll` around this view, so it always has its usual look." |
| `motion.stagger` (warning) | Nothing inside has an `enter` or `exit`: "`stagger` lets views come and go one after another, but no view in here has `enter` or `exit`." |
| `motion.index_delay` (warning) | `.after(30ms * index)` or such a `delay` on the `enter` of a view in a `for`: "A view that is added alone at place 50 would wait 1.5s. `stagger` counts only those that come together." [`stagger: 30ms` on the container] |
| `motion.nothing_moves` (warning) | `animate` on a call of a `draw` or `layout` without a parameter that can move, and with nothing else that changes: "`count` is an `int`, which changes at once. As a `float` it would move." |
| `motion.shared_twice` (warning, in development) | Two views with one name are made in the same frame, except where rule 3 in [7](#7-shared-views-on-their-way) keeps them apart: "Two views are called "card 7". Only the first one is linked. Add what tells them apart, such as the list they are in." |
| `motion.clock` (warning, `--strict`) | A loop over `clock.frame()` that only writes a state that goes into a `draw`: "This runs code in every frame. `animate` moves the arguments of `Ring` by itself, and `paint` can have a parameter `time`." |
| `style.border_paint` (warning) | A gradient with `style: .dashed` or `.dotted`: "A border with a gradient is one line without gaps." |
| `layout.function` | Gets one more sentence: "`paint` and `pixel` can have `time: Duration` as their last parameter. `arrange` can't." |

Words from elsewhere lead here: `transition`, `animation`, `keyframes`, `whileInView`, `staggerChildren`, `layoutId`, `matchedGeometryEffect`, `animateFloatAsState`, `withAnimation`, `borderImage`, `velocity:` in a spring. Each names the word that does it.

## 16 Tests of the runtimes

These find real mistakes. The first ten run on random programs with random changes at random moments, with a fixed seed.

1. **The end is right.** After `settle`, the picture is the same, pixel by pixel, as without motion. This is the most important one. It finds tracks that are never cleaned up.
2. **Nothing jumps.** From one frame to one that is 1ms later, no shown number changes by more than its speed allows, whatever is interrupted. Changes with `.instant` and jumps of the table in chapter 9 are left out.
3. **The web shows the same.** Pause all animations with `document.getAnimations()`, set `currentTime` to five moments, and compare boxes, opacities and what is in front with the scene: 0.6px and 1%. In the three browsers, for each of the five programs and for random ones.
4. **Speed.** Random paths of a finger: just after it is lifted, the speed of the box is that of its last 100ms, within 5%. A jump followed by a spring has no speed.
5. **Never stretched.** For each traveller that is a text or a picture, horizontal and vertical factor are equal in each frame, and corners are circles.
6. **Never cut without reason.** What is completely visible in both places is so in between.
7. **Less motion.** Between two frames of a motion only opacities differ.
8. **Rest is rest.** When everything is over, or nobody can see it, the scene asks for no frame, and on the web `getAnimations()` is empty.
9. **Loops.** One with `delay: -d` shows at 0 what the same one without it shows at `d`. After `paused` for any time it goes on where it was. `again` changed three times in one round plays one more.
10. **500 rows with `stagger`** are over 1s and one motion later, and cost no more than 2ms a frame natively.

Single programs, each for a mistake that is easy to make:

11. Two `Tabs` on a page that change in the same frame, and `Tabs` in a dialog in front: each line stays in its own.
12. A card travels while a toast that was opened before is there, and while the focus is in a menu with a scroll: the toast is in front, focus and scroll stay.
13. A gradient border on a `Scroll`, on a view with `clip`, on an `Image`, with corners, and at one edge only: the ring is whole, also after scrolling.
14. A loop with `rotate`, together with an `enter` with an offset: it comes from below, whatever the angle.
15. A shared picture that is loaded 1s after the way is over.
16. `.in_sight` below the end of the window: Tab to a button in it, and print the page.
17. A `Spinner` in a terminal turns.
18. A card leaves while its `enter` with a long `delay` runs, and comes back at once.

By hand, once for each target: the five programs side by side on a phone, in three browsers, natively and in a terminal, by somebody who draws motion for a living.

## 17 Order and size

After each step everything works, and what was there before looks as before. The lines are a guess, without tests. Each step brings its part of the specification, the guide, the skill and the completion in the editor (`mosaic_lsp`) with it.

| Step | What | Crates | Needs | Size |
| --- | --- | --- | --- | --- |
| 1 | **Seeing a moment**: `motion: true`, `shown`, `settle`, `over`; tests 1, 2, 3, 7 and 8 for what exists, with a list of what is known to differ on the web | `std`, `mosaic_check`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_js` (`test.js`), `mosaic_fuzz` | | medium, 700 |
| 2 | **`Motions`**, `after`, `length`, `steps`. All properties and enums of [13](#13-what-is-appended) get their numbers here, so that nobody waits for one later | `std`, `mosaic_abi`, `mosaic_ir`, `mosaic_check`, `mosaic_scene`, `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js` | 1 | medium, 900 |
| 3a | **`loop`**, and `repeats` goes. On the web `translate`, `rotate` and `scale` in place of `transform` | As 2, with `mosaic_tui`, `examples` | 2 | medium, 900 |
| 3b | **Speed** and `landing` | `std`, `mosaic_scene` (`values.rs`), `mosaic_js` (`motion.js`) | 2 | small, 300 |
| 3c | **Moving arguments**, `time`, `CountingText` | As 2, with `mosaic_shader`, `mosaic_gpu` and `mosaic_prove` | 2 | medium, 1,100 |
| 3d | **Gradients** as colors, their `repeats`, mixing them | `std`, `mosaic_check`, `mosaic_scene` (`look.rs`, `mix.rs`), `mosaic_paint`, `mosaic_gpu`, `mosaic_rt`, `mosaic_c`, `mosaic_js` (`css/`), `mosaic_tui`, `mosaic_prove` | 2 | medium, 1,000 |
| 3e | **`shared`** | `mosaic_check`, `mosaic_scene` (`places.rs`, the painter), `mosaic_interp`, `mosaic_rt`, `mosaic_c`, `mosaic_js` (`motion.js`, `layer.js`), `mosaic_prove` | 2; for lifting, layers without `showModal` and with `z` | large, 1,400 |
| 4 | **`runs`**, `%` in transitions, `stagger`, `.in_sight`, and `with_parent` goes | As 2, with `examples` | 3a | medium, 900 |
| 5a | `run` in a `Loop` | `mosaic_scene`, `mosaic_js` | 3a, 3d | small, 150 |
| 5b | `numbers` in a `Transition` | `mosaic_check`, `mosaic_scene`, `mosaic_js` | 3c, 4 | small, 150 |
| 5c | `.by_scroll` | `mosaic_scene` (`scrolls.rs`), `mosaic_js` | 4 | medium, 500 |
| 6 | **The library and the ports**: `Spinner`, `Skeleton`, the check mark, dialogs, sheets and toasts without fixed lengths; `sonner`, `jetsnack`, `player`, `chat` | `std`, `examples`, `skills`, `docs/guide` | 4, 5b | small, more goes than comes |

**Side by side.** After 2, all steps with a 3 can be built at the same time, by up to five people: they meet only in `motion/mod.rs` of the scene and in `motion.js`. 4 waits for 3a, because both take a field out of `Transition` and change `comings.rs`. The three with a 5 are again side by side. 3b is small and changes most for a phone, so it is first if there are fewer hands. The ports get shorter in 6. That is the proof that the design is right.

## Decisions to look at

Each is decided as written above. These change what people feel, or are hard to change later.

1. **`loop` with lists, and `repeats` goes away** ([2](#2-loops)). *Recommended* now: five places use it, and the checker rewrites them.
2. **Four parts and no names of properties** ([1](#1-a-motion-for-each-part)). *Recommended.* The one place where somebody may want more is `scale` apart from `offset`. A fifth part could be added later without breaking anything.
3. **`%` in a transition is of the view itself**, although `offset_x: 50%` of a view is of its parent ([3](#3-coming-and-going)). It changes a sentence of [additions.md](additions.md) 4. *Recommended*: "out by its own height" is what everybody wants there, and a leaving view has no parent to ask.
4. **`stagger` also plays when its container comes** ([4](#4-one-after-another)), against the rule that a new screen doesn't move, **and nobody waits longer than 1s**. *Recommended*: without the first, everybody would search for the reason why nothing happens; without the second, a long page is empty for seconds.
5. **The older of two views with one `shared` name isn't painted and can't be used while the newer is there**, except for constant names of one place in the program ([7](#7-shared-views-on-their-way)). *Recommended.* A computed name that is used twice by mistake hides a view; `motion.shared_twice` catches the usual case, a list.
6. **What leaves a scroll passes over bars** at the edge of the window, as on phones ([7](#7-shared-views-on-their-way)). *Recommended.* Compose has a function to lift a bar above it; here a bar that must stay in front is a `Layer`.
7. **A gradient colors one text or one icon and is never inherited** ([9](#9-colors-that-run)). *Recommended.* It could be allowed for more later, but not taken back.
8. **Loops of opacity go on with less motion** ([10](#10-less-motion)). *Recommended*, as phones do it. The strict rule makes every loading sign look stuck.
9. **Speed is taken over without a word, from any change, and `landing` is half a second** ([6](#6-the-speed-of-a-finger)). *Recommended.* Try it on a real phone first: it is the part that is felt most. If a flick is too strong, only one number changes.
10. **Sizes that follow from the content still change at once** ([left out](#what-is-left-out)). *Recommended* for now. It is the first thing to design next if programs ask: a box that grows with its text, a dialog that changes its page.
11. **Older browsers** get 0.4 kB of script for `.by_scroll` instead of standing still. *Recommended* until Safari 26 is two years old.

## What is left out

No program has asked for these, or something else does it:

- **Sizes that change because the content did.** It would need two layouts in each frame, and on the web a measurement in the script. What opens and closes does it itself: `if open { Column(enter: .expand, exit: .expand) { … } }`.
- An event for the end of a motion, and motions that code starts, stops or reads. `exit`, `after`, `length`, `again` and `paused` cover what the ports needed, and with less motion the event would come at another time.
- `spring(duration:, bounce:)`, as Apple and Figma have it. Two ways to write one spring. The guide gets a line: for a duration `d` in seconds and a bounce `b`, stiffness is `(2π / d)²` and damping `4π (1 - b) / d`.
- Different motions for the ways of one loop, and uneven times.
- `stagger` from the middle or backward, and for views that change places.
- Ways along a curve, shapes that turn into other shapes, turning in space, and playing files from Rive or Lottie. The last needs a player of its own; a `platform` view can hold one.
- A page that follows the finger when somebody goes back from the edge of the screen, and different motions for going forward and back in a `Router`. This belongs to the screens of phones, and deserves a design when the first phone program asks.
- A `share` in the middle of a scroll that isn't an edge, and scroll timelines made from expressions ([8](#8-scrolling-as-the-clock)).
- Structs of one's own as moving arguments. A list of numbers does it so far.

**Sources.** [Shared elements in Compose](https://developer.android.com/develop/ui/compose/animation/shared-elements/customize): drawn in a layer above, scaling recommended for texts. [Animate with springs](https://developer.apple.com/videos/play/wwdc2023/10158/): only springs keep the speed, and gestures hand it over by themselves. [Scroll-driven animations](https://infoq.com/news/2026/12/firefox-159-scroll-animations) in Firefox 159, and [in Safari 26](https://webkit.org/blog/17101/a-guide-to-scroll-driven-animations-with-just-css/). [View transitions of a part of a page](https://caniuse.com/wf-view-transitions-element-scoped), only in Chromium. [Modes of `AnimatePresence`](https://motion.dev/tutorials/react-animate-presence-modes). "Tried" means a small page in Chromium 159; Firefox and Safari are still to be tried.
