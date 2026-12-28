# Chapters 9 and 10, views and style: where the program does something else

Two readers compared chapters 9 and 10 of the specification, and the properties of appendix B, with the tool: the checker, the interpreter, the layout and the painter. One of them went sentence by sentence, the other one wrote programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 7. **What stands here is what was left: 91 findings.** All programs ran once more with `ab4539ea` on 25 December 2026, and what stands below is what they do there.

*Serious* means that a program is accepted, and then stops or shows or does something wrong. It is *normal* if only rare programs get there or little is wrong, and if a fix leads into the next error or changes what was meant. *Small* are messages, and sentences of the specification where the program is right and the sentence isn't. No correction was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentence of the specification, a program with its command, what happens, what should happen, and a correction. Names such as `c/exit-list.mos` are programs in [`chapter-9-10-programs.txt`](chapter-9-10-programs.txt), whose first lines say how to unpack it. Many have a test that ends with `expect false`, so that `mosaic test` shows what the program prints. Line numbers are those of `ab4539ea` too. Numbers such as 11.30, 7-8.12 and 2-3.8 are findings in the files of those chapters. Files such as `09-views.typ` and `b-properties.typ` are in `spec/src/chapters`, `language.md` is in `docs/design`, and `13-motion.md` in `docs/guide`.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `mosaic_check` | **9**: 9 to 13, 17 to 20 | **10**: 31, 34, 37, 40, 41, 43, 48 to 50, 52 | **11**: 66, 70, 79, 80, 82, 84, 86 to 90 |
| `spec` |  | **6**: 36, 38, 39, 45 to 47 | **18**: 58 to 65, 67 to 69, 71 to 74, 76 to 78 |
| `mosaic_interp` | **9**: 1, 2, 5 to 8, 15, 22, 26 | **2**: 35, 44 | **1**: 75 |
| `mosaic_scene` | **6**: 14, 16, 23 to 25, 27 | **4**: 28 to 30, 42 |  |
| `mosaic_syntax` |  | **6**: 51, 53 to 57 | **4**: 81, 83, 85, 91 |
| `mosaic_ir` | **2**: 3, 4 |  |  |
| `mosaic_tools` | **1**: 21 | **1**: 33 |  |
| `std` |  | **1**: 32 |  |

In this table and the next one, 9 is 9-10.9. A finding stands once, where most of its correction belongs. These need a sentence in the specification as well: 2, 11 to 13, 21, 35, 37, 40, 41, 44, 70.

Files where three findings or more meet, so that whoever changes one of them can take the others along:

| File | Here | In other chapters |
| --- | --- | --- |
| `crates/mosaic_check/src/comps/rules/keys.rs` | 10 to 13, 31, 32, 66 |  |
| `crates/mosaic_check/src/body/view/call.rs` | 7, 17, 18, 37, 40 | 7-8.13, 7-8.17 |
| `crates/mosaic_check/src/body/view/args.rs` | 49, 80, 84, 86 |  |
| `crates/mosaic_check/src/suggest/views.rs` | 49, 80, 84, 89 | 11.52 |
| `crates/mosaic_ir/src/style.rs` | 3, 4, 21, 38 |  |
| `crates/mosaic_scene/src/lazy.rs` | 14, 16, 29, 30 | 11.15, 11.16, 11.17, 11.30 |
| `crates/mosaic_scene/src/restyle.rs` | 4, 23, 27, 41 | 11.30 |
| `crates/mosaic_syntax/src/parser/foreign/block.rs` | 53, 55, 57, 83 | 2-3.8, 2-3.19, 2-3.25, 4.23, 5-6.24, 7-8.75 |
| `crates/mosaic_check/src/body/view/block.rs` | 9, 48, 79 |  |
| `crates/mosaic_check/src/body/view/fit.rs` | 7, 18, 37 |  |
| `crates/mosaic_check/src/body/view/style.rs` | 3, 20, 70 |  |
| `crates/mosaic_interp/src/plan/views.rs` | 2, 15, 21 |  |
| `crates/mosaic_interp/src/runtime/events.rs` | 5, 22, 44 |  |
| `crates/mosaic_interp/src/runtime/items.rs` | 1, 8, 33 |  |
| `crates/mosaic_interp/src/runtime/theme.rs` | 5, 6, 35 |  |
| `crates/mosaic_syntax/src/parser/recover.rs` | 51, 54, 85 | 4.92, 11.33 |

## Serious

### 9-10.1 A view that comes back while it is leaving is there twice, and starts from the far end

`mosaic_interp`. crates/mosaic_scene/src/motion/comings.rs:245, `continue_from`, does what the chapter says, but only tests of the scene call it. crates/mosaic_interp/src/runtime/items.rs and crates/mosaic_interp/src/runtime/make.rs never do.

Chapter 9, "Views that come and go" (09-views.typ:291): "If a view is made that has the same identity as one that is still leaving, the leaving one disappears, and `enter` starts from the look of the moment." language.md:412 and the guide (13-motion.md:99) promise the same.

```mosaic
export component App {
  state on = true
  Column {
    if on { Box(id: "a", size: 40px, enter: Transition(offset_x: 100px, motion: linear(160ms)), exit: Transition(offset_x: -100px, motion: linear(160ms))) }
    Button("on", on click => on = !on)
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  let a = v.by_id("a")
  v.find(.button, "on").click()
  clock.advance(80ms)
  print("leaving, at ${a.shown.box.x}")
  v.find(.button, "on").click()
  print("back, at ${v.by_id("a").shown.box.x}")
  clock.advance(80ms)
  print("80ms later, at ${v.by_id("a").shown.box.x}")
  expect false
}
```

`mosaic test c/coming-back.mos`.

**Happens.** "leaving, at -50px", "back, at 100px", "80ms later, at 50px". The new view starts at the far end of `enter`, and the old one goes on leaving beside it, so for a moment both are painted. An item of a `for` that comes back under the same `key` does the same. `check` has no problems.

**Should.** "back, at -50px", 80ms later "-25px", and only one box. The code is wrong. Whoever opens and closes something quickly sees it twice, and sees it jump.

**Correction.** The interpreter remembers what is leaving at which place of a block and under which key: items of a `for`, views of an `if`, `match` or slot, and root views of components. When a view with this identity is made, it calls `continue_from`. About 60 lines, and a test with this program.

### 9-10.2 The code of `exit` runs once more when its condition no longer holds, and can stop the program

`mosaic_interp`, `mosaic_check`, `spec`. crates/mosaic_interp/src/runtime/remove.rs:22 `exits_again` and 67 `layer_exits`; crates/mosaic_interp/src/plan/views.rs:444-451 finds the codes that belong to `exit`. The checker takes the conditions around the view as a proof for this code too.

Chapter 9, "Views that come and go" (09-views.typ:286): "The code of `exit` runs once more when the view leaves, with the values that the cells have then." The same in 14-execution.typ:215 and language.md:413.

```mosaic
export component App {
  state count = 1
  Column {
    if count > 0 { Box(size: 10px, exit: Transition(offset_x: 1px * (100 / count))) }
    Button("less", on click => count -= 1)
  }
}
test "x" {
  let v = render App()
  v.find(.button, "less").click()
}
```

`mosaic check c/exit-divides.mos; mosaic test c/exit-divides.mos`.

**Happens.** `check` has no problems. The click stops the program: "error[int.divide_by_zero]: division by zero", though the view stands in `if count > 0`. With a list it is the same: c/exit-list.mos has `exit: Transition(offset_x: xs[i])` in a loop and stops with "error[list.index]: position 1 is outside of a list with 1 item" when the list gets shorter. In c/exit-type.mos the code calls a function that takes `type Pos = int where self > 0`. It prints "part of 1", and then "part of 0".

**Should.** A view can leave without stopping the program, and a function never gets a value that its type forbids. The condition around the view is what makes this code right, and it no longer holds when the code of `exit` runs again. The code is wrong, and the chapter should say what happens then.

**Correction.** In the interpreter: if the code of `exit` stops when it runs once more, the value from before counts (about 10 lines). In the checker: the conditions around a view prove nothing for the code in its `exit`, so `part(count)` is an error there (about 20 lines). A sentence for 09-views.typ:286: "The conditions around the view may no longer hold then, so they prove nothing in this code. If it stops, the view leaves with the value from before."

### 9-10.3 The value of a `set` is worked out also while its condition doesn't hold, and can stop the program

`mosaic_ir`. crates/mosaic_ir/src/style.rs:22 ("every one is evaluated, whether its rule holds or not") and 333 `rules`; crates/mosaic_interp/src/runtime/nodes.rs:246 and crates/mosaic_interp/src/runtime/update.rs:408 run them all; crates/mosaic_check/src/body/view/style.rs:513 assumes the condition.

Chapter 10, "Conditions" (10-style.typ:140): "While $c$ holds, the settings in the block apply." And "Value in a call" (199): "If the condition holds and the block gives $p$ a value, that is the result."

```mosaic
component Bar {
  property all: int
  Box(id: "a", height: 10px, when all != 0 { set width = 1px * (100 / all) })
}
export component App { Bar(0) }
```

`mosaic check c/rule-divides.mos; mosaic tree c/rule-divides.mos`.

**Happens.** `check` has no problems. `tree` says "error[int.divide_by_zero]: division by zero" at `100 / all`, though the condition is `all != 0`. In c/rule-refined.mos, `when count > 0 { set width = part(count) }` gives a function for numbers above 0 the number 0. In c/rule-runs.mos, `when !xs.is_empty { set width = 1px * xs[0] }` stops with "error[list.index]: position 0 is outside of a list with 0 items".

**Should.** The value of a `set` is worked out only while its condition holds, like the code in an `if`. The checker counts on that: it takes the condition as a proof for the code in the braces, and so it accepts what then stops. The code is wrong.

**Correction.** In `Split::rules`, the value of a rule whose condition is code of the program becomes "the value if the condition holds, otherwise none". That is about 40 lines, for all backends at once. Conditions that only the scene knows, such as `hovered`, prove nothing, so nothing changes for them. 14-execution.typ:230, which lists the pieces of view code, should name the value of a `set` and say when it is worked out.

### 9-10.4 A token that is given to a component has the value of the theme inside of it, not that around the call

`mosaic_ir`. crates/mosaic_ir/src/style.rs:389 (a token that stands alone becomes `StyleValue::Token`); crates/mosaic_scene/src/restyle.rs:128 (one theme for all calls of a node).

Chapter 10, "The theme of a part" (10-style.typ:77): "The other arguments and the block of this call use $T$ too." That is only the call that has `theme:`.

```mosaic
theme Wide { space { md = 40px } }
component Panel { Row(theme: Wide) { Box(size: 10px) } }
export component App {
  state on = true
  Column(align: .start) {
    Panel(pad: space.md)
    Panel(pad: if on { space.md } else { 0px })
  }
}
```

`mosaic tree c/theme-of-call.mos`.

**Happens.** "Panel 0,0 90x90 pad 40" and "Panel 0,90 34x34 pad 12". The same value, written in two ways, gives two distances. The first is taken from the theme of the root view in `Panel`, the second from the theme around the call. `dark` does the same: in c/theme-of-call-dark.mos, `Panel(when dark { set pad = 5px })` has a pad of 5, and `Panel(pad: if dark { 5px } else { 0px })` has none.

**Should.** 12 both times, and no pad for both lines of the second program. The call of `Panel` has no `theme:`, so its arguments use the theme around it. The code is wrong. Otherwise nobody can say what `space.md` is without reading the component that is called.

**Correction.** If the root view of the component can have a `theme`, `Split` makes computed values of the tokens and of `dark` in the calls around it, as it does for `self.width` with `other_width` (crates/mosaic_ir/src/style.rs:294). About 30 lines.

### 9-10.5 Handlers and lambdas in a part with another theme see the theme around the part

`mosaic_interp`. crates/mosaic_interp/src/runtime/theme.rs:142 `pile_for`; crates/mosaic_interp/src/runtime/remove.rs:194 `tell` and crates/mosaic_interp/src/runtime/events.rs:259 `call_handler` call handlers without the theme of their view.

Chapter 10, "The theme of a part" (10-style.typ:77 and 79): "The other arguments and the block of this call use $T$ too." and "A function uses the theme of the code that calls it." language.md:406: "the view, its other arguments and everything inside use another theme".

```mosaic
theme Night { look { dark = true } }
export component App {
  state seen = ""
  Column(theme: Night) {
    Text("shown $dark, clicked $seen", id: "t", on click => seen = "$dark")
  }
}
test "x" {
  let v = render App()
  v.by_id("t").click()
  print(v.text)
  expect false
}
```

`mosaic test c/theme-in-handler.mos`.

**Happens.** "shown true, clicked false". A lambda that is given to a component has the same mistake: c/theme-in-lambda.mos shows "here true, the lambda false".

**Should.** true each time. The handler and the lambda are arguments of views in the part with `Night`. The code is wrong. The design for later says that a handler belongs to the place of its component (docs/design/themes.md:356). For somebody who writes programs that is worse, because one word then means two things in one line. So that sentence should change as well. If it is meant to stay, chapter 10 has to say it.

**Correction.** A handler is called with the theme of its node, and a lambda keeps the theme of the place where it was made. About 30 lines.

### 9-10.6 A text that shows `dark` isn't made again when the theme of its part changes

`mosaic_interp`. crates/mosaic_interp/src/runtime/theme.rs:396 `expect_theme` looks only for `Dep::Theme`; crates/mosaic_interp/src/plan.rs:550 gives code that reads `dark` a `Dep::Lazy`.

Chapter 10, "Tokens" (10-style.typ:10): "When the theme changes there, everything that uses the token follows." And 70: `dark` is `look.dark` of the theme in force.

```mosaic
theme Night { look { dark = true } }
export component App {
  state night = false
  Column(theme: if night { Night } else { none }) {
    Text("$dark", id: "a", on click => night = true)
  }
}
test "x" {
  let v = render App()
  v.by_id("a").click()
  print(v.by_id("a").text)
  expect false
}
```

`mosaic test c/theme-changes.mos`.

**Happens.** "false". After the click the part has the theme `Night`, but the text that shows `dark` isn't made again. If `night` is true from the start, it says "true".

**Should.** "true". The code is wrong.

**Correction.** Code that reads `dark` gets `Dep::Theme` as well, or `expect_theme` also wakes code with that `Dep::Lazy`. About 4 lines.

### 9-10.7 A `let` in a part with another theme has the value of the theme around it

