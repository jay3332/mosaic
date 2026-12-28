# Chapter 11, layout: where the program does something else

Two readers compared chapter 11 of the specification with the checker and the interpreter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 8. **What stands here is what was left: 53 findings.** All programs ran once more with `de9f80a0` on 25 December 2026, and what stands below is what they do there. Only 11.45 is by reading. What a browser does was seen with Chromium 159, without a window.

*Serious* means that a program is accepted and computes something wrong, that the compiler dies, or that a right program is broken by its own fix. No correction was tried, so how many lines one takes is an estimate. Names such as `c/hug.mos` are programs in [`chapter-11-programs.txt`](chapter-11-programs.txt), whose first lines say how to unpack it. Line numbers are those of `de9f80a0`, unless a sentence says otherwise.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_scene` | 5 | 8 | 2 |
| `mosaic_check` | 11 | 1 | 2 |
| `spec` | 0 | 0 | 14 |
| `mosaic_layout` | 2 | 1 | 0 |
| `mosaic_interp` | 1 | 1 | 1 |
| `std` | 0 | 1 | 0 |
| `mosaic_tools` | 0 | 1 | 0 |
| `mosaic_syntax` | 0 | 1 | 0 |
| `mosaic_shader` | 0 | 0 | 1 |

## Serious

### 11.1 A component that fills is as wide as its content where its parent hugs, so `self.width` never comes to rest

`mosaic_layout`. crates/mosaic_check/src/comps/rules/sizes.rs:174-222 (looks only at the component's own values), crates/mosaic_check/src/comps/rules/floors.rs:233-249 and 342-399 (only direct calls in a `Row` or `Flow`), crates/mosaic_scene/src/frame.rs:355-425 and crates/mosaic_interp/src/runtime/frames.rs:223-240 (each new size is told, however often)

spec/src/chapters/11-layout.typ:480-489 ("They can be used only if the size along that axis can't depend on what the component shows") and docs/design/language.md:532 ("wherever the component stands"): a component that fills, in a parent that hugs

```mosaic
component Flip {
  Column(width: .fill) {
    Box(width: if self.width > 100px { 50px } else { 200px }, height: 10px)
  }
}
export component App {
  Column(width: .hug) { Flip() }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/hug.mos; mosaic test c/hug.mos; mosaic test c/two_states.mos; mosaic test c/table.mos`.

**Happens.** `check` says "no problems". The test stops with `turn.endless`: "the program needs one frame after the other, without an end". `tree` and `render` say "problems: none". c/hug.mos shows the same in `Layer(anchor: .below)`, in a column `.hug` of a `Grid`, as a child of a `layout`, and in `Row(width: .hug)` after the fix `min_width: 0px` that the checker itself offers there. The quiet side of it is c/two_states.mos: the same state is 50px wide at first, and 200px after something wider was opened and closed. With the library, c/table.mos: a `Table` in `Layer(anchor: .below)` is 45.9px wide, and 226px after it was wider for a moment. None of the six conditions looks at the parent.

**Should.** What `check` accepts comes to rest, and the same state looks the same, whatever was shown before.

**Correction.** The chapter lacks a rule here, so this is decided by what is better for somebody who writes programs. In place of condition 6: "A component that uses `self.width` counts for the natural and the least width of what is around it as if it showed nothing: only its padding, its border and its limits count. The same goes for `self.height` and heights." This extends what docs/design/additions.md:740 has decided for lengths to everything that a component shows. It is what `container-type: inline-size` does on the web, so pages could always use that instead of a `ResizeObserver` (docs/design/css-mapping.md:545). About 40 lines in mosaic_layout, with a mark that the interpreter sets for such components. In the checker most of floors.rs (418 lines) goes, and a call whose parent is known to hug gets `layout.cyclic` with "nothing gives it a width here", about 20 lines. By reading, not tried: then 11.2, 11.3, 11.4, 11.5, 11.7, 11.8, 11.9 and 11.10 come to rest without corrections of their own, and the programs of 11.21 and 11.22 are accepted. 11.6, 11.11 and 11.12 need their own. A smaller way: an instance that gets another size in many frames in a row without another cause keeps its last one and is reported, about 30 lines at crates/mosaic_interp/src/runtime/frames.rs:223. That ends the endless ones, but the same state still looks different in c/two_states.mos.

### 11.2 The same with heights: `self.height` decides the content, and the content decides the height

`mosaic_layout`. crates/mosaic_check/src/comps/rules/floors.rs:342-399 (only widths), crates/mosaic_check/src/comps/rules/sizes.rs:174-222

spec/src/chapters/11-layout.typ:482 and 487: the conditions for `self.height`. Condition 6 speaks only of widths in a `Row` or `Flow`

```mosaic
component Tall {
  Box(height: .fill) {
    Box(width: 10px, height: if self.height > 100px { 50px } else { 200px })
  }
}
export component App {
  Column(height: .fill) { Tall() }
}
test "in a window that is 80px high" { let _ = render App() at (400px, 80px) }
```

`mosaic check c/height.mos; mosaic test c/height.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. A view whose height is a weight is never lower than its content, so the content decides. The same happens in a `Scroll` at 400x300, and for `height: 100%` in a `Column` without a height. In a window of 400x80, `.fill` is also endless in a `Row`, `Grid`, `Flow`, `Layer`, `Scroll` and `layout` (c/s4.txt with c/run1.py, 70 cases). Heights in px were always at rest. Two ports have met it and worked around it: docs/work/local/ports-2.md:521 and docs/work/local/site.md:759.

**Should.** Refused by `check`, or at rest.

**Correction.** The rule of 11.1 for heights too: what a component shows that uses `self.height` doesn't count for the heights around it. In the chapter the sentence has to name both axes. The checker alone can't do it well: `min_height: 0px` helps only where the height is given, and the component can't know that.

### 11.3 A view between the row and the component hides the circle from the checker, and what follows stands outside of the window

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:233-249 (`Rows::children` sees only the direct children, also through `if`, `match`, `for` and slots)

spec/src/chapters/11-layout.typ:487: "If the root view fills along the main axis of a `Row` or `Flow` that a call of the component stands in": a view between the row and the component

```mosaic
component Chart {
  Box(width: .fill, height: 40px) { Box(width: self.width, height: 40px) }
}
export component App {
  Row {
    Card { Chart() }
    Box(id: "after", size: 40px)
  }
}
test "the box after the card is in the window" {
  let v = render App() at (400px, 100px)
  expect v.by_id("after").bounds.x == 360px
}
```

`mosaic check c/between.mos; mosaic test c/between.mos`.

**Happens.** "No problems". The chart keeps the 400px of the first guess, and the box after the card begins at 434px, outside of the window. In the same file, a week of seven days in `Column(fill: true)` is seven times as wide as the window: the second day begins at 700px in a window of 700px. With content of twice `self.width`, what stands beside it begins at 1000000000px. Directly in the `Row` the same component is refused.

**Should.** The box at 360px, and the second day at 100px.

**Correction.** The rule of 11.1 makes it right without a condition. With the checker alone, condition 6 becomes "that a call of the component stands in, also with other views between them whose width their content decides", about 15 lines. But that also refuses c/cards.mos, which works today, and a `Page` in a `Column(fill: true)` in a `Row`. So the first way is better for programmers. docs/work/local/site.md, entry 59, knows only the direct case.

### 11.4 A height from `self.width` and a ratio make a width again: the next box stands at 1000000000px

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:17-27 (`WIDENS` knows no heights and no `aspect`) and 163-191

spec/src/chapters/11-layout.typ:487 with 443: a height that needs `self.width` decides a width through a ratio

```mosaic
component Card {
  Column(width: .fill) { Box(height: self.width / 4, aspect: 8.0) }
}
export component App {
  Row {
    Card(id: "card")
    Box(id: "after", size: 10px)
  }
}
test "both fit" {
  let v = render App() at (400px, 300px)
  expect v.by_id("after").bounds.x == 390px
}
```

`mosaic check c/ratio.mos; mosaic test c/ratio.mos`.

**Happens.** "No problems", and the box after the card begins at 1000000000px. The same with an `Image` that is `self.width * 0.6` high and stands twice in a `Row`, with `min_height: self.width / 4` in place of `height`, and with `min_height: self.width` and an `aspect` on the root view itself. With `aspect: if self.width > 200px { 1.0 } else { 30.0 }` it is endless. These cases are in c/s1.txt.

**Should.** `layout.cyclic`, as for `width: self.width * 2`, or 390px.

**Correction.** Where a view has a ratio, an `Image` always, `height`, `min_height`, `max_height` and `aspect` count as something that widens. About 8 lines. Not needed with the rule of 11.1.

### 11.5 An `if` or `match` on `self.width` that chooses the root view isn't looked at

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:210-222 (`whole` looks into each root view, and never at what chooses between them)

spec/src/chapters/11-layout.typ:487: "nothing that decides the least width of its content needs `self.width`": the condition of the root statement itself

```mosaic
component Panel {
  if self.width >= 200px {
    Column(width: .fill) { Box(width: 50px, height: 10px) }
  } else {
    Column(width: .fill) { Box(width: 250px, height: 10px) }
  }
}
export component App {
  Row {
    Panel()
    Box(fill: true)
    Box(fill: true)
  }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/root_choice.mos; mosaic test c/root_choice.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. `match` does the same. One view further in, with the `if` inside of a `Column(width: .fill)`, the same choice is refused.

**Should.** `layout.cyclic`: the condition decides which content there is, and so how wide it is at least.

**Correction.** If the condition or subject of the root statement needs the size, and a root view fills and has no `min_width`, report it as for an `if` inside. About 10 lines. Not needed with the rule of 11.1.

### 11.6 `self.width` decides the component's own width through a property, a context or a theme, without a word

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:174-222 (only the values that the component itself writes on the root view), crates/mosaic_check/src/comps/rules/floors.rs:136 (`ProvideContext` and `ProvideService` are left out)

spec/src/chapters/11-layout.typ:484 and 485: "don't need `self.width`, neither directly nor through `self.height`": through a property, a context or a theme

```mosaic
component Inner {
  property wide: px
  Column(width: wide) { "a" }
}
component Outer {
  Inner(wide: if self.width > 100px { 50px } else { 200px })
}
export component App {
  Column { Outer() }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/through.mos; mosaic test c/through.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. The same file does it with `provide side = if self.width > 100px { … }` around a component that reads `side` for its width, and with `Column(width: space.lg, theme: if self.width > 100px { Tight } else { Loose })`. Written directly, or as `Inner(width: …)`, it is refused.

**Should.** `layout.cyclic` at the `self.width`, with a mark at the property, the context or the token that carries it.

**Correction.** Follow what gives the root view its width, `min_width` and `max_width`, and what chooses between root views: through a property to the argument of the call, through a context to the `provide`, and through a token to the `theme` of the root view. About 20 lines. Condition 4 then says "neither directly, nor through the other size, a property, a context or a theme". The rule of 11.1 doesn't help here, because the width itself changes and not the content.

### 11.7 `clip`, `fill`, `axis`, `column_span`, `theme` and the words of a `Span` are missing among what widens the content

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:17-27 (the list), 96-116 (`own` stops at a width in px without looking at `fill`), 183 (a `Text` returns before its spans)

spec/src/chapters/11-layout.typ:487 with 97 (`clip`: the least width is only the frame): arguments that decide the least width and are missing in the checker's list

```mosaic
component Clip {
  Box(width: .fill) {
    Row(clip: self.width >= 200px) { Box(width: 300px, height: 10px) }
  }
}
export component App {
  Row(width: 400px) {
    Clip()
    Box(fill: true)
    Box(fill: true)
  }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/widens.mos; mosaic test c/widens.mos`.

**Happens.** "No problems", and all six tests of the file stop with `turn.endless`: `clip`, `fill` of a child, `axis` of a `Scroll`, `column_span`, the words of a `Span` in a `Text`, and a `theme` whose token gives padding inside.

**Should.** `layout.cyclic`, as for `pad_start`, `gap` or the words of a `Text`.

**Correction.** Add `clip`, `fill`, `axis`, `column_span` and `theme`, and go into the spans of a `Text`. About 8 lines. Not needed with the rule of 11.1.

### 11.8 Views that come from a function or a computed value aren't looked into

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:132-141, 238-249 and 253-270

spec/src/chapters/11-layout.typ:487: views that are values

```mosaic
component Wide {
  func inside() -> View { Box(width: self.width * 2, height: 10px) }
  Box(width: .fill) { inside() }
}
export component App {
  Row {
    Wide()
    Box(id: "after", size: 10px)
  }
}
test "both fit" {
  let v = render App() at (400px, 300px)
  expect v.by_id("after").bounds.x == 390px
}
```

`mosaic check c/values.mos; mosaic test c/values.mos`.

**Happens.** "No problems", and the box after it begins at 1000000000px. The same where the component comes into the `Row` through a function or a `computed start: View = Plain()` (both in the file), and also through a `let`, a property `part: (int) -> View` and an element of a `List<View>`. A view that is given to a slot is seen.

**Should.** `layout.cyclic`, or 390px.

**Correction.** Look into the code that gives the view, for the content and for the component in the row. What can't be seen counts as needing the size. About 20 lines. Not needed with the rule of 11.1.

### 11.9 `fill: grows` counts as not filling, because its value isn't known

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:94-101 (`fills` knows only constants), used at crates/mosaic_check/src/comps/rules/floors.rs:331

spec/src/chapters/11-layout.typ:487: a root view that fills only if a value says so

```mosaic
component Panel {
  property grows: bool
  Column(width: 100px, fill: grows) {
    Box(width: if self.width >= 200px { 50px } else { 250px }, height: 10px)
  }
}
export component App {
  Row(width: 400px) {
    Panel(grows: true)
    Box(fill: true)
    Box(fill: true)
  }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/grows.mos; mosaic test c/grows.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. With `fill: true` in place of `fill: grows` it is refused.

**Should.** `layout.cyclic`: it may fill, so its content may decide its width.

**Correction.** In floors.rs a `fill` that isn't known counts as one that fills. About 5 lines. Not needed with the rule of 11.1.

### 11.10 `fill: true` counts for both axes, also where it has no effect on one of them

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:94-101 and 210-216 (any `fill: true` ends the search)

spec/src/chapters/11-layout.typ:489: "`fill: true` on the root view counts for both axes … where it has no effect on an axis, that axis must be fixed in another way"

```mosaic
component Panel {
  Column(fill: true) {
    Box(width: if self.width > 100px { 50px } else { 200px }, height: 10px)
  }
}
export component App {
  Column(align: .start) { Panel() }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/other_axis.mos; mosaic test c/other_axis.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. In a `Column` that stretches its children the same component is 400px wide and right.

**Should.** By the second half of the sentence this axis isn't fixed, so `layout.cyclic`.

**Correction.** An error at the call, where the parent is known not to stretch: "nothing gives it a width here", with `width: .fill` as the fix. About 15 lines. With the rule of 11.1 it comes to rest, but with a width of 0, so the error is worth it all the same.

### 11.11 `fill: false` at the call takes the given width away, without a word

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:180 and 210-216, and 419 (a call counts only if it sets `width` or `height`)

spec/src/chapters/11-layout.typ:483: "A call of the component doesn't replace this extent by `.auto` or `.hug`": `fill: false` at the call

```mosaic
component Panel {
  Box(fill: true) {
    Box(width: if self.width > 100px { 50px } else { 200px }, height: 10px)
  }
}
export component App {
  Column(align: .start) { Panel(fill: false) }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/fill_false.mos; mosaic test c/fill_false.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. The same with `Panel(when true { set fill = false })` in the same file, and with `fill: 0fr`.

**Should.** `layout.cyclic` at the call.

**Correction.** A call that sets `fill` counts too, and a `fill` that is 0 or false ends what the root view said. About 6 lines. Condition 2 should name it: "by `.auto`, `.hug` or `fill: false`".

### 11.12 Two components of different widths in an `if` on `self.width` count as equally wide

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:297-332 (`written` takes only the arguments of the call, and both calls have none)

spec/src/chapters/11-layout.typ:486: "$X$, `min_width` and `max_width` are written in the same way for all root views", with 484 for calls

```mosaic
component Small {
  Column(width: 40px) { "a" }
}
component Wide {
  Column(width: .fill) { "b" }
}
export component App {
  if self.width > 100px { Small() } else { Wide() }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/two_calls.mos; mosaic test c/two_calls.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`. With the two columns written directly in the `if` it is refused.

**Should.** `layout.cyclic`: the root views have the widths 40px and `.fill`.

**Correction.** For a call, compare what its own root views say, with the arguments of the call on top. About 15 lines. The rule of 11.1 doesn't help here, because the width itself changes.

### 11.13 After a move sideways by 2px, a log with `stick_to_end` no longer follows new lines

`mosaic_scene`. crates/mosaic_scene/src/scroll.rs:151-163 (`set_offset` compares both axes with an end that has the old position sideways), 61-72 (`end`)

spec/src/chapters/11-layout.typ:379: "with `stick_to_end`, a scroll that was within 1px of the end is at the end afterwards", and docs/design/language.md:520: with `axis: .both`

```mosaic
export component App {
  state lines = 5
  Scroll(axis: .both, id: "log", label: "log", size: 60px, stick_to_end: true, on click => lines += 1) {
    for i in 0..<lines key i { Box(id: "line $i", width: 200px, height: 20px) }
  }
}
test "a new line is seen, also after a move sideways" {
  for by in [0px, 1px, 2px, 10px] {
    let v = render App() at (60px, 60px)
    v.by_id("log").scroll(by: Point(by, 0px))
    v.by_id("log").click()
    expect v.by_id("line 5").bounds.y == 40px
  }
}
```

`mosaic check c/stick.mos; mosaic test c/stick.mos`.

**Happens.** After a move sideways of 0 or 1px a new line is at 40px. After 2 or 10px it is at 60px, below the visible part, though the log was at its lower end all the time.

**Should.** 40px each time.

**Correction.** Compare only along the axis that has the end: down for `.vertical` and `.both`, sideways for `.horizontal`. About 4 lines. The chapter should say which end is meant: "With `.both` the end is the lower one."

### 11.14 A `Scroll` that a `layout` hides forgets how far it was scrolled

`mosaic_scene`. crates/mosaic_scene/src/scroll.rs:97-128 (`update_scrolls` limits the position while the hidden box is 0 by 0)

spec/src/chapters/11-layout.typ:512: "A child that isn't placed is hidden … It keeps its state": a `Scroll` in it

```mosaic
layout Pages(shown: int) {
  func arrange(children: Children, limits: Limits) -> Size {
    children[shown].place(x: 0px, y: 0px, width: limits.width, height: 100px)
    return Size(limits.width, 100px)
  }
}
export component App {
  state at = 0
  Column(id: "next", label: "next", on click => at = 1 - at) {
    Pages(shown: at) {
      Scroll(id: "s") { Box(id: "a", height: 1000px) }
      Text("two")
    }
  }
}
test "away and back" {
  let v = render App() at (200px, 100px)
  v.by_id("s").scroll(by: Point(0px, 300px))
  v.by_id("next").click()
  v.by_id("next").click()
  expect v.by_id("a").bounds.y == -300px
}
```

`mosaic check c/pages.mos; mosaic test c/pages.mos`.

**Happens.** The page is at 0px after it was hidden and shown again, so its place is lost without a word. The same with the `Scroll` one view further in.

**Should.** -300px.

**Correction.** Leave out scrolls that aren't shown (`is_there`, crates/mosaic_scene/src/geometry.rs:216), and bring them up to date when they are shown again. About 3 lines.

### 11.15 A lazy column removes items, and their state, that are less than one visible part away

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:573 (`MARGIN.max((to - from) / 2.0)`), 24 (`MARGIN` is 200)

spec/src/chapters/09-views.typ:168: "no item is removed that is closer than the height of the visible part"

```mosaic
component Counter {
  property number: int
  state n = 0
  Box(id: "$number", height: 30px, label: "count", on click => n += 1) { Text("$n") }
}
export component App {
  Scroll(id: "s", height: .fill) {
    Column(lazy: true) {
      for i in 0..<1000 key i { Counter(number: i) }
    }
  }
}
test "down and up again by less than the visible 300px" {
  let v = render App() at (200px, 300px)
  v.by_id("2").click()
  // What has the focus is kept, so another one gets it.
  v.by_id("8").click()
  v.by_id("s").scroll(by: Point(0px, 290px))
  v.by_id("s").scroll(by: Point(0px, -290px))
  expect v.by_id("2").text == "1"
}
```

`mosaic check c/lazystate.mos; mosaic test c/lazystate.mos`.

**Happens.** The counter shows 0 again: it was removed when it was less than 290px away, and its state is gone. On a phone of 844px the same happens after 530px there and back.

**Should.** 1.

**Correction.** `MARGIN.max(to - from)`. 1 line.

### 11.16 A lazy column shows nothing, or only a part, with `justify: .end`, `scale` or `offset_y`

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:370-391 (`lazy_view` takes the items to begin at the top of the column, at their own size)

spec/src/chapters/09-views.typ:164 and 168: "The list is laid out as if all items existed", "an item that would be visible is always made before the frame is painted": with `justify`, `scale` and `offset_y`

```mosaic
export component App {
  property lazy: bool = true
  Scroll(height: .fill, stick_to_end: true) {
    Column(lazy: lazy, min_height: 600px, justify: .end) {
      for i in 0..<5 key i { Text("Line $i", height: 30px) }
    }
  }
}
test "the last message is seen" {
  expect (render App(lazy: false) at (200px, 100px)).text.contains("Line 4")
  expect (render App(lazy: true) at (200px, 100px)).text.contains("Line 4")
}
```

`mosaic check c/lazyend.mos; mosaic test c/lazyend.mos; mosaic test c/lazyscale.mos`.

**Happens.** Without `lazy` the last line is seen, with `lazy` nothing is: the window is empty. c/lazyscale.mos: at `scale: 0.5` the lower half of the window stays empty. With `offset_y: -600px` the lines that move into the window are missing too.

**Should.** The same with and without `lazy`.

**Correction.** Count the free space that `justify` puts before the items, and take the position of the visible part back through the `scale` and offsets of the views between the column and the scroll. About 15 lines. Or `lazy` has no effect there, with a sentence in chapter 9.

### 11.17 A sticky item of a lazy column disappears while one scrolls

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:548-575 (`held_items` knows the focus, presses and drags, and not `sticky`)

spec/src/chapters/09-views.typ:164-168 with 11-layout.typ:383: an item with `sticky` in a lazy column

```mosaic
export component App {
  property lazy: bool = true
  Scroll(id: "s", height: .fill) {
    Column(lazy: lazy) {
      for i in 0..<200 key i {
        Text("Line $i", height: 20px, sticky: if i == 0 { .top } else { .off })
      }
    }
  }
}
test "the first line stays in sight" {
  for lazy in [false, true] {
    let v = render App(lazy) at (200px, 100px)
    v.by_id("s").scroll(by: Point(0px, 1000px))
    expect v.text.contains("Line 0")
  }
}
```

`mosaic check c/lazysticky.mos; mosaic test c/lazysticky.mos`.

**Happens.** Without `lazy` the first line stays at the top. With `lazy` it disappears without a word, as soon as its own place is far enough away. So the headers of a long list are lost.

**Should.** It stays, because it is visible.

**Correction.** Hold an item whose view has `sticky` once it was made. About 6 lines. Sentence for chapter 9, line 166: "An item with `sticky` stays too, once it was made. One that was never near the visible part can't stick, so a section with its header is best one item."

### 11.18 A type of the program that is called `Size` or `Canvas` is taken for the library's, and the interpreter breaks

`mosaic_check`. crates/mosaic_check/src/primitives.rs:123-150 (compares `self.show(ty)` with a name)

spec/src/chapters/11-layout.typ:555 (`layout.function`: "its parameters or its result have other types than above"): a type of the program that has the name of one of the library's

```mosaic
struct Size { a: int }
layout Own() {
  func arrange(children: Children, limits: Limits) -> Size { return Size(1) }
}
export component App {
  Own { "a" }
}
```

`mosaic check c/size.mos; mosaic tree c/size.mos`.

**Happens.** `check` says "no problems". `tree` ends with "error: mosaic itself is broken: an integer instead of float (crates/mosaic_interp/src/runtime/frames.rs:297)" and exit code 3. `mosaic test` dies with SIGABRT (134) and prints nothing. An own `struct Canvas` in `paint` does the same with "a handle instead of struct (crates/mosaic_interp/src/exec.rs:431)". An own `Point` in `pixel` is refused with "A shader is a function like `pixel(at: Point, size: Size) -> Color`", which is what is written there.

**Should.** `layout.function`, with a note that `Size` is the program's own type here.

**Correction.** Compare with the types of the library, as is done for `Layer`, and add the note "`Size` here is the program's own type". About 10 lines.

### 11.19 When its time is over in a `pixel`, a test goes on, passes, and stores a picture that is mostly magenta

`mosaic_interp`. crates/mosaic_interp/src/runtime/pixels.rs:237-241 (`stopped` returns for `Interrupted`, and the pixel stays magenta), crates/mosaic_tools/src/test/mod.rs:33 (60 s)

spec/src/chapters/11-layout.typ:549: "In a development build it is `#ff00ff`, and the message and the place are shown": pixels that take longer than a test may

```mosaic
draw Fractal() {
  func pixel(at: Point, size: Size) -> Color {
    let a = at.x / size.width * 0.5 - 0.5
    let b = at.y / size.height * 0.5 - 0.25
    var x = 0.0
    var y = 0.0
    for _ in 0..<20000 {
      let next = x * x - y * y + a
      y = 2.0 * x * y + b
      x = next
      if x * x + y * y > 4.0 { return #ffffff }
    }
    return #000000
  }
}
export component App {
  Fractal(width: .fill, height: .fill)
}
test "a picture" {
  let v = render App() at (800px, 600px)
  expect v.matches_picture("fractal")
}
```

`mosaic test c/fractal.mos; mosaic test c/long.mos`.

**Happens.** `mosaic test` says "new picture, right from now on" and "1 test passed" after 230.65 s, though a test may take 60 s. 404,256 of the 480,000 pixels of the stored picture are #ff00ff, and nothing says so. The next run fails with `test.expect`, because another part is magenta: 334,075 pixels. When the time is over, the pixel that is being computed stops and stays magenta. The next one begins all the same, and computes 16,384 steps up to its first look at the clock (crates/mosaic_interp/src/exec.rs:27 and 816). c/long.mos is a small one: it passes after 60.0 s with 10 of 16 pixels in #ff00ff, and the next run passes too, because it finds the same wrong picture.

**Should.** The test fails and says that its time was over in `pixel`, as for all other code. No picture is stored.

**Correction.** Remember the interruption, compute no further pixels, and stop the test with it after painting, with the place of the `pixel`. About 10 lines.

## Normal

### 11.20 Padding that needs `self.width` makes the box wider, and so itself, without an end

`mosaic_scene`. crates/mosaic_check/src/comps/rules/sizes.rs:177-180 (looks at the width, its limits and `fill`), crates/mosaic_scene/src/frame.rs:355-425 (tells the size of the box)

spec/src/chapters/11-layout.typ:485, with "no box is smaller than its border and padding" (line 27): padding and border of the root view that need the size

```mosaic
component Panel {
  Box(width: 50px, pad: raw self.width / 2 + 10px) { "a" }
}
export component App {
  Column(align: .start) { Panel() }
}
test "comes to rest" { let _ = render App() at (400px, 300px) }
```

`mosaic check c/padding.mos; mosaic test c/padding.mos`.

**Happens.** "No problems", and the test stops with `turn.endless`: the padding makes the box wider than 50px, and that makes the padding larger. The same with `when self.width < 100px { set pad = raw 60px }`, and with a border whose width needs the size.

**Should.** At rest. It can't be refused in general, because docs/design/language.md:446 itself writes `when self.width < 480px { set pad = space.sm }` on a root view.

**Correction.** Sentence for the chapter: "If padding or border make the box of the root view wider than its width and limits say, `self.width` is still the width by these." About 10 lines where the scene tells the size.

### 11.21 `Page`, `Bar`, `SidebarLayout`, `DetailLayout` and `Table` can't stand in a `Row`, and the offered fix is in the library's own files

`std`. std/ui/navigation.mos:197, 336, 438 and 597, std/ui/lists.mos:1332, crates/mosaic_check/src/comps/rules/floors.rs:401-417 (`widens` puts the fix at the root view, whoever wrote it)

spec/src/chapters/11-layout.typ:487: the library's `Page`, `Bar`, `SidebarLayout`, `DetailLayout` and `Table` directly in a `Row`

```mosaic
export component App {
  Row(height: .fill) {
    Column(width: 60px) { "Rail" }
    SidebarLayout(title: "Bills", navigation: Text("Places")) { "Main" }
  }
}
```

`mosaic check c/page_row.mos; mosaic fix --all c/page_row.mos; mosaic check c/table_row.mos`.

**Happens.** `layout.cyclic` for all five components of the library that use `self.width`. The place of the error and its fix ("let it be narrower than its content") are in std/ui/navigation.mos and std/ui/lists.mos, files of the library, and `mosaic fix --all` changes nothing. Nothing names the way out: `min_width: 0px` at the call is accepted and right.

**Should.** A rail beside a `SidebarLayout`, or a `Table` beside something else, is an ordinary page and should just work. An error in a library should offer something that the program can change.

**Correction.** `min_width: 0px` at these five root views, 5 lines. And in floors.rs, if the root view is in another package, the fix goes to the call: `Page(title: "Bills", min_width: 0px)`, about 6 lines. Neither is needed with the rule of 11.1.

### 11.22 Right programs are refused: a root view that clips, and one that is a `Layer`

`mosaic_check`. crates/mosaic_check/src/comps/rules/floors.rs:163-191 (`inside` knows what scrolls and cut text, and not `clip`), 210-222 (`whole`), 288-298 (a `Layer` counts as something in the row)

spec/src/chapters/11-layout.typ:487 with 97: right programs that are refused, a root view that clips and one that is a `Layer`

```mosaic
component Wide {
  Box(width: .fill, clip: true) { Box(width: self.width * 2, height: 10px) }
}
export component App {
  Row {
    Wide()
    Box(size: 10px)
  }
}
```

`mosaic check c/clip.mos; mosaic check c/clip_layer.mos`.

**Happens.** `layout.cyclic` for both. But the least width of a view that clips is only its frame (line 97), and a `Layer(anchor: .window, width: .fill)` takes no space in the `Row`.

**Should.** Accepted.

**Correction.** A view with `clip: true` that isn't an `Image` or `Icon` needs only its padding and border, and a root view that is a `Layer` is left out. About 6 lines. Not needed with the rule of 11.1.

### 11.23 A sticky view in a sticky view is moved twice and covers what is below it

`mosaic_scene`. crates/mosaic_layout/src/scroll.rs:86-162 (`sticky_shift`), crates/mosaic_scene/src/scroll.rs:236-270 (`update_stickies`)

spec/src/chapters/11-layout.typ:383-389: "it stops at the edge of what is visible, but never leaves its parent": a sticky view in a sticky view

```mosaic
export component App {
  Scroll(id: "s") {
    Column(id: "outer", sticky: .top) {
      Box(height: 10px)
      Box(height: 10px, id: "inner", sticky: .top)
      Box(height: 20px)
    }
    Box(height: 300px)
  }
}
test "both stay in sight, and the inner one keeps its place in the outer one" {
  let v = render App() at (100px, 100px)
  v.by_id("s").scroll(by: Point(0px, 15px))
  expect v.by_id("outer").bounds.y == 0px
  expect v.by_id("inner").bounds.y == 10px
}
```

`mosaic check c/sticky.mos; mosaic test c/sticky.mos`.

**Happens.** The outer view stays at 0px, and the inner one is at 15px and later at 30px, over what stands below it. Its move is worked out as if the outer one had not moved, and then both moves add up. The formula of the chapter gives that, and its sentence "In words" does not.

**Should.** 10px. Chromium (headless, c/sticky.html) shows 0px and 10px.

**Correction.** Go from the outside in, and count the moves of the sticky views around it. About 8 lines. Sentence for the chapter: "The places $a$, $b$, $p$ and $q$ count the moves of the sticky views around it."

### 11.24 The start of what is too large for a `Scroll` and aligned to its end or middle can never be seen

`mosaic_layout`. crates/mosaic_layout/src/scroll.rs:13-49 (`content_size` counts only what sticks out at the end)

spec/src/chapters/11-layout.typ:378: "The size of the content goes from the edges of the children at the start and the top": content that begins before the start

```mosaic
export component App {
  Scroll(id: "s", height: .fill, axis: .both) { Box(id: "a", width: 500px, height: 50px, align_self: .end) }
}
test "the start of the content can be reached" {
  let v = render App() at (200px, 100px)
  v.by_id("s").scroll(by: Point(-5000px, 0px))
  expect v.by_id("a").bounds.x == 0px
}
```

`mosaic check c/reach.mos; mosaic test c/reach.mos`.

**Happens.** The box is at -300px however far one scrolls, so its first 300px can never be seen. With `align_self: .center` it stays at -150px.

**Should.** What is in a `Scroll` can be reached.

**Correction.** Sentence: "In a `Scroll`, a child that is larger than the room for it begins at the start, whatever its alignment says." About 4 lines in mosaic_layout. That is better than a position below 0, which every program that reads `offset` would have to know.

### 11.25 A rounding error in 32 bits paints a pixel of a box that has no room

`mosaic_scene`. crates/mosaic_scene/src/place.rs:104-121 (`edges`: `high.max(least)` for everything larger than 0)

spec/src/chapters/11-layout.typ:465-466: "an edge at $e$ … is painted at floor(k e + 1/2) / k": a rounding error paints a pixel

```mosaic
export component App {
  Row(width: .hug, height: 10px, align: .stretch) {
    Box(fill: true, background: #ff0000)
    Box(width: 19.2px)
    Box(width: 7.7px)
  }
}
```

`mosaic render c/line.mos --size 40x10 --scale 1`.

**Happens.** Column 0 of the picture is #ff0000, though the row leaves nothing for the red box: 19.2 + 7.7 in 32 bits leaves a tiny rest, and a box that isn't empty keeps one pixel.

**Should.** No red pixel. By the formula every box thinner than a pixel can vanish. But thin boxes keep a pixel on purpose (the test `hairlines_stay`), and Chromium paints a box of 0.3px one pixel wide too.

**Correction.** Only what is larger than 1/64px keeps a pixel, about 2 lines. Sentence for the chapter: "A box that is larger than 1/64px and would get no device pixel is painted one wide, like a border."

### 11.26 At scales such as 1.5, a line of the background shows between a border and what fills the box

`mosaic_scene`. crates/mosaic_scene/src/place.rs:125-133 (`thickness`), crates/mosaic_scene/src/geometry.rs:385 (`borders`)

spec/src/chapters/11-layout.typ:466: "two boxes that meet still meet. A border that is wider than 0 is painted at least one device pixel wide": a line between a border and what fills the box

```mosaic
export component App {
  Box(width: 80px, height: 40px, border: raw Border(#000000, 1px), background: #ffff00) {
    Box(fill: true, background: #0000ff)
  }
}
```

`mosaic render c/seam.mos --size 80x40 --scale 1.5` (also 1, 1.25, 1.75, 2, 2.5 and 3).

**Happens.** At 1.5, pixel 1 is yellow between the black border and the blue child. At 1.75, pixels 1 and 138 are, at 2.5 pixel 2. None at 1, 1.25, 2 and 3. The border is painted rounded down (1.5 becomes 1), and the child begins at 1.5, which is rounded up to 2. The chapter doesn't say how thick a border is painted.

**Should.** No line. Chromium has none at 1.5 and 1.75 (headless, c/seams.html).

**Correction.** As browsers do it: a border is rounded down to whole device pixels, at least one, before layout, so that the content begins where the border ends. About 6 lines where the scene makes the style for the layout (crates/mosaic_scene/src/restyle.rs:724), again when the scale changes. The same sentence for the chapter.

### 11.27 A `draw` between two boxes leaves a pale line on both sides

`mosaic_scene`. crates/mosaic_scene/src/paint.rs:342-353 (paints from the exact edge of the content box)

spec/src/chapters/11-layout.typ:465-466: a `draw` beside boxes

```mosaic
draw Red() { func paint(canvas: Canvas, size: Size) { canvas.fill_rect(Rect(0px, 0px, size.width, size.height), #ff0000) } }
export component App {
  Row(width: 100px, height: 10px, align: .stretch) {
    Box(fill: true, background: #ff0000)
    Red(fill: true)
    Box(fill: true, background: #ff0000)
  }
}
```

`mosaic render c/drawseam.mos --size 100x10 --scale 1`.

**Happens.** All three thirds are #ff0000, but pixels 33 and 66 are #fe5455: the boxes end at whole pixels, and the drawing ends at 33.3 and 66.7 and is mixed with what is behind it. A `pixel` does the same.

**Should.** One red row. Chromium has no such line with a `<canvas>` between two boxes (headless, c/seams.html).

**Correction.** Move and stretch the drawing by less than a pixel, so that its content box ends where the box is painted. About 8 lines. Entry 180 of docs/work/local/ports-4.md knows only rectangles inside of one drawing.

### 11.28 A layer at the `.pointer` opens in the corner of the window after Enter

`mosaic_scene`. crates/mosaic_scene/src/input/click.rs:72-81 (`click_without_pointer` doesn't set `input.pointer`), crates/mosaic_scene/src/input/keys.rs:174 (the menu key does)

spec/src/chapters/11-layout.typ:420: `.pointer`, "at the height of the pointer", with 13-input.typ:124: a click by Enter has "the middle of the view" as its position

```mosaic
export component App {
  state open = false
  Box(width: 300px, height: 200px, align: .bottom_end) {
    Box(id: "b", label: "Open", width: 100px, height: 50px, on click => open = true) {
      if open {
        Layer(id: "menu", anchor: .pointer) { "Cut" }
      }
    }
  }
}
test "with Enter, at the middle of the button" {
  let v = render App() at (300px, 200px)
  v.press(.tab)
  v.press(.enter)
  expect v.by_id("menu").bounds.x == 250px
}
```

`mosaic check c/pointer.mos; mosaic test c/pointer.mos`.

**Happens.** With the mouse the layer is at 250, 175. With the menu key (Shift and F10) it is there too. With Enter it is at 0, 0, in the corner of the window.

**Should.** 250, 175, as with the menu key.

**Correction.** `self.input.pointer = self.middle_of(ix);` in `click_without_pointer`, 1 line. Sentence: "After a key, or a press by assistive technology, the pointer counts as in the middle of the view."

### 11.29 Twice as many layers take about five times as long: 6,000 tooltips need 5 seconds

`mosaic_scene`. crates/mosaic_scene/src/scene.rs:652-689 (`list_layer` and `order_layers`: for each new layer all are sorted again, and each is looked for in the old list)

spec/src/chapters/11-layout.typ:8: "So the time is linear in the number of views": many layers

```mosaic
export component App {
  property count: int = 1000
  property tips: bool = true
  Column { for i in 0..<count key i { Box(height: 20px) { if tips { Tooltip("Row $i") } } } }
}
```

`mosaic tree c/tips.mos --props '{"count": 6000}'; mosaic tree c/many.mos --props '{"count": 4000}'`.

**Happens.** 6,000 rows with the library's `Tooltip` take 4,792 ms, and without it 192 ms. 4,000 rows: 1,534 and 146 ms. c/many.mos, only layers: 1,000 take 142 ms, 2,000 306 ms, 4,000 1,419 ms and 8,000 9,195 ms. So from 2,000 layers on, twice as many take 4.6 and 6.5 times as long. These times are from `6fc7bc77`, some hours older. With `de9f80a0`, one run each of the whole command and so only roughly: 10.1 s for 6,000 rows, 3.5 s for 4,000, and 0.4 s without tooltips.

**Should.** About twice as long for twice as many.

**Correction.** Note that the order is stale and sort once in a frame, with a number for each layer instead of `contains`. About 15 lines.

### 11.30 A lazy column with a height of its own gets many times as high

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:493-520 (`update_pads`), crates/mosaic_scene/src/restyle.rs:724-737 (`adjusted` adds them to `style.pad`)

spec/src/chapters/09-views.typ:164: "The list is laid out as if all items existed": a lazy column with a height of its own

```mosaic
export component App {
  property lazy: bool = true
  Scroll(height: .fill) {
    Column(id: "c", lazy: lazy, height: 100%) {
      for i in 0..<100 key i { Box(height: 30px) }
    }
  }
}
test "as high as the scroll" {
  expect (render App(lazy: false) at (200px, 100px)).by_id("c").bounds.height == 100px
  expect (render App(lazy: true) at (200px, 100px)).by_id("c").bounds.height == 100px
}
```

`mosaic check c/lazyhigh.mos; mosaic test c/lazyhigh.mos`.

**Happens.** 100px without `lazy`, 2760px with it. The items that don't exist are added to the padding, and no box is smaller than its padding.

**Should.** 100px both times.

**Correction.** A field of its own in the style for the space before and after the items, which counts as content and not as padding. About 15 lines.

### 11.31 `tree` and `render` say "problems: none" when `pixel` has stopped and half of the picture is magenta

`mosaic_tools`. crates/mosaic_interp/src/runtime/pixels.rs:174-186 (they become warnings of the runtime), read in crates/mosaic_interp/src/tools/test_run.rs:310, but not for crates/mosaic_scene/src/dump/problems.rs:193 and crates/mosaic_tools/src/stage/notes.rs:56

spec/src/chapters/11-layout.typ:549: "the message and the place are shown": `tree` and `render`

```mosaic
draw Bars() {
  func pixel(at: Point, size: Size) -> Color {
    let heights = [1.0, 0.5]
    return if at.y / size.height > heights[(at.x / 10px).floor()] { #ff0000 } else { #0000ff }
  }
}
export component App { Bars(width: 40px, height: 10px) }
test "a picture" { let v = render App() at (40px, 10px); expect v.matches_picture("stops") }
```

`mosaic tree c/stops.mos; mosaic render c/stops.mos --size 40x10; mosaic test c/stops.mos`.

**Happens.** The right half of the picture is #ff00ff, and `tree` and `render` say "problems: none". Only `test` warns: "`pixel` stops here for some pixels, which are magenta: list.index". Somebody who looks at the picture has no hint, and an agent that reads only the words is told that all is well.

**Should.** The same message with its place among the problems of `render`, and of `tree`, if it paints.

**Correction.** Add the warnings of the runtime to the problems that `render` and `tree` print. About 10 lines.

### 11.32 A `layout` runs without its child while an `if` waits for `self.width`, and `children[0]` stops the program

`mosaic_interp`. crates/mosaic_interp/src/runtime/frames.rs:275-306

spec/src/chapters/11-layout.typ:499 and 14-execution.typ:146 ("An `if` … shows nothing if its condition … needs the size"): a `layout` runs without its child

```mosaic
layout First() {
  func arrange(children: Children, limits: Limits) -> Size {
    children[0].place(x: 0px, y: 0px)
    return Size(children[0].width, children[0].height)
  }
}
export component App {
  Column(width: .fill) {
    First {
      if self.width > 100px { "wide" } else { "narrow" }
    }
  }
}
test "is shown" {
  expect (render App() at (400px, 300px)).text.contains("wide")
}
```

`mosaic check c/waits.mos; mosaic test c/waits.mos`.

**Happens.** "No problems", and then the program stops at once: `list.index`, "position 0 is outside of a list with 0 items". In the first layout the `if` still waits for the size, so `arrange` runs with 0 children, though one is there in every state.

**Should.** The text "wide". Nobody who writes a `layout` for one child thinks of a moment without it.

**Correction.** While something directly in a `layout` waits for a size, `arrange` isn't run and the content is empty, as for the 65th `layout` in another. About 10 lines, and this as a sentence at line 499.

### 11.33 `mosaic fix --all` turns `size: 10px 20px` into a square with the text "20px"

`mosaic_syntax`. crates/mosaic_syntax/src/parser/recover.rs:733-752 (`separator` offers a comma between any two elements)

docs/design/language.md, extents (`size: 10px`): two values for one argument, as CSS writes them

```mosaic
export component App { Box(size: 10px 20px) }
```

`mosaic check c/two_sizes.mos; mosaic fix --all c/two_sizes.mos`.

**Happens.** The only advice is "a comma is missing before `20px`". `mosaic fix --all` then writes `Box(size: 10px, children: "${20px}")` and says "3 problems fixed", and `check` has no problems: a square of 10px that shows the text "20px". `Box(pad: 8px 16px)` becomes `Box(pad: space.sm, children: "${16px}")`. Plain `mosaic fix` changes nothing.

**Should.** An error that knows what is meant: `width: 10px, height: 20px` for `size`, and `Insets.xy(16px, 8px)` for `pad`.

**Correction.** If a second value follows the value of a named argument directly, no comma. Say that an argument takes one value, with these two forms for `size`, `pad` and `radius`, and `Border(#ff0000, 1px)` for `border`. About 15 lines.

## Small

### 11.34 The chapter and language.md disagree on which root views have a given width

`spec`. crates/mosaic_check/src/comps/rules/sizes.rs:71-101 (`is_fixed` goes through `if` and `match`, and `fills` doesn't)

spec/src/chapters/11-layout.typ:482: "$X$ is a length, a percentage or a weight, by its own arguments", against docs/design/language.md:532: "the root view says `.fill`, a length or a percentage on that axis"

```mosaic
component ByRatio {
  Box(height: 100px, aspect: 2.0) { Box(width: self.width / 2, height: 10px) }
}
export component App {
  Column(align: .start) { ByRatio() }
}
```

`mosaic check c/fixed.mos`.

**Happens.** `layout.cyclic` for a height with a ratio, for `Grid(columns: 2)`, and for `fill: if big { 1fr } else { 2fr }`. By line 443 and the table of extents, $X$ is a length or a weight for each of them by its own arguments. `width: if big { 1fr } else { 2fr }` in the same file is accepted, and so is `Icon(.plus, size: 100px)`.

**Should.** One rule in both texts. language.md is right: what the root view says counts, and somebody who reads the program can see it.

**Correction.** Condition 1: "Every root view that the root statement can show says its `width` as a length, a percentage or a weight, or has `fill`. For `self.height` its `height`." And `fills` goes through `if` and `match` like `is_fixed`, about 6 lines.

### 11.35 The same `when` rule in both root views counts as two different widths

`mosaic_check`. crates/mosaic_check/src/comps/rules/sizes.rs:321-324 (adds the place in the file to what is compared)

spec/src/chapters/11-layout.typ:486: "written in the same way for all root views that it can show": the same rule in both

```mosaic
component Panel {
  property half: bool
  if self.width > 100px {
    Box(width: .fill, when half { set width = 50% }) { "wide" }
  } else {
    Box(width: .fill, when half { set width = 50% }) { "narrow" }
  }
}
export component App {
  Column { Panel(half: true) }
}
```

`mosaic check c/alike.mos`.

**Happens.** `layout.cyclic`: "this decides which view `Panel` shows, and they don't all have the same width". They are written in exactly the same way.

**Should.** Accepted.

**Correction.** Compare the condition and the value as they are written, without their places. About 5 lines.

### 11.36 Across its axis, the content of a scroll is as wide as the scroll, and the chapter says something else

`spec`. crates/mosaic_layout/src/scroll.rs:38-46

spec/src/chapters/11-layout.typ:378: the size of the content across the axis of a scroll

```mosaic
export component App {
  state seen = ""
  Scroll(
    id: "s",
    width: 100px,
    height: 50px,
    on scroll(p) => seen = "${p.content.width} x ${p.content.height}",
  ) {
    Box(width: 300px, height: 200px) { Text(seen, id: "seen") }
  }
}
test "as wide as what is in it" {
  let v = render App() at (100px, 50px)
  v.by_id("s").scroll(by: Point(0px, 10px))
  expect v.by_id("seen").text == "300px x 200px"
}
```

`mosaic test c/across.mos`.

**Happens.** "100px x 200px". By the sentence, the content goes to the edges that are farthest away, so it is 300px wide.

**Should.** The code is more useful: a program that compares `content` with `viewport` sees whether there is something to scroll. The test `content_of_a_scroll` in crates/mosaic_layout/tests/placing.rs:55 wants it so.

**Correction.** Sentence: "Across its axis, a scroll that has only one has content of the size of its own box without the border, whatever sticks out."

### 11.37 A scroll moves by whole device pixels, and the chapter doesn't say it

`spec`. crates/mosaic_scene/src/scroll.rs:38-43 (`pixels`), crates/mosaic_scene/src/geometry.rs:252-263 (`inner`)

spec/src/chapters/11-layout.typ:468: "`self.width`, `resize` and the boxes that tests see are not rounded": what is in a scroll

```mosaic
export component App {
  Scroll(id: "s", width: 40px, height: 50px) {
    Box(height: 170.8px)
    Box(id: "a", height: 10px, background: #ff0000)
    Box(height: 19.6px)
  }
}
test "at the end, 20.4px from the upper edge" {
  let v = render App() at (40px, 50px)
  v.by_id("s").scroll(by: Point(0px, 1000px))
  expect (v.by_id("a").bounds.y - 20.4px).abs() < 0.01px
}
```

`mosaic test c/scroll_half.mos; mosaic render c/scroll_half.mos --size 40x50 --scale 1 --after 'scroll #s 1000'`.

**Happens.** The test sees 20.8px, and the box is painted at 21..30. A box at 20.4px outside of a scroll is painted at 20..29. The distance that a scroll has moved is rounded to whole device pixels first.

**Should.** That is good, because what is in a scroll then keeps its shape while it moves. The chapter has to say it.

**Correction.** Sentence after line 468: "One thing is: a scroll moves what is in it by whole device pixels, and tests see it there."

### 11.38 Views with `scale` are rounded before they are scaled, and the chapter says that they aren't rounded

`spec`. crates/mosaic_scene/src/geometry.rs:231-249 (`step` rounds before the scale)

spec/src/chapters/11-layout.typ:466: "Views with `scale` or `rotate` aren't rounded"

```mosaic
export component App {
  Box(width: 200px, height: 60px, align: .top_start) {
    Box(id: "a", width: 10.4px, height: 4px, scale: 10.0, transform_origin: .top_start, background: #000000)
  }
}
test "where it is" {
  let v = render App() at (200px, 60px)
  print("${v.by_id("a").shown.box.width}")
  expect false
}
```

`mosaic test c/scaled.mos; mosaic render c/scaled.mos --size 200x60 --scale 1`.

**Happens.** The test says 104px, and pixels 0..99 are black: the box is rounded to 10 pixels first and then painted ten times as large.

**Should.** The code is right, and the sentence is wrong. Chromium paints 0..99 too (headless, c/seams.html). It keeps a view and what is in it together, and nothing moves by a pixel when a motion begins.

**Correction.** Sentence: "Views with `scale` or `rotate`, and what is in them, are rounded as if they were neither scaled nor turned, and are then painted with that, so their edges can be between device pixels."

### 11.39 In a terminal half a cell goes to its start, and by the formula of the chapter to its end

`spec`. crates/mosaic_scene/src/place.rs:8-10 (`ROUND_CELLS`), crates/mosaic_scene/src/tests/cells.rs:462

spec/src/chapters/11-layout.typ:465 and 471: "Their edges are rounded when painting, as on any screen": halves of cells in a terminal

```mosaic
export component App {
  Column(width: 40px, align: .center) { "ab" "cd" "e" "fghi" }
}
```

`mosaic run --target terminal c/half.mos`.

**Happens.** `ab` stands 1.5 cells from the edge and is painted in column 1. By the formula, floor(k e + 1/2), it is column 2. `fghi` is at 0.5 and in column 0.

**Should.** The code does it on purpose, with a reason in a comment and a test. So the chapter has to say it.

**Correction.** Sentence after line 471: "In a terminal an edge in the middle of a cell goes to its start, because half a cell is a lot there."

### 11.40 In a terminal, a box with a low `max_height` keeps lines that cover its text

`mosaic_scene`. crates/mosaic_scene/src/cells/mod.rs:70-83 (`fitted` looks at `height` and `width`, and not at `max_height` and `max_width`)

spec/src/chapters/11-layout.typ:471: "borders that are more than 0 become at least one cell": low boxes with a border in a terminal

```mosaic
export component App {
  Column(align: .start) {
    Box(border: raw Border(#ffffff, 1px)) { "one" }
    Box(height: 32px, border: raw Border(#ffffff, 1px)) { "two" }
    Box(max_height: 32px, border: raw Border(#ffffff, 1px)) { "three" }
  }
}
```

`mosaic run --target terminal c/low.mos`.

**Happens.** The box with `height: 32px` has only its sides and no lines above and below, which the chapter doesn't say. The one with `max_height: 32px` keeps both lines, and its text is painted over the lower one: `└three┘`.

**Should.** The same for both: no lines where they would leave no room for the text.

**Correction.** Look at the maximum too, about 2 lines. Sentence: "In a terminal, a box that is only as high as its lines above and below gets neither of them, and the same for the sides. A `Text` gets none above and below."

### 11.41 At its edge an effect goes on with its outermost pixels, and the chapter mixes in what is beside it

`spec`. crates/mosaic_paint/src/computed.rs:99-116

spec/src/chapters/11-layout.typ:531: "Between the middles of device pixels it is mixed from the four nearest ones. Outside of the content box it is that at the nearest place on its edge"

```mosaic
draw Edge() {
  func pixel(at: Point, size: Size, behind: Layer) -> Color { return behind.at(Point(0px, at.y)) }
}
export component App {
  Box(width: 40px, height: 10px, align: .top_start) {
    Row(width: 40px, height: 10px, align: .stretch) { Box(width: 20px, background: #ff0000); Box(width: 20px, background: #0000ff) }
    Edge(offset_x: 20px, width: 10px, height: 10px)
  }
}
```

`mosaic render c/edge.mos --size 40x10 --scale 1`.

**Happens.** The effect is #0000ff. By the sentence, the place on the edge is mixed from the four nearest pixels, two of which are red.

**Should.** The code is right: an effect doesn't show what is beside it, and it does the same as a picture at its edge.

**Correction.** In place of the last sentence: "Only pixels of the content box count, and beyond its edges the outermost ones go on, as for a picture."

### 11.42 A press hits the box as it is painted, and chapter 13 speaks of the exact one

`spec`. crates/mosaic_scene/src/input/hit.rs:95-150

spec/src/chapters/13-input.typ:60-64: "If the point is in the view's box, the result is the view": thin views

```mosaic
export component App {
  state clicked = false
  Box(width: 40px, height: 20px, align: .top_start) {
    Box(id: "a", label: "a", offset_x: 10.5px, width: 0.5px, height: 20px, on click => clicked = true)
    Text(if clicked { "yes" } else { "no" }, id: "answer")
  }
}
test "a thin view can be clicked at its middle" {
  let v = render App() at (40px, 20px)
  v.by_id("a").click()
  expect v.by_id("answer").text == "yes"
}
```

`mosaic test c/thin_click.mos`.

**Happens.** `test.gone`: "the button "a" can't be reached: at its middle is the text "no"". The box goes from 10.5 to 11px and is painted in the pixel from 11 to 12, and only there it can be hit.

**Should.** The code is sensible: what one sees is what one hits. The chapter speaks of the exact box.

**Correction.** Sentence in 13-input.typ after line 64: "The box is the one that is painted, with its edges on whole device pixels."

### 11.43 A height in `%` gives a layer a width by its ratio, and the chapter excludes that

`spec`. crates/mosaic_scene/src/restyle.rs:724-747 (`adjusted` turns the percentages of a layer into px)

spec/src/chapters/11-layout.typ:401: "$X$ and $Y$ are found as in a parent with a vertical main axis": percentages of a layer

```mosaic
export component App {
  Box(width: 100px, height: 80px, align: .top_start) {
    Column(id: "column", height: 50%, aspect: 3.0) { Box(width: 5px) }
    Layer(id: "layer", anchor: .below, height: 50%, aspect: 3.0) { Box(width: 5px) }
  }
}
test "how wide" {
  let v = render App() at (400px, 300px)
  print("column ${v.by_id("column").bounds.width} x ${v.by_id("column").bounds.height}, layer ${v.by_id("layer").bounds.width} x ${v.by_id("layer").bounds.height}")
  expect false
}
```

`mosaic test c/layer_part.mos`.

**Happens.** "column 5px x 40px, layer 120px x 40px". For the column a height in `%` gives no width by its ratio (line 443 wants a length). For the layer it does.

**Should.** The layer is better for programmers: its percentages are of a size that is already known. So the chapter has to say it.

**Correction.** Sentence at line 401: "What a percentage refers to is known before, so percentages count as lengths here, also for a ratio."

### 11.44 The space on the other side of a layer is also less `gap`, and the chapter leaves that out

`spec`. crates/mosaic_layout/src/layer.rs:54-60

spec/src/chapters/11-layout.typ:423: "let $r$ be the space on the side that is asked for … less `gap`, and $r'$ the space on the opposite side"

```mosaic
export component App {
  Column(align: .start) {
    Box(width: 10px, height: 95px)
    Box(width: 20px, height: 10px, align: .top_start) {
      Layer(id: "a", anchor: .below, gap: 15px, width: 20px, height: 82px)
    }
  }
}
test "82px below or above a box at 95px, in 200px" {
  let v = render App() at (400px, 200px)
  print("${v.by_id("a").bounds.y}")
  expect false
}
```

`mosaic test c/flip.mos`.

**Happens.** 118px: the layer stays below. There are 80px below, less `gap`, and 95px above. By the letter 95 > 80, so it would go above, where it has 80px less `gap` as well and so has no more room.

**Should.** The code is right: it takes `gap` off on both sides before it compares.

**Correction.** "… and $r'$ the space on the opposite side, also less `gap`."

### 11.45 No sentence says that layers keep clear of what the system covers

`spec`. crates/mosaic_scene/src/layer.rs:178-206 (`window.insets`), crates/mosaic_scene/src/tests/layers.rs:88-100, crates/mosaic_rt/src/front/keys.rs:21-34

spec/src/chapters/11-layout.typ:399: "The room for a layer is the size of the window", with 20-apps.typ:125: "The keyboard on the screen makes the window smaller"

```mosaic
export component App {
  Column(height: .fill) { "under the clock of a phone" }
}
```

Not tried: no test and no picture of the command has a window with covered parts. By reading only.

**Happens.** A window has parts that something covers, such as the clock, rounded corners and the keyboard on the screen. Layers keep clear of them, the outermost view doesn't, and a program can't ask for them. The keyboard sets such a part, while chapter 20 says that it makes the window smaller. The specification has no sentence about it. `local/build-5` (ce877d94c, not joined yet) decides the half about the outermost view, with a sentence in chapter 20: it lies beside these parts, and its background goes to the edges. Layers aren't in that sentence.

**Should.** One sentence for the room of layers.

**Correction.** Once `local/build-5` is joined: "The room for a layer is the window without the parts that the system covers: the clock, rounded corners, the keyboard on the screen." And in chapter 20 "The keyboard on the screen makes the window smaller" goes, because it covers a part of the window.

### 11.46 A layer in a layer is never behind it, whatever its `z`, and two texts say something else

`spec`. crates/mosaic_scene/src/scene.rs:691-706 (`z_of_layer`)

spec/src/chapters/09-views.typ:160: "The `z` of a `Layer` is compared with that of all layers of the window, also of those inside of other layers", and docs/design/language.md:526

```mosaic
export component Inside {
  Box(width: 100px, height: 100px) {
    Layer(anchor: .window, width: 60px, height: 60px, background: #ff0000) {
      Layer(anchor: .window, z: -1, width: 20px, height: 20px, background: #0000ff)
    }
  }
}
```

`mosaic render c/z.mos:Inside --size 100x100 --scale 1` (also c/z.mos:Beside and c/z.mos:InsideHigher).

**Happens.** The inner layer with `z: -1` is in front of the red one that it is in. Beside each other, the one with `z: -1` is behind. And an inner layer with `z: 2` in one with `z: 5` is in front of a third with `z: 4`.

**Should.** The code does it on purpose, and it is better: a menu in a dialog is never behind the dialog. Both texts say something else.

**Correction.** Sentence for both: "A layer inside of another counts with the highest `z` of its own and of those around it, so it is never behind them."

### 11.47 A lazy column is only as wide as the items that exist, and chapter 9 promises more

`spec`. crates/mosaic_scene/src/lazy.rs:493-520 (only heights are assumed for missing items)

spec/src/chapters/09-views.typ:164: "The list is laid out as if all items existed": its width

```mosaic
export component App {
  property lazy: bool = true
  Scroll(id: "s", height: .fill) {
    Row(justify: .start) {
      Column(lazy: lazy) {
        for i in 0..<1000 key i { Text("$i") }
      }
      Text("note", id: "note")
    }
  }
}
test "what stands beside it stays where it is" {
  let v = render App() at (200px, 300px)
  let before = v.by_id("note").bounds.x
  v.by_id("s").scroll(by: Point(0px, 5000px))
  expect v.by_id("note").bounds.x == before
}
```

`mosaic test c/lazywide.mos`.

**Happens.** The text beside the list moves from 16.5px to 30.0px while one scrolls. Without `lazy` it is always at 30.9px.

**Should.** It can't be otherwise, because nobody knows how wide an item is that wasn't made. The chapter promises too much.

**Correction.** "The list is as high as if all items existed. Its natural and least width are those of the items that exist, so give a lazy column a width, such as `.fill`."

### 11.48 A length without an end counts as 0, and by the chapter as 10⁹

`mosaic_scene`. crates/mosaic_scene/src/look.rs:310 (`length` through `finite`, 359, which gives 0 for what isn't finite), 324 (`fill`), 335 (`line_gap` through `number`)

spec/src/chapters/11-layout.typ:28: "Every length … counts as 0 if it is NaN or below 0, and as $10^9$ if it is above that"

```mosaic
const endless = 1.0 / 0.0
export component App {
  Row(gap: raw 1px * endless) {
    Box(size: 10px)
    Box(id: "b", size: 10px)
  }
}
test "a length without an end is the largest one" {
  let v = render App() at (100px, 100px)
  expect v.by_id("b").bounds.x > 100px
}
```

`mosaic test c/inf.mos; mosaic test c/nan.mos`.

**Happens.** An endless `gap` counts as 0: the second box is at 10px. Padding, borders and `fill` do the same. c/nan.mos: a `line_gap` that is NaN counts as unset, so `gap: 10px` is used and not 0.

**Should.** As the chapter says. A limit that is NaN is unset by the next sentence, but `line_gap` is no limit.

**Correction.** Clamp before looking whether it is a number, and take NaN as 0 for `line_gap`. About 6 lines.

### 11.49 A `draw` with both `paint` and `pixel` gets a warning, and the chapter calls it an error

`spec`. crates/mosaic_check/src/primitives.rs:327-336

spec/src/chapters/11-layout.typ:555: `layout.function`, "a `draw` neither `paint` nor `pixel` or both"

```mosaic
draw Both() {
  func paint(canvas: Canvas, size: Size) { canvas.fill_rect(Rect(0px, 0px, size.width, size.height), #ff0000) }
  func pixel(at: Point, size: Size) -> Color { return #0000ff }
}
export component App { Both(size: 10px) }
```

`mosaic check c/both.mos`.

**Happens.** A warning `name.unused`: "nothing in `Both` uses the function `pixel`", with the note "with both, by `paint`". By the chapter this is the error `layout.function`.

**Should.** The code is wanted by crates/mosaic_check/tests/cases/drawing.txt, and it is better: the program runs, and the message says which one counts.

**Correction.** "… or a `draw` neither `paint` nor `pixel`, or …", and after line 556: "In a `draw` with both, `paint` counts, and `pixel` gets this warning."

### 11.50 The width of a `layout` can follow a height, and a note in the chapter excludes that

`spec`. crates/mosaic_layout/tests/programs.rs:109 (`a_width_that_depends_on_a_height_follows_it`)

spec/src/chapters/11-layout.typ:8: "A width never depends on a height, except on one given in `px` together with a ratio"

```mosaic
layout Turned() {
  func arrange(children: Children, limits: Limits) -> Size {
    children[0].place(x: 0px, y: 0px)
    return Size(children[0].height, children[0].width)
  }
}
export component App {
  state high = false
  Row(align: .start) {
    Turned(id: "a") {
      Box(id: "b", label: "b", width: 20px, height: if high { 100px } else { 60px }, on click => high = !high)
    }
    Box(size: 5px)
  }
}
test "a width that follows a height" {
  let v = render App() at (400px, 300px)
  let before = v.by_id("a").bounds.width
  v.by_id("b").click()
  print("$before, then ${v.by_id("a").bounds.width}")
  expect false
}
```

`mosaic test c/turned.mos`.

**Happens.** "60px, then 100px": the width of a `layout` follows the height of its child, as its program says.

**Should.** That is right, and crates/mosaic_layout/tests/programs.rs:109 wants it. The note is wrong for a `layout`.

**Correction.** "… except on one given in `px` together with a ratio, and in a `layout`, whose program can use the heights of its children for its width."

### 11.51 Three messages about `pixel` don't say what is wrong

`mosaic_shader`. crates/mosaic_shader/src/pixel.rs:130 and 219 (`FORMS`), crates/mosaic_shader/src/lower/mod.rs:354-361

spec/src/chapters/11-layout.typ:544-547 (`gpu.unsupported`): messages about `pixel`

```mosaic
draw Stops() {
  func pixel(at: Point, size: Size) -> Color { panic("not yet") }
}
export component App { Stops(size: 10px) }
```

`mosaic check c/shader.mos; mosaic check c/shader_layer.mos`.

**Happens.** "A shader is a function like `pixel(at: Point, size: Size) -> Color`", which is what is written. In c/shader_layer.mos a wrong use of the type `Layer` gets its own good error, and before it a second one, "`Glass.pixel` can't be used on a graphics card … It isn't what the checker makes". In c/shader.mos, `colors.first` of a list says "It has no memory that grows", and not that a list of known length is needed as a parameter.

**Should.** For the first, that `pixel` has to give a color in some case. No second error after the first. For the last, a way on.

**Correction.** Three texts, and no problem of the shader if the checker has already reported one in the function or in what it calls. About 15 lines.

### 11.52 Words from CSS get errors without a way on, and arguments without an effect get none

`mosaic_check`. crates/mosaic_check/src/suggest/views.rs:350 (`ARGUMENTS`), 445 (`paddingLeft`)

docs/design/language.md, layout: words from CSS and other toolkits, and arguments without an effect

```mosaic
export component App {
  Column {
    Row(wrap: true) { "a" }
    Column(overflow: .scroll) { "a" }
    Text("a", align: .center)
    Box(pad_left: 8px) { "a" }
    Box(sticky: true) { "a" }
    Layer(anchor: .bottom) { "a" }
    Grid(columns: "1fr 1fr") { "a" }
    Row {
      Box(fill: 50%) { "a" }
    }
    Box(justify: .center) { "a" }
    Box(aspect: "16:9") { "a" }
    Box(size: (10px, 20px)) { "a" }
  }
}
```

`mosaic check c/words.mos; mosaic check c/no_effect.mos`.

**Happens.** 11 errors, and none of them offers a way on ("maybe: …"), though `paddingLeft` is known. c/no_effect.mos has "no problems", and nothing in it does what it says: `Grid(columns: [50%, 50%])` gives two columns that hug, `column_span` outside of a `Grid`, `sticky` outside of a `Scroll`, `align_self` on a `Layer`, `min_width: 200px, max_width: 100px`, and `aspect: -1.0`.

**Should.** `Flow`, `Scroll` or `clip: true`, `text_align`, `pad_start`, `.top`, `.window_bottom` or `.below`, `[1fr, 1fr]`, `width: 50%`, `align`, `16.0 / 9.0`, and `width: 10px, height: 20px`. And a warning for what has no effect where the checker can see it.

**Correction.** One line in the list for each word, about 15 lines. The warnings are about 10 lines each.

### 11.53 Messages of `click` call a view "the generic"

`mosaic_interp`. crates/mosaic_interp/src/testing/hands.rs:162-172 (`name` takes the role and the label), crates/mosaic_interp/src/testing/tree.rs:438

docs/design/language.md, tests: messages of `click` in a test

```mosaic
export component App {
  Box {
    Box(id: "below", size: 20px)
    Box(size: 40px)
  }
}
test "covered" {
  let v = render App() at (40px, 40px)
  v.by_id("below").click()
}
test "no such id" {
  let v = render App() at (40px, 40px)
  v.by_id("nothing").click()
}
```

`mosaic test c/reached.mos`.

**Happens.** "the generic can't be reached: at its middle is the generic", and "there is no view with the id "nothing". Nothing is on the screen" above a tree with three boxes.

**Should.** "`Box #below` can't be reached: at its middle is a `Box` (c/reached.mos:4)", and for the second the ids that there are, or that no view has one.

**Correction.** Name a view without a role or label as the tree does, by its kind and `id`, and say "nothing has a role or a text" only where that is meant. About 8 lines.

## Refuted

So that nobody looks for them again:

- spec/src/chapters/11-layout.typ:379: `offset.x` of a scroll is below 0 from right to left: True (-30px in c/rtl.mos), but known and decided: docs/work/local/agents-2.md:53 has it, and docs/design/additions.md:315 says "It must send `offset.x` from 0 up from right to left". It comes with the work on positions.
- spec/src/chapters/11-layout.typ, `layout.overflow`: the warning is never reported: Known and planned: crates/mosaic_check/tests/spec.rs:24 lists it as not built, docs/design/proving.md:265 says how the prover will find it, and the board has it with `prove-command`.
- spec/src/chapters/11-layout.typ:70, direction: a `draw` counts x from the left in a window from right to left: Decided, and in the chapter since `local/texts` was joined on 25 December: "Texts, pictures, the angles of gradients and what a `draw` paints aren't mirrored."
- spec/src/chapters/09-views.typ:164: "In all other places `lazy` has no effect": without a `Scroll` only the items in the window are made: True, but it belongs to the findings of chapter 9. The code does it on purpose: the test `without_a_scroll_the_window_counts` in crates/mosaic_scene/src/tests/lists.rs:293 wants it.
- spec/src/chapters/09-views.typ:168: the assumed height of missing items is learned only once: True, but it belongs to the findings of chapter 9.
- spec/src/chapters/11-layout.typ:487: a parameter of a `layout` that needs the size, such as `Tall(gap: self.width / 10)`, is refused in a `Row` though it changes no width: The checker can't see what `arrange` does with the parameter, and it could decide the width. `min_width: 0px`, which the message offers, is the way out. The two other cases of this finding are confirmed (c/clip.mos, c/clip_layer.mos).
- spec/src/chapters/11-layout.typ:485: the proposal to refuse padding of the root view that needs `self.width`: docs/design/language.md:446 does exactly that in `SaveBar`: `when self.width < 480px { set pad = space.sm }`. Only padding that makes the box larger than its width is a problem, and that is confirmed with another correction (c/padding.mos).
- spec/model/check_layout.py: the claim that nothing runs it: ci/whole.py:650 runs it.

## Sentences that hold, but that no test would notice if they broke

- Container size: run what `check` accepts and ask that it comes to rest, and that it is as wide as with `min_width: 0px`. The cases in floors.txt and rules.txt only compare messages. Lists to begin with: a/floors.py, a/roots.py, a/stands.py, c/run1.py with c/s1.txt, c/s2.txt, c/s3.txt, c/s4.txt, c/s5.txt and c/s6.txt, and all programs named above. The command that these and the other scripts test is `$MOSAIC`, or `mosaic`.
- `stick_to_end` near the end: 0.6, 1, 1.5 and 2px away, and `.both` after a move sideways. crates/mosaic_scene/src/tests/scrolling.rs knows only 0 and 30px.
- `.pointer`: at the edge of the window where it changes sides, with a `gap`, with content that fills, and after Enter, a press by assistive technology and the menu key.
- From the source to the engine: `line_gap`, `column_span`, `row_span` and `max_height` are in no test that goes through a program. Random programs against spec/model/layout.py would find mistakes between them (a/gen.py with a/model.py, which run in the folder of the repository: 400 programs, and none differs).
- `place` twice for one child, where the last time counts, `child.width` before and after placing, a place that is NaN (0), and one above 10^9 (a/last/a5.mos, b/final/u.mos).
- A child that a `layout` doesn't place: it can't be hit, has no focus and isn't in the accessibility tree, and it keeps its text and its place in a scroll (a/y2.mos, c/pages.mos).
- Layers and sticky views in spec/model/layout.py, which leaves both out, also a sticky view in a sticky view (a/gen3b.py with a/layers.py, and a/gen6.py: 400 programs each, and none differs; c/sticky.mos).
- The limits of `gpu.unsupported`: 39 and 40 numbers with `Layer`, 49 and 50 without, exactly 4 pictures. crates/mosaic_check/tests/cases/drawing.txt has only one far above.
- Rounding in terminals: `max_width`, `min_height`, `max_height`, `line_gap`, `.fit(…)`, the `gap` of a `Column`, padding that becomes 0, and halves. crates/mosaic_layout/tests/placing.rs:339 has one row of values (a/gen10.py: 60 programs, and none differs).
- Pictures and drawings in a window from right to left: crates/mosaic_scene/src/tests/frames.rs:342 only has left to right.
- `sticky` in a `Layer` inside of a `Scroll`: the scroll outside doesn't count (a/k2.mos).
- `self.width`, `resize` and the boxes that tests see with sizes such as 10.4px. crates/mosaic_scene/src/tests/frames.rs only has whole numbers.
- A `draw` with a picture is painted again when the picture arrives: `Runtime::set_picture` is in no test of mosaic_interp.
- An effect in a terminal shows nothing, and what is behind it stays (a/z6.mos).
- The promise of 1/64px up to 16384px: crates/mosaic_layout/examples/trees.rs:48 makes windows of at most 900px.
- Whole pictures at the scales 1, 1.25, 1.5, 1.75, 2, 2.5 and 3 against the rounding of the chapter, with borders and children that fill (a/gen7.py with c/runs.py does it without borders and without 2.5: 600 pictures, and none differs; c/seam.mos, c/line.mos, c/drawseam.mos).
- A limit that is NaN counts as unset (b/final/u.mos), and a component whose root statement shows nothing keeps the size that it had (b/final/kept.mos).
- `.natural` against `.contain`: `fitting_pictures` in crates/mosaic_scene/src/tests/frames.rs expects the same three pixels for both, so it can't tell them apart. Also a picture that is larger than its place and is cut, and the limits 10^-6 and 10^6 of a ratio (b/final/u2.mos).
- Lazy columns against the same column without `lazy`: `justify`, `scale`, offsets, `sticky`, a given height, and state after a short way there and back (c/lazyend.mos, c/lazyscale.mos, c/lazysticky.mos, c/lazyhigh.mos, c/lazystate.mos).