`mosaic_interp`, `mosaic_check`. crates/mosaic_interp/src/runtime/cells.rs:95 (`theme_now` is taken away while a `let` is worked out); crates/mosaic_check/src/body/view/call.rs:383-387 (the braces of a view with `theme:` have no block of their own, so nothing says where the `let` stands); crates/mosaic_check/src/body/view/fit.rs:207 `settled` puts larger values into a `let` of the block around.

Chapter 10, "The theme of a part" (10-style.typ:77): "The other arguments and the block of this call use $T$ too."

```mosaic
theme Night { look { dark = true } }
export component App {
  state on = true
  func ask() -> bool = dark
  Column(theme: Night) {
    let a = dark
    Text("a let: $a, without: $dark")
    if on {
      let b = ask()
      Text("a let: $b, without: ${ask()}")
    }
  }
}
```

`mosaic tree c/theme-let.mos`.

**Happens.** Twice "a let: false, without: true". A name for an expression changes what it is. The checker makes such a `let` by itself for larger values that go to a template: in c/theme-template-value.mos, `Box(theme: Night, use Sized(if dark { 7px } else { 20px }))` is 390x20, and with the same value as the argument `height` it is 390x7.

**Should.** "a let: true, without: true", and 7px both times. The code is wrong.

**Correction.** The braces of a view with `theme:` become a block of their own that has this theme, and a `let` is worked out with the theme of its block. The values for templates of this call go into that block too. About 20 lines.

### 9-10.8 The items of a lazy column don't have the theme of their part

`mosaic_interp`. crates/mosaic_interp/src/runtime/items.rs:407-421, `lazy_ranges`: `enter_theme` gets the scope of the view, not the place of the column.

Chapter 10, "The theme of a part" (10-style.typ:76): "`theme: T` in the call of a view or component puts $T$ in force for it, for all of its own code, and for everything that is shown inside."

```mosaic
theme Night { look { dark = true } }
export component App {
  Column(theme: Night) {
    Scroll(height: 60px, id: "list") {
      Column(lazy: true) { for i in 0..<100 { Text("$i $dark", height: 30px) } }
    }
  }
}
test "x" {
  let v = render App()
  print(v.text)
  v.by_id("list").scroll(Point(x: 0px, y: 900px))
  print(v.text)
  expect false
}
```

`mosaic test c/theme-lazy.mos`.

**Happens.** "0 false" to "6 false", and after scrolling "23 false" to "38 false". The items of a lazy column don't have the theme of the part in which they are shown. With `lazy: false` all of them say "true".

**Should.** "true" for all items. The code is wrong.

**Correction.** Take the theme from the place of the column, as when its children are first made. About 6 lines.

### 9-10.9 Strings in braces don't get the template that a theme has for `Text`

`mosaic_check`, `mosaic_interp`. crates/mosaic_check/src/body/view/block.rs:231 `text` makes the node without the templates of the theme; crates/mosaic_interp/src/runtime/make.rs:538 `make_text` does the same for strings in slots.

Chapter 10, "Templates of a theme" (10-style.typ:97): "`use T(…) for C` in a theme applies a template to every use of the component $C$ while the theme is in force." And 09-views.typ:17: a string in a view block is `Text(e)`.

```mosaic
template Tall for Text { set height = 50px }
theme Big { use Tall for Text }
export component App { Column(theme: Big) { "a string"; Text("a call") } }
```

`mosaic tree c/theme-strings.mos`.

**Happens.** Text "a string" is 390x24, Text "a call" is 390x50.

**Should.** Both are 50px high. The code is wrong. Most programs write their texts as strings in braces, so a theme that changes all texts misses most of them.

**Correction.** A string goes the same way as a call of `Text`, in the checker and for slots in the interpreter. About 15 lines.

### 9-10.10 A view with a state that is given as an argument needs no `key`, and its state goes to another item

`mosaic_check`. crates/mosaic_check/src/comps/rules/keys.rs:65 `comp_use` never looks at the arguments of a call; the walk over views is in crates/mosaic_check/src/comps/rules/walk.rs:141.

Chapter 9, *Keys* (09-views.typ:99): "Without `key`, a `for` is an error if its block can hold something that would then belong to the wrong item", and "also inside the components that it uses".

```mosaic
component Memory { property name: string; state n = 0; Text("$name $n", on click => n += 1) }
component Holder { property children: View; Row { children } }
func fresh(x: string) -> View = Memory(x)
export component App {
  state xs = ["a", "b"]
  Column {
    for x in xs { Holder(children: fresh(x)) }
    Button("remove", on click => xs = ["b"])
  }
}
test "x" {
  let v = render App()
  v.find(.button, "a 0").click()
  v.find(.button, "remove").click()
  print(v.text)
  expect false
}
```

`mosaic check c/key-argument.mos; mosaic test c/key-argument.mos`.

**Happens.** `check` has no problems. After a click on `a` and removing `a`, the program shows "b 1": `b` has the counter of `a`. `check` also accepts a slot with another name (`Holder(content: fresh(x))`), a list of views (`Holder(rows: [fresh(x)])`) and a function that gives a view (`Holder(make: () => fresh(x))`). With braces, `Holder { fresh(x) }`, it reports `view.key`.

**Should.** `view.key` at the `for`. The code is wrong.

**Correction.** `comp_use` also looks at arguments that are views, lists of views or functions that give views, as `in_blocks` does for a slot. About 15 lines.

### 9-10.11 A gesture with a state needs no `key`, and goes on counting for another item

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/rules/keys.rs:56 `node` looks at the kind of a view and at `enter`, `exit` and `shared`, but not at its gestures.

Chapter 9, *Keys* (09-views.typ:99-104): the list of what a block can hold that "would then belong to the wrong item". It doesn't name gestures.

```mosaic
gesture Taps { event tap(n: int); state n = 0; when idle { on pointer_down { n += 1; tap(n) } } }
export component App {
  state xs = ["a", "b"]
  Column {
    for x in xs { Box(id: x, size: 40px, use Taps(on tap(n) => print("$x $n"))) }
    Button("remove", on click => xs = ["b"])
  }
}
test "x" {
  let v = render App()
  v.by_id("a").click()
  v.by_id("a").click()
  v.find(.button, "remove").click()
  v.by_id("b").click()
  expect false
}
```

`mosaic check c/key-gesture.mos; mosaic test c/key-gesture.mos`.

**Happens.** `check` has no problems. The program prints "a 1", "a 2", and after removing `a` the first click on `b` prints "b 3".

**Should.** `view.key` at the `for`. A gesture has a `state`, and that belongs to the item. The code is wrong, and the list should name it.

**Correction.** A gesture with a `state` counts, at a view and at a call of a component. About 8 lines. One line for the list: "a view with a gesture that has a `state`".

### 9-10.12 A service that a loop provides needs no `key`, and goes to another item

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/rules/keys.rs:98 `in_blocks` looks at views, components and slots, but not at `provide`.

Chapter 9, *Keys* (09-views.typ:99-104): the list of what a block can hold that "would then belong to the wrong item". It doesn't name `provide`.

```mosaic
service store { state n = 0; func up() { n += 1 } }
component Uses { property name: string; consume store; Text("$name ${store.n}", on click => store.up()) }
export component App {
  state xs = ["a", "b"]
  Column {
    for x in xs { provide store = store() { Uses(x) } }
    Button("remove", on click => xs = ["b"])
  }
}
test "x" {
  let v = render App()
  v.find(.button, "a 0").click()
  v.find(.button, "remove").click()
  print(v.text)
  expect false
}
```

`mosaic check c/key-service.mos; mosaic test c/key-service.mos`.

**Happens.** `check` has no problems. After a click on `a` and removing `a`, the program shows "b 1": `b` has the service that was made for `a`.

**Should.** `view.key` at the `for`. The `provide` makes a service for each item, and the service has a state. The code is wrong, and the list should name it.

**Correction.** A `provide` that makes a service counts. About 8 lines. One line for the list: "a `provide` that makes a service".

### 9-10.13 `enter` needs no `key` if `.forever` stands anywhere in it, also in a branch that never runs

`mosaic_check`, `spec`. crates/mosaic_check/src/comps/rules/keys.rs:28 `repeats_forever` is true if `.forever` stands anywhere in the value.

Chapter 9, *Keys* (09-views.typ:103), in the list of what needs a key: "a view with `enter`, `exit` or `shared`".

```mosaic
export component App {
  state xs = ["a", "b"]
  property forever: bool = false
  Column {
    for x in xs { Box(id: x, size: 20px, enter: Transition(offset_x: 100px, motion: linear(100ms), repeats: if forever { .forever } else { .once })) }
    Button("add in front", on click => xs = ["new", "a", "b"])
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  clock.advance(200ms)
  v.find(.button, "add in front").click()
  for x in ["new", "a", "b"] { print("$x comes in at ${v.by_id(x).shown.box.x}") }
  expect false
}
```

`mosaic check c/key-enter-branch.mos; mosaic test c/key-enter-branch.mos`.

**Happens.** `check` has no problems. After "new" is added in front: "new comes in at 0px", "a comes in at 0px", "b comes in at 100px". The last item, which was there before, comes in, and the new one doesn't.

**Should.** `view.key` at the `for`. The checker leaves out an `enter` that repeats for ever, as that of a spinner, because it looks the same for every item. Here `.forever` stands only in a branch that never runs. The code is wrong, and the list doesn't name the exception.

**Correction.** It is true only if every branch of an `if` or `match` has `.forever`. About 6 lines. In the list: "a view with `exit` or `shared`, or with an `enter` that doesn't repeat for ever".

### 9-10.14 Whoever scrolls upward in a lazy column with items of different heights is thrown back to its end

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:418 and 432-433: the item that is held in its place can be one that was never made. Its height then changes from the assumed to the true one, but the place in it stays. Also 191 `at_top`, and 567-570 `covered`: items are asked for only when the visible part itself isn't covered.

Chapter 9, *Lazy columns* (09-views.typ:164): "The list is laid out as if all items existed."

```mosaic
export component App {
  Scroll(height: 100px, id: "s") {
    Column(lazy: true) { for i in 0..<100 { Text("$i", height: if i < 5 { 300px } else { 20px }) } }
  }
}
test "x" {
  let v = render App()
  let s = v.by_id("s")
  let first = () => v.find_all(.text).filter(t => t.bounds.y >= 0px)[0].text
  for _ in 0..<5 { s.scroll(by: Point(0px, 100000px)) }
  var seen = "at the end ${first()}, then up by two items each time:"
  for _ in 0..<12 { s.scroll(by: Point(0px, -40px)); seen += " ${first()}" }
  print(seen)
  expect false
}
```

`mosaic test c/lazy-up.mos`.

**Happens.** "at the end 95, then up by two items each time: 95 93 95 93 91 95 93 91 89 95 93 91". Each time the wheel turns, the list should go up by 40px. Every few steps it jumps back to its end.

**Should.** "93 91 89 87 …". The code is wrong. Whoever scrolls upward in a list with heights that differ sees it jump, and hardly gets on.

**Correction.** Hold the first visible item whose height is known, and ask for items as soon as the margin around the visible part isn't covered. About 20 lines, and a test with heights that differ.

### 9-10.15 `lazy: true` makes all items at once if an item isn't exactly one view, and nothing says so

`mosaic_interp`. crates/mosaic_interp/src/plan/views.rs:636 `one_each`, 638 `is_lazy`, 648 `can_be_lazy`.

Chapter 9, *Lazy columns* (09-views.typ:164): "With `lazy: true`, a `Column` that is inside a vertical `Scroll` makes the items of a `for` directly in it only when they come near the visible part."

```mosaic
component One { Scroll(height: 200px) { Column(lazy: true) { for i in 0..<200 { Text("$i") } } } }
component Two { Scroll(height: 200px) { Column(lazy: true) { for i in 0..<200 { Text("$i"); Divider() } } } }
component Either { Scroll(height: 200px) { Column(lazy: true) { for i in 0..<200 { if i == 0 { Text("first") } else { Text("$i") } } } } }
component Function { func line(i: int) -> View = Text("$i"); Scroll(height: 200px) { Column(lazy: true) { for i in 0..<200 { line(i) } } } }
component List { property children: View; Scroll(height: 200px) { Column(lazy: true) { children } } }
component Slot { List { for i in 0..<200 { Text("$i") } } }
test "x" {
  print("one text ${(render One()).find_all(.text).count}")
  print("two views ${(render Two()).find_all(.text).count}")
  print("an if ${(render Either()).find_all(.text).count}")
  print("a function ${(render Function()).find_all(.text).count}")
  print("the for in a slot ${(render Slot()).find_all(.text).count}")
  expect false
}
```

`mosaic test c/lazy-not.mos`.

**Happens.** "one text 11", "two views 200", "an if 200", "a function 200", "the for in a slot 200". Only an item that is exactly one view or one component is made late. All others are made at once, and nothing says so. (That something before the `for` does the same is known: docs/work/local/seeing.md.)

**Should.** A few texts in the first four cases. The last `for` isn't directly in the column, so there the chapter allows it. The code is wrong. Whoever writes `lazy: true` for a list of 100,000 lines waits for all of them.

**Correction.** An item is a group with any number of views, and a group is made and removed as one. 80 lines or more. Until then a warning at `lazy: true` that says why all items are made and that one view around them helps, about 15 lines.

### 9-10.16 A lazy column with a height of its own gets several times as high

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:439 `update_pads`: the room for items that aren't made is padding of the column, and a view can't be lower than its padding.

Chapter 9, *Lazy columns* (09-views.typ:164): "The list is laid out as if all items existed."

```mosaic
export component App {
  Scroll(height: 60px) {
    Column(lazy: true, height: 100px, id: "lazy") { for i in 0..<20 { Text("$i", height: 30px) } }
  }
}
component Plain {
  Scroll(height: 60px) {
    Column(height: 100px, id: "plain") { for i in 0..<20 { Text("$i", height: 30px) } }
  }
}
test "x" {
  print("lazy ${(render App()).by_id("lazy").bounds.height}, without it ${(render Plain()).by_id("plain").bounds.height}")
  expect false
}
```

`mosaic test c/lazy-height.mos`.

**Happens.** "lazy 390px, without it 100px". Directly in the window, without a `Scroll`, c/lazy-height-window.mos says "lazy 210px, without it 100px".

**Should.** 100px each time: `height` says how high the column is, with or without `lazy`. The code is wrong.

**Correction.** Give this room to the first and the last item that exist, not to the column. About 10 to 15 lines. 11.30 is the same, with a height of 100%.

### 9-10.17 A template wins over what stands in the braces of a call, which is lost without a word

`mosaic_check`. crates/mosaic_check/src/body/view/call.rs:421 puts in the braces, and 435 `weaker_values` and 449 `final_value` look only at `call.own`, which doesn't have them.

Chapter 10, "Value in a call" (10-style.typ:200): "If an argument gives $p$ a value, that is the result." And 08-components.typ:107: "What stands in braces after the call is the argument for the property named `children`".

```mosaic
component Card { property children: View; Column { children } }
template Empty for Card { set children = Text("of the template") }
export component App {
  Column { Card(use Empty) { "of the call" }; Card(use Empty, children: Text("of the call")) }
}
```

`mosaic tree c/template-children.mos`.

**Happens.** The first card shows "of the template", the second "of the call". What stands in the braces is lost without a word.

**Should.** "of the call" both times. The code is wrong.

**Correction.** The braces count as an own argument of the call before templates are asked. About 5 lines.

### 9-10.18 A rule that doesn't hold changes the default of a property that reads a context

`mosaic_check`. crates/mosaic_check/src/body/view/call.rs:490 `default_here`; crates/mosaic_check/src/body/view/fit.rs:275 copies the context into the component that calls.

Chapter 8, defaults of properties (08-components.typ:97): "A default may use constants, tokens, pure functions, other properties and consumed contexts", and "While no argument is given it acts like a computed value".

```mosaic
context density: px = 8px
component Inner {
  consume density
  property gap2: px = density
  Box(width: gap2, height: 10px)
}
export component App {
  property wide: bool = true
  Column {
    provide density = 4px { Inner(); Inner(when !wide { set gap2 = 3px }) }
  }
}
```

`mosaic tree c/default-of-context.mos`.

**Happens.** "Inner 0,0 4x10" and "Inner 0,10 8x10". The rule doesn't hold, so it should change nothing. But because of it the default is worked out in `App`, with the value of `density` around `App` and not with that of the `provide`.

**Should.** 4x10 both times. The code is wrong.

**Correction.** The copied context is asked at the place of the call, inside of the `provide`s around it. About 15 lines.

### 9-10.19 `self.title` in a template is its parameter, not the property of the component

`mosaic_check`. crates/mosaic_check/src/templates.rs:96-144: one map for the names of parameters and of properties, with "A parameter hides a property with its name." at 143.

Chapter 10, "Conditions", *Names* (10-style.typ:162): "In a template for $C$, `self` and the names of properties are those of $C$."

```mosaic
component Card { property title: string; property note: string = ""; Text("$title: $note") }
template Marked(title: string) for Card { set note = "parameter $title, property ${self.title}" }
export component App { Card(title: "of the call", use Marked("of the template")) }
```

`mosaic tree c/template-self.mos`.

**Happens.** "of the call: parameter of the template, property of the template". `self.title` is the parameter of the template. In c/template-self-none.mos, `self.other` is accepted though `Card` has no `other`, and shows the parameter with this name.

**Should.** "parameter of the template, property of the call", and an error for `self.other`. The code is wrong. `self.` is the only way to reach a property that a parameter hides.

**Correction.** `self.` looks only at the members of the component. Parameters count only without `self.`. About 10 lines. 7-8.12 is the same.

### 9-10.20 A label at the call has no effect if the root view of the component is `.decorative`

`mosaic_check`. crates/mosaic_check/src/body/view/style.rs:157 `label` takes `.decorative` apart into a text and "hidden". A label of a call further out sets only the text.

Chapter 10, "Precedence" (10-style.typ:188): "The last one, $k_m$, is the strongest: what a component is given wins over what it does itself."

```mosaic
component Mark { Icon(.star, label: .decorative) }
export component App { Mark(label: "Starred") }
```

`mosaic tree c/decorative.mos`.

**Happens.** "Mark 0,0 24x24 hidden". The label of the call has no effect, and nothing says so.

**Should.** `image "Starred"`. The code is wrong. Somebody gives a component a label, and assistive technology stays silent.

**Correction.** A label that is a text also says that the view isn't hidden. About 15 lines.

### 9-10.21 A view with more than 256 rules and computed values passes `check`, and then nothing is shown

`mosaic_tools`, `mosaic_check`, `spec`. crates/mosaic_ir/src/style.rs:49 `MAX_SLOTS` and 247; crates/mosaic_interp/src/plan/views.rs:388; crates/mosaic_tools/src/stage/seen.rs:83 `Sight::all` and 189 `exit`: no window counts as fine.

Appendix D (d-limits.typ:6): "A program within these limits can't be rejected for its size." No limit for rules or computed values of a view is named.

```mosaic
template A(n: int) for Box { when n == 1 { set width = 1px * n }; when n == 2 { set width = 2px * n } }
template B(n: int) for Box { use A(n); use A(n + 2); use A(n + 4); use A(n + 6) }
template C(n: int) for Box { use B(n); use B(n + 8); use B(n + 16); use B(n + 24) }
template D(n: int) for Box { use C(n); use C(n + 32); use C(n + 64); use C(n + 96) }
export component App {
  state n = 1
  Box(height: 10px, use D(n), when n == 0 { set width = 3px * n })
}
```

`mosaic check c/many-rules.mos; mosaic tree c/many-rules.mos; mosaic render c/many-rules.mos --out many.png`.

**Happens.** `check` has no problems. `tree` prints nothing and ends with exit code 0, as if all were well. `render` dies: "mosaic itself is broken: index out of bounds: the len is 0 but the index is 0 (crates/mosaic_tools/src/stage/render/mod.rs:336)", exit code 3. Only a test that renders `App` (c/many-test.mos) says why: "error[program.unsupported]: a view has more than 256 computed values and conditions".

**Should.** The limit stands in the specification and the checker reports it with its place, or there is no such limit. And `tree` and `render` say why a program stopped, also if it stopped before its first window.

**Correction.** A `#limit` in chapter 10 and an error of the checker, about 20 lines. The stage shows the reason also without a window, about 15 lines.

### 9-10.22 `focus.to` doesn't reach a field that the same click has enabled

`mosaic_interp`. crates/mosaic_interp/src/runtime/events.rs:359 `move_focus` and 439 `first_focusable`; crates/mosaic_interp/src/testing/tree.rs:463 `can_focus` asks for the state of the last frame. crates/mosaic_scene/src/input/mod.rs:265 `is_disabled` does it right.

Chapter 13, *Moving it from code* (13-input.typ:267): "`focus.to("id")` acts when the views have been updated at the end of the turn."

```mosaic
export component App {
  consume focus
  state editing = false
  Column {
    TextInput(value: "Ada", label: "Name", id: "name", on change {}, disabled: !editing)
    Button("Edit", on click => { editing = true; focus.to("name") })
  }
}
test "x" {
  let v = render App()
  v.find(.button, "Edit").click()
  print("focused ${v.by_id("name").focused}, disabled ${v.by_id("name").disabled}")
  expect false
}
```

`mosaic test c/focus-enabled.mos`.

**Happens.** "focused false, disabled false". The field can be used after the click, but the focus isn't in it, and nothing says so.

**Should.** "focused true, disabled false". The code is wrong. This is the usual way to write a button "Edit".

**Correction.** `can_focus` asks for the value of `disabled` after the update, as the scene does. About 8 lines.

### 9-10.23 `autofocus` has no effect if a rule or a template of a theme sets it

`mosaic_scene`. crates/mosaic_scene/src/restyle.rs:250-254: in the first round the rules aren't known yet, and in the second one the view isn't new any more.

Chapter 13, *Moving it from code* (13-input.typ:268): "If there is no call, the first new view with `autofocus` gets the focus."

```mosaic
template Auto for TextInput { set autofocus = true }
theme T { use Auto for TextInput }
export component App {
  state open = 0
  Column {
    if open == 1 { TextInput(value: "", label: "argument", id: "1", on change {}, autofocus: true) }
    if open == 2 { TextInput(value: "", label: "rule", id: "2", on change {}, when open == 2 { set autofocus = true }) }
    if open == 3 { TextInput(value: "", label: "template of the theme", id: "3", on change {}, theme: T) }
    if open == 4 { TextInput(value: "", label: "template", id: "4", on change {}, use Auto) }
    Button("next", on click => open += 1)
  }
}
test "x" {
  let v = render App()
  for i in 1..4 {
    v.find(.button, "next").click()
    print("${v.by_id("$i").label}: ${v.by_id("$i").focused}")
  }
  expect false
}
```

`mosaic test c/autofocus-rule.mos`.

**Happens.** "argument: true", "rule: false", "template of the theme: false", "template: true".

**Should.** true four times. The code is wrong.

**Correction.** Decide about `autofocus` after the last round. About 8 lines.

### 9-10.24 A click on a `sticky` search field, or typing in it, scrolls the list back to its start

`mosaic_scene`. crates/mosaic_scene/src/edit/field.rs:479 `reveal` and 507 `show` take the place that the field has in the layout, not the one where `sticky` shows it; crates/mosaic_scene/src/edit/mod.rs:299 calls them. crates/mosaic_scene/src/input/wheel.rs:295 `reveal` does it right.

Chapter 12, text fields (12-text.typ:233): "A field with one line scrolls sideways to keep the caret in sight, and so does the nearest `Scroll` around any field." With `sticky` (11-layout.typ:383).

```mosaic
export component App {
  Scroll(height: 100px, id: "s") {
    Column {
      Text("Contacts")
      TextInput(value: "", label: "Search", on change {}, sticky: .top, z: 1)
      for i in 0..<50 { Text("Person $i") }
    }
  }
}
test "x" {
  let v = render App()
  let first = () => v.find_all(.text).filter(t => t.bounds.y >= 24px)[0].text
  v.by_id("s").scroll(by: Point(0px, 300px))
  print("scrolled: ${first()}, and the field is at ${v.find(.text_field, "Search").bounds.y}")
  v.find(.text_field, "Search").click()
  print("a click on the field: ${first()}")
  expect false
}
```

`mosaic test c/sticky-field.mos`.

**Happens.** "scrolled: Person 12, and the field is at 0px", then "a click on the field: Person 0". The field stays at the top and can be seen, but a click on it scrolls the list back to its start. Each letter that is typed into it does so too.

**Should.** The list stays at "Person 12", because the caret is in sight. The code is wrong.

**Correction.** On its way outward, `show` adds how far `sticky` has moved each view. About 15 lines. (Entry 36 of docs/work/local/site.md is another problem.)

### 9-10.25 A test with a clock and motion stops with `turn.endless` as soon as something scrolls

`mosaic_scene`. crates/mosaic_scene/src/input/bars.rs:322 `next_bars` (a scroll bar stays for 800ms and fades for 200ms, 30-31) and crates/mosaic_scene/src/frame.rs:125 `next_besides_motion`, which counts it as something other than motion; crates/mosaic_interp/src/runtime/tests.rs:186-212.

Chapter 19, test clocks (19-tests.typ:72 and 154): "A program that never becomes idle stops with `turn.endless`", and with a `TestClock` a motion goes on only when the test advances the clock.

```mosaic
export component App {
  Scroll(height: 100px, id: "s") { Box(height: 500px) }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  v.by_id("s").scroll(by: Point(0px, 10px))
  clock.advance(5000ms)
}
```

`mosaic test c/scroll-clock.mos`.

**Happens.** "error[turn.endless]: the program needs one frame after the other, without an end". The program only scrolls.

**Should.** The test passes. The code is wrong. With `motion: true`, no test can scroll and then let time pass.

**Correction.** A scroll bar that fades counts as motion for tests, so the clock of the test moves it. About 10 lines. (docs/work/local/hunt.md has corrected the case without `motion`.)

### 9-10.26 Tests don't load pictures from files, so approved screens lack them

`mosaic_interp`, `mosaic_tools`. crates/mosaic_interp/src/platform/mod.rs:116 (`Image::Url(_) | Image::Asset(_) => None`) and crates/mosaic_interp/src/tools/test_run.rs:286 (`Memory::default()`). crates/mosaic_tools/src/run/system/mod.rs:487 reads the file for `mosaic run`.

Chapter 19, *Pictures* (19-tests.typ:254): "`matches_picture("name")` paints the window as with `.exact` fidelity and compares it with the file `name.png`".

```mosaic
export component App { Image(asset("p.png"), label: "p", id: "p") }
test "x" {
  let v = render App()
  print("${v.by_id("p").bounds.width}x${v.by_id("p").bounds.height}")
  expect false
}
```

`mosaic test c/picture-from-file.mos` (`p.png` beside it is any picture, here 20 by 14 pixels).

**Happens.** "1280pxx0px". In tests, a picture from a file has no height and isn't painted, and nothing says so. `mosaic tree` shows it with 390x273. So `matches_picture` stores and approves screens without their pictures.

**Should.** "1280pxx896px", as the shape of the picture says. The code is wrong.

**Correction.** The platform of tests reads the files of the package, as `mosaic run`, `tree` and `render` do already (crates/mosaic_tools/src/stage/offstage.rs:148). About 20 lines.

### 9-10.27 A button in a layer of something disabled looks as if it could be pressed

`mosaic_scene`. crates/mosaic_scene/src/restyle.rs:269 (`node.kind != NodeKind::Layer`); crates/mosaic_scene/src/input/mod.rs:253-262 `is_off` goes on around layers; crates/mosaic_scene/src/access/walk.rs:282 tells the state.

Chapter 10, *Not by precedence* (10-style.typ:227): "`disabled` is true for a view if it is true for the view or for one around it." 152 says the same of the condition, and 19-tests.typ:202 of what a test sees.

```mosaic
export component App {
  Column(disabled: true) {
    Button("below", on click => print("below was clicked"))
    Layer { Button("in the layer", on click => print("in the layer was clicked")) }
  }
}
test "x" {
  let v = render App()
  for b in v.find_all(.button) { print("${b.label}: disabled is ${b.disabled}"); b.click() }
  expect false
}
```

`mosaic test c/layer-disabled.mos`.

**Happens.** "below: disabled is true", "in the layer: disabled is false", and no click does anything. The button in the layer looks as if it could be pressed, and assistive technology says so, but it can't.

**Should.** "in the layer: disabled is true", with the look of `when disabled`. The code is wrong: the part for clicks looks at what is around a layer, the part for looks doesn't.

**Correction.** A layer takes `disabled` from what is around it, like every other view. About 5 lines.

## Normal

### 9-10.28 `shared` moves with the `motion.settle` of the window, not with that of its part

`mosaic_scene`. crates/mosaic_scene/src/motion/places.rs:217 takes `scene.motion.settle`, of which there is one for the window.

Chapter 9, *`shared`* (09-views.typ:294): "The motion is its `animate`, or `motion.settle` if that is `.instant`." And 10-style.typ:76: `theme: T` counts "for everything that is shown inside".

```mosaic
theme Slow { motion { settle: Motion = linear(1000ms) } }
export component App {
  state on = false
  Column(theme: Slow, align: if on { .end } else { .start }) {
    if on { Box(size: 20px, shared: "knob", id: "new") } else { Box(size: 20px, shared: "knob") }
    Button("go", on click => on = true)
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true } at (220px, 100px)
  v.find(.button, "go").click()
  clock.advance(100ms)
  print("after a tenth of the time at ${v.by_id("new").shown.box.x} of 200px")
  expect false
}
```

`mosaic test c/settle-of-theme.mos`.

**Happens.** "after a tenth of the time at 127.07562255859375px of 200px". The view moves with the `motion.settle` of the window, not with that of its part.

**Should.** 20px. The code is wrong. Only the length of a motion is wrong, so this is normal and not serious.

**Correction.** Take the token from the theme of the node. About 10 lines.

### 9-10.29 A lazy column assumes the height of its first items for all others, for ever

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:428-431 sets `estimate` only as long as there is none; 137 `guess`.

Chapter 9, *choice* about lazy columns (09-views.typ:168): "The height that is assumed for items that aren't made yet may differ too. It must be the average height of the items that are, or closer to their true height."

```mosaic
export component App {
  Scroll(height: 300px, id: "s") {
    Column(lazy: true, id: "c") { for i in 0..<100 { Box(height: if i < 5 { 100px } else { 20px }) } }
  }
}
test "x" {
  let v = render App()
  print("at first ${v.by_id("c").bounds.height}")
  for _ in 0..<3 { v.by_id("s").scroll(by: Point(0px, 1000px)) }
  print("scrolled down ${v.by_id("c").bounds.height}")
  expect false
}
```

`mosaic test c/lazy-estimate.mos`.

**Happens.** "at first 5097px", "scrolled down 2865px". The true height is 2400px. The average of the first items that were made is assumed for all others, for ever.

**Should.** The assumed height follows all heights that are known, so it comes closer to 24px with each item. The code is wrong. The scroll bar has a wrong size and place.

**Correction.** The average of all heights that are known, and what is visible keeps its place when it changes. About 15 lines.

### 9-10.30 A lazy column removes items, and their state, at half of the distance that the chapter promises

`mosaic_scene`. crates/mosaic_scene/src/lazy.rs:24 `MARGIN` and 573: one distance, half of the visible height, for making and for removing.

Chapter 9, *choice* about lazy columns (09-views.typ:168): "no item is removed that is closer than the height of the visible part".

```mosaic
component Item {
  property i: int
  mount { defer { print("item $i, which ends at ${20 * i + 20}px, is removed") } }
  Box(height: 20px)
}
export component App {
  Scroll(height: 600px, id: "s") {
    Column(lazy: true) { for i in 0..<200 { Item(i) } }
  }
}
test "x" {
  let v = render App()
  v.by_id("s").scroll(by: Point(0px, 300px))
  print("scrolled by 300px")
  v.by_id("s").scroll(by: Point(0px, 50px))
  print("scrolled by 350px")
  expect false
}
```

`mosaic test c/lazy-removed.mos`.

**Happens.** 600px are visible. After scrolling by 350px, "item 1, which ends at 40px, is removed" and "item 0, which ends at 20px, is removed". They are 310px and 330px away. Their state is lost.

**Should.** They stay until they are 600px away. The code is wrong. An item loses its state in any case when it is far enough away, so this is normal.

**Correction.** Two distances: make items at half of the height, remove them at the full height. About 8 lines. 11.15 is the same. It proposes the full height for both, which is 1 line and keeps more items.

### 9-10.31 If two components contain each other, only the first loop is asked for a `key`

`mosaic_check`. crates/mosaic_check/src/comps/rules/keys.rs:79 and 93: while a component that contains itself is looked at, "remembers nothing" is noted for it, and an answer that was found with this note is kept.

Chapter 9, *Keys* (09-views.typ:99): "A block can hold something if one of these is in it, also inside the components that it uses".

```mosaic
component Counter { state n = 0; Text("$n", on click => n += 1) }
component A { property n: int; Column { if n > 0 { B(n - 1) }; if n >= 0 { Counter() } } }
component B { property n: int; if n > 0 { A(n - 1) } }
export component App {
  property xs: List<int> = [1, 2]
  Column {
    for x in xs { A(x) }
    for x in xs { B(x) }
  }
}
```

`mosaic check c/key-recursion.mos`.

**Happens.** `view.key` is reported for the first loop only. The second loop shows the same counters inside of `B`. If the first loop isn't there, the second one is reported.

**Should.** `view.key` for both loops. The code is wrong. Only components that contain each other get there, so this is normal.

**Correction.** Don't keep answers that were found while a circle was open. About 8 lines.

### 9-10.32 A theme that gives every `Box` an `enter` gets five errors in the files of the library

`std`, `mosaic_check`. std/ui/charts.mos:473, std/ui/panes.mos:490, 498 and 535, std/ui/pickers.mos:747; crates/mosaic_check/src/comps/rules/keys.rs:39 `moves` and 138 `keys`.

Chapter 10, "Templates of a theme" (10-style.typ:97): "applies a template to every use of the component $C$ while the theme is in force". With *Keys* (09-views.typ:103).

```mosaic
template Fades for Box { set enter = .fade }
theme T { use Fades for Box }
export component App { Box(theme: T) }
```

`mosaic check c/key-theme-template.mos`.

**Happens.** Five errors `view.key` in the library: one in std/ui/charts.mos, three in std/ui/panes.mos, one in std/ui/pickers.mos. "nothing says which item it belongs to". The program is right, and whoever wrote it can't correct them. `tree` leaves the three files out and says "problems: none".

**Should.** No problems. The library is wrong, because a theme may give every `Box` an `enter`.

**Correction.** Keys in these five loops, 5 lines. And a loop in another package shouldn't stop a program because of what a theme adds to it.

### 9-10.33 `tree` and `render` don't say that two items have the same key, and no command names the code

`mosaic_tools`. crates/mosaic_interp/src/runtime/items.rs:313; crates/mosaic_tools/src/stage/notes.rs knows no warnings of the program; crates/mosaic_preview/src/preview.rs:351-356 tells them for `mosaic run`, without the code.

Chapter 9, `view.duplicate_key` (09-views.typ:110): "Development builds and tests report this while the program runs, once for each `for`."

```mosaic
export component App {
  Column { for x in [1, 1] key x { Text("$x") } }
}
```

`mosaic tree c/key-twice.mos`.

**Happens.** "problems: none", and the same from `render`. Only `mosaic test` (c/key-twice-test.mos) and `mosaic run` say "two items of this `for` have the same key, so what belongs to which may change", and without the code `view.duplicate_key`, so nobody can ask `mosaic explain`.

**Should.** `tree` and `render` name it among their problems, with the code. The code is wrong. These are the commands with which people look at a screen.

**Correction.** The notes of the stage take in the warnings of the running program, with their code. About 15 lines. 11.31 is the same for what a `pixel` reports.

### 9-10.34 In a function, a constant of the module wins over a group of tokens with its name

`mosaic_check`. crates/mosaic_check/src/body/names.rs:237-242 looks in the module first, and 210, for components, asks for the group first.

Chapter 10, "Tokens" (10-style.typ:13): "A name that is a group in any theme of the program or its dependencies is a group everywhere in the program." 07-declarations.typ:187 puts groups before names of the module, also in functions, and so does language.md:259.

```mosaic
theme T { brand { main = "token" } }
struct Brand { main: string = "constant" }
const brand = Brand()
func f() -> string = brand.main
export component App { Column(theme: T) { "in the component: ${brand.main}"; "in the function: ${f()}" } }
```

`mosaic tree c/token-in-function.mos`.

**Happens.** "in the component: token" and "in the function: constant". `brand.main` means two things in one file.

**Should.** "token" both times. The code is wrong. It needs a constant with the name of a group, which is rare, so this is normal. But 7-8.33, which is accepted, goes the other way: chapter 7 is to say that in a function a group comes after the names of the module, as the code has it. If that stays, nothing changes in the code, and 10-style.typ:13 and language.md:259 have to say it too.

**Correction.** In functions that see tokens, ask for the group before the module. About 4 lines.

### 9-10.35 In the body of a test, tokens have the theme of the program, not that of the test

`mosaic_interp`, `spec`. crates/mosaic_interp/src/runtime/theme.rs:142 `pile_for`: the code of a test gets the theme of the program.

Chapter 19 (19-tests.typ:99): "`theme` sets the theme." Chapter 10 (10-style.typ:16) lists where tokens can be used and doesn't name tests.

```mosaic
theme Red { color { accent = #aa0000 } }
component App { "in the component ${color.accent.hex()}" }
test "x" with { theme: Red } {
  print("in the test ${color.accent.hex()}, ${(render App()).text}")
  expect false
}
```

`mosaic test c/theme-of-test.mos`.

**Happens.** "in the test #2269dc, in the component #aa0000". The test and what it renders have two themes.

**Should.** #aa0000 both times. The code is wrong: a test compares what it sees with `color.accent` and gets the color of another theme.

**Correction.** The body of a test uses the theme of its `with`. About 6 lines. In 10-style.typ:16: "… and in functions, and in the body of a test, where the theme is that of its `with`."

### 9-10.36 If two themes declare a token, the names of their files decide its type and its first value

`spec`, `mosaic_check`. crates/mosaic_check/src/tokens.rs:3 and 40-69 `declare_tokens`.

Chapter 10, "Tokens" (10-style.typ:14): "The first declaration of a token, in the theme from which the others are extended, gives its type". And 47: a theme without a value for it has "that of the theme that adds the token".

```mosaic
// c/token-types.mos
theme North { size { a = 7px } }
theme South { size { a = "large" } }
export component App { Text("${size.a}", theme: South) }

// c/order/one: src/a_north.mos
export theme North { size { a = 7px } }
// src/b_south.mos
export theme South { size { a = 3px } }
// src/main.mos
import a_north.{North}
import b_south.{South}
export component App { Column { Text("${size.a}", theme: Base); Text("${size.a}", theme: North); Text("${size.a}", theme: South) } }

// c/order/two is the same with the files b_north.mos and a_south.mos.
```

`mosaic check c/token-types.mos; mosaic tree c/order/one; mosaic tree c/order/two`.

**Happens.** "error[type.mismatch]: this is a `string`, and a `px` is expected" at `South`. Nothing points to `North`, which made it a `px`. In the two packages, only the names of two files differ, and the first text, with `theme: Base`, shows "7px" in one and "3px" in two.

**Should.** The specification doesn't say which declaration is the first if two themes don't extend each other. The tool takes the module whose path comes first. That is a fixed rule, but people have to know it, and the message has to show the other place.

**Correction.** A sentence for 10-style.typ:14: "If several themes that don't extend each other declare it, the first one counts: the modules in the order of their paths, and in a module from top to bottom." In the message a note with the place, "`North` declares it as a `px`", about 10 lines. (docs/design/themes.md:217 wants only one declaration later.)

### 9-10.37 Which value of a property a template sees depends on where the value comes from

`mosaic_check`, `spec`. crates/mosaic_check/src/body/view/call.rs:435 `weaker_values` and 449 `final_value`; crates/mosaic_check/src/body/view/fit.rs:280 `prop`.

Chapter 10, "Templates" (10-style.typ:129): "Its expressions see the parameters, the properties of the component by their names, tokens, and names of the module." It doesn't say which value of a property they see.

```mosaic
component Card { property p: px = 45px; Box(width: p, height: 5px) }
template Seven for Card { set p = 7px }
template High for Card { set height = p }
template Both for Card { set p = 7px; set height = p }
export component App {
  Column(align: .start) {
    Card(p: 7px, use High)
    Card(use Seven, use High)
    Card(use High, use Seven)
    Card(use Both)
    Card(use High, when true { set p = 7px })
  }
}
```

`mosaic tree c/template-sees.mos`.

**Happens.** The cards are 7x7, 7x7, 7x45, 7x45 and 7x45. `p` is 7px in all five. A template sees it if it comes from an argument or from a template further left. It sees the default, 45px, if `p` comes from its own `set`, from a template further right or from a rule.

**Should.** 7x7 five times: the value that the property has. Nobody can guess the rule of today.

**Correction.** Better for writers: a template sees the final value, and a circle is an error. 60 to 100 lines. Cheaper is a sentence in 10-style.typ:129: "They see the value that arguments and templates further left give a property, or its default, but not what a rule, a template further right or this template sets." 7-8.18, which is accepted, keeps the code and has a sentence for the same place. It doesn't name rules and templates further right, so take this one.

### 9-10.38 `none` in a rule does nothing, and chapter 10 says that it counts

`spec`, `mosaic_check`. crates/mosaic_ir/src/style.rs:13 and 373 `given`.

Chapter 10, "Value in a call" (10-style.typ:199): "If the condition holds and the block gives $p$ a value, that is the result."

```mosaic
export component App {
  property open: bool = true
  Column(width: 80px, align: .start) {
    Text("some more words than fit", max_lines: 1, when open { set max_lines = none })
    Text("some more words than fit", max_lines: if open { none } else { 1 })
  }
}
```

`mosaic tree c/none-in-rule.mos`.

**Happens.** The first text is 80x24, one line, though the rule holds and sets `none`. The second one is 80x96. `check` has no problems.

**Should.** By the words, both are 80x96. The tool leaves a value that is `none` to weaker values on purpose (crates/mosaic_ir/src/style.rs:13). That is better for components that hand on optional properties, so the specification is wrong. But a `none` that somebody writes out and that does nothing needs a warning.

**Correction.** A sentence after 10-style.typ:202: "A value that is `none` counts as not given, so the next weaker one counts." And a warning for a written `none` in a rule or template above a weaker value, about 15 lines.

### 9-10.39 A template for `View` goes past a property of the component, and two texts say something else

`spec`. crates/mosaic_check/src/body/view/template.rs:44 and crates/mosaic_check/src/templates.rs:98-100; crates/mosaic_check/tests/precedence.rs:278 leaves this case out.

Chapter 10, "Value of a property" (10-style.typ:191): "For each call from $k_m$ down to $k_1$, except those whose component takes $p$ for itself". And 127: "A template for `View` can set universal arguments, and can be used on every view."

```mosaic
component Chart { property width: px = 20px; Box(width: width * 2, height: 10px) }
template Wide for View { set width = 50px }
export component App { Column(align: .start) { Chart(width: 50px); Chart(use Wide) } }
```

`mosaic tree c/template-for-view.mos`.

**Happens.** `Chart(width: 50px)` is 100x10, and `Chart(use Wide)` is 50x10: the template sets the width of the root view, past the property of the component.

**Should.** By 10-style.typ:191 the call is left out, and the chart is 40px wide. By language.md:414 the component gets the value, and it is 100px wide. The tool's way is the best of the three, because a template for every view can't know what a component does with its own `width`. The specification is wrong.

**Correction.** A sentence for 10-style.typ:127: "What it sets is always the universal argument of the root view, also if the component has a property with this name." In 191: "… except those whose component takes $p$ for itself, of which only templates for `View` count".

### 9-10.40 An argument such as `label` doesn't reach the component that is the root view, and chapters 9 and 10 disagree

`mosaic_check`, `spec`. crates/mosaic_check/src/body/view/call.rs:239 `own_values` gives an argument only to properties of the component that is called itself.

Chapter 9, "Universal arguments" (09-views.typ:197): "If the root view is a call of another component $D$, the argument goes on as if it stood in that call: $D$ can take it for itself in step 1, and so on, until a built-in view gets it."

```mosaic
component Email { property value: string; TextField(label: "Email", value: value, on change => {}) }
export component App { Email(label: "Your address", value: "") }
```

`mosaic tree c/argument-through.mos`.

**Happens.** "Email TextField group "Your address"", and in it the field, which is still called "Email". The label doesn't reach the property `label` of `TextField`, it goes to the column in it. In c/argument-through-width.mos, `Any(width: 40px)`, whose root view is `Wide(width: 1px)`, is 40x10. `Wide(width: 40px)` would be 140x10.

**Should.** Chapter 9 and language.md:414 say that `TextField` gets it. 10-style.typ:191 says that calls whose component takes the property for itself are left out. Chapter 9 is better for writers: `Email(label: …)` changes the label of the field.

**Correction.** The argument goes on to the first component inward that has the property. 100 to 200 lines, because the components between have to hand it on. At least both chapters say the same, and the call gets a warning. 7-8.17 is the same with `disabled` and `width`, and expects about 25 lines.

### 9-10.41 A rule that takes away its own condition is accepted, although it has no right answer

`mosaic_check`, `spec`. crates/mosaic_scene/src/restyle.rs:15 `MOST_ROUNDS` and 181-215.

Chapter 10, "Conditions" (10-style.typ:140 and 153): "While $c$ holds, the settings in the block apply." And `selected` is "the view's property `selected` is `true`".

```mosaic
export component App {
  Box(height: 5px, selected: true, when selected { set selected = false; set width = 30px })
}
```

`mosaic check c/rule-selected.mos; mosaic tree c/rule-selected.mos`.

**Happens.** No problems. The box isn't selected and doesn't have the width of 30px either. The scene looks at the rules at most four times and keeps the last answer.

**Should.** An error. The rule takes away its own reason, so there is no right answer.

**Correction.** An error for a rule that sets a property that its own condition asks for, about 10 lines. A sentence for 10-style.typ:140: "A rule can't set what its condition asks for."

### 9-10.42 With 256 calls around a view, the outermost arguments are lost

`mosaic_scene`. crates/mosaic_scene/src/scene.rs:307: `layer.min(255) as u8`.

Chapter 10, *Calls* (10-style.typ:187-188): "… and so on. The last one, $k_m$, is the strongest". No number of calls is named as a limit.

```mosaic
component Deep { property n: int; if n > 0 { Deep(n - 1, width: 1px * n) } else { Box(size: 10px) } }
export component App { Column(align: .start) { Deep(255, id: "a"); Deep(256, id: "b") } }
test "x" {
  let v = render App()
  print("255 deep: ${v.by_id("a").bounds.width}")
  print("256 deep: ${v.by_id("b").bounds.width}")
  expect false
}
```

`mosaic test c/deep-roots.mos`.

**Happens.** "255 deep: 255px", "256 deep: 0px".

**Should.** "256 deep: 256px". The code is wrong. Only a component that calls itself gets there, so this is normal.

**Correction.** A wider number, about 5 lines, or a `#limit` in chapter 10 and an error.

### 9-10.43 A rule or template that does nothing for a `Span` gets no error

`mosaic_check`. crates/mosaic_check/src/body/view/text.rs:61 `span_arguments` looks only at arguments and handlers.

Chapter 12 (12-text.typ:176-178): "Other universal arguments have no effect on a `Span` and are the error below." (`text.children`)

```mosaic
template Wide for Span { set pad = raw 5px }
export component App {
  property on: bool = true
  Text { Span("a", when on { set opacity = 50% }); Span("b", use Wide) }
}
```

`mosaic check c/span-rule.mos`.

**Happens.** No problems. The rule and the template do nothing. `Span("a", opacity: 50%)` is reported.

**Should.** `text.children` for both: "`opacity` does nothing for a `Span`, which has no box of its own". The code is wrong.

**Correction.** It also looks at the `set`s in rules and in templates for `Span` and `View`. About 15 lines.

### 9-10.44 `focus.to` doesn't find a view that a function of the module makes

`mosaic_interp`, `spec`. crates/mosaic_interp/src/runtime/events.rs:403 `nodes_named_by` and 415 `look`.

Chapter 13 (13-input.typ:267): `focus.to` looks for "the views that it makes itself, in its layers too, and the root views of the components that it uses, as in `SearchField(id: "search")`". And 09-views.typ:33: a function that returns a `View` "has no state of its own, and what its views hold belongs to the places where they are shown".

```mosaic
func made() -> View = Box(id: "made", size: 10px, focusable: true)
component Field { Box(id: "inner", size: 10px, focusable: true) }
export component App {
  consume focus
  func own() -> View = Box(id: "own", size: 10px, focusable: true)
  Column {
    made(); own(); Field()
    for i in ["made", "own", "inner"] { Button(i, on click => focus.to(i)) }
  }
}
test "x" {
  let v = render App()
  for i in ["made", "own", "inner"] { v.find(.button, i).click(); print("$i ${v.by_id(i).focused}") }
  expect false
}
```

`mosaic test c/focus-by-id.mos`.

**Happens.** "made false", "own true", "inner false". A view that a function of the component makes is found, and one that a function of the module makes isn't. The root view of `Field` isn't found under the `id` that `Field` gives it.

**Should.** "made true": where a function stands makes no difference for what it shows. There the code is wrong. "inner false" is right, because how a component names its views is its own business. There the specification is wrong.

**Correction.** The views of a function of the module belong to the component that calls it, about 10 lines. In 13-input.typ:267: "… and the root views of the components that it uses, if the call gives them the `id`, as in `SearchField(id: "search")`".

### 9-10.45 A layer in a layer is never behind it, and two texts say something else

`spec`. crates/mosaic_scene/src/scene.rs:692-707 `z_of_layer`: "One inside of another is never behind that."

Chapter 9, "Built-in views" (09-views.typ:160): "The `z` of a `Layer` is compared with that of all layers of the window, also of those inside of other layers." language.md:528 says the same.

```mosaic
export component App {
  Box {
    Layer(z: 2) {
      Box(size: 60px, background: raw #ff0000)
      Layer(z: 0) { Box(size: 30px, background: raw #0000ff) }
    }
    Layer(z: 1) { Box(size: 45px, background: raw #00aa00) }
  }
}
```

`mosaic render c/layer-z.mos --size 200x150 --out layer-z.png`.

**Happens.** The blue layer has `z: 0` and is written inside of the red one, which has `z: 2`. It is painted in front of the red one. The green one, with `z: 1`, is hidden behind the red one.

**Should.** By the words, blue is behind green and red. Then the menu of a dialog that has a `z` would be hidden by its own dialog. The tool is right, and the specification is wrong.

**Correction.** A sentence for 09-views.typ:160 and language.md:528: "A layer inside of another one has at least the `z` of that one." 11.46 is the same, also with a sentence.

### 9-10.46 Chapter 10 doesn't know the contrast that is checked for colors made in a view

`spec`. crates/mosaic_check/src/themes/shades.rs:1-4 and 229 `report_shade`.

Chapter 10, "Contrast" (10-style.typ:102): "The following pairs are checked, for all tokens of the group `color`". The table names only pairs of tokens.

```mosaic
app Demo {
  id = "org.example.demo"
  window Main(title: "Demo") { Text("5", color: color.text, background: color.surface.mix(color.text, 70%)) }
}
```

`mosaic check c/contrast-view.mos`.

**Happens.** "error[theme.contrast]: `color.text` can't be read well on this color in `BaseDark`: the contrast is 2.14, and it needs 4.5", at the `background` of the view.

**Should.** The error is good, because it finds what can't be read. But the chapter doesn't know it, so another compiler would accept the program, and nobody can look up when it is asked. The specification is wrong.

**Correction.** A paragraph after the table: "If a view makes its background from a color token, as in `color.accent.lighter(0.05)`, the text that is shown on it needs the same contrast with this color as with the token." And when that is asked: see shades.rs.

### 9-10.47 Chapter 9 says that a view moves gradually when a sibling grows, and it jumps on purpose

`spec`, `docs`. crates/mosaic_scene/src/motion/places.rs:65 `note_reorder` and 103 `start_shifts`.

Chapter 9, "Changes of a view" (09-views.typ:249), what `animate` moves: "A change of the view's place within its parent, when its siblings changed or it was given another position in a `for`." language.md:403 and the guide (13-motion.md:7) say even less.

```mosaic
export component App {
  state open = false
  state empty = false
  Column {
    Box(height: if open { 60px } else { 20px })
    if open && empty { Box(height: 0px) }
    Box(id: "next", height: 10px, animate: raw linear(100ms))
    Button("open", id: "open", on click => open = true)
    Button("both", id: "both", on click => { empty = true; open = true })
  }
}

test "ways" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  v.by_id("open").click()
  var s = ""
  for _ in 0..<5 { s += " ${v.by_id("next").shown.box.y}"; clock.advance(25ms) }
  print("a sibling grows:$s")
  let clock2 = TestClock()
  let w = render App() with { clock: clock2, motion: true }
  w.by_id("both").click()
  var t = ""
  for _ in 0..<5 { t += " ${w.by_id("next").shown.box.y}"; clock2.advance(25ms) }
  print("and an empty box comes:$t")
  expect false
}
```

`mosaic test c/sibling-grows.mos`.

**Happens.** "a sibling grows: 60px 60px 60px 60px 60px": the view jumps. "and an empty box comes: 20px 30px 40px 50px 60px": it moves gradually.

**Should.** The tool is right, and a test of the scene wants it (`neighbors_that_grow`, crates/mosaic_scene/src/tests/motion/places.rs:71): if the sibling grows gradually by its own `animate`, the view has to stay beside it. But "when its siblings changed" says that it moves. The specification is wrong.

**Correction.** In 09-views.typ:249: "…, when a sibling came or went, or the order changed. If a sibling only changes its size, the view moves with it at once. The sibling's own `animate` makes that gradual." The same in language.md:403 and in the guide.

### 9-10.48 The certain fix for `true` among views changes nothing, every time

`mosaic_check`. crates/mosaic_check/src/body/view/block.rs:314-319: `is_name` says that `true` is a name.

The message of `view.type` (09-views.typ:31) for `true` in a view block.

```mosaic
export component App {
  Column { true }
}
```

`mosaic check c/m/true-in-block.mos; mosaic fix c/m/true-in-block.mos`.

**Happens.** The certain fix "put it into a text" is `Column { "$true" }`. `check` says "mosaic fix repairs 1", but `mosaic fix` changes nothing, every time.

**Should.** `Column { "${true}" }`.

**Correction.** `true` and `false` aren't names there. About 3 lines.

### 9-10.49 `action:` of a button is turned into `active:`

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:509 `similar` comes before 518 `foreign_where`; crates/mosaic_check/src/suggest/views.rs:670 has `action`.

The message of `component.unknown_argument` (09-views.typ:195) for `action`, as SwiftUI writes it.

```mosaic
export component App { Button("a", action: () => print("x")) }
```

`mosaic check c/m/action.mos; mosaic fix --all c/m/action.mos`.

**Happens.** "maybe: use `active`". `mosaic fix --all` makes `Button("a", active: () => print("x"), on click { })` of it, and then there is "error[type.mismatch]: this is a function, and a `bool` is expected".

**Should.** "here it is written as `on click => …`". The table of other toolkits has it, but a name that is written alike comes first.

**Correction.** If the table has the name, it comes first, unless a similar name also fits the type of the value. About 4 lines.

### 9-10.50 The certain fix for `when focus` leads into the next error

`mosaic_check`. crates/mosaic_check/src/body/unknown.rs:50 reports `context.not_consumed`; crates/mosaic_check/src/comps/rules/mod.rs:152 makes the fix.

Chapter 10, "Conditions": the table of names has `focused`. The message for `focus` in a `when`.

```mosaic
export component App { Text("a", when focus { set opacity = 50% }) }
```

`mosaic check c/m/when-focus.mos; mosaic fix c/m/when-focus.mos`.

**Happens.** The certain fix is "let `App` use `focus`". After `mosaic fix` there is `consume focus;` in the component, and "error[name.not_a_value]: `focus` is a service, not a value".

**Should.** "use `focused`".

**Correction.** In the condition of a `when`, a service that stands alone is compared with the names of the table first. About 6 lines.

### 9-10.51 `pad: 8px 4px` is turned into a box with the text "4px"

`mosaic_syntax`. crates/mosaic_syntax/src/parser/recover.rs:732-748.

The message of `syntax.missing_comma` for `pad` and `border` as CSS writes them.

```mosaic
export component App { Box(pad: 8px 4px) }
```

`mosaic fix --all c/m/css-pad.mos`.

**Happens.** "a comma is missing before `4px`", "maybe: add the comma". `mosaic fix --all` goes on until there is `Box(pad: space.sm, children: "${4px}")`. That has no problems, and shows the text "4px". `border: 1px solid red` (c/m/css-border.mos) becomes `border: color.line, solid, red`.

**Should.** `pad: raw Insets.xy(x: 4px, y: 8px)` and `border: raw Border(#ff0000)`, or at least no comma.

**Correction.** If lengths, words or colors follow each other in the value of `pad`, `border`, `radius` or `shadow`, a message of its own says how it is written here, without "add the comma". About 15 lines. 11.33 is the same with `size: 10px 20px`, and 2-3.8 the same in braces.

### 9-10.52 `opacity: 50` is turned into `50x`, which is 5000 %

`mosaic_check`. crates/mosaic_check/src/body/mismatch.rs:666-673.

Appendix B: `opacity` is a `Ratio`. The message of `type.mismatch` for a whole number.

```mosaic
export component App { Text("a", opacity: 50) }
```

`mosaic check c/m/opacity-50.mos; mosaic fix --all c/m/opacity-50.mos`.

**Happens.** "maybe: give it the unit `x`". `mosaic fix --all` writes `opacity: 50x`, which is 5000 %. That has no problems, and the text isn't transparent at all.

**Should.** `50%`.

**Correction.** For a `Ratio`, a number above 1 gets `%`. About 4 lines.

### 9-10.53 The certain fix for `use Night` in braces leads into the next error

`mosaic_syntax`, `mosaic_check`. crates/mosaic_syntax/src/parser/foreign/block.rs:219-231.

Chapter 10, "The theme of a part": `Column(theme: Night)`. The message for `use Night` in the braces.

```mosaic
theme Night { look { dark = true } }
export component App { Column { use Night; Text("a") } }
```

`mosaic check c/m/use-theme-in-block.mos; mosaic fix c/m/use-theme-in-block.mos`.

**Happens.** The certain fix is "move it into the parentheses". `mosaic fix` writes `Column(use Night) { ; Text("a") }`, and then there is "error[template.unknown]: there is no template `Night` for `Column`".

**Should.** `Column(theme: Night) { Text("a") }`.

**Correction.** The parser can't know what `Night` is, so its fix is only a likely one and takes the `;` away. If `use` names a theme, the checker says `theme: Night`. About 10 lines.

### 9-10.54 `set width = 4px` among the arguments is turned into `set, width: 4px`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/recover.rs:732-748.

Chapter 10, "Conditions" and "Templates": `set` and `use`. The message for `set` among the arguments, and for `use` with a string.

```mosaic
export component App { Box(size: 3px, set width = 4px) }
```

`mosaic check c/m/set-as-argument.mos; mosaic fix --all c/m/set-as-argument.mos`.

**Happens.** "a comma is missing before `width`" and "arguments are written `name: value`". `mosaic fix --all` writes `Box(size: 3px, set, width: 4px)`, and then there is "there is no name `set` here". In c/m/use-string.mos, `use "Primary"` becomes `use, "Primary"`.

**Should.** `width: 4px`, because `set` stands only in the braces of a `when` or a template. And `use Primary`, without quotes.

**Correction.** `set` followed by a name, and `use` followed by a string, get messages of their own before a comma is missed. About 15 lines.

### 9-10.55 `when hovered` with views in it gets two messages that contradict each other

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:63-66 reads `when` as `if`.

Chapter 10, `style.condition` (10-style.typ:167). The message for `when hovered { … }` with views in it.

```mosaic
export component App { Box(size: 9px) { when hovered { Text("x") } } }
```

`mosaic check c/m/when-in-block.mos; mosaic fix c/m/when-in-block.mos`.

**Happens.** "`when` is written `if`", with a certain fix. After it there is still "error[style.condition]: `hovered` is only known in the condition of a `when`". So one message says `if`, and the next one says `when`.

**Should.** One message: views can't come and go with `hovered`. Keep it in a state with `on hover(h) => …`, and write `if` with the state.

**Correction.** If the condition is a name of the table, no fix with `if`, but this explanation. About 8 lines.

### 9-10.56 The certain fix for `template Large: Primary for Button` leads into the next error

`mosaic_syntax`. crates/mosaic_syntax/src/parser/style.rs:21-23; crates/mosaic_syntax/src/parser/component.rs:958 `colon_for`.

Chapter 10, "Templates" (10-style.typ:128): a template uses another one with `use` in its body. The message for `template Large: Primary for Button`.

```mosaic
template Primary for Button { set radius = radius.lg }
template Large: Primary for Button { set pad = space.lg }
export component App { Button("a", on click => print("x"), use Large, use Primary) }
```

`mosaic check c/m/template-extends.mos; mosaic fix c/m/template-extends.mos`.

**Happens.** The certain fix is "write `for`". `mosaic fix` writes `template Large for Primary for Button`, and then there is "error[syntax.expected]: expected `{`, but found `for`".

**Should.** `template Large for Button { use Primary; set pad = space.lg }`.

**Correction.** If `for` follows after the colon and the name, a message of its own, with the `use` as its fix. About 8 lines.

### 9-10.57 The certain fix for `Card { … } footer: { … }` moves the slot into the view around the card

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:219-231.

Chapter 8, slots: all but `children` are arguments of the call. The message for `Card { … } footer: { … }`.

```mosaic
component Card { property children: View; property footer: View = Text("default"); Column { children; footer } }
export component App { Column { Card { "block" } footer: { Text("footer") } } }
```

`mosaic check c/m/slot-after-block.mos; mosaic fix --all c/m/slot-after-block.mos`.

**Happens.** "`footer` goes in the parentheses: `Column(footer: …)`", with a certain fix that moves it into the column around the card. At the end there is "error[component.unknown_argument]: `Column` has no property `footer`".

**Should.** `Card(footer: Text("footer")) { "block" }`.

**Correction.** An argument on the line where the braces of a call have just ended belongs to that call. About 15 lines.

## Small

### 9-10.58 Of several removed views with one `shared` name, the last one in the tree is linked, not the last one removed

`spec`. crates/mosaic_scene/src/motion/places.rs:172-180 `link`.

Chapter 9, *`shared`* (09-views.typ:295): "If several views have the same name, the last one removed and the first one made are linked."

```mosaic
component Bar { property n: int; Box(width: 10px * n, height: 20px, shared: "s", on disappear => print("$n is removed")) }
export component App {
  state on = false
  Column(align: .start) {
    if on { Box(width: 100px, height: 20px, shared: "s", id: "new") } else { Bar(1); Bar(2); Bar(3) }
    Button("go", on click => on = true)
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  v.find(.button, "go").click()
  print("the new one begins with a width of ${v.by_id("new").shown.box.width}")
  expect false
}
```

`mosaic test c/same-shared-name.mos`.

**Happens.** "3 is removed", "2 is removed", "1 is removed", "the new one begins with a width of 30.000001907348633px". It is linked with bar 3, which is removed first.

**Should.** By the words it is bar 1, with 10px, because views are removed from last to first. The tool takes the last one in the order of the tree, which is what one expects. The specification is wrong.

**Correction.** "If several views have the same name, the last of the removed ones in the order of the tree and the first one made are linked."

### 9-10.59 With reduced motion a leaving view fades where it is, and chapter 9 says that it jumps

`spec`. crates/mosaic_scene/src/motion/comings.rs:162-165.

Chapter 9, *Reduced motion* (09-views.typ:297): "only opacity changes gradually. Everything else in a motion has its final value at once".

```mosaic
export component App {
  state on = true
  Column {
    if on { Box(size: 20px, exit: Transition(offset_x: 100px, opacity: 0%, motion: linear(200ms)), id: "a") }
    Button("go", on click => on = false)
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true, reduced_motion: true }
  let a = v.by_id("a")
  v.find(.button, "go").click()
  clock.advance(100ms)
  print("x ${a.shown.box.x}, opacity ${a.shown.opacity}")
  expect false
}
```

`mosaic test c/less-motion.mos`.

**Happens.** "x 0px, opacity 50%". The view fades where it is.

**Should.** By the words the view would jump by 100px at once and fade there. The tool is right, and a test of the scene wants it (`less_motion`, crates/mosaic_scene/src/tests/motion/comings.rs:487). The specification is wrong.

**Correction.** "While `reduced_motion` is on, only opacity changes gradually. The offsets, `scale`, `rotate` and `collapse` of a transition are left out. All other changes are made at once, and nothing repeats: …"

### 9-10.60 The table of values that move lacks `Insets`, `Corners` and `Border`

`spec`. crates/mosaic_scene/src/motion/values.rs:119-126 and 143-150: each edge and each corner is a number or a color of its own.

Chapter 9, the table of values at the progress $p$ (09-views.typ:233-242): "everything else | $b$ at once". Appendix B says that `pad`, `radius` and `border` move.

```mosaic
export component App {
  state on = false
  Column {
    Row(pad: Insets(start: if on { 40px } else { 0px }), animate: linear(200ms)) { Box(size: 10px, id: "in") }
    Button("go", on click => on = true)
  }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  v.find(.button, "go").click()
  clock.advance(100ms)
  print("half way: ${v.by_id("in").shown.box.x}")
  clock.advance(200ms)
  print("at the end: ${v.by_id("in").shown.box.x}")
  expect false
}
```

`mosaic test c/pad-moves.mos`.

**Happens.** "half way: 20px", "at the end: 40px". The `Insets` change gradually.

**Should.** The tool is right, and the table is wrong.

**Correction.** A row in the table: "`Insets`, `Corners`, `Border`: part by part, like lengths and colors".

### 9-10.61 Nothing says that the delay counts only before the first run of `.forever`

`spec`. crates/mosaic_scene/src/motion/flight.rs:45-50: the delay moves only the start.

Chapter 9 (09-views.typ:290): "With `.forever`, `enter` starts over as soon as it ends." With 223: "Before its `delay` has passed, $p = 0$."

```mosaic
export component App {
  Column { Box(id: "a", size: 40px, enter: Transition(offset_x: 160px, repeats: .forever, delay: 80ms, motion: linear(160ms))) }
}
test "x" {
  let clock = TestClock()
  let v = render App() with { clock, motion: true }
  var s = ""
  for _ in 0..<12 { s += " ${v.by_id("a").shown.box.x}"; clock.advance(40ms) }
  print(s)
  expect false
}
```

`mosaic test c/forever-delay.mos`.

**Happens.** "160px 160px 160px 120px 80px 40px 160px 120px 80px 40px 160px 120px", one value each 40ms. The delay comes only before the first run.

**Should.** "Starts over" can also mean that the delay comes again. The tool's way is the useful one: three dots begin one after the other and then stay in step. The specification should say it.

**Correction.** In 09-views.typ:290: "The delay counts only before the first run."

### 9-10.62 Chapters 8 and 9 have another order of removal than chapter 14

`spec`. crates/mosaic_interp/src/runtime/remove.rs

Chapter 9 (09-views.typ:138): "Removing a view that isn't an instance removes what is in it, from last to first, then sends it `disappear`, if it listens." (08-components.typ:66 is similar.) Against the algorithm "Remove" in 14-execution.typ:207-213.

```mosaic
component Part { mount { defer print("part, its mount") }; Text("p", on disappear => print("part, its text")) }
export component App {
  state on = true
  Column {
    if on {
      Row(on disappear => print("row")) {
        Text("a", on disappear => print("first"))
        Part()
        Text("b", on disappear => print("last"))
      }
    }
    Button("go", on click => on = false)
  }
}
test "x" { let v = render App(); v.find(.button, "go").click(); expect false }
```

`mosaic test c/removal-order.mos`.

**Happens.** "part, its text", "part, its mount", "last", "first", "row". First the instances, then the nodes, as chapter 14 says.

**Should.** By chapter 9 it begins with "last". The tool and chapter 14 agree, so chapter 9 is wrong.

**Correction.** 09-views.typ:138 gives no order of its own: "Making and removing follow #sec("components-life") and #sec("execution-life")." 08-components.typ:66 refers to chapter 14 as well. 7-8.76 changes line 69 there.

### 9-10.63 With the item that has the focus, its two neighbors stay too

`spec`. crates/mosaic_scene/src/lazy.rs:648-664 `held_items`, with "Those next to it are where Tab goes."

Chapter 9, *Lazy columns* (09-views.typ:164): an item with the focus stays, "until that is over: it alone, and not the items between it and the visible part".

```mosaic
component Item {
  property i: int
  mount { defer { if i < 6 { print("item $i is removed") } } }
  Box(height: 20px, id: "$i", focusable: true, label: "item $i")
}
export component App {
  Column {
    Scroll(height: 100px, id: "list") { Column(lazy: true) { for i in 0..<1000 { Item(i) } } }
    Button("other", id: "other", on click {})
  }
}
test "x" {
  let v = render App()
  v.by_id("2").focus()
  v.by_id("list").scroll(by: Point(0px, 5000px))
  print("scrolled away, with the focus in item 2")
  v.by_id("other").focus()
  print("the focus is elsewhere")
  v.by_id("list").scroll(by: Point(0px, 500px))
  expect false
}
```

`mosaic test c/lazy-held.mos`.

**Happens.** Items 5, 4 and 0 are removed. Items 1 and 3 stay with item 2. When the focus has left, all three stay until the list is scrolled again.

**Should.** The tool is right: the items on both sides are where Tab goes. The specification is wrong.

**Correction.** "… stays however far away it is, until that is over, and with it the item before and the item after it, because Tab goes there. They are removed when the list is scrolled after that."

### 9-10.64 Without a `Scroll` a lazy column makes what is in the window, and chapter 9 says that `lazy` has no effect

`spec`. crates/mosaic_scene/src/lazy.rs:370 `lazy_view`.

Chapter 9, *Lazy columns* (09-views.typ:164): "In all other places `lazy` has no effect."

```mosaic
export component App {
  Column(lazy: true) { for i in 0..<200 { Text("$i") } }
}
test "x" {
  print("${(render App() at (200px, 200px)).find_all(.text).count} of 200")
  expect false
}
```

`mosaic test c/lazy-without-scroll.mos`.

**Happens.** "11 of 200". Without a `Scroll` around it, the column makes only what is in the window.

**Should.** The tool is right, and a test of the scene wants it (`without_a_scroll_the_window_counts`, crates/mosaic_scene/src/tests/lists.rs:293). The specification is wrong.

**Correction.** In place of that sentence: "Without a vertical `Scroll` around it, the window takes its place."

### 9-10.65 Keys are compared like those of a map, not with `==`

`spec`. crates/mosaic_interp/src/value/compare.rs:138 (`SameKey`) and crates/mosaic_interp/src/runtime/items.rs:21 `pair`.

Chapter 9, *Keys* (09-views.typ:97): "Keys are compared with `==`, among the items of the same `for`."

```mosaic
component Counter { state n = 0; Text("$n", on click => n += 1) }
export component App {
  state xs = [0.0 / 0.0]
  Column { for x in xs key x { Counter() }; Button("again", on click => xs = [0.0 / 0.0]) }
}
test "x" {
  let v = render App()
  v.find(.button, "0").click()
  v.find(.button, "again").click()
  print("equal: ${0.0 / 0.0 == 0.0 / 0.0}, and the counter: ${v.find_all(.button)[0].text}")
  expect false
}
```

`mosaic test c/key-nan.mos`.

**Happens.** "equal: false, and the counter: 1". The item keeps its state, though its two keys aren't equal by `==`.

**Should.** The tool is right. With `==`, an item with this key would be made anew at each update. The specification is wrong.

**Correction.** "Two keys are the same if they would be the same key of a map."

### 9-10.66 A `let` with a plain text from outside of the loop asks for a `key`

`mosaic_check`. crates/mosaic_check/src/comps/rules/walk.rs:97 (`passed`) and crates/mosaic_check/src/comps/rules/keys.rs:113.

Chapter 9, *Keys* (09-views.typ:104), the last line of the list: "a slot of the component around it".

```mosaic
export component App {
  property xs: List<string> = ["a", "b"]
  Column {
    let line = Text("a line")
    for x in xs { Text(x); line }
  }
}
```

`mosaic check c/key-let-view.mos`.

**Happens.** "error[view.key]: this shows a view that can be anything, also one with a state, and nothing says which item it belongs to".

**Should.** No error. The view is a `Text`, and that can be seen from the `let`. By the list no key is needed.

**Correction.** Follow a `let` to its value, about 10 lines. Or the list says: "a slot of the component around it, or another value of the type `View` from outside of the loop".

### 9-10.67 Chapter 10 speaks of one template of a theme for a component, and all of them count

`spec`. crates/mosaic_check/src/body/view/template.rs:222 `theme_templates`.

Chapter 10, "Value in a call" (10-style.typ:202): "Look in the template that the theme uses for the component of $k$." And 98: "The nearest theme that has a `use` for $C$ counts".

```mosaic
template Wide for Box { set width = 40px; set height = 40px }
template Low for Box { set height = 10px }
theme Both { use Wide for Box; use Low for Box }
export component App { Column(theme: Both, align: .start) { Box() } }
```

`mosaic tree c/theme-two-uses.mos`.

**Happens.** "Box 0,0 40x10". Both templates count, and the later one wins.

**Should.** The chapter speaks of one template. The tool does the same as with two `use` in a call, which is what one expects. The specification should say it.

**Correction.** In 10-style.typ:98: "If it has several for $C$, all of them count, the last one first."

### 9-10.68 Themes that nothing uses are checked for contrast too

`spec`. crates/mosaic_check/src/themes/app.rs:227-228 `checked_themes`: "those that the program uses, and all that the project declares".

Chapter 10, "Contrast" (10-style.typ:102): "A theme that the program uses must have readable colors." language.md:461 says "A theme that doesn't is an error", for every theme.

```mosaic
theme Pale { color { text = #cccccc } }
app Demo {
  id = "org.example.demo"
  window Main(title: "Demo") { Text("x") }
}
```

`mosaic check c/contrast-unused.mos`.

**Happens.** "error[theme.contrast]: `color.text` can't be read well on `color.surface_sunken`: the contrast is 1.46, and it needs 4.5", for a theme that nothing uses.

**Should.** The tool is right, also for libraries, whose themes are for others. Chapter 10 is wrong.

**Correction.** "A theme that the program uses or that the project declares must have readable colors." The same in `theme.cycle` (50).

### 9-10.69 `theme.cycle` is also reported for themes that extend each other

`spec`. crates/mosaic_check/src/themes/mod.rs:158.

Chapter 10, `theme.cycle` (10-style.typ:50): "A token needs its own value, in a theme that the program uses."

```mosaic
theme A: B { }
theme B: A { }
export component App { Text("x") }
```

`mosaic check c/theme-cycle.mos`.

**Happens.** "error[theme.cycle]: the theme `A` extends `B`, which extends it in turn". No token is involved, and nothing uses the themes.

**Should.** The tool is right. The rule doesn't name this case.

**Correction.** "A theme extends itself, directly or through others, or a token needs its own value."

### 9-10.70 A template can't set the children of a built-in view, and the message speaks of a condition

`mosaic_check`, `spec`. crates/mosaic_check/src/body/view/style.rs:295.

Chapter 10, "Templates" (10-style.typ:127): "A template for a component can set its properties and universal arguments."

```mosaic
template Empty for Column { set children = Text("nothing") }
export component App { Column(use Empty) }
```

`mosaic check c/template-children-alone.mos`.

**Happens.** "error[style.rule_property]: `children` is a view, which can't depend on a condition here". There is no condition. For a component of one's own it is allowed (c/template-children.mos).

**Should.** It is allowed, or the message says what is wrong, and the chapter says it too.

**Correction.** A message of its own, "a template can't set the children of a built-in view", and a sentence in 10-style.typ:127. About 5 lines.

### 9-10.71 Chapter 10 allows `raw` in a block, which is no value

`spec`. crates/mosaic_syntax/src/parser/primary.rs:474.

Chapter 10, "Literals" (10-style.typ:262): "In an `if`, `match` or block that is the whole argument or value of a `set`, `raw` can also stand in front of the value of a branch".

```mosaic
export component App { Box(pad: { raw 7px }) }
```

`mosaic check c/block-value.mos`.

**Happens.** "error[syntax.block_value]: a block is not a value here".

**Should.** The tool is right: a block isn't a value. The specification is wrong.

**Correction.** Leave out "or block".

### 9-10.72 By the words of chapter 10, `space.md + 3px` would be a literal value

`spec`. crates/mosaic_check/src/body/view/literal.rs:86 `literal_part` and 142 `look`: a token counts as a name.

Chapter 10, "Literals" (10-style.typ:259): "An expression is a literal value if it contains no name other than those of the standard library, and is or contains a color literal, a length other than `0px`, a duration, or a call that makes a `Color`, `Font`, `Shadow` or `Motion`."

```mosaic
export component App {
  Column {
    Text("a", pad: space.md + 3px)
    Text("a", font: font.body.with(size: 20px))
    Box(size: 9px, background: color.accent.faded(50%))
    Text("a", pad: Insets(top: space.md, end: 3px))
  }
}
```

`mosaic check c/literal.mos`.

**Happens.** No warning `style.literal`. By the words all four are literal values, because `space`, `font` and `color` are names of the standard library, and each contains a length or a call that makes such a value.

**Should.** The tool is right: these values follow the theme. The specification is wrong.

**Correction.** "… if it contains no token, and no name other than those of types and functions of the standard library, and is or contains …"

### 9-10.73 `opacity` doesn't act on a layer that is written inside, and chapter 10 doesn't say so

`spec`. crates/mosaic_scene/src/paint.rs:216-226: a layer is painted by itself.

Chapter 10, *Not by precedence* (10-style.typ:227): "`opacity`, `scale`, `rotate` and `blur` apply to what is painted, so they act on everything inside as well." 19-tests.typ:165 says "up to the layer that it is in".

```mosaic
export component App {
  Box(size: 40px, background: raw #0000ff, opacity: 20%) { Layer(anchor: .after) { Box(size: 40px, background: raw #ff0000) } }
}
```

`mosaic render c/layer-opacity.mos --size 200x150 --out layer-opacity.png`.

**Happens.** The blue box is pale, and the red box in its layer has its full color.

**Should.** The tool is right: the menu of a button that is half transparent must be easy to read. Chapter 10 should say it.

**Correction.** "… so they act on everything inside as well, but not on a `Layer` that is written inside."

### 9-10.74 Appendix B says that `hover_only` and `modal` change nothing that is painted

`spec`. crates/mosaic_abi/src/lib.rs:355 `Modal` and 362 `HoverOnly`.

Appendix B (b-properties.typ:12): "_layout_ is boxes and what is painted, _paint_ only what is painted, and _meaning_ neither." The table calls `hover_only` and `modal` _meaning_.

```mosaic
export component App {
  state on = true
  Column(pad: space.sm, align: .start) {
    Button("go", on click => on = false)
    Box(size: 20px, background: raw #0000ff) { Layer(anchor: .after, hover_only: on) { Box(size: 20px, background: raw #ff0000) } }
  }
}
```

`mosaic render c/hover-only.mos --size 200x150 --after '' --after 'click button "go"' --out hover-only.png`.

**Happens.** Without a click only the blue box is painted. After the click, which changes only `hover_only`, the red one is painted too.

**Should.** The property changes what is painted. The list or the sentence is wrong.

**Correction.** In b-properties.typ:12: "… and _meaning_ neither, except that `hover_only` and `modal` decide whether a layer and its scrim are shown". Or both become `Paint` in the list (not tried).

### 9-10.75 A test gets 60.00000238418579% for an opacity of 60%

`mosaic_interp`. crates/mosaic_interp/src/intrinsics/test.rs:229-230.

Chapter 19, "Moments of a motion" (19-tests.typ:165): `opacity` is "That of the view times those of all views around it, up to the layer that it is in".

```mosaic
export component App { Box(size: 20px, opacity: 60%, id: "box") }
test "x" { let v = render App(); expect v.by_id("box").shown.opacity == 60% }
```

`mosaic test c/shown-opacity.mos`.

**Happens.** The test fails: "left: 60.00000238418579%", "right: 60%".

**Should.** The test passes. The code is wrong: the scene has numbers with 32 bits, and the test gets one with 64 bits that isn't the number that was written.

**Correction.** Give the shortest number that is the same in 32 bits, also for `scale` and `rotate`. About 5 lines.

### 9-10.76 The body of a function that gives a view is a view block too, and chapter 9 doesn't say so

`spec`. spec/src/chapters/05-expressions.typ:464

Chapter 9, "View blocks" (09-views.typ:10): "A view block is the body of a component, the braces after a call of a component, and each block of an `if`, `match`, `for` or `provide` in another view block."

```mosaic
func lines(n: int) -> View { for i in 0..<n { "line $i" }; "end" }
export component App { Column { lines(2) } }
```

`mosaic tree c/view-function.mos`.

**Happens.** The body of the function is a view block: "line 0", "line 1" and "end" are shown.

**Should.** The tool is right. 05-expressions.typ:464 says it for lambdas: "If the result type is `View`, a block is a view block". The list in chapter 9 isn't complete.

**Correction.** "… in another view block, and the body of a function or lambda whose result is a `View`."

### 9-10.77 `view.statement` doesn't name `let … else`

`spec`. crates/mosaic_check/src/body/view/block.rs:47 and 92 `no_else`.

Chapter 9, `view.statement` (09-views.typ:30): "A view block contains `var`, `return`, `while`, `break`, `continue`, `defer`, `expect`, `go` or an assignment."

```mosaic
export component App {
  property name: string? = none
  Column { let known = name else { }; known }
}
```

`mosaic check c/let-else.mos`.

**Happens.** "error[view.statement]: a block of views can't be left, so there is no `else` here".

**Should.** The tool is right. The rule doesn't name this case.

**Correction.** The rule names "`let … else`" as well.

### 9-10.78 Not every view accepts the universal arguments: `Span` and `Router` don't

`spec`. crates/mosaic_check/src/body/view/call.rs:154-168 and crates/mosaic_check/src/body/view/text.rs:61.

Chapter 9, "Universal arguments" (09-views.typ:172): "Every view, built in or not, accepts the universal arguments". The table of built-in views (146-158) doesn't have `Router`.

```mosaic
export component App { Column { Text { Span("a", pad: space.sm) }; Router(id: "pages") } }
```

`mosaic check c/every-view.mos`.

**Happens.** "error[text.children]: `pad` does nothing for a `Span`, which has no box of its own" and "error[component.unknown_argument]: `Router` has no view of its own that could take this".

**Should.** The tool is right, and chapters 12 and 20 say so. Chapter 9 should name the two exceptions.

**Correction.** "Every view, built in or not, accepts …, except `Span` (#sec("text")) and `Router` (#sec("apps-routes"))." And a row for `Router` in the table.

### 9-10.79 The fix for a list of views forgets the parentheses around `vs ?? []`

`mosaic_check`. crates/mosaic_check/src/body/view/block.rs:292. 283 and 301 put a text into code in the same way.

The message of `view.type` (09-views.typ:31) for a list of views.

```mosaic
export component App {
  property vs: List<View>? = none
  Column { vs ?? [] }
}
```

`mosaic check c/m/show-each.mos; mosaic fix --all c/m/show-each.mos`.

**Happens.** "maybe: show each of them" writes `for (i, view) in vs ?? [].enumerated() key i { view }`. After `mosaic fix --all` there is "error[type.unknown]: nothing here says which type the items of `[]` have".

**Should.** `for (i, view) in (vs ?? []).enumerated() key i { view }`.

**Correction.** Parentheses around a value with an operator. About 6 lines. 2-3.26 is the same for `range(…)` and `enumerate(…)` of Python.

### 9-10.80 For `on toggle` the message names the event `change`, which doesn't exist there either

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:743-744, without the question of 521-525 (`may_have`); crates/mosaic_check/src/suggest/views.rs:756.

The message of `event.unknown` (09-views.typ:195) for a name from other toolkits.

```mosaic
component C { property on: bool; Box(size: 10px) }
export component App { C(on: true, on toggle => print("x")) }
```

`mosaic check c/m/on-toggle.mos`.

**Happens.** "neither `C` nor views in general have an event `toggle`", "here it is written as `change`". Neither of them has an event `change` either.

**Should.** Only what the component has. For properties this is corrected already (docs/work/local/messages-4.md, no. 164).

**Correction.** The same question for events. About 4 lines.

### 9-10.81 `raw` in front of a default gets a message that isn't true

`mosaic_syntax`. crates/mosaic_syntax/src/parser/primary.rs:116 `misplaced_mode`.

Chapter 10, "Literals" (10-style.typ:261): "`raw` in front of something that isn't a literal value is allowed." The message for `raw` in front of the default of a property.

```mosaic
export component App {
  property tint: Color = raw #0000ff
  Box(size: 10px, background: tint)
}
```

`mosaic check c/m/raw-default.mos`.

**Happens.** "error[syntax.mode]: `raw` goes in front of a whole value". It does stand in front of a whole value.

**Should.** "A default needs no `raw`", with the fix that takes it away. Without it there is no warning.

**Correction.** A message of its own after the `=` of a property, parameter or constant. About 8 lines.

### 9-10.82 A gesture in a template gets a message about a `when` that isn't there

`mosaic_check`. crates/mosaic_check/src/body/view/gesture.rs:142 `gesture_in_rule`.

Chapter 10, `template.unknown` (10-style.typ:133). The message for a gesture in the body of a template.

```mosaic
gesture Taps { event tap(count: int); state count = 0; when idle { on pointer_down { count += 1; tap(count) } } }
template Tapping for Box { use Taps }
export component App { Box(size: 10px, use Tapping) }
```

`mosaic check c/template-gesture.mos`.

**Happens.** "`Taps` is a gesture, and a `when` can only use templates". There is no `when`.

**Should.** "`Taps` is a gesture, and a template can only use templates".

**Correction.** Tell the two places apart. About 4 lines.

### 9-10.83 `if hovered { set … }` among the arguments gets a message that isn't true

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:263-265.

Chapter 10, "Conditions": `when c { set p = e }`. The message for `if hovered { set … }` and `on hover { set … }` among the arguments.

```mosaic
export component App { Text("a", if hovered { set opacity = 50% }) }
```

`mosaic check c/m/if-hovered.mos; mosaic check c/m/on-hover-set.mos`.

**Happens.** "`opacity: …` is an argument, which belongs in the parentheses of a view or call". It does stand in the parentheses of a call. `Box(size: 9px, on hover { set width = 4px })` says the same of `width`.

**Should.** `when hovered { set opacity = 50% }`.

**Correction.** At a `set` in the braces of an `if` or an `on` among arguments, a message that names `when`, with the fix. About 12 lines.

### 9-10.84 For `bold: true` no message names `font` or a weight

`mosaic_check`. crates/mosaic_check/src/suggest/views.rs, the table of arguments; crates/mosaic_check/src/body/view/args.rs:510-516 does it for `weight`.

The message of `component.unknown_argument` (09-views.typ:195) for `bold: true`.

```mosaic
export component App { Text("a", bold: true) }
```

`mosaic check c/m/bold.mos`.

**Happens.** "`Text` has no property `bold`", and then the list of what it has. Neither `font` nor a weight is named.

**Should.** `font: font.body.with(weight: 700)`, and `italic: true` in the same place for `italic`. For `weight` this is known (docs/work/local/apps.md) and there is a message.

**Correction.** `bold` and `italic` in the table. About 4 lines.

### 9-10.85 `else` after a rule gets the advice to add a comma

`mosaic_syntax`. crates/mosaic_syntax/src/parser/recover.rs:732-748.

Chapter 10, "Conditions": a rule has no `else`. The message for `when … { … } else { … }`.

```mosaic
export component App { Box(size: 3px, when hovered { set width = 4px } else { set width = 5px }) }
```

`mosaic check c/m/rule-else.mos; mosaic fix --all c/m/rule-else.mos`.

**Happens.** "expected an argument, but found `else`" and "a comma is missing before `else`", "maybe: add the comma". The comma helps nothing.

**Should.** One message: a rule has no `else`. Give the other value as an argument, or write a second rule, `when !hovered { set width = 5px }`.

**Correction.** A message of its own at `else` after a rule. About 8 lines.

### 9-10.86 `offset: (3px, 4px)` is turned into `offset_x: (3px, 4px)`

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:553.

Chapter 9, "Universal arguments": `offset_x` and `offset_y`. The message for `offset`.

```mosaic
export component App { Box(size: 3px, offset: (3px, 4px)) }
```

`mosaic check c/m/offset.mos; mosaic fix --all c/m/offset.mos`.

**Happens.** "maybe: use `offset_x`", and after `mosaic fix --all` "error[type.mismatch]: this is a `(px, px)`, and a `px` is expected".

**Should.** `offset_x: 3px, offset_y: 4px`.

**Correction.** For a pair of lengths, the fix writes both arguments. About 5 lines.

### 9-10.87 `linear-gradient(red, blue)` gets three errors that have nothing to do with it

`mosaic_check`. crates/mosaic_check/src/suggest/ has no entry for it. The `-` is read as a minus.

Appendix B: `background` is a `Paint`. The message for a gradient as CSS writes it.

```mosaic
export component App { Box(size: 9px, background: linear-gradient(red, blue)) }
```

`mosaic check c/m/css-gradient.mos`.

**Happens.** Three errors that have nothing to do with it: "there is no name `red` here", "there is no name `blue` here" and "`-` doesn't work between a `(Duration, Duration) -> Motion` and a `Paint`".

**Should.** `raw gradient([#ff0000, #0000ff])`.

**Correction.** `linear-gradient(…)` and `radial-gradient(…)` get a message that names `gradient`. About 8 lines.

### 9-10.88 `color.text.muted` and `color.text-muted` don't lead to `color.text_muted`

`mosaic_check`. crates/mosaic_check/src/tokens.rs:202 `unknown_token` is asked only for the last one; the others come from crates/mosaic_check/src/members.rs:481 and crates/mosaic_check/src/body/unknown.rs:153 `unknown`.

Chapter 10, "Tokens": names such as `color.text_muted`. The messages for other ways to write it.

```mosaic
export component App {
  Column {
    Text("a", color: color.text.muted)
    Text("a", color: color.text-muted)
    Text("a", color: color.textMuted)
  }
}
```

`mosaic check c/m/token-names.mos`.

**Happens.** "`Color` has no member `muted`", "there is no name `muted` here", and only for the last one "maybe: use `text_muted`".

**Should.** `color.text_muted` for all three.

**Correction.** If a token is followed by `.name` or `-name` that doesn't exist, look for the token `token_name`. About 10 lines.

### 9-10.89 `pad_left` and `pad_right` don't lead to `pad_start` and `pad_end`

`mosaic_check`. crates/mosaic_check/src/suggest/views.rs:445-446.

Chapter 9, "Universal arguments": `pad_start` and `pad_end`. The message for `pad_left` and `pad_right`.

```mosaic
export component App {
  Column { Box(size: 9px, pad_left: 3px); Box(size: 9px, padding_left: 3px); Box(size: 9px, pad_right: 3px) }
}
```

`mosaic check c/m/pad-left.mos`.

**Happens.** `padding_left` gets "here it is written as `pad_start`" and an explanation. `pad_left` and `pad_right` get only a list of properties, without `pad_start`.

**Should.** The same answer for all three.

**Correction.** Two more lines in the table: `padLeft` and `padRight`. 11.52 has more words from CSS without a way on.

### 9-10.90 The messages for `theme: .Night` and `theme: dark` don't say how a theme is written

`mosaic_check`. crates/mosaic_check/src/body/implied.rs:165.

Chapter 10, "The theme of a part": `theme: Night`, `theme: Base.dark`. The messages for a theme written with a dot in front.

```mosaic
theme Night { look { dark = true } }
export component App {
  Column { Text("a", theme: .Night); Text("a", theme: .dark); Text("a", theme: dark) }
}
```

`mosaic check c/m/theme-with-dot.mos`.

**Happens.** "`Theme` has nothing named `.Night`" and "a `Theme` has no cases or constants", the same for `.dark`, and "this is a `bool`, and a `Theme?` is expected" for `dark`. None says how it is written.

**Should.** `Night`, and `Base.dark` for the other two.

**Correction.** If a `Theme` is expected and there is a theme with this name, the fix takes the dot away. For `.dark` and `dark`, a note that names `Base.dark`. About 8 lines.

### 9-10.91 `semantics { … }` is turned into `Semantics`, which doesn't exist

`mosaic_syntax`. crates/mosaic_syntax/src/parser/postfix.rs:314 `odd_children`.

Chapter 10, "Precedence", with chapter 8: `semantics(…)` in a component. The message for `semantics { … }`.

```mosaic
export component App {
  semantics { label = "a" }
  Box(size: 10px)
}
```

`mosaic check c/m/semantics-block.mos; mosaic fix --all c/m/semantics-block.mos`.

**Happens.** "only names in UpperCamelCase take children", "maybe: write `Semantics`". After `mosaic fix --all` there is "error[name.unknown]: there is no name `Semantics` here".

**Should.** `semantics(label: "a")`.

**Correction.** At `semantics` a message of its own that shows the parentheses. About 5 lines.

## Refuted

So that nobody looks for them again:

- Chapter 10, `template.property` (10-style.typ:134): a value of the wrong type in a `set` gives `template.property` and not `type.mismatch`: Known and corrected already: docs/work/local/hunt.md, "New since `b34ff55`".
- Chapter 10, "Contrast" (10-style.typ:112-118): 4.49 in place of 4.506 for a color that isn't opaque: 4.49 is right. Chapter 4 says what "painted over" is (`c.covered(d)`, 04-types.typ:325), and that gives whole channels. The formula of the contrast gets this color.
- Chapter 10, "The theme of a part" (10-style.typ:74-76): it isn't said which theme wins if the call of a component and its root view both have one: It is said. `theme` is a universal argument, so 10-style.typ:188 and language.md:394 decide: the call wins, and the tool does that. docs/design/themes.md:216 describes another rule, for later.
- Chapter 10, "Themes" (10-style.typ:47): `name.unused` for a theme whose token the program uses, and `mosaic fix --all` removes the theme (c/m/unused-theme.mos): It was so at `dcc1c2a2` and is corrected (6b624a25e): there are "no problems" now.
- Chapter 10, "Light and dark" (10-style.typ:67): `t.dark` for a value `t` of the type `Theme` is `type.unknown_member` (c/m/theme-dark.mos): Known: docs/work/local/stacks.md, "For others": "`Theme.dark` and `Theme.light` can't be used in programs." It was left so on purpose, because step 3 of the themes gives them another meaning.
- Chapter 9, *Keys*: `Entry(x, key: x)` in a `for` gets "`key` is an event, which is handled with `on key => …`" (c/m/key-as-argument.mos): The same message at the same place in the code is known: docs/work/local/apps.md, about `Room(id: chosen, key: chosen)`. Whoever corrects it should also look at the case in a loop. There the message should say to write `key x` behind the list (crates/mosaic_check/src/body/view/args.rs:483-489).
- Chapter 9, *Keys*: a view with a state that reaches the loop through `let c = fresh(x); c`, through a field of a struct, through a function chosen by `if`, or through braces: `check` reports `view.key` in all of these cases. Only views in the arguments of a call are missed, and that is confirmed above.

## Tests that are missing

Some of them would have found what stands above. The others are for sentences that hold today, where no test would notice if they broke.

- Coming back while leaving, as a program: c/coming-back.mos with `expect`, for an `if`, for an item of a `for` under a key and for a component, and in the random programs. Only the function of the scene is tested, so nobody noticed that nothing calls it.
- A `theme:` that changes while the program runs, in crates/mosaic_interp/tests/incremental, with `dark` and tokens in arguments, rules, `if`, `let`, functions, handlers, lambdas, lazy columns and strings. The only test with a changing `theme:` (`themes_of_parts` in tests/components/looks.rs) looks at colors.
- Random programs with rules whose condition protects the value, as in `when n != 0 { … 100 / n … }`, and the same for `exit` inside of an `if`.
- Lazy columns with random heights: jump to the end, go up in steps, and compare the place after each step with the one that the true heights give. Also that items stay as long as promised, that the assumed height is the average, and that a column with a `height` keeps it.
- `view.key` for everything that the list in chapter 9 names. The cases (views.txt, "keys that are needed") have only `state`, `enter`, a slot and a `TextField`. Missing are `async computed`, `watch`, `mount`, a bare `TextInput`, `Scroll`, `Layer`, `exit` and `shared`, and now gestures, `provide` and views in arguments.
- The case for `view.statement` has neither `expect` nor `go`. Two more lines in it.
- Another type argument makes a new instance: a generic component `Keeps<T>` with a counter, shown at one place with `1` and then with `"a"`, begins anew.
- Handlers add up: the same event at the root view and in one or two calls around it runs all of them, the root view's own first. For `key`, the next one runs only if the one before hasn't used the key.
- `on resize`, `self.width` and `scroll` follow a motion: a box with `animate` that gets larger in a `Scroll`, with the values of each frame.
- The tokens `motion.enter`, `motion.exit` and `motion.settle` in the theme of a part. No test names them.
- An `exit` with `.forever` or `.back_and_forth` ends after one run, and then the view is gone.
- A progress beyond 1 is limited to what the property allows: for each property that moves, a curve with y = 2 in the middle.
- A theme that declares a function with the same name and another type stands beside the first one, and both can be called.
- Contrast with colors that aren't opaque in front, and as `surface`, light and dark, and `line_strong` with its 3: four themes just below and just above the limit.
- The random programs of crates/mosaic_check/tests/precedence.rs also run in the interpreter, against the same model, with `background`, the edges of `border`, `radius` and an inherited `color`. The names that stand for several properties are tested only for `pad` and `size`, so `border`, `border_x`, `border_y` and their edges belong in there.
- `semantics` in the order of precedence: a component with `semantics` whose root view has a label too, called with and without `label:`, with a template, and as the root view of another component.
- At a view with a `theme`, `font` and `focus_ring` start again like `color`, and `text_align` doesn't.
- Appendix B against the code: a test that goes through all properties of mosaic_abi. Each property is taken by the views that the table names and by no other. Each default written out gives the same tree and picture. Each property moves or doesn't as the table says, and changes only what "Affects" allows.
- Each property from an argument, a rule, a template, a template of the theme and through a component does the same, also if the condition changes later. Compare pictures, tree and focus. This would have found `autofocus`.
- `style.overridden` and `style.never` are never wrong, and `mosaic fix`, `mosaic fix --all` and `mosaic fmt` don't change how a program looks: random programs, compare the pictures.
- `fit` of `Image` in all four ways, with pictures and boxes of several shapes, each pixel against the formula. There are only two pictures today, one of `cover` and one of `contain`.
- The certain fixes of the messages above: after `mosaic fix`, the program has no error at the same place. A test can go through all cases of the checker and ask that.
- `mosaic tree` and `mosaic render` with a program that stops before its first window: they say why, and don't end with exit code 0.
- `matches_picture` and the sizes in a test with a picture from a file of the package.
- Tests for the findings themselves. The programs in c/ can be used: put the right values into `expect` in place of `expect false`.
