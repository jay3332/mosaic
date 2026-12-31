# Additions

What eight real programs asked for ([the report](../work/local/apps.md)), and then five translated ones ([the report](../work/local/ports.md)), and how it will be built. The table says what is there. It was compared with the specification, the library and small programs on 28 December 2026, and only what such a program has shown counts as built.
Until an addition is built, [`language.md`](language.md) and the specification say what holds. Whoever builds one changes both in the same commit, and the skills too.

Each part was designed, then judged by somebody who wrote programs with it on paper, and by somebody who planned the building. This is what was left after that. No program here went through `mosaic check`, because the syntax doesn't exist yet. "Tried" means: run in Chromium, and in WebKitGTK where it says so. Safari, Firefox, a real phone and a real screen reader weren't there: try them before a part that depends on them counts as built.

| | Addition | State | Order | Size |
| --- | --- | --- | --- | --- |
| [1](#1-keys) | Keys: the focused control comes first, and `on key(k) if …` | built: what is typed goes to the field first, and `on key(k) if …`. Buttons, sliders and focus groups don't come first | 1 | medium |
| [2](#2-focus-finds-the-control-inside) | `autofocus` and `focus.to` find the control inside | built | 1 | small |
| [3](#3-the-share-of-two-numbers) | `Ratio.of(part, whole)`, and an error for `int / int` where a share is meant | built | 1 | small |
| [4](#4-offsets-in-parts-of-the-view) | `offset_x: 50%` | written, not compiled yet | 1 | medium |
| [5](#5-the-date-of-today) | `clock.today` | built | 1 | small |
| [6](#6-events-that-are-passed-on) | `on open` passes an event on. Events have no result | built | 1 | small |
| [7](#7-a-key-for-one-view) | `key room.id { … }` | built | 1 | small |
| [8](#8-three-rules-made-exact) | Three rules made exact: kept lambdas, two statements on a line, the help for a missing `key` | built, but for one proposal | 1 | small |
| [9](#9-scrolling-to-a-place) | `Scroll(position: …)`, and scrolls that hold on to what is in sight | the first is built, the second isn't | 2 | large |
| [10](#10-storage-keeps-values) | `storage` keeps values, not only text | built, as `load` and `save` | 2 | small |
| [11](#11-contexts-without-a-default) | `context today: Date`, `context.missing`, `service.missing`, `provide.outer` | built | 2 | medium |
| [12](#12-carrying-views) | Carrying views to another place: `carry`, `on drop(task: Task, before: Task?)` | built for the checker and the interpreter, also with keys, `Grip` and lazy columns; not yet for JavaScript, C and the terminal | 3 | large |
| [13](#13-fields-for-numbers-and-times) | A `NumberField` that one can type in, and `TimeField` | built | 3 | small |
| [14](#14-is-anybody-looking-and-keys-that-are-let-go) | `window.visible`, `window.active`, `on key_up` | built | 3 | medium |
| [15](#15-sound) | `asset` for sounds, `sounds`, `player`, `PlayerBar` | built | 4 | large |
| [16](#16-later-steps) | Second halves: several things, folders; sound on native systems, video, microphone | designed in outline | 5 | large |
| [17](#17-what-five-translated-programs-asked-for) | Rules about services, layers, clipped views and shortcuts; small additions; five things to design | partly: 6 of 8 rules, most small additions, 2 of 5 designs | 1 | medium |
| [18](#18-what-eight-more-programs-asked-for) | Rules about sizes, keys and addresses; `private`, plain texts, `?.` in front of a change; most of the library is built | partly: nearly all; 3 of 5 designs are missing | 1 | medium |
| [19](#19-what-the-web-site-and-a-second-look-at-the-library-asked-for) | Rules about the focus, layers, limits and texts; `self.hovered`, parts of a text; three things to design | partly: the language and the library, and about half of the rules | 1 | large |
| [20](#20-what-four-more-programs-asked-for) | What can be hit, names in an extension, a last moment to save, kernels and `pixel` that read data, `font.measure` | partly: what can be hit, and half of the events and the library are missing | 1 | medium |
| [22](#22-a-table-is-one-stop-for-tab) | A `Table` is one stop for Tab, and the arrow keys go through its cells | built | 1 | medium |
| [24](#24-the-microphone) | `microphone.record`, `Media.bytes` | built | 5 | large |

*Small*: the checker or the library, and at most some lines in a runtime. *Medium*: several crates. *Large*: every target. Everything with the same order can be built side by side. Inside of a step the numbers aren't an order.
Then follow [what is appended to the ABI](#what-is-appended-to-the-abi), [decisions to look at](#decisions-to-look-at) and [what is still missing](#what-is-still-missing).

## 1 Keys

Built: the guards of `on key`, `k.types("n")`, `shift: true` for `k.shortcut` and `view.shortcut`, and that what is typed goes to the field first. The specification says how, in "Handlers for keys".

**What was built of the order.** Only the first line of the table below, and only its first part: a key that types a character, or Space, while a field that can be changed has the focus. All other keys go outward as before, because the library and the examples rely on it: `NumberField`, `Combobox`, `Select`, the palette and lists of suggestions take the arrows, Enter, Escape, Backspace and Tab from around a field.

- *The edge* isn't a view, but a mark on the call. `TextField(on key(k) if k.types(",") => …)` gives its handler to the outermost view of `TextField`. The compiler finds out which components are fields: those with an event `change`, and with exactly one field among the views that they write. It marks the calls of these that have a handler for `key` (`field_keys` in `mosaic_abi`, `field_keys.rs` in `mosaic_ir`). The handlers of a component on its own views around its field count as further out.
- *Why not `key_edge` on the root view of each component that writes a `TextInput`:* it finds the wrong one where a component both writes a field and shows children, and a page that writes its `TextInput` itself would still take the letters out of it.
- *Not built:* the other lines of the table. A page that uses Space or an arrow for itself, also while one of its buttons, sliders or tabs has the focus, would lose it to them. And `key.typed`, because no handler around a field gets a letter any more.

What follows is the design as it was. The guards are built that way.

**What for.** Handlers of all views come before what the focused control does. So `on key` with the letter "n" around a page takes the "n" out of every field in it: typing "new one" gives "ewoe", and Space doesn't press the focused button when the page uses it (tried). And `return true` with `return false` around it is the largest block of noise: 37 lines in the eight programs.

```mosaic
Column(
  on key(k) if k.types("n") => add(),
  on key(k) if k.shortcut("z") => board.undo(),
  on key(k) if let to = way(k) => shift(to),
) { SearchField(value: bind query) }
```

**Order.** A key is an *own key* of what has the focus if this table says so. Each has an *edge*, a view around it or itself.

| Focus in | Own keys | Edge |
| --- | --- | --- |
| a `TextInput` | all that chapter 12 gives a meaning in *Editing*: what types a character, the keys and shortcuts for the caret, deleting, copying and undo. In one line not Up, Down and Enter. Never Escape and Tab | the root view of the component that writes the `TextInput` |
| a view with a handler for `click` | plain Enter, and plain Space unless it is a link | the view itself |
| a view with a handler for `increment` or `decrement` | the plain arrows that call it | the view itself |
| an item of a focus group | the plain arrows, Home and End that move the focus in it | the view with `focus_group` |

1. Handlers get the key from the focused view outward, as today. For an own key this ends at the edge, with the edge included.
2. If none has used an own key, the control does its thing, and nobody further out hears of it. If two lines fit, the one with the inner edge counts.
3. For all other keys nothing changes: all handlers, then the table of chapter 13.

- So `TextField(on key(k) if k.is(.down) => …)`, `TextArea(on key(k) if k.is(.enter) => send())` and the handlers inside of `TextField` come before typing. Those of the page come after it.
- Up, Down and Enter of a field with one line go outward because a list around it needs them (`Combobox`, `CommandPalette`).
- A component *writes* the `TextInput` that stands in its own text, also in a slot that it fills. A function that returns a `View` counts as part of the component that calls it.

**Guards.**

- `on key(k) if g => …` or `{ … }`. `g` is a `bool`, or `let p = e`, joined with commas, as after `if`. It may read state, and is evaluated for each key.
- If the guard holds, the handler runs and the key is used. The body gives no value, so it may `await`. If not, the next handler is asked.
- A call can have any number of them, and after them at most one `on key` without a guard, which gives a `bool` as today. They are tried in order. The root view's own ones all come before those of the call.
- Guards are for `key`, and later for `drop` ([12](#12-carrying-views)), in views and in phases of gestures. These are the two events that somebody else can take instead.
- `k.types("n")`: this character is typed, without the shortcut key, Control and Meta. Alt is fine, because some keyboards need it for "@". `k.shortcut("z")` isn't true with Shift: that is `k.shortcut("z", shift: true)`.

**Targets.** `Handler` in the grammar gets `("if" <head> Condition)?` after its parameters. All `key` handlers of a call become one function that gives a `bool`; a body with `await` starts a task and gives `true`. The compiler sets the new property `key_edge` on the root view of each component that writes a `TextInput`. Scene: `offer_key` in `input/keys.rs` stops at the edge. DOM: `onKeyDown` in `focus.js` does too, and then leaves the key to the browser. The terminal has the scene.

**Messages.**

- `event.guard`: a guard on another event. `wheel` and `drop` can have one by now, too. "`click` can't have a condition: only a `key` is offered to others when it is false." The fix asks in the handler.
- `event.duplicate`: a `key` handler after one without a guard. "This never runs, because the handler before it takes every key." In a phase it is `gesture.handler`, as for any second handler there.
- `key.typed` (warning): `k.types(…)`, or plain Space, on a view between a `TextInput` and its edge. "This takes the letter from the `TextInput` in `Main`. Use a `TextField`, or put the field into a component of its own."

**Tests.** `view.type("new one")` sends each character as a key, so a shortcut that eats letters is found. `view.press(.space)` and `view.shortcut("z")` as today, and new `view.shortcut("z", shift: true)`.

**Rejected.** A field `Key.wanted` that says "the focused control needs this key", with a warning for those who don't ask: everybody would have to know it. Compose has two events for it, one before the control and one after it. Flutter has our old rule, and there a letter that is a shortcut [can't be typed](https://gist.github.com/loic-sharma/7570365e06dee849868f9dad0419ba3f) in a field. `on key(.escape)`: it can't say a letter, a shortcut or a condition, so there would be two forms. Guards for all events: for `click` they would be a second way to write `if`.

## 2 Focus finds the control inside

Built. The warning says nothing where an `id` in the component is computed. Then `mosaic test` says it with the other warnings of a test, and `mosaic dev` in the console of the browser. A program that `mosaic run` has built says nothing.

**What for.** `TextField(autofocus: true)` gives the argument to its root view, a `Column`, which can't have the focus. The browser runtime finds the field inside, the scene does nothing. `focus.to("x")` with a wrong `id` does nothing either, without a word.

- **Rule.** `autofocus` and `focus.to` give the focus to the view, or if it can't have it, to the first view in it that can, in the order of the tree. A `Layer` in it counts only if the view is in the same layer or is the layer itself.
- `focus.to` acts after layout and before painting, not after the turn. So it finds a row that a lazy column makes in this frame because of `position` ([9](#9-scrolling-to-a-place)), and views under an `if` with `self.width`.
- **Targets.** Scene: `focus_wanted` in `input/focus.rs` takes the first that can have it, in place of `can_focus(ix)`. DOM: `giveFocus` does it already; only the moment changes.
- **Message.** `focus.no_view` (warning): `focus.to("emial")` with a constant that no view has which this component writes. "An `id` belongs to the component that writes it. This one has `email`." In development and in tests the same is said when it happens with a computed `id`.
- **Test.** `expect view.find(.text_field, "Email").focused`

```mosaic
import std.ui.{Button, TextField}

component SignIn {
  event done(email: string)
  consume focus
  state email = ""
  state problem = ""
  func send() {
    if email.contains("@") { done(email) } else {
      problem = "An address has an @ in it"
      focus.to("email")
    }
  }
  Column(gap: space.md) {
    TextField(id: "email", label: "Email", value: bind email, error: problem, autofocus: true, on submit => send())
    Button(on click => send()) { "Go on" }
  }
}
```

**Rejected.** A property of `TextField` that passes `autofocus` on: every component around a field would need it again.

## 3 The share of two numbers

Built.

**What for.** `float(done) / float(count) * 1x` is long, `done / count * 1x` is 0% until everything is done, and 0 of 0 becomes a width that isn't a number.

```mosaic
Progress(label: "Steps done", value: .of(task.finished, task.steps.count))
```

- `Ratio.of<T: Quantity>(part: T, whole: T) -> Ratio` is `part / whole` as a share. It is 0% when `whole` is 0, whatever `part` is. Nothing is limited: 4 of 3 is 133%.
- `Quantity` is a trait of the library, for numbers and dimensions. Its function `divided(by:)` gives a `float`, and integers become `float`s first.
- Where an `Extent` is expected, the name is written out: `width: Ratio.of(1, lanes)`.
- **A quotient of integers has lost its rest.** So has a `+`, `-`, `*` or prefix `-` of integers with such an operand. It isn't converted to `float`, `float32` or `Ratio`, and can't be multiplied with a `Ratio`. Literals are computed exactly, as today: `const half: float = 1 / 2` is 0.5. `px`, `fr`, `deg` and `Duration` may be multiplied with it, because `row_height * (i / columns)` is right.
- **Message.** `type.whole_division` (error): "`done / count` has no fraction: between `int`s, 2 / 3 is 0." Fixes: `Ratio.of(done, count)` where a `Ratio` is expected, and the factor `* 1x` or `* 100%` goes away; `float(a) / float(b)` where a `float` is; second, `float(a / b)`. This is number 2 of the task `messages` with a code of its own.
- **Targets, tests.** Library and checker. Nothing in the ABI.

**Rejected.** `int / int` gives a `float`: then every index needs a conversion. A warning: there is no program in which the silent conversion is meant.

## 4 Offsets in parts of the view

`50%` is a part of the view's *own* size here, and not of its parent, as an earlier version of this section had it. That is what a sheet that comes in from an edge, a drawer and a label over a point need, above all in `enter` and `exit`, and the reason why `offset_y: 420px` stands in programs today. For events side by side in a calendar, which wanted parts of the parent, `width` in `fr` or `%` within a `Row` does it, or `self.width * Ratio.of(1, 3)`.

```mosaic
Column(enter: Transition(offset_y: 100%), exit: Transition(offset_y: 100%)) { … }
Text("Vienna", offset_x: -50%, offset_y: Offset(-8px, -100%))
```

**Decisions**

- *The type.* `struct Offset { length: px = 0px, part: Ratio = 0% }`, with the conversions `px → Offset` and `Ratio → Offset`. `width: 50%` has an enum, because a size is one or the other. An offset is a sum: a layout works with one kind of size after the other, but everything that moves a view is added up already (its own offset, `enter`, `sticky`, a movement to another place). So the sum isn't an addition for the sake of `Offset(-8px, -100%)`. It is what stands between `12px` and `100%`, and an enum would have no value for that.
- *Its own size* is that of its box after layout, with padding and border, without `scale` and `rotate`: what `self.width` and `self.height` are for a component. So `100%` is exactly out of the place where it was, whatever is in the view. It is taken anew in each frame: when the view grows, it stays 100% away.
- *From px to %.* `length` and `part` move each by itself, with the same motion. A spring keeps the speed of both when it turns back, since a sum of two springs with the same weight is one. Nothing has to be measured for it, as it has to for `width`.
- *From right to left* both parts of `offset_x` are mirrored.
- *`Transition`* takes the same type in `offset_x` and `offset_y`.
- *No `+` for `px` and `%`.* `100% - 8px` would need a type for each sum of units. `Offset(-8px, 100%)` says it.
- *Layout* doesn't change. No box moves, and an offset still makes no room.

**Places**

| Where | What |
|---|---|
| `std/core/style.mos`, `std/ui/views.mos` | `Offset`, `Transition`, the two properties of `View` |
| `mosaic_abi` | `offset_x_part`, `offset_y_part` at the end of the properties: numbers that are painted and move with `place` |
| Checker | the two conversions; `offset_x` stands for two properties, as `pad` does for four. A program without any part has none of the new ones afterwards, so its code stays as it is |
| Scene | `Look` has both; `Geometry::pose` adds them up. Painting, hits, places for assistive technology, damage and `Found` all ask there. `enter` and `exit` have two numbers more on their way, and a view that moves forever reaches further |
| Interpreter, `mosaic_rt`, C | only `Transition` has another form: `mos_offset` in place of a `double` |
| JavaScript | `translate: 50%`, or `calc(8px + 50%)`, in styles, key frames and `transitionOf`. `%` of `translate` is of the box of the element, which is the same |
| Prover | the size of the node times the part is added to its place, in the window and for layers |
| Terminal | nothing: the scene rounds the sum |

**Rejected.** Parts of the parent (see above). `x:` and `y:` for children of a `Box`, or a new container: two ways to do what an offset does. An enum like that of `width`: there is nothing between two of its cases.

## 5 The date of today

Built in the library: `today` is worked out from what `time_zone` tells of a new day, so a program that reads only the offset is woken at midnight too. `clock.old_date` is said only for a `state` whose whole first value is the date and that nothing changes. For the prover the cell of `clock` behind it can hold anything, as every cell of a service; nobody has tried yet what it makes of the date.

**What for.** `board` reads the date once, and after midnight marks cards by the date of yesterday. `calendar` has a loop for it. `Calendar` in the library has the mistake too.

```mosaic
import std.time.{Date}
import std.ui.{Base}

component Due {
  property day: Date
  consume clock
  Text(day.short, color: if day < clock.today { color.text_danger } else { color.text_muted })
}
```

- `clock` gets `intrinsic computed today: Date`: the date where the person is. It is a cell, as `dark` is, so views, `computed` and `watch` follow it. A change is a turn of its own.
- It changes at midnight, when the time zone changes, and when the program comes to the front or the device wakes. The runtime sets a timer only while something reads it. A timer in Mosaic would be late by the time that a laptop slept, which is every morning.
- `clock.time() -> Time` is the time of day now. It is no cell, so a view that calls it gets `effect.not_pure`, as with `clock.now()`: nobody shows a time that stands still.
- A page that is made at build time treats `today` as something that depends on the visitor.
- **Targets.** `setTimeout` and `visibilitychange` on the web, `wake_at` and the notices of the shell elsewhere. Nothing in the ABI. The grammar allows `intrinsic computed` in services of the library.
- **Tests.** `TestClock(at: …)` has it, and `clock.advance(24h)` changes it. For the prover it is any date.
- **Message.** `Date.at(clock.now(), offset: …)` gets the warning `clock.old_date`: "This date is read once, and is wrong after midnight." The fix is `clock.today`.

**Rejected.** The same in Mosaic with a loop in a `mount`: see above, and it wakes every program that uses `clock`.

## 6 Events that are passed on

Built.

**What for.** `on open(e) => open(e)` is every seventh handler in the programs. And who writes `event step(k: Key) -> bool` gets "expected an operator".

```mosaic
DayCell(day: day, on open, on create, on choose)
```

- `on open` without `=>` calls the event `open` of the component where it is written. It means exactly `on open(a, b) => open(a, b)`. The parameters are the first ones of the event that arrives, and their types must fit (`event.parameters`). So `on click` passes a click on to `event click()`.
- `mosaic fmt` writes the long form as the short one when the component declares the event and nothing else in it has this name. Only the form with `=>`: `{ open(e) }` stays.
- Not for `key`, which needs an answer: a handler at the call of a component reaches its root view anyway. Not for `drop` with types.
- **Events have no result.** They tell the owner that something happened, maybe nobody listens, a handler may wait, and in React and in a DOM event there is no place for an answer. The owner answers with a property. For keys, the component that reads the key decides, with a guard:

```mosaic
CardButton(on click => open(), on key(k) if let to = way(k) => shift(to)) { task.title }
```

- **Messages.** `event.forward` (error): "`MonthView` has no event `open` to pass this on to. Say what happens: `on open(event) => …`". `syntax.event_result` (error, the parser goes on without the type): "An event has no result. The owner answers with what it gives as a property. For keys, write `on key(k) if …` and an event." `effect.hidden` for a property of a component names the event that it needs.
- **Targets, tests.** The checker takes it apart. Nothing else changes.

**Rejected.** Results for events, for the reasons above. A handler `on *` that passes on everything: nobody would see what a component tells.

## 7 A key for one view

Built. Only the proposal of this form for a `for` over a list with one item is left out.

**What for.** A view that shows another thing keeps its state: the draft for one room stands in the next one. Today the way out is a loop with one item, `for id in [chosen] key id { … }`.

```mosaic
key room.id { RoomView(room: room) }
```

- It is exactly `for _ in [e] key e { … }`: when `e` changes, everything inside is removed and made anew, with `exit` and `enter`. `e` has a type that can be a key.
- `key` stands where a view can stand, and joins `if`, `match`, `for` and `provide` in the rule for lines ([8](#8-three-rules-made-exact)). Grammar: `KeyView = "key" <same-line> <head> Expr Block`.
- **Messages.** `RoomView(room: room) key room.id` is `syntax.same_line`, with this form as the fix. A `for` over a list literal with one item gets it too, as a proposal.
- **Targets, tests.** Lowered as the `for`. Nothing else changes.

**Rejected.** A universal argument `key:`: every view has an event of this name. A warning for each component with state whose `id` changes: often that is meant.

## 8 Three rules made exact

Built: the lambdas that are kept, the `;` between statements, and the help for a missing `key`. Where only the position is left, the help asks for an `id` and doesn't propose the position.

**Lambdas that are kept.** `effect.hidden` and `lambda.stale` use the same words from now on. A lambda is *used at once* if it is an argument of a call, and:

1. the parameter is declared with a function type, before type arguments are put in;
2. the function that is called is pure, and if it is `async`, `await` stands before the call;
3. nothing that is left after the call can hold it: neither the result type nor, for a `mutating` function, the type of the value it is called on contains a function type or `View`.

Every other lambda can be kept. A lambda with effects fits a type without effects only if it is used at once. `lambda.stale` warns only for one that can be kept. `sizes.map(n => n * group.count)` is used at once; `toasts.show("Gone", run: () => add(n))`, `fs.push(() => n)` and `let f = () => n` can be kept.
Point 3 closes a hole: today a `mutating` function can store a lambda with effects in a struct, and a `computed` value that calls it changes a state whenever it is read.

**Two statements on a line** need a `;` between them. Only views stand side by side without one: after a call of a component, a string, an `if`, `match`, `for`, `provide` or `key`, another of these may follow.

```mosaic
Column(on pointer_down(p) { since = clock.now(); go down }) {
  Row { Icon(.star) Text("Starred") if new { Badge("New") } }
}
```

Today it depends on the last character of the first statement, which nobody can remember. A function that gives a `View` counts as a function, not as a view. Cases, members, `set`, `when` and tokens need nothing between them, as today. The formatter writes statements on lines of their own. `syntax.same_line` has the fix `;`. No line in `std`, `examples` and the eight programs breaks; two examples in chapter 6 and three lines of `grammar/right.txt` do.

**The help for a missing `key`** (number 4 of `messages`). The first line that fits:

| Items | Proposal |
| --- | --- |
| a struct with an `id` that can be compared, or a tuple with one such struct | `key item.id`, also by `mosaic fix --all` |
| a struct in which exactly one field is such a struct | `key item.song.id`, also by `mosaic fix --all` |
| an integer, `string`, `char`, `Date`, `Time` or enum without payloads, if the block has no `TextInput`, also not inside of its components | `key item`, as a choice |
| anything else | the position, `(i, item) in items.enumerated() key i`, as a choice, with "when items can move or go away, give `Step` an `id`" |

`mosaic fix` never writes the position by itself: it silences the error and keeps the mistake that the error is about. A whole struct is never proposed, because it is another key after every change.

**Targets, tests.** The parser, the grammars of the editors, and the checker. Nothing else changes. One case for each line above in `tests/cases`.

## 9 Scrolling to a place

**What for.** A calendar opens at eight o'clock, a chat goes to the message that was quoted, a list keeps the chosen entry in sight, a page is where it was when one comes back.

```mosaic
import std.input.{ScrollPosition}
import std.ui.{Button}

component Thread {
  property messages: List<Message>
  /// Loads older messages.
  event older()
  state position: ScrollPosition = .end

  Box(width: .fill, height: .fill) {
    Scroll(
      position: bind position,
      stick_to_end: true,
      height: .fill,
      animate: motion.settle,
      on change(p) => if p.offset.y < 400px { older() },
    ) {
      Column(lazy: true, role: .list) {
        for message in messages key message.id {
          MessageRow(message: message, on quote(id) => position = .item(id, align: .center))
        }
      }
    }
    if !position.at_end {
      Button(icon: .arrow_down, align_self: .bottom_end, on click => position = .end) { "Newest" }
    }
  }
}
```

**What is built.** `position`, `change` in place of `scroll`, the wishes `.start`, `.end`, `.at` and `.item`, reports, and waiting, for the scene, for C and for the web. The work was large on paper because of four things that `position` doesn't need: holding on (rule 8), `names` and `past`, items by their `key`, and motion. They are still missing, and each can come by itself. What is built differs from the text below in this:

- `ScrollPosition` is an ordinary struct of the library, not an intrinsic one. Besides `offset`, `viewport` and `content` it has `goal`, `name` and `align`, and what makes wishes are two constants and two functions. So comparing, storing and `with` need nothing of their own, and a wish differs from a report by its `goal`, which is `.nowhere` for a report.
- There is no new `ValueKind`. The checker takes a position apart into five properties, `scroll_goal`, `scroll_x`, `scroll_y`, `scroll_name` and `scroll_align`, as it does with `border`. Targets that carry numbers, texts and cases to the scene carry it already.
- `position` isn't optional. Whoever leaves it out leaves the place to others; its default is only what a new `Scroll` without `stick_to_end` does.
- `align` is a `ScrollAlign` with the cases `.nearest`, `.start`, `.center` and `.end`, and so the message `scroll.align` isn't needed.
- `.item` finds the `id` of a view, not a `key`, and nothing that a lazy column hasn't made: the scene doesn't know the keys, and a `Host` that is asked for them needs a part in the list code of C. Until then `.item` waits for such an item, and `.at` leads there if all rows have the same height.
- A report that is given back leads to its `offset`. Without `names`, a text whose lines break elsewhere is a little off.
- `.at` with a `name` is the distance until there is a view with this `id`. The [scroll of the page](websites.md#the-places-of-the-page) uses it for a new page whose address names a part.
- A wish has come true when the scroll is there and nothing changes in this frame anymore, not when its item was seen. So a lazy column that learns how high its items are doesn't lose it.
- `position.progress` is still that from the top to the bottom, also with `axis: .horizontal`.

Missing as well: `by_person`, `axis`, `Found.in_sight`, the messages `scroll.unbound`, `scroll.no_item` and `scroll.compare`, and what is under *In the library* for `Combobox`, `CommandPalette` and `Tabs`.

**Written.** `Scroll` gets `property position: ScrollPosition? = none`. Its event is `event change?(position: ScrollPosition)` in place of `scroll`, so `bind` works by the rule that exists. `ScrollPosition` is an intrinsic struct:

| Made by a program: a *wish* | Told by a `Scroll`: a *report* |
| --- | --- |
| `.start`, `.end` | `offset` (from the start side and the top, never negative), `viewport`, `content`, `axis` |
| `.at(x: 0px, y: 400px)`, both with the default 0px | `names`: the keys and `id`s around the first view in sight and its own, the outermost first; `past: Point`: how far the last of them is scrolled out |
| `.item(name, align: none)`, a `key` or an `id` | `by_person: bool`: a person caused the last movement, not the program |

Both have `at_start`, `at_end` (within 1px, or on the way there), `progress` along the main axis, and `is_at(name)`. It is `Equatable`, and a wish is never equal to a report. It is `Codable`: a report keeps `names`, `past`, `offset`, `at_start` and `at_end`, a wish itself. So a reader opens where one stopped:

```mosaic
state place: ScrollPosition = storage.load("place") ?? .start
watch place.names { await clock.sleep(1s); storage.save("place", place) }
```

**Rules.** The main axis of a `.both` scroll is the vertical one.

1. *Only new values do something.* A value is new if it differs from the one that `position` had last and from the one that the `Scroll` told last. A program that updates for another reason never pulls anybody back.
2. *Without `position`* a new `Scroll` is at its home: the start, or with `stick_to_end` the end. The first value of `position` counts as new, except when the page was made from HTML and somebody has scrolled it before the script ran. Then the place where it is counts as told.
3. *Where a wish leads*, limited to what can be scrolled. `.start` and `.end` concern the main axis. `.item(name)` moves as little as needed to show all of the item, or its start if it is too large. With `align: .start`, `.center` or `.end` the item is there in the visible part. What sticky views cover isn't part of the visible part.
4. *Which item.* The first in the order of the tree whose `id` is the name, or whose `key` is it, written as `"${key}"`. An `id` counts if a component outside of the `Scroll` wrote it. What is in a layer, or in another `Scroll` with the same axis, isn't looked at. An item of a lazy column is found whether it is made or not, but nothing inside of it is.
5. *When.* After layout and before painting, in the first frame too: nobody sees the start first. In a frame: layout, wishes, holding on (rule 8), items of lazy columns, again until nothing changes; then `change`, at most once for each `Scroll`, in the order of the tree.
6. *What isn't there yet* is waited for. `.item` stays where it is, `.at` and `.end` go as far as they can, and each layout tries again, until it is there, a person scrolls, the focus moves the `Scroll`, or a new value comes. So it doesn't matter whether a program loads or wishes first.
7. *Reports that are given back* are followed at once, without motion and without `change`. Each axis by itself, and only those that both scroll: at the start or end there means the same here; else the last of `names` that exists here, scrolled out by `past`; else `offset`, and it waits for the name. So two scrolls can share one state: a head that goes sideways with its table, two texts side by side.
8. *Holding on.* When something changes its size, a `Scroll` at its start stays there, and one with `stick_to_end` at its end. Elsewhere the *held view* stays where it is on the screen, upright only:
   - Go from the content inward, each time to the first child that ends more than 1px after the start of the visible part, and stop at a view that begins after that start, has no children, or is a `Text`. Views with `sticky` and layers are left out.
   - If it is removed, the next view beside it takes its place, or else the view around it. If two items that a `for` had before have changed their order, no item of this `for` is held, but what is around it. So sorting carries nobody away.
   - This is so for every `Scroll`, with or without `position`. The scene does it by itself (`hold.rs`). A page leaves it to the browser, so it has no code of it.
9. *A person and the program.* A new value counts at once, also while a finger is down; the finger goes on from there. When a person scrolls, a motion toward a wish ends, and so does waiting. Fingers, wheel, bar, keys, assistive technology and the search of a browser are a person.
10. *Motion.* `animate` of the `Scroll` holds for wishes, not for the first one, reports and rule 8. From more than two visible parts away it begins two of them before the goal. With reduced motion it jumps.
11. `position` moves this `Scroll` only, and not the focus. `focus.to` moves all of them.

**Targets.** ABI: `PropId::Position` with the new `ValueKind::Position`. The checker turns `on change` of a `Scroll` into `EventId::Scroll`, which stays: for the prover, `Change` is something that a person can always do, and a scroll must not be a way out of a state. `EventData::Scroll` gets the new fields. `Host` gets two functions that are only called when needed: `item(scroll, name)`, which gives a node or the number of a lazy item, and is asked again only when items were added; and `names(node)`.
Scene: `scroll.rs` has offsets, gliding and an anchor for lazy columns. The wish, holding on in all scrolls, and names are new. It must send `offset.x` from 0 up from right to left, and send the first frame as the web does.
DOM: `scrollTop` and `scrollLeft` in the phase after layout. Rule 8 is what browsers do by themselves with `overflow-anchor: auto`, in Safari from version 27 on. A function of our own would be in every page with a `Scroll`, and gives little: a browser doesn't hold on in the turn in which padding, a margin, a height or a `translate` of something around the held view changes too (tried: it jumps by 136px), and it may follow an item that is sorted. Only a `Scroll` with a lazy column has `overflow-anchor: none`, because that corrects itself. It doesn't notice when something above the list grows. The runtime tells `change` in the frame in which it moved something, and ignores the browser's `scroll` event that follows with the same offset. A program without `position` and `change` contains nothing of this.

**In the library.** `Combobox`, `CommandPalette`: `position: .item("$at")` and `key i`, because Down moves the mark out of sight today; and `on pointer_move` in place of `on hover`, so that a list that scrolls under a still mouse doesn't move the mark. `Tabs`: the chosen tab. `SidebarLayout`: shows `children` in one place only, so that a page keeps its state when the window passes 800px, and keeps a position for each entry of `router.history`. A new page opens at the start, and going back leads to the old place, also when its content is loaded again.

**Messages.**

- `scroll.unbound` (warning): a state of this type without `bind` and without `on change`, or the constant `.start`. "This happens once. To go there again, keep the position in a state and write `position: bind position`." Other constants are fine: `position: .at(y: hour * 8)` opens a calendar at eight.
- `scroll.no_item` (warning): a constant name that nothing in the `Scroll` can have, with the closest one. While a program runs in development, and at the end of a test: it still waits after 2 s.
- `scroll.align` (error): `align` is another value than these three. `scroll.compare` (warning): `position == .start`. "Ask `position.at_start`."
- `on scroll`, `scroll_to`, `initial_offset`, `ScrollViewReader`, `contentOffset` lead to `position`.

**Tests.** `Found.in_sight`: all of it, or its start if it is too large, can be seen without scrolling. `expect view.by_id("8:00").in_sight`. `Found.scroll(by)` is a person.

**Rejected.** A service `scroll.to("id")`: a `Scroll` would need a name, a first place a `mount`, and coming back a second function. A property `reveal` on the item: an item that isn't made can't say it. Only a distance in `px`: in a lazy list the heights are guesses.

## 10 Storage keeps values

Built in the library, as `load` and `save`, so that nothing is renamed: `get` and `set` stay for texts. They are functions beside the service, as `cli.parse` is one, because a call of a service has no place for types in the IR. They use the `get` and `set` that are provided. So a replacement in a test has only those, `storage.load` can't be asked of a `TestStorage` itself, and no code of errors is needed.

**What for.** All eight programs that keep something (six of the new ones and two examples) turn it into text by hand, in five different ways.

```mosaic
service todos {
  consume storage
  state items: List<Todo> = storage.load("todos") ?? []
  watch items { storage.save("todos", items) }
}
```

- `load<T: Codable>(key: string) -> T?` and `save<T: Codable>(key: string, value: T)` keep the value as JSON. `get(key) -> string?` and `set(key, text)` are for a text as it is. `remove(key)` stays.
- `T` comes from the type that is expected. Without one it is `type.unknown`, with a declared type as the help.
- A field with a default may be missing in the text, and fields that the struct doesn't have are ignored, as in `json`. So a new field in something that is kept needs a default.
- *If the text doesn't fit*, `load` gives `none` and prints a line that begins with `error: `, with the key and the place in the text, in release builds too. The next `save` puts the old text under `"$key.old"` first, or it would write an empty list over what somebody has made. `load` can't do that itself, because the first value of a state must not change a state, and a `storage` of a test has its texts in one.
- **Targets.** Nothing changes for them.
- **Tests.** Each `render` begins with an empty storage. `with { storage: … }` gives another.

**Rejected.** `saved state x = …`: it would read and write something outside without a word in `consume`. Failing with a `Result`: there is nothing a program could do except what `load` does.

## 11 Contexts without a default

`mosaic docs` says what a component needs. Where one is shown by itself, as by `mosaic render` and in previews, such a context gets a sample value like a property, and the answer names it under "made up". For a function there is no sample, and the program stops when something reads it.

*Built in another way:* `context.missing` stands where `service.missing` does, at the `app` or at the `render`, with the place of `consume` next to it, and not at the last call on the way. Functions that return `View` need no rule of their own: the search follows what is in states and lists to where it is shown. A package without an `app` gets no error, without an exception. The `app` can't provide the `locale`, because the fonts and the direction of the window follow it. In tests its values don't count.

**What for.** `context today: Date = Date(1970, 1, 1)` shows a wrong date where nobody provides one. For services there is `service.missing` in the specification, which isn't built.

```mosaic
context chosen: string
context choose: (string) -> void

export component OptionGroup {
  property label: string
  property value: string
  property children: View
  event change(value: string)
  provide chosen = value {
    provide choose = v => change(v) {
      Column(role: .radio_group, label: label, focus_group: .vertical) { children }
    }
  }
}

export component Option {
  property value: string
  property children: View
  consume chosen, choose
  Row(role: .radio, checked: chosen == value, on click => choose(value)) { children }
}
```

- `context name: T [= e]`. The type is always written. Without `= e` it is *required*, also for `T?`.
- `app` can provide contexts too: `provide currency = .euro`, evaluated once when the program starts. A default implementation of a service sees them.
- **What is needed** is found in the text, through all branches, for contexts and services in one analysis. `needs(C)` is what the code of `C` names, and what its views need. For `D(…)`: `needs(D)`, and for each slot what is given to it less what `D` provides around *every* place where it shows the slot. `provide x = e { … }`: what is inside, without `x`, and what `e` needs. `Router()`: all routes. Take the smallest solution; both are sets of names, so it ends.
- **Functions that return `View` can escape.** Such a function *escapes* if it is put into a state, an event, or a call of a service, directly or in another value. It can then be shown outside of the `provide` where it was written. What it needs must be provided by `app` as well. For a property it is part of the interface of the component.
- Whoever is the root must provide it: `app`, or in a test `with { today: … }`. A package without an `app` gets no error: `mosaic docs` shows `needs today`, and the program that uses it gets the error. One exception: an exported component needs something that isn't exported and that no exported component provides. `mosaic render`, `explore` and previews take a sample value, and say so in one line.
- **`context.missing`** (error), at the last call in the user's own package on the shortest way, with that way: "`TaskCard` needs `today`, and nothing around it provides it." If a component provides it for its slot, the help is only: "`OptionGroup` provides it for what is inside of it. Put `Option` into one." `service.missing` gets the same texts. As a net below both, a use that finds nothing stops the program with a place in the source.
- **`provide.outer`** (warning): inside of the block of `provide x = …`, the component that writes it uses `x`. A component doesn't see what it provides itself, so this is the one outside. "`player` here isn't the one that this block provides. Put what is inside into a component of its own." If the outer one is meant: `let outer = level` before the block.
- **Targets, tests.** `Context.default` in the IR becomes an option, and `App` gets a list of contexts. Nothing in the ABI. `render Option("s") { "Small" } with { chosen: "m", choose: v => {} }` gives them in a test.

**Rejected.** `none` or a stop where it is missing, as everywhere else: SwiftUI, Compose and Flutter find it only when the view runs. Contexts found by type: two dates can't be told apart.

## 12 Carrying views

**What for.** Cards to another column, songs into a queue, rows in order, files into a folder. The board of the newcomer measures every card for it, has 130 lines more than it needs, and still loses the focus, lands one place too low, and can't scroll.

A view says what it carries, another says what it takes, and the runtime does everything between. **Drag** stays a press that moves (`on drag`). **Carry** is new: a view brings a value to a place, by mouse, finger, pen, keys or a click.

```mosaic
import std.ui.{Grip, Heading}

service board {
  state tasks: List<Task> = []
  func place(task: Task, stage: Stage, before: Task?) {
    tasks.place(task.with(stage: stage), before: before, by: t => t.id)
  }
}

component StageColumn {
  property stage: Stage
  consume board
  Column(
    height: .fill,
    gap: space.sm,
    role: .group,
    label: stage.title,
    when targeted { set background = color.accent_soft },
    on drop(task: Task, before: Task?) => board.place(task, stage, before),
  ) {
    Heading(stage.title, level: 2)
    for task in board.tasks.filter(t => t.stage == stage) key task.id {
      Row(carry: task, gap: space.sm, when carried { set rotate = 2deg; set shadow = shadow.lg }) {
        Grip(label: "Move ${task.title}")
        Text(task.title, fill: true, overflow: .ellipsis)
      }
    }
  }
}
```

**Words.**

| Written | Means |
| --- | --- |
| `carry: value` | Universal argument. This view can be carried and brings `value`, of a type that is `Equatable`. `none`: not now |
| `on drop(task: Task) => …` | Takes a `Task` onto the view as a whole |
| `on drop(task: Task, before: Task?) => …` | Takes it at a place between its items. `before` is the item after the place, `none` is the end. The two may have different types |
| `on drop(task: Task) if !full => …` | Takes it only while the condition holds: pure, `bool` or `let p = e`, may read the parameters |
| `on drop(items: List<DropItem>) => …` | Files and text from other programs. The type is written now |
| `when carried`, `when targeted` | It is on its way. What is on its way would go here if it were let go now, also from outside |
| `grip: true` | Universal argument. A press on it picks up the innermost view around it with `carry`, also out of a layer: `MenuItem("Move…", grip: true)` |
| `Grip(label: "Move")` | An icon with `grip: true` in std/ui |
| `list.place(item, before: before, by: t => t.id)` | `mutating func place<K: Equatable>(item: T, before: T?, by: (T) -> K)`. Takes out every item with the same `by`, and puts `item` before the one with that of `before`, or at the end if there is none. If `before` is the item itself, it stays in its place |

`by` is always written: without it, a card that has changed isn't equal to the old one, and would be there twice. `List.move(from:, to:)` goes away: only two tests use it, `mosaic_c/tests/of_std.mos` and `mosaic_js/tests/programs/library.mos`.

**Picking up.**

1. A press on a view with `carry` picks it up after 3px with a mouse and 10px with a pen. The innermost of `drag`, `carry`, selectable text and `Scroll` wins, as today. This claims the press, so no `click` follows. If nothing moves, it is a click as before.
2. A finger picks up after resting for 500ms, or on a grip after 10px. This claims the press: nothing scrolls and no `click` follows. If it is let go within 10px of where it began, the view goes back, and `long_press` runs, or else `context_menu`, or else nothing. On a view with `carry` these two always run when the finger is let go.
3. A click on a grip, Enter or Space on it, Alt with Up or Down on a view with the focus in or on a view with `carry`, and the action "Move" of assistive technology pick up as well. The view is then *kept*: no button is held, until the next press or key. Alt with an arrow is a new line in the table of chapter 13, so handlers come first. What a grip picks up is decided when it is pressed, and it is picked up at the end of the turn, after layers have closed and the focus has gone back.
4. In a window at most one view is carried. `disabled` views are neither picked up nor targets. A view with `carry` can have the focus; if it has a grip outside of layers and is no control, the grip has it instead.
5. If the view stands in an item of a list that belongs to a target for its type (rule 8), the whole item is lifted, with a line above it for example.

**On the way.**

6. The view itself moves, not a picture of it: in front of everything, cut by nothing, not hit by the pointer. It keeps its state, its focus, and the size, scale and rotation that it had on the screen. If no target that it stands in takes its type, a still picture stays in its old place: a song in the library.
7. *The target* is the innermost view under the pointer with a `drop` for exactly this type and a condition that holds. It isn't inside of the carried view, and not behind a modal layer. If a view doesn't take it, the next one outward is asked. If one view has several, the root view's own come first, and the first that fits takes it.
8. *The items* of a target with places are those of the one `for` in it whose items carry the type of `before`, at any depth, but not inside of another target for the same types. Its block makes one view for each item. The view that has them as children is the *list*: a `Column`, `Row`, `Flow` or `Grid`. There the places are. The target stays the view with `drop`, so a heading and the empty part below count too.
9. *Resting layout.* Targets are found in the layout in which the carried view is still in its old place, nothing makes room, nobody is `targeted`, and nothing moves. It is computed when the view is picked up, and again when the tree, a size or a scroll offset changes. What is shown while carrying never decides anything, so nothing can flicker. (Looking into what is shown gave a target that came and went with each pixel. Tried.)
10. *The place.* Take the list without the carried item. The corner of a place is the start corner of the item after it, and for the end the one where the next item would begin. The corner of the carried item's old place is its own old corner. The place whose corner is nearest to the start corner of the carried view counts, the first if two are. An empty list has one place. In words: it goes where it has the shortest way to. The same rule holds for all four containers and both writing directions.
11. *Room.* The list is laid out with an empty box at the place, as large as the carried view, and stretched if the list stretches. The others move there with their `animate`, or with `motion.settle` if they have none.
12. Within 48px of an edge of the innermost `Scroll` under the pointer that can go on, it scrolls by `1.2 * (48 - distance) / 48` px per millisecond. If a fifth of the visible part is less than 48px, that counts. At its end, the next one outward does.
13. Carrying calls no handler. Its room and its scrolling are layout and scrolling like any other, with `resize`, `change` and `mount`. The facts of a view in specs are those without the room.

**Letting go.**

14. Target, condition and place are found once more. Then one turn runs one `drop`, with the value that the view carries now. At its old place or without a target nothing runs, and it goes back.
15. After the turn the view moves to its box. If it was made anew, the item of the target with the same `key` takes over, with the focus. If there is none, it fades out, and the focus goes by the usual rule for removed views.
16. Escape cancels. So does it when the view is removed, its `carry` becomes `none`, the window loses the pointer, closes or isn't shown any more, a modal layer opens that doesn't hold it, or code moves the focus. Then no `drop` runs.

**Kept by keys.** Until it ends, all keys go to the window's carrying, before every handler. The arrows, with Alt or without: Up and Down go to the nearest place in the next line, Left and Right to the place before or after on the screen; at the edge of the target, to the nearest place of the nearest target in that direction. Tab and Shift Tab: next and previous target. Home, End: first and last place. Enter, Space: put down. Escape: cancel. All others do nothing. Each step scrolls the place into sight, and is announced: "Offline maps, In progress, 3/5".
The pointer moves the view too, and a press puts it down, or cancels where no target is. A finger that moves scrolls, and a tap puts down.

**From outside.** Rules 7, 12 and 13 hold for files and text too. The view is `targeted` and not `hovered`: this changes chapter 13, `onDrop` in `event.js` and `DropZone`, which lights up for an empty mouse today. A condition can't read the items, because systems don't give them before they are let go.

**Targets.** Values never cross the ABI. The compiler gives each type in a `drop` a number. `PropId::Carry` is that number, 0 for `none`; `PropId::Grip`; `Interaction::Carried` and `Targeted`; for each node with `drop` a list of `{ type, type of before, has a condition }` in the order of rule 7, given to the scene beside `listen(node, Drop)`; its place in the list is the `handler`, and files from outside are an entry with a number of their own. `Host::may_drop(target, handler, from) -> bool` asks a condition. `EventId::Drop` has the new data `Carried { from, before, handler }`, and the generated code reads the values from these nodes. `AssistAction::Move`.
Scene: a new file beside `input/press.rs`. The carried node belongs to the window while it is carried, like a layer. Its container gets `room: { before, size }`, which `mosaic_layout` adds as it does the pads of lazy columns. In a lazy column the item is `away`: it exists, is in no range, and has no height.
DOM (tried): the element goes to the top layer with `popover="manual"` and `position: fixed`, and keeps pointer, focus and state. Boxes are read at the moments of rule 9, not with each move. `dragstart` is prevented on everything with `carry` or `on drag`, or the browser takes links and pictures away. "Move" is a hidden button beside the view, never inside of a control, whose name it would change; for options, tabs and tree items only `aria-keyshortcuts`. All behind a flag, so a page without `carry` pays nothing.
Terminal: 3px are one cell, 48px three rows. Where the terminal keeps Alt with arrows for itself, a `Grip` with Enter does the same.

**In the library.** `Table` gets `event move?(row: T, before: T?)` and `Tree` `event move?(id: string, into: string?, before: string?)`. With a handler, their rows carry themselves. `RowList` needs nothing: `on drop` at its call, `carry` in the row.

**Messages.**

| Code | When, and what it says |
| --- | --- |
| `drop.type` | `on drop(items)`: "`drop` takes what the type says", with `: List<DropItem>` as the fix. Also `List<Task>`, until several can be carried |
| `drop.place` | The second parameter isn't optional: "After the last item there is no item." |
| `drop.items` | No `for` in the target can be its list, there are two, the block makes several views for an item, or it is in a `Box` or `Scroll` directly. An error where the text shows it, otherwise while running in development |
| `event.duplicate` | Two `drop`s of a call take the same type, and the first has no condition |
| `carry.type`, `carry.drag` | The value has functions or a `View` in it. `carry` and `on drag` stand on one view: "Both want the same movement." |
| `grip.alone` | Nothing around it carries something, and it isn't exported. A layer that isn't inside of a view with `carry` counts |
| `carry.nowhere`, `drop.nothing` (warnings) | Nothing in the program takes a `Task`, or carries one. Names what is close, such as `Task.Id` |
| `carry.plain` (warning) | Two places of the program carry the same plain type: "All `string`s go to the same places. Carry the thing itself." |
| `drop.copies` (warning) | A `drop` with `before` and no condition changes only a `state` of its own component, whose items carry the same type: "A `Step` from another `Steps` can be let go here, and stays there too. Write `if steps.contains(step)`, or keep both lists in one place." |

`draggable`, `onDragStart`, `ReorderableListView`, `onMove` lead to `carry` and `on drop(item: T, before: T?)`.

**Tests.** `Found.drag(by: Point = .zero, to: Found? = none)`: with `to`, the mouse goes to the middle of the other view, plus `by`. `Found.drop(items)` comes from outside. `view.press(.up, modifiers: Modifiers(alt: true))` and `view.press(.enter)` move by keys. `view.announced` has what was said. Edges scroll only with `clock.advance`. For the runtime, on random programs: every place can be reached, a view that isn't moved is at its own place, Escape calls no `drop`, and no box jumps after letting go.

**Rejected.** A component `Reorderable`: with `carry`, a list is one line more, and it would have to know rows, grids, sections and trees. A number in place of `before`: wrong by one when moving down (Flutter had to replace its event for this), and wrong with a filter. Events on the way: other libraries flicker because the layout changes the state and the state the layout. An event for the source: two handlers for one change. A color of its own for marks: `color.accent` is right.

## 13 Fields for numbers and times

Built. In a `TimeField` a typed time is told on Enter and when the focus leaves, not while it is typed: "9" is a time already on the way to "9:30". Its button, Down and Up open hours and minutes, not one list with a time for each `step`, and the page keys do nothing there. So it is a `.text_field` and no `.stepper`. The button isn't a stop for Tab.

**What for.** Nobody can type 1250 into `NumberField`. For a time of day, `calendar` has a `Combobox` with 96 entries. `TimeField` is also in the task `first-steps`; this is what it should be.

```mosaic
NumberField(label: "Guests", value: bind guests, low: 1, high: 400)
TimeField(label: "Begins", value: bind start, step: 15min)
```

- `NumberField` keeps its properties and gets `step: int = 1`. The text can be edited. While it is, it stays as typed, and each text that is a whole number from `low` to `high` calls `change`. On Enter and when the focus leaves, a number outside goes to the nearest limit, and something else goes back to the last value. Spaces and marks between thousands are ignored.
- `TimeField` has `value: Time?`, `earliest`, `latest`, `step: Duration = 15min`, `hint`, `error` and `event change(value: Time)`, like `DateField`. "9", "930", "9:30" and "9:30 pm" are understood. Down and Up open the times to choose from; those between the steps can be typed.
- In a `NumberField` Up and Down are one `step`, Page Up and Page Down ten. The wheel does nothing. In fields with one line these keys go outward ([1](#1-keys)), so this is an ordinary handler. The `TextInput` has the role `.stepper` with its values, and the buttons are skipped by Tab.
- **Targets, messages, tests.** Library only. `find(.stepper, "Guests").type("12")`.

**Rejected.** Fractions and 12 hours by language now: they need the comma and the habits of a language, which is the task `languages`. A second component for prices: the same.

## 14 Is anybody looking, and keys that are let go

Built. What was decided on the way is in [the report](../work/local/key-up.md).

**What for.** Marking a message as read when it was seen, pausing a game, hiding a bank balance. A game that moves while a key is held.

```mosaic
component Game {
  state speed = 0.0
  state paused = false
  Column(
    focusable: true,
    autofocus: true,
    label: "Game",
    on key(k) if k.is(.right) => speed = 1.0,
    on key_up(k) => if k.is(.right) { speed = 0.0 },
  ) { Road(speed: if paused { 0.0 } else { speed }) }
  watch window.active { paused = !window.active }
}
```

- `window.visible` and `window.active` are cells beside `window.width`, for `if`, `when`, `watch` and `computed`. *Visible*: not minimized, not in a tab or program in the background. A window behind another one is visible. *Active*: it has the keyboard; this implies visible. In a service they are true if they are for any window.
- On phones `visible` becomes false, and the turn that this causes ends, before the system stops the program. So a `watch` can save with `storage`. In a terminal both are true, unless it reports the focus. In a page made at build time both are true.
- `on key_up(k: Key)`: the view whose `key` handler used the key gets it once, when the key is let go, or before that when the window loses the keyboard, the focus leaves the view, or the view becomes `disabled`. So no key stays held. A removed view gets nothing. It has no answer and no guard.
- Terminals that don't report it send it right after `key`. The documentation of the event says so.
- **Targets.** `EventId::KeyUp` is appended. `mosaic_shell` has all of this already; `front/desktop.rs` and `front/keys.rs` of `mosaic_rt` drop it. Web: `visibilitychange`, `focus`, `blur`, `keyup`.
- **Message.** `key_up.unused` (warning): `on key_up` on a view without `on key`. "Only the view that used the key hears when it is let go."
- **Tests.** `view.hide()`, `view.show()`, `view.hold(.right)`, `view.release(.right)`. `press` does both.

**Rejected.** Events `on suspend` and `on resume`: a cell works with `if` and `watch` as they are. `k.held(.right)` as a question: a view that reads it wouldn't follow.

## 15 Sound

**What for.** `mosaic docs audio` finds nothing, and the newcomer's player only pretends to play. It plays in tests, in the browser, with `mosaic run` and in native programs. Built in `std/core/media.mos`, and the report is [sound](../work/local/sound.md).

**A player is an instance of a service.** So it has state that everybody can follow, functions, and `provide` for one of its own. No new syntax, no kind of view, no object to close.

```mosaic
import std.ui.{IconButton}

component SongRow {
  property song: Song
  property songs: List<Song>
  property at: int
  consume player
  computed current = player.media == song.media
  Row(gap: space.sm, when current { set background = color.accent_soft }) {
    IconButton(
      icon: if current && player.playing { .pause } else { .play },
      label: if current && player.playing { "Pause ${song.title}" } else { "Play ${song.title}" },
      on click => if current { player.toggle() } else { player.play_all(songs.map(s => s.media), from: at) },
    )
    Text(song.title, fill: true, overflow: .ellipsis)
  }
}

app Needle {
  id = "com.example.needle"
  provide player = Player(background: true)
  window Main(title: "Needle") { Main() }
}
```

**`asset(path)`** is a constant for a file of the package. The path is known while the program is built ([websites 3](websites.md#3-contents)), and starts at the folder of `mosaic.toml`. The ending says the type, without regard to capital letters, and one table in one place has them: `png jpg jpeg webp gif svg` give `image`; `mp3 wav flac m4a ogg opus mp4 webm` give `Media`; `vtt` gives `string`; `glb` gives `ModelData` ([things in space](space.md)). For a `Media`, the tool reads `length` and `size` while it builds. `image` and `asset` for pictures come first, as entry 26 needs them.

**`Media`** has `address: string`, `title`, `by`, `album`, `cover: image?`, `length: Duration?`, `size: Size?`, and `Media.url("https://…")`. Two with the same address are the same recording, whatever their titles are.

`sounds` and `player` are their own default implementations, so `consume player` is enough, and `Player()` is only for a program that wants another one. **`sounds`** is for short sounds that may overlap: `sounds.play(asset("coin.wav"), volume: 60%, speed: 1.1, side: -0.5)` and `set_volume`. It gives a `Playing`, and `playing.stop(fade: 20ms)` ends the sound, also before it has begun. With `at:` it begins at that moment, which is when the device gets it; a program with a picture to the beat will be told later how long it takes from there to the ear. One that would begin more than 200ms late is left out, and those that wait don't count among the 32. If the data isn't there within 200ms, the sound is left out, because a late click is worse than none. At most 32 at once; the oldest ends. `side` goes from -1, only the left ear, to 1, only the right one, and makes the other ear softer: at 0.5 the left one has half, and the right one what the sound has. So nothing gets louder, and a sound in the middle is as loud as without `side`. While no window is visible, nothing sounds: on a phone the program doesn't run then, and it should be the same everywhere. For a timer that rings in the pocket there is `notifications.schedule(…, at: when, id: …)`.

**`player`** is `service player`, and `Player` its implementation.

| | |
| --- | --- |
| Properties | `mix: bool = false` (sounds together with others), `background: bool = false` |
| States | `queue: List<Media>`, `at: int`, `playing`, `waiting`, `blocked`, `ended`, `muted: bool`, `problem: PlayError?` (`.offline .not_found .unsupported .failed(string)`, with a `message`), `position: Duration`, `length: Duration?`, `size: Size?`, `volume: Ratio`, `speed: float`, `repeat: Replay` (`.off .all .one`; motions have a `Repeat` already), and `has_volume: bool`, which is `false` in browsers on iPhone and iPad |
| Computed | `media: Media?`, `progress: Ratio` (0% without a length), `has_next: bool` |
| Functions | `play(media)`, `play_all(queue, from: int = 0)`, `set_queue(queue)`, `toggle()`, `pause()`, `resume()`, `seek(to)`, `next()`, `previous()`, `stop()` (pauses and empties the queue), `set_volume(to)`, `set_muted(to)`, `set_speed(to)`, `set_repeat(to)`, `async finished()` |

1. `playing` says what the person wants; the icon of a button follows it. `waiting`: it should play, but there is no data yet. `problem`: why it doesn't. `ended`: the last item is over. Three facts and not one enum, because "paused and still loading" exists.
2. `play_all(q, from: i)` begins the item `i`, limited to the list, at 0s, also if it is what plays now. `play(m)` is `play_all([m])`.
3. `set_queue(q)`: if `q` has an item with the address of the one at `at`, the nearest one becomes `at`, takes the new title and cover, and plays on without a break. Otherwise the item with the old number, or the last one, is there from 0s. `playing` stays, or is `false` with an empty queue.
4. `next()` begins the next item, the first after the last with `repeat == .all`, or does nothing. A `problem` makes `playing` `false`, as `blocked` does, so that the button tries again. `previous()` begins the one before if `position` is under 3s and there is one, else it goes to 0s. At the end of an item, `.one` begins it again; otherwise the next one begins; otherwise `playing` is `false`, `ended` is `true` and `position` is the length.
5. `resume()` also tries again after a `problem`, and begins again after the end. With an empty queue it does nothing. `seek(t)` is limited, and `position` is `t` at once.
6. `position` is brought up to date every 100ms while a window is visible, else every second. For a smooth bar: `animate: linear(100ms)`.
7. Of all players without `mix` that aren't muted, one sounds: the last that was asked. The others get `playing == false`. The library keeps this in one internal state, so the last call in a turn wins. A phone call or another program does the same.
8. Without `background`, a player pauses while no window is visible, and goes on afterwards. `playing` doesn't change.
9. If the browser refuses to begin because nobody has pressed anything yet, `playing` becomes `false` and `blocked` `true`, muted or not (Safari refuses silent video too in Low Power Mode). It doesn't begin by itself later: a play button does it.
10. `await player.finished()` goes on when what plays now is over: at the end of the queue, after `stop()`, on a `problem`, or when something else is begun. With nothing playing, at once. Cancelling it doesn't stop the sound.
11. An instance ends its sound when it is removed. Nothing is loaded before `play` or `resume`, so a `length` that isn't known stays `none` until then.

**`PlayerBar { … }`** has the controls of the nearest `player`, as far as there is room; what is written inside comes at the end. The bar is a `Slider` whose words are "1:05 of 3:20". While it has the focus, its words change only after a key or a drag, or a screen reader would talk over the music.

**Lock screens, the keys for media and headphones** belong to the player that is heard, if it doesn't have `mix`. They show `title`, `by`, `album` and `cover` of its `media`, and what they are pressed for goes through the functions above. A program does nothing for it. While somebody records they are empty. A native program shows a cover that is one of its files or data in memory, and none from the web. With `background`, a bundle for iOS gets the mode `audio`, and one for Android the service that keeps it alive.

**Targets.** `mosaic_abi`: nothing. The rules above are Mosaic code in `std/core/media.mos`, the same everywhere. Below it is an internal service that plays one thing: load, run, move, set, and "the next news", which tests replace by one that goes by the clock. Web: a `<video>` element for each player, Web Audio for `sounds`, with a `GainNode` for each ear between a splitter and a merger, because a `StereoPannerNode` is 3 dB softer in the middle and adds one ear to the other; 1,020 and 410 bytes with brotli in a draft. Everywhere else [`mosaic_media`](../../crates/mosaic_media/README.md). A native program has it only if it plays something, and only the decoders for the endings of its files. If it plays an address that isn't a file of its own, it has all of them. A program that is painted into a canvas with WebAssembly has no sound: `player.problem` is `.unsupported`, with one line in the log.

**Messages.** Errors: `asset.missing`, with files of similar names; `asset.kind`, for an ending that isn't in the table; `asset.constant`. Warnings: `media.long`, a sound of over 30 s in `sounds.play`: "This is 3:12 long. `player` plays long things." `media.format`, for a target that can't play the file. `access.unasked_sound`: `play`, `play_all` or `resume` without `set_muted(true)` in a `mount` that runs at the start of the program. `provide.outer` ([11](#11-contexts-without-a-default)) finds the usual mistake with a player of one's own.

**Tests.** Nothing is heard, and time is that of the `clock`: an item lasts as long as its `length`, or 1min. For a test that moves the time, `with { clock }` is enough. A `TestPlayer` in the same `with` goes by that clock too, but one in a variable goes by the clock of the test. `TestSounds()` has `played`, a list of `Media`. `TestPlayer(fails: .offline, waits: 3s)` answers every item with that.

**Rejected.** An object with `play()` and `close()`: a view can't follow it, and it gets lost. A view `Audio(src)` that sounds while it is shown: music outlives its screen. One service for both: every system has two, because a click must start in milliseconds and overlap, and a song is loaded bit by bit. `sounds.play` that can be awaited: it would belong to the button and be cut when a dialog closes.

## 16 Later steps

In this order, each after two real programs have used what comes before it.

1. **Carrying, second half.** Lines in place of room where items take the type too, such as folders: the first and last quarter mean before and after, the middle the item itself. Several at once: `carry: Carry(entry, chosen: …)` and `on drop(entries: List<Entry>, before: Entry?)`, always one call; if several are carried, only a `drop` for a list is a target. It is designed together with `Chosen<K>` below. Files that go out to other programs (`out`) come last, system by system; until then, `files.save_as` and `share`.
2. **Sound on native systems.** A new crate `mosaic_media`: a mixer and small decoders for WAV, MP3 and FLAC, and for the rest what the system has: AVFoundation, Media Foundation, `MediaPlayer`, on Linux GStreamer if it is there. Then the lock screen and media keys, which need no line in a program: they show `title`, `by`, `album` and `cover`, and call `toggle`, `next`, `previous` and `seek`. `background` of a reachable `Player` tells the bundler what to declare.
3. **Video.** Built as [video](video.md) says. The first idea was: `player.picture` is an `image`, so `Image(player.picture, label: …)` shows a video with corners, motion and shaders. In the first version only `Image` moves; elsewhere it is the cover, with the warning `media.picture`. `Video(source, label:, muted: false, repeat: false)` and `Captions` with a warning for a video without them. There is no `Clip`: a silent `Video` that repeats is one. Needs `window.set_full_screen`.
4. **Microphone.** Designed in [24](#24-the-microphone).
5. **The camera** is part of [video](video.md). Calls are packages, over an image that others paint.

## 17 What five translated programs asked for

Of the small additions, all are built. `rounded(to:)` of a `float` counts decimals (44). Of the designs: 1 to 3. Lambdas that take a tuple apart (32), `{ … }` for any `View` (68), tokens of libraries (27), the two corners of `Anchor` (50), `focus.back()` (43), `click(at:)`, `context_menu(at:)` and `press_text` in tests (40), `Motions` (28) and `watch` of a part of a struct (60) are built.

Five programs from Slint, SwiftUI, C, React and JavaScript were translated ([`local/ports.md`](../work/local/ports.md), entries 1 to 71 with the smallest example of each). What is a plain mistake is on the board. These are the decisions about the language. A number in brackets is the entry there.

**Rules that change.** They are built together with the other rules that all runtimes share, before anything else here.

| | Rule | Why |
| --- | --- | --- |
| Work of a service (19) | A task belongs to the instance whose function it runs. So a call of an `async` function of a service that nobody awaits belongs to the service, and goes on when the screen that called it is gone. An awaited call is part of the task that awaits it, as before, and ends with it. A function outside of any instance runs for its caller | "Save, then close" is the most common order there is, and today it cancels the saving. Whoever does the work owns it: that is one rule for components and services, and no new word |
| Functions of a service (20) | One that gives no value has effects, whatever its default does. One that gives a value is pure if its default is, unless it says `needs { … }`: then it has effects, also with `needs {}` | A default that does nothing is what everybody writes first for sounds and notifications. No view calls a function without a value, so nothing is lost |
| Views that are cut (58) | A view with `clip: true` can be cut short, like a `Scroll`: beside others, it gets smaller than what is in it, in both directions | It is what `clip` says, and what CSS does. A status line must not leave the window because a list above it grew |
| Order of layers (22) | `z` of a `Layer` compares it with all layers of the window. Without one it is 0, and equal ones lie in the order in which they were made. What lies in front of a modal layer can be used, and a press on it is no press outside. `Toasts` has 1 | "Deleting failed" must be readable when a dialog is open. In browsers, a modal layer is not a `<dialog>` with `showModal`, because that shuts out everything else |
| Width of layers (65) | A layer that belongs to a view never fills the window because something in it fills. It is as wide as its content asks, at most the window, unless it has a `width` | Everybody who writes a small layer with a `Spacer` in it would get one as wide as the window |
| Shortcuts (25) | `Key.text` is what the key types with the Shift and Alt that are held. `Key.base` is what it types without any, always in Latin letters if the keyboard has none there. `k.shortcut(">")` is true if one of the two is `>` | Each of the ports asked for keys that only its author's keyboard has |
| Tokens of libraries (27) | A theme that adds a token gives its value for every theme that doesn't extend it. So two libraries with tokens fit into one program, and `theme.missing_token` is left for a token without any value | The engine does it already, and nothing else would let libraries have tokens |
| Conditions with the name of a state (2) | `when selected` means the component's own `selected` if it has one, as today. For `hovered`, `pressed` and `focused` this is a warning. If it isn't a `bool`, the message says that it is the state and not whether this view is selected | `property selected: bool` and `when selected` mean the same nearly always |

**Small additions**, which the checker, the library or one runtime can do:

- A lambda with as many parameters as the tuple that it gets has parts takes it apart: `.filter((i, name) => …)` (32).
- Where a `View` is expected, `{ … }` is a view, for every argument and not only for `children`: `actions: { Button(…) … }` (68).
- `direction` can be read everywhere, like `dark` (36). As an argument, `direction: .right_to_left` turns a view with all that is in it, and what is inside reads that one. `clock.utc_offset(at:)` can too, and views follow it when the person travels (31).
- `inert: true` takes a view and all in it out of everything but the layout and the picture: no presses, no focus, not in the tree for screen readers. Like `inert` in HTML (24).
- `Drag.claimed`: the drag has taken the press, so no click will follow (34).
- `focus.back()`: to where the focus was before this component took it (43).
- `clock.until(moment)`, for a beat that doesn't come later each time (42).
- `x.rounded(to: 5)`, and a `float32` prints its own shortest text (44). `int.parse(text, base: 16)` and `n.text(base: 16)` (54). `float.parse` reads `5.` and `.5`, because people type them (53). `text.has("//", at: i)` (46). `list.insert_all(items, at:)` and `list.remove(from:, to:)` (55). `FileError.message` (47). `ease(…)` and `curve(…)` with a `delay` that can be left out (51). The two missing corners of `Anchor` (50).
- Tests: `click(at:)`, `context_menu(at:)` and `press_text("t", Modifiers(alt: true))` (40).

**To be designed**, in this order:

1. **Text for views of one's own** (38): `on text(more)` for what is typed, pasted or finished by an input method, and a property that says where the caret is. Editors, terminals and tables need it, and today a hidden field has to do it.
2. **A token for a part of the window** (26): `provide color.accent = project.color { … }`. All tokens that are computed from it follow. Colors that people choose are in half of all programs.
3. **Shortcuts of the whole window** (21): heard after everything else, wherever the focus is, but not behind a modal layer. With [1](#1-keys).
4. **A motion for each part of a view** (28), and one that goes back and forth with a beginning and an end (30).
5. **States that are structs** (60): what reads `both.grid` follows only `both.grid`. The compiler can do it without a change of the language. Until then the skill says it.

**Not added.** A type for functions that change their argument (29): `(Grid) -> Grid` does it, and the compiler moves the value in and out. A `computed` with a parameter (33): when should it forget? The guide shows a map that a `computed` fills. `in` for a letter in a text (10): there is `contains`, and the message will propose what works. Arguments without a name after one with a name (9): one message with all names is enough.

## 18 What eight more programs asked for

*Missing:* of the designs, 8 to 10. In the background (6) and C (7) are built. What hasn't been shown by a program: 35, 59, 72, 79, 133 and 136.

`conduit`, `jless`, `puzzles`, `jetsnack`, `ray_weekend`, `sqlime`, `glow` and `compass`: entries [72 to 106](../work/local/ports-2.md) and [107 to 145](../work/local/ports-3.md). What is a plain mistake is on the board. A number in brackets is the entry there.

**One rule for all targets, before anything else (102).** A link leads to a place in the program, which begins with one `/`, or out of it, with `http:`, `https:`, `mailto:`, `tel:` or `sms:`. Nothing else is ever opened, on no target, and nothing with a control character in it, so that `java\tscript:` is no way around the rule. Spaces around an address don't count. `//a.b` and `/\a.b` are other sites to a browser, so they lead nowhere either. A finished program does nothing with such a link, and `mosaic tree` names it as a problem. The rule is `Address` in `mosaic_abi`, and [`addresses.txt`](../../crates/mosaic_abi/addresses.txt) is the test for all targets. What is left: the checker says it at once for an address that is written out, `"#"` above all, and proposes `"/about"` for `"about"` and `"https://example.org"` for `"example.org"`.

**Certain fixes that do harm (76, 84, 85, 119, 120, 124, 126).** `mosaic fix` makes certain fixes without anybody looking. So a fix is certain only if whoever wrote the line would make it without thinking. Never certain: one that takes away something that somebody wrote and that has a meaning, one that adds a unit or converts a number, one that makes public what was hidden, one that chooses a name because it sounds similar in another library, and one of two for the same place.

**Rules that change.** They are built with the rules of [17](#17-what-five-translated-programs-asked-for) that all runtimes share.

| | Rule | Why |
| --- | --- | --- |
| Views in front of others (140) | In a `Box` that isn't told its size, a view with `.fill` is as large as the others make the box, if at least one of the others doesn't fill in that direction. It only makes the box fill when all of them do | "As large as what lies behind it" is what everybody means by it, as `inset: 0` in CSS |
| Long words (78) | A `Text` that isn't stretched is at most as wide as its place in a `Column`, a `Box`, a `Grid` or a layer, and breaks a word that is longer. In a `Row`, the longest word stays the least width | The sentence in `language.md` was always this one |
| Layouts without a limit (79) | What is said of the width of `arrange` counts for its height: a result of 10⁹/2 or more is the largest natural height of the children | One rule for both directions |
| 100% at the outside (101) | The outermost view knows its height, so 100% of it is the window's | It is what chapter 11 says, and what the engine doesn't do yet |
| Room around icons (142) | `size` of an `Icon` and a `Spinner` is the size of the drawing. `pad` comes on top of it | Whoever adds room wants more of it |
| `focus_ring` (72) | A ring that can't be seen counts for the view itself only. Any other goes on to what is inside, as before | A list that takes the focus must not take the ring from thirty links |
| `max_lines` (93) | Its type is `int?`. `none`, the default, is one line with `.ellipsis` and any number without. 0 is always any number | Somebody who writes 0 means it |
| Fields with several lines (58) | They can be cut short like a `Scroll`, down to one line, because they scroll what doesn't fit | |
| Keys that scroll (103) | A key that nobody used scrolls the innermost `Scroll` around the focus. If there is none, it scrolls the first one inside of the view with the focus that can still move that way | Help that closes with any other key has to be readable without a mouse |
| Why a view leaves (35) | `exit` is worked out once more when the view leaves, with the states as they are then. The item of a `for` keeps its last value | "Archived goes right, deleted goes left" is one handler |
| Addresses inside of the program (71) | Whoever runs the program gives an address that begins with `/` to `router.push`, on every target. So `NavItem` has an `href` and no `click` | A link is a link |
| The same address again (95) | `router.push` of the address where one already is replaces the entry | Browsers do the same |
| Themes for terminals (59) | `terminal_dark_theme` beside `terminal_theme`, chosen by the background that the terminal reports. Without it, `terminal_theme` is for both | As `dark_theme` does it for windows |
| Two themes (80) | Nothing new: with the rule about tokens of libraries (27), a terminal's theme has the tokens that the other theme adds | |

**Changes of the language**, all small:

- **`private`** in front of a member of a struct, an enum's function or a service (76): only its module knows it. A struct with a private field that has no default is made only there. Such a type is `Codable` only if its module says so, and its text doesn't show the field. Types that keep a promise need it, and no refinement can say "only `sign_in` makes one".
- **Texts in which nothing is special** (77): `#"\d+ "quoted" $5"#`, and over several lines `#"""…"""#`. With `"#` inside, one more `#` on both sides. No values can stand in them.
- **`?.` in front of a change** (108): `page?.press()` and `page?.count = 3` change what is there, and do nothing without a value. The right side of an assignment is worked out only if there is one.
- **A service that asks for values** (109): `state token: string?` and `computed signed_in: bool` without a value, in a service that has functions without a body. Every implementation has to have them.
- **Any whole number is an index** (111) of a list, of `Bytes` and of `slice`. One outside of the list stops the program, as always.
- **Operators for places and colors in numbers** (110): `Point` has `+`, `-` and a sign, and `*` and `/` with a `float`. The same for the new types `float2`, `float3` and `float4`, which also multiply with each other part by part, and have `dot`, `length`, `normalized` and `mix`. Shaders need them. One's own types declare theirs: `func +(other: Money) -> Money`.
- **`atan2`, `atan`, `asin` and `acos` give a `deg`** (120), as `sin`, `cos` and `tan` take one. `x.radians()` is there for those who want the number, and `deg.radians(x)` makes an angle out of one.
- **Painting and arranging are pure** (86), except for the canvas and for `place`. A function with a parameter `Canvas` may paint on it without `needs`, and can be called only by those who have one.
- **Type parameters that follow** (75): if a type has only one implementation of a trait, its arguments are known from it. Decided anew since: traits have [types and constants of their own](traits.md).

**The library**, each with a test:

- JSON: `names: .camel` (also `.kebab`, `.pascal`) for `json.encode` and `json.decode` (89); a type `Json` for any value, with `null` in it, which also answers how to send one (92); `Instant`, `Date` and `Time` are texts as everybody writes them, `"2026-12-25T09:30:00.250Z"`, with `parse` and `iso` (91).
- `Regex` (90): written in Mosaic, so that it is the same everywhere and costs nothing where it isn't used. Its time is linear in the text. `Regex.parse(text)` gives an error with a place for people, and `matches`, `find`, `find_all`, `replace` and `split` do the rest. A pattern that is written out is checked when the program is.
- `image.pixels(bytes, width: 2)`: four bytes for each pixel, red, green, blue and alpha, not multiplied (132). `Font` has `ligatures: bool`, which `font.code` turns off (135). `Path.parse("M10 0…")` (99).
- `text.cells`, the width in a terminal (45). `trim_start`, `trim_end` (139). `list.swap(i, j)` (100). `wrapping_…` for all whole numbers, and `sqrt`, `abs` and the others for `float32`, whose `min(x, 0.5)` works (129, 139). `sin` and `cos` are exact at multiples of 30deg, `tan` at those of 45deg (139).
- `router.back(to: "/")` (137). `share.send` gives `.shared`, `.copied` or `.cancelled` (138). `files.write(…, overwrite: false)` with `FileError.already_exists` (100). `files.changed(path)` and `storage.changed(key)`, which end with the next change by somebody else (134, 97).
- `Found.find` and `find_all` look inside of what was found (98).
- `Button(href: …)` needs no `click` and is a link (94). `MenuButton` takes the look and the content of a `Button` (96). `Slider` also binds an `int` (49). The cursor of a `Calendar` stays on days that can be chosen (133). `Toasts` says how to keep the place of a main button free (136).

**To be designed**, after the five of [17](#17-what-five-translated-programs-asked-for):

6. **Work on another core** (107): `let tree = await in_background(() => Bvh.of(world))`. Only for pure functions of values. What it takes is copied, and so is its result. Threads on native systems, a worker on the web, and in place in the interpreter.
7. **C, second round** (113 to 117), one design for all: `Memory`, a pointer that C has lent, with `read(count)`; texts in which wrong bytes become U+FFFD instead of stopping the program; memory that the program holds for C; functions that may run beside others with the same handle. One rule is decided: a handle that came from a call with another handle keeps that one open, and calls with the two never run at the same time. So the order of closing is always right, and nobody has to say anything. And C with its `sources` is compiled for the web, too (114).
8. **`animate` for one's own drawings and layouts** (74): their arguments that are numbers, lengths, shares, angles or colors move like the engine's own.
9. **Shared views on their way** (73): painted above the scrolls that would cut them; a text grows by the ratio of its two font sizes and is never stretched; corners and borders keep their shape.
10. **Colors that change along a border, a text and an icon** (99), and gradients that repeat or turn back.

**Later**: patterns for lists, `case ["users", name]` and `[first, ..rest]` (81), with a message that shows `get` until then; `app Online extends Travel` (112); a name of its own for one field in JSON (89); a tool that says where a large list was copied (105).

**Not added.** Values of a trait's type (82): a `const` list of functions that give views does it, and shows in one place what there is.

## 19 What the web site and a second look at the library asked for

*Missing* of the rules: `drag_axis` (35), and `#part` in a scene (39). Of the language: `system.platform()` in a constant (69). Of the designs: 12 and 13. Not shown by a program: 37, 38, 58, 21, L 2, L 6, L 17, L 20, 15, 40, 41 and 46.

One program is now the web site of Mosaic itself, with 77 previews and five tutorials ([`local/site.md`](../work/local/site.md), entries 1 to 79, here with their number alone). And all 75 components were redrawn by somebody who looked at each of them as a designer ([`local/look.md`](../work/local/look.md), entries L 1 to L 27). What is a plain mistake is on the board. Entries that 17 and 18 have decided aren't repeated.

**Rules that change.** They are built with those of [17](#17-what-five-translated-programs-asked-for) and [18](#18-what-eight-more-programs-asked-for) that all runtimes share.

| | Rule | Why |
| --- | --- | --- |
| Keys without a focus (34, L 11) | A key begins at the view with the focus. If there is none, it begins where the focus was last: at the innermost view around that place that is still there. If nothing ever had it, at the outermost view of the program. That place shows no ring, and Tab goes on from it | A shortcut has to work right after the start, and a button that removes itself must not make a program deaf |
| `blur` of what is around (76) | If the view with the focus goes away, the place stays where it was, so the views around it get no `blur` | A game that pauses `on blur` must not pause because its own "Play" button is gone |
| Tab after a press (L 9) | A press moves this place too, also on a view that can't have the focus | Browsers do it, and nobody notices until it is missing |
| `focusable: false` (L 8) | With `on click`, the view is no stop, neither for Tab nor for the arrow keys of a `focus_group` | It says so |
| `focus.to` (66, L 3) | It looks for the `id` in the component that calls it, in what was given to it as children, and then in the components around it, one after another. It never looks inside of others: a component that has been given the `id` is found, and then the focus goes to the first view in it that can have one. The ring is shown if a key was pressed last, or if it is a field | An `id` is a name in the component that wrote it. Outside of it, nobody can know it |
| One's own drag (35, 38) | `drag_axis: Axis = .both`. A finger's press is claimed only when it moves along the axis, otherwise it goes on to the `Scroll`. `Slider` and `Rating` have `.x`. A press that has become a drag is no longer `pressed`, also for the view that drags | Whoever scrolls past a slider must not change the volume |
| Sticky views (36, 37) | They lie above their siblings, unless these have a larger `z`. What they cover doesn't count as visible when something is scrolled into view | Nobody wants to see lines through a heading |
| Going to a place (39) | An address with `#part` scrolls to the view with this `id`, so that it is at the top, below what sticks there. `focus.to` scrolls as little as possible, as before | |
| Layers (L 5, L 6, L 20) | A layer that belongs to a view stays 8px away from the edges of the window, if there is room. It begins with the looks of texts of the window, not with those around the place where it is written. It grows out of its anchor: `transform_origin` that nobody has set is the corner or the middle of the edge that touches the anchor | The library had to repair each of these in four places |
| Lengths from the own size (59) | A component that uses `self.width` counts for the widths around it as if it showed nothing, only with its padding, border and limits. The same for `self.height` and heights | Otherwise the first guess about the width confirms itself, and a week shows only its Monday |
| `min_height` where space is unlimited (60) | What fills in a `Scroll` is at least as high as its content needs. `min_height` can only add to that. On a page and in the scene, a view with both starts from the size of its content, and grows from there: `flex: 1 0 auto` in CSS. So where several fill, one with a least size gets its content and a share of the rest. `min_height: 100%` isn't needed for a page that is at least as high as the window, since `fill: true` says that. Sideways, `min_width` stays what it was, in place of the natural width: a `Table` with a `least_width` breaks its lines there, and would be as wide as its longest text otherwise | "At least" must not hide the end of a page. Without it, `min_height` takes the place of the size of the content, in CSS too |
| Weights in a row as wide as its content (L 12) | No rule. The `Row` is as wide as all children together, as in CSS, and the shares can be too narrow for one of them. Equal parts that all have room are a `Grid(columns: 2, width: .hug)`, which is as wide as twice the widest | There is a way already, and a `Row` that follows CSS costs a page nothing |
| Limits (72, L 14) | `min_width` and the others also take percentages. Where the two contradict each other, the minimum wins, as in chapter 11: `min_width: 256px, max_width: 100%` is never narrower than 256px | It is what CSS does, and one rule for all sizes |
| Children that stay whole (L 13) | `min_width: .hug` in a row means what chapter 11 says | A button never breaks because the sentence beside it is long |
| `gap` below 0 (44) | Counts as 0 everywhere but in a `Layer`, as [21](#21-what-the-third-round-of-the-look-asked-for) says, and a constant one gets a warning, `style.gap`. Faces that overlap stand in boxes that are narrower than they are: `Box(width: 28px) { Avatar(name, diameter: 40px) }` | There is a way already. CSS has no `gap` below 0, so it would be margins on every child there, and another way to share space in the scene |
| Size of an `Icon` (L 17) | Without a `size`, it is as high as a line of the text around it: 24px as today, 20px beside a label | An icon in a small button was much too large in nearly every program |
| Links in a text (15, L 15) | A `Span` with an `href` has `color.text_accent` and a line below it, unless it says something else | |
| Signs and numbers (L 2) | A text without any letter runs from left to right, wherever it stands: "+12%" and "-10°" stay as they are. `.start` always follows the direction of the layout. `text_direction` says it for a text by hand | HTML does the same with `dir="auto"` |
| Icons that point sideways (L 2) | `.arrow_back`, `.arrow_forward`, `.chevron_back`, `.chevron_forward` and a list of others, such as `.send` and `.undo`, are mirrored where the layout runs from right to left. `mirror: false` turns it off. What has `left` or `right` in its name shows that side everywhere | |
| Lines (40, 43, 46) | A line can break before a point that begins a word. Spaces count for the natural width unless a line is broken after them. A `Span` whose line isn't higher than that of its `Text` doesn't make the line higher | As in browsers, where that is good |
| A high `TextInput` (41) | Its line is in the middle | |
| `null` for a number (10) | `json.decode` gives an error with its place when a `null` or a word stands where a `float` is asked for. `json.encode` still writes `null` for a number that isn't one | The mistake has to show where it is made |

**Changes of the language**, small ones first:

- `self.hovered`, `self.pressed` and `self.focused` in conditions (64): whether the pointer, the press or the focus is somewhere in this component. Together with `if`, a text can change with the card around it. In the DOM it is `.card:hover .text`, without a script.
- `can_hover` beside `dark` (66): false where the main pointer is a finger. `hovered` is never true for a finger.
- `raw` in front of a value in a branch of `if` and `match` (L 25), if the whole argument could have it.
- `back != none` for an optional event (L 7): whether somebody handles it.
- Values in the case of an enum can have a default (70), as fields and parameters do.
- `system.platform()` is a constant (69). So views can read it, and what is for other systems isn't in the program at all.
- `border_x` and `border_y` (72).
- **Parts of a text** (65, L 15). A component whose outermost view is a `Span` can stand in a `Text`: `Code("ls")`, `Link("guide", href: …)`, or one's own. And a property of the type `TextPart` takes what a `Text` takes, so that a paragraph of one's own is written like this:

  ```mosaic
  import std.ui.{Base}

  component Paragraph {
    property children: TextPart
    Text(color: color.text_muted) { children }
  }
  ```

  Such a component has no layout of its own: it can use what a `Span` can. Used outside of a `Text`, it is a text of its own.
- **Token groups belong to packages** (58). In a file, the names of the groups are those of `Base`, of the themes in its own package, and of the packages that it depends on. So a program's `size` group is no business of the library.

**The library**, each with a test:

- `Grid`: `align` takes the nine places; `rows: [.fit, 1fr, .fit]`; `columns: .fill(min: 200px)` stretches a few cards over the whole line where `.fit` leaves room for more; `column_span: .all` (16).
- `asset.text(path)` and `asset.names(folder)` for files of one's own package, checked when the program is (25). `Image(align:)` (26). `http.get(url, query: ["name": name])` and `url.encode(text)` (24). `notifications.ask()` (27; `request()` since 30 December).
- `Duration`, `px` and `deg` have `floor`, `ceil` and `rounded(to:)` (28). `std/icons/all` for those who show all icons (29).
- `Text(wrap: .balance)` for titles, and `wrap: .off` for a `Text` or a `Span` that stays on one line (67). `Span(raise: 6px)` for raised and lowered words (30). `Stroke(join: .round)` (L 18).
- `PointerKind.keyboard` and `.assistive` for clicks that aren't presses (45).
- A menu entry with `checked` is one that can be checked, for screen readers too (9, L 26).
- The colors of charts are chosen by a program that also sees them as people with the common kinds of color blindness do, and a test keeps it so (21).
- Tests: `TestRandom` has the members of `random` (51), `TestClock.skip(1h)` passes time in one step as after sleep, and `view.restart()` closes the program and opens it again with the same storage (72).

**What the tools do.** `mosaic check` says of its own accord what can be read in the text of a program and is now said only after painting (49): controls that are too small, a focus that nothing shows, colors without contrast, controls inside of a picture, and a `Divider` that has no size. These are warnings with the codes that the painter uses. The other corrections (48, 50, 52 to 56, 73 to 76) are on the board.

**To be designed**, after the ten of 17 and 18:

11. **Web sites made of files** (61). This is wanted: Mosaic's own site has 648 pages, and most sites are texts. Which pages stand behind `/guide/*rest`, evaluated while building; contents that the build reads and that stand in the file; what the head of a page says; a map of the site and a page for what isn't there; a site that doesn't begin at `/`.
12. **Themes that follow** (62, 63): `when dark` and `when window.width >= 768px` in a theme, which the web turns into rules for `:root`; a theme that changes only what is in force around it, for a dark tile or a part with another color. It goes together with 2, a token for a part of the window, and one design has to answer both.
13. **Tables in texts** (68): columns that share the width by what each cell needs, with the rows and cells that a screen reader names. A `layout` can ask `child.least_width`.

**Later**: a hanging first line and columns like those of a newspaper (67, 72), formulas inside of a sentence (30).

**Not added.** `gap`, `align` and `justify` that every component with a column passes on by itself (71): a component says what can be changed about it. `Card` gets a `gap`. A component that is two views (72): then nobody could say what its `width` is.

## 20 What four more programs asked for

*Missing* of the rules: what can be hit (146). Dropped: `blur` before the view with the focus goes (169). Of the events: everything for `Wheel` but `modifiers` (170), all for `Drag`, and the `Pointer` of a `Button` (171). Of the library: `sounds.play` (166), `rest` (167). Not shown by a program: the speed (178, 179) and what `mosaic docs` says (177, 180).

A simulation of smoke, an editor for music, a drawing board and a program that watches servers ([`local/ports-4.md`](../work/local/ports-4.md), entries 146 to 180). They are larger than the programs before them, and three of them are editors, so most of this is about surfaces that one works on.

**Rules that change**, for all runtimes:

| | Rule | Why |
| --- | --- | --- |
| What can be hit (146, L 22) | A view that paints nothing and hears nothing isn't hit: a press on the empty part of a `Column` goes to what lies below. A view is hit if it has a background, a border, a shadow, a handler, a `cursor`, a `tooltip`, a role that can be pressed, or a look for `hovered` or `pressed`. A `Text`, a picture and a `Canvas` paint. `hit: .children` lets presses through a view that paints, such as a fade over the edge of a table, and `hit: .all` stops them at one that paints nothing | Panels over a map, a game or a drawing are written as a `Column` with a `Spacer` by everybody. SwiftUI and Flutter do the same. On the web it is `pointer-events`, and only where views can lie on top of each other |
| Focus that goes away (169) | A view that is removed with the focus in it gets no `blur`: many fields store their value there, and one that goes away because somebody pressed Escape would store what they didn't want. Views around it that stay get none either, as decided for 76 in [19](#19-what-the-web-site-and-a-second-look-at-the-library-asked-for). The question behind both is answered by `focus.is_typing`: whether the focus is in something that takes text, with a value that can be read in views | Shortcuts of an editor must neither fire while somebody types nor stay dead when the field is gone |
| Extensions and names (147, question 1 of `hunt`) | Without `self.`, a function in an `extend` finds the members that the type itself has, and those of extensions that its own module can see. Everything else needs `self.`. An extension in a program never changes what a call in the library or in another package means | A trait with a function `times` gave `3.0.pow(2.5) == 1` |
| `-x` for a `uint8` (question 2 of `hunt`) | An error of the checker, as it is. T-Neg in chapter 5 is only for types with negative numbers | Found while writing instead of while running |
| Functions of a service without a body (152) | One that gives a value has no effects, unless it says `needs { … }` or `async`. Then no implementation can have any. One that gives no value has them, as before | It is the rule for 20, for the case where nobody has said anything |
| Components without a view (154) | A component with `mount`, `watch` or `on` needs no view. It takes no place, and a `gap` doesn't count it | |
| `match` on a name (153) | After `case none`, the name isn't `none` in the arms below. The same for the cases of an enum, where it saves a question | |
| Written lists beside `==` (151) | `==` gives its right side the type of the left one, also inside of lists, tuples, sets and maps. If the left side is written out and the right one isn't, the other way round | `language.md` says so already |
| `bool?` for a `Tristate` (161) | `none` becomes `.unset` | As `MenuItem(checked:)` has it |

**Changes of the language**

- Names in the type of a function: `cell: (left: T, right: T, at: int) -> R` (156). They mean nothing to the checker, and are shown by `mosaic docs` and in editors.
- **The last moment** (150): `on stop(problem) { … }` in the `app`. It runs once after the program has stopped, before the window closes, with the states as the stopped code left them. It can read services and write with `files` and `storage`, and nothing else in the program runs any more. It isn't `async`, and if it stops too, that is the end. On the web, the page then shows what it shows today. Chapter 1 stays true: nobody can catch a stop. The guide gets a page about data from outside: `max(n, 1)` before a division, `int.from`, and a test with broken files.
- **Kernels that read anywhere** (148): a list that is one value for all items is a buffer, and `field[at - 1]` reads it. This is what Metal, WGSL and CUDA have. An index outside of the list stops the program, as everywhere. On a card, the read gives 0, a flag is set, and the program stops when the results come back. A card without such buffers (WebGL 2) leaves the work to the processor.
- **`pixel` reads pictures** (149): `picture.at(x, y)` for a property of the type `image`, with parts of its width and height, smooth between the pixels, and `smooth: false` for cells. `image.values(numbers, width: 2)` makes a picture of a `List<float32>`, one number for each pixel, which `picture.value(x, y)` reads: for heat maps, terrains, sound, and light that is brighter than white.

**Events**

- `Wheel` gets `position`, `modifiers` and `is_precise`, which is true for a touchpad (170).
- `Drag` gets `modifiers` and `button`. A drag begins with the main button, unless `drag_buttons: [.primary, .secondary]` says more (171).
- `click` of `Button`, `IconButton` and `MenuItem` brings a `Pointer`, like that of any view (171).
- An event of a component in a `defer` of its `mount`, or in its `on disappear`, gets a warning: nobody hears it (169).

**The library**, each with a test:

- `font.measure(text, width: 200px)` gives a `TextSize` with `width`, `height` and `lines`, in the same way as a `Text` breaks it (165). It is pure, so it can stand in a `computed`, and is worked out again when a font arrives. `Font` says in its description that widths don't grow evenly with the size.
- A row of beats begins half a second ahead, because the device may have to be opened first: `sounds.play(tick, at: clock.now() + 500ms)`, and each one after it at its own moment, by the clock of the sound device. It gives a `Playing` with `stop(fade: 20ms)` (166). `background_sound = true` in the `app` lets sounds go on while no window is visible, as `background: true` does for a player: that was open in [15](#15-sound). MIDI is for a package.
- JSON: a field with the type `json.Rest`, as in `rest: json.Rest = json.Rest()`, keeps what the struct doesn't know, and `json.encode` writes it back in its old order, after the fields (167). The type says it, and no argument of `decode`, so it also holds in lists, in other structs and for `storage.load`. For a `Json`, it is `data.read<Track>()`, and `Json.of(track)` the other way.
- `storage.problem` says `.full` or `.refused` until a write works again, and the runtime writes a line about it in every build. `clipboard.write_text` is `async` and says whether it worked (168).
- `Set`: `minus`, `filter`, `any`, `all`, `map` (173). `List.find_last`, `Map.from(pairs)`, `Bytes.base64()` and `hex()` with their way back, `Cursor.resize_diagonal_up` and `_down`, `Stroke(dash_offset:)` (177).
- `Random(seed: 1)`, a struct with the members of `random`, by the algorithm of chapter 19 (174).
- `Url`: `parse`, its parts, `with`, and `text()` (177). `http` takes texts, so it is `http.get(address.text())`: a function that takes both would need a rule of its own in the language. `Method.options`, `Request(redirects:)` and `Response.url` (176).
- `SplitPane(keep: .first)`, `.second` or `.share`: what stays when the window changes (175). A `Menu` is as high as its entries if there is room, and `max_height` counts.
- `canvas.clip` takes a `Path`, and both `clip` and `fill_path` take a `fill_rule` (172). A hole is a path with a second outline and `.even_odd`.
- An optional's `map` with a function that gives an optional gives no optional of an optional: `words.get(1).map(parsed)` is an `int?` (15). `T??` stays a type of its own, as chapter 4 has it: `get` of a `Map<string, int?>` gives one.
- `mosaic docs` says for `Map` that the order doesn't count for `==`, and for `fill_rect` that edges between pixels are blended, so tiles are rounded to whole pixels (177, 180).

**Speed** (178, 179). Whether something has *changed* is first answered by a look at the memory: a list, struct or text that is the same block is unchanged. `==` may do this too, but not for types with a `float` in them, since `nan == nan` is false. Sorting by a tuple compares its parts without making the tuples. `float32` has its own `pow`, `sin` and `exp`, which are worked out with one `float` and rounded, so they are right for all but a few numbers in a billion, and equal everywhere.

**Later**: when a certificate ends (176), a name for the last arm of a `match` on an enum (153).

## What is appended to the ABI

Numbers are in compiled programs: append, never reorder. Whoever builds first appends first.

| Kind | New |
| --- | --- |
| `PropId` | `KeyEdge` (Bool, Meaning), `OffsetXPart` and `OffsetYPart` (F32, Paint, animatable), `Position` (Position, Meaning), `Carry` (I32, Meaning), `Grip` (Bool, Meaning), `DragAxis` (Enum, Meaning), `TextDirection` (Enum, Layout), `Wrap` (Enum, Layout), `Raise` (F32, Layout), `Hit` (Enum, Meaning), `DragButtons` (Enum, Meaning), and `MinWidthSize`, `MaxWidthSize`, `MinHeightSize`, `MaxHeightSize` (Extent, Layout) for limits that aren't lengths. These four are there |
| `ValueKind` | `Position` |
| `EventId` | `KeyUp`. `Scroll` stays, although it is called `change` in a program |
| `Interaction` | `Carried`, `Targeted`. `self.hovered` needs none: it is a value of the component (`CellKind::SelfIs`), which the scene reports with `Host::state_changed` |
| `PointerKind` | `Keyboard`, `Assistive` |
| `AssistAction` | `Move` |
| `Host` and scene | `item`, `names`, `may_drop`; the list of types beside `listen(node, Drop)` |
| Data of events | `Scroll` gets `names`, `past`, `axis`, `by_person`, `at_start`, `at_end`. `Drop` gets `Carried { from, before, handler }`. `Wheel` gets `position`, `modifiers`, `is_precise`. `Drag` gets `modifiers` and `button` |

## Decisions to look at

Each is decided as written above. These are the ones that change what people feel, or that are hard to change later.

1. **The focused control gets its keys before handlers around it** ([1](#1-keys)). It reverses a rule of chapter 13. *Recommended*: with the old rule, two of the eight programs do the wrong thing, and Flutter has the same trouble.
2. **The words `carry`, `carried`, `targeted`, `grip`** ([12](#12-carrying-views)). `drag:` isn't possible, because the event has this name. *Recommended*; read the board example aloud and see if they fit.
3. **`on scroll` of a `Scroll` becomes `on change`** ([9](#9-scrolling-to-a-place)). *Recommended* now: one program uses it. With the old name, `bind` would need an exception.
4. **Sound stops while no window is visible** ([15](#15-sound)), also for a minimized window on a desktop, unless a player has `background: true`. *Recommended*, because it is the same everywhere. Ask again after the first real music program.
5. **`int / int` isn't converted to `float` or `Ratio`**, as an error and not a warning ([3](#3-the-share-of-two-numbers)). *Recommended.* The first build with it will show whether the library depends on the conversion.
6. **`;` between statements is always needed**, except between views ([8](#8-three-rules-made-exact)). *Recommended.* Only five examples in the specification and the tests of the grammar change, and a few lines in the skills.
7. **The names in `storage`** ([10](#10-storage-keeps-values)). `load` and `save` keep values, `get` and `set` texts. The other way was that `get` and `set` keep values, and texts move to `read` and `write`. It would have to be decided before anything is released: later it would lose what people have stored.
8. **Moving without dragging.** WCAG 2.5.7 wants a way with single presses for whatever can be carried. A `Grip` or a menu entry with `grip: true` is one. *Recommended*: a warning only with `mosaic check --strict`, and a line in the skill. As an ordinary warning it would be in the way of every first try.
9. **Linux plays AAC and H.264 only if GStreamer is installed** ([16](#16-later-steps)). *Recommended*: own decoders mean patents and security work.

10. **What paints nothing and hears nothing can't be hit** ([20](#20-what-four-more-programs-asked-for)). It reverses a sentence of chapter 13, where every view stops a press. *Recommended*: the panels of every map, game and drawing board depend on it. The cost is one more thing to know when a press goes through a gap.
11. **A last moment to save after a stop** ([20](#20-what-four-more-programs-asked-for)). The states can be half changed when `on stop` runs. *Recommended* nevertheless: somebody's work in a second file is better than none.

## What is still missing

Only the real ones, ranked by what they are worth for what they cost. Size in brackets. `mosaic_shell` has much of it already, so several are a few words in `std` and a wire.

**Next**

1. **HTTP bodies** (small): `text`, `bytes` and `form` in both directions. Built ([report](../work/local/http-bodies.md)).
2. **Large tables** (medium): built in the library, for a `Table` with more than 200 rows ([report](../work/local/large-tables.md)). `lazy: false` turns that off, for a smaller page ([report](../work/local/table-size.md)). Only the rows near the visible part exist, the head stays in sight, and the arrow keys, Home, End, Page Up and Page Down go to all rows. Missing in the runtimes: a row that gets the focus is scrolled to the edge of the visible part, and so behind the head, and nothing tells assistive technology how many rows there are.
3. **`UnsavedChanges(when: changed, on save => …)`** (small): built ([report](../work/local/controls.md)). It asks before a window closes or the page changes, on [`window.closing()` and `router.leaving()`](asks-the-system.md#before-a-window-closes).
4. **Real files** (medium): built ([report](../work/local/files.md), [design](cores.md#9-files)). `files.entries(folder)` with name, size, date and whether it is a folder; make, move, copy; choose a folder; the path of a chosen file, so that "Save" writes to it.
5. **Notifications** (small): at a time built, `notifications.schedule(…, at:, id:)` and `withdraw(id)` ([report](../work/local/announce.md)). Buttons, answers and `to:` a route are being built, as [`asks-the-system.md`](asks-the-system.md#messages-with-an-answer) has them.
6. **Arrow keys by place in a `.both` group** (small): built.
7. **The text size that the user has chosen** (medium): [built](asks-the-system.md#the-color-and-the-text-size-of-the-user), without a line in the `app`.
8. **Languages** (large): built ([languages.md](languages.md)).

**Then**

9. **Caret and selection of a field** (medium): built, `selection` and `on selection_change` of a `TextInput` ([report](../work/local/field-selection.md)), and a `Layer` at the caret.
10. **Several windows** (medium; [one of each that the `app` declares](menus.md#windows-that-open-later) is built): first a level for each window in chapter 15, with `router`, `window` and `focus` in it; then the windows of chapter 20; then `window.open("/notes/7")`.
11. **Choosing several rows of a `Tree`** (small): built, `chosen: bind picked`.
12. **HTTP that lasts** (medium): built. A `Socket` (`std.sockets`), answers in parts ([report](../work/local/http-parts.md)), and event streams that connect again ([report](../work/local/http-again.md)).
13. **`InputKind`** (small): built. `username`, `given_name`, `family_name`, `organization`, `street`, `city`, `region`, `postal_code`, `country`, and `card_name`, `card_number`, `card_expiry` and `card_code`.
14. **Addresses that arrive while a program runs** (small): built, links and files opened by the system ([report](../work/local/arriving.md)).
15. **Shortcuts that are written once** (medium): built, as [`Shortcut` and `Command`](typing.md#6-commands-and-shortcuts). The menu bar of macOS later.
    **Keys without a focus that begin where it was last** ([19](#19-what-the-web-site-and-a-second-look-at-the-library-asked-for)) (small): missing in the scene and on pages. A command in a row isn't heard any more once the thing with the focus in that row is gone, until somebody goes into a row again.
16. **Saying something that isn't on the screen** (small): built, `window.announce(text)` ([report](../work/local/announce.md)).
17. **Full screen, and keeping the screen awake** (small): built, `window.set_full_screen(on)` with `window.full_screen`, and `window.keep_awake()` ([report](../work/local/announce.md)).
18. **Marks in text** (medium): `background` and `radius` for a `Span` are built. Missing are colored parts in a `TextInput` that don't change widths, for code, links and spelling. A colored copy behind a `<textarea>` breaks lines elsewhere (tried).
19. **High contrast** (small): the shell knows it, the `Base` theme should follow.
20. **Programs for the command line** (small): built ([guide](../guide/21-command-line.md)).
21. **More controls** (large, one at a time): all of them are built, `PullToRefresh`, `AmountField`, `CodeField`, menus at the pointer (`Menu(at_pointer: true)`), `Submenu`, `ChipField`, `DateRangeField`, `ColorField`, `Carousel`, `SwipeRow`, and `main_places` of a `SidebarLayout`, a bar at the bottom for phones.

**Can wait**

22. Zooming with two fingers: built, `Zoomable` and the gesture `Pinch` ([design](pinch.md)). Missing: facts of a page for search engines; signing in; pictures and PDF of a view, and printing. Built: paste of pictures and files ([report](../work/local/paste-pictures.md)), `secrets` in the system's keychain ([design](secrets.md)), and `History<T>` for undo ([typing.md](typing.md#7-undo-that-belongs-to-the-program)).

**Left out on purpose.** Keeping whole pages alive in `Router`: their data would be old when one comes back, and [9](#9-scrolling-to-a-place) brings back the place. `bind` into a part of a property: two of them in one handler would lose the first change. A stream type: `state`, an async function that gives the next one, and one that ends when it is over do it all. Widgets, watches, trays, shortcuts for the whole system and sensors: packages over `extern`, because no two systems have the same.

## 21 What the third round of the look asked for

Ten more screens and all pictures of the site, painted with the new library ([`local/look.md`](../work/local/look.md), L 28 to L 63).

**Rules that change**, for all runtimes:

| | Rule | Why |
| --- | --- | --- |
| A word that is too long (L 28) | A text is never wider than the room that it gets. A word that doesn't fit breaks where its language allows a hyphen, if `hyphens` is on, and otherwise between any two letters. The least width that a row counts with stays that of the longest word. In CSS: `overflow-wrap: break-word` and `max-width: 100%` | German compounds and addresses otherwise stick out of narrow columns, and nobody notices before a user does |
| Limits in percent (L 30) | `min_width`, `max_width`, `min_height` and `max_height` take what `width` and `height` take: `max_width: 50%` | It was refused for no reason |
| `max_lines: 0` (L 29) | Means "as many as needed", also with `overflow: .ellipsis` | It says so |
| Where a layer stands (L 30) | `Layer(gap: -8px)` lays it 8px over its view, in all runtimes. The `gap` of what lays out children can't be negative | The web did it, the scene took it as 0 |
| Arrow keys in a grid (L 32) | `focus_group: .both` goes to what is next in the direction of the arrow, by where things are on the screen, and not by their order. Built | A calendar, a plan of seats, a grid of tiles |
| Who has the last word about the focus (L 54) | A layer that closes gives the focus back, unless the program has moved it since the layer began to close: then `focus.to` counts. So it is, and tested | It worked only from a `watch` |
| `href: "#part"` (L 45) | Goes to the view with `id: "part"` in the same page and scrolls to it, as on the web. `scroll.to("part")` does it from code (L 41). A name that no view has is an error where the checker sees all of them, as for routes | Lists of contents are in every long page |

**Added:**

- `child.least_width` in a `layout`: how narrow a child can be without cutting anything off (L 31). `Bar` stops guessing.
- In tests (L 47, 48, 51): `view.address` and `view.go("/a/b")`, as somebody does it with the address bar; the clipboard's shortcuts, with a clipboard that belongs to the test; `alt:` for keys; `find(.button, "Remove", at: 1)`; a stand-in for `log`. The tree of a failed test writes spaces that aren't ordinary as `\u{2009}`, and a search that fails only because of them says so (L 49).
- `expect` in a function outside of a `test` (L 38). Only tests and functions of the same kind can call it. A function that only calls `panic` isn't unused code.
- `mosaic test` compares each `kernel` that has an `impl` with its `reference`, for a hundred random inputs, and `mosaic explore` for as many as there is time (L 63).
- `data.size: ByteSize`, which can be compared with `10mb`, and `b` as a unit (L 58).

**Corrections:** a button that is busy keeps its name and says that it is busy apart from it; `spoken` leaves out empty groups and doesn't say a `label` twice (L 50); the runner prints mistakes as `mosaic check` does (L 52); `mosaic explain turn.endless`, and the message names the step and the view (L 43); `Scene::problems` knows that what is behind an open dialog can't be reached, and that `clip` cuts off (L 60); what does nothing is a warning: `label` on something inside of a button, `value_text` on a field for text, `theme:` on a view (L 45). A `Badge` never cuts off its text.

**Letters that Inter changes** (L 62): "5x5" becomes "5×5" and "->" an arrow. The library's copy of Inter comes without these replacements. Whoever wants them loads the font as it is.

**Messages:** L 33 to L 37, 44, 46, 55, 58 and 61, as they are described there. A type of one's own that hides a component of the library stays allowed, and each message about it says so (L 37).

**For the library:** amounts of money; days with rooms as columns. One and many ("1 answer", "2 answers") belongs to `Words` ([`languages.md`](languages.md)), and reading a number in the user's form too (L 57).

**In the library:** choosing several of many, a countdown, a viewer for photos and steps with numbers. The rules, so that others follow them:

- `chosen: bind picked` is a `Set<string>` of keys, on `RowList`, `Table`, `TileList` and `Tree`, where an open folder and what is in it are chosen each for itself. What is chosen is `checked`, and has a box. The one that is open stays `selected`, and both can be used at the same time.
- A press on the box changes one. Where a press on the row opens nothing, it changes the row too. Shift takes everything from the last one that was changed. Shift and an arrow key take one more, or give one back on the way back. Space changes one, Control or Command and A choose all, and Escape lets go of all.
- The box at the head of a table chooses the rows that are shown. Keys of rows that are filtered away stay chosen, so a program that filters decides what happens with them.
- `SelectionBar` takes the place of what stands above the list as long as something is chosen. It has the same height, so that nothing jumps.
- `TileList` shows its boxes under the pointer, on a touch screen, and as long as something is chosen.
- `Countdown` reckons from the moment that it goes to, so it is never late. It says aloud what is left only at a few marks, and not each second.
- `PhotoViewer` has the colors of the app and isn't always dark. `theme: BaseDark` makes it so.

**Not changed:** `mosaic fmt` still writes one argument on each line when a call doesn't fit into 110 columns (L 39). Four short arguments on six lines are easier to compare than a line that breaks in the middle, and one rule for all is worth more than the lines.

## 22 A table is one stop for Tab

Tab stopped at each button in each row of a `Table`: 200 presses to get past 200 rows. Now it is the grid that people know from the web, [as WAI-ARIA describes it](https://www.w3.org/WAI/ARIA/apg/patterns/grid/). Built in the library alone, with `focus_group` and handlers for keys ([report](../work/local/keys-in-tables.md)).

| Key | At a title | At a row | At a cell | At a control in a cell |
| --- | --- | --- | --- | --- |
| Tab | leaves the table | the same | the same | the same |
| Up, Down | Down: to the first row, or to its cell in this column if the last one was a cell | to the next row; from the first one to the titles | to the cell above or below | to the control in the cell above or below |
| Left, Right | to the next title that sorts | Right: into the first cell | to the next cell; from the first one to the row | to the next control in the cell, then to the next cell |
| Home, End | the first and the last title | the first and the last row | the first and the last cell of the row; with Control, of the table | the same |
| Page Up, Page Down | Page Down: ten rows | ten rows | ten rows | ten rows |
| Enter | sorts | presses the row | to the first control in it; without one, presses the row | is for the control |
| F2 | | | to the first control in it | is for the control |
| Space | sorts | chooses the row, or presses it | the same; where rows do neither, as Enter | is for the control |
| Escape | | lets go of what is chosen | | back to the cell |

Where the pattern leaves a choice:

- **The row comes first** where it can be pressed or chosen, as in the pattern for a tree with columns. Right leads into the cells only if a column has a `view`, so a table that only shows texts has the keys of its rows and no others.
- **The arrow keys stop at the cell, also if there is a single button in it.** The pattern would go to the button at once. But nobody can say what is in a cell, and a `Slider` or a `MenuButton` uses the arrow keys itself: on the way down a column of sliders, each one would be moved. From the cell nothing can happen.
- **From a control, Up and Down go to the control in the next row.** It has left these keys to the table, so those in the same column do, too. A column of switches needs Enter once, and then Down and Space. Left and Right lead to other columns, and so to the cell.
- **Left and Right go through several controls in one cell** before they leave it. So nobody has to know how many there are.
- **In a field**, Left, Right, Home and End move the caret. Up and Down leave a field with one line, as in every `focus_group`.
- **It doesn't go around.** After the last row comes nothing, as in the pattern, and above the first one are the titles. A `RowList` still goes around.
- **The titles belong to it**, and the box that chooses all rows. That is one stop less, and Up leads there.
- **A row that is gone**, as after "Delete" in it, gives the keyboard to the one that stands there now. Tab used to find the next button by itself, and with one stop it would leave the table.
- **For screen readers it is a `grid` if rows can be pressed or chosen**, because then the keys are for the program. Otherwise it stays a `table`, also with buttons in it: people read it with the keys of their screen reader, and those find the buttons.

**The same in every list.** What a control does with its own arrow keys doesn't change, and there is one way in and one way out: F2 or Enter goes in, Escape comes out. The scene and the runtime of pages do this for every `focus_group`, so a list of your own has it too ([report](../work/local/keys-rest.md)).

- **Enter goes in where it has nothing else to do**, which is at a cell. The row of a `RowList` or a `TileList` is pressed by Enter, so there it is F2, or Tab.
- **A list has the stops of one row**: the row, and then the controls in it. Before, each row with controls had a stop for them. The list that a `Table` with a `row` becomes in a narrow window is a `RowList`.
- **`Segments` and a `RadioGroup` in a cell** are no stop of their own. The arrow keys choose, as everywhere, and go on beyond the last one instead of around. Both begin at the chosen one.
- **A `Slider`** has all arrow keys for as long as it has the keyboard. Escape, F2 and Tab lead out of it.
- **A `Switch`** needs only Space and Enter, and leaves the arrow keys to the table. Tab comes back to the last one that was used, and no longer to the first one that is on.
- **A cell is a view with `role: .cell`.** That is what assistive technology needs anyway, so nothing new has to be written.

## 23 A `Select` for a finger is a sheet

A list that opens below its field has little room on a phone: the field is often in the lower half, the hand covers the names, and with the keyboard open there is no room at all. Phones show such a list at the bottom, over the whole width. So does `Select` now, without a word in the program.

- **When.** A finger has opened it, and the window is narrower than 600px, which is where a `Sheet` comes from the bottom, too. A mouse, a pen and the keyboard get the list below the field as before, also in a narrow window. So does an `Assistive` press, whose list needs no room for a finger. It is decided anew each time that it opens.
- **What it is.** The `Sheet` of the library with the `label` as its title, and in it the same entries: a `.list_box` with an `.option` for each, `selected` for the chosen one. Around it is the `.dialog` of the sheet. A test that looks for `.combo_box` and `.option` finds them as before, and what `view.find(…).click()` does is a mouse.
- **An entry is 44px high** or more, which a finger hits. "Clear" is a button at the end of the sheet.
- **It closes** with a choice, the cross, Escape or a press beside it, and the field gets the focus back.
- **The same on every target**, also on pages. A `<select>` of the browser would open the list of the system, but can't have a `row`.

`Combobox`, `DateField` and `Menu` stay as they are: the first two need the field while they are open, and a menu belongs to its button.

## 24 The microphone

**What for.** Voice messages, memos, and what somebody hums. A call or a meter that listens for hours isn't this.

```mosaic
import std.media.{Media, MicrophoneError, microphone}
import std.ui.{Button, Progress}

component Memo {
  event recorded(memo: Media)
  consume microphone
  state problem: MicrophoneError? = none
  Column {
    if microphone.recording {
      Progress(label: "Loudness", value: microphone.level)
      Button("Stop", on click => microphone.stop())
    } else {
      Button("Record", on click { await record() })
    }
    if let why = problem { Text(why.message) }
  }
  async func record() {
    match await microphone.record(at_most: 2min) {
      case ok(memo) => recorded(memo)
      case error(why) => problem = why
    }
  }
}
```

**`microphone`** is a service with a default implementation, like `player`.

| | |
| --- | --- |
| `await record(at_most: Duration = 2min) -> Result<Media, MicrophoneError>` | Asks the person if nobody has yet, records, and gives the recording at `stop()` or after `at_most` |
| `stop()` | Ends it, and `record` gives what there is |
| `cancel()` | Ends it, and `record` gives `.error(.cancelled)`. Nothing is kept |
| States | `waiting`: the system asks the person, or the device begins. `recording`: it is listening now. `level: Ratio`, new every 100ms: 0% is -60 dB and less, 100% as loud as possible. `position: Duration` |
| `MicrophoneError` | `.refused`: the person or the system has said no. `.unsupported`: nothing here can record, such as a page without HTTPS. `.not_found`: there is no microphone. `.cancelled`. `.failed(string)`. Each has a `message` |

1. The device is open only while `waiting` or `recording`. No other line of a program can open it.
2. If the code that waits is cancelled, because its view has gone, that is `cancel()`. A permission that comes later opens nothing.
3. A second `record` cancels the one before it. A player that sounds pauses first, or it would be in the recording. It doesn't go on by itself.
4. If the device goes while it records, or a phone takes it away, `record` gives what there is, as at `stop()`.
5. `level` is there because people have to see that they are heard. It is not data: nobody can make the sound out of it.

**What comes out** is the same everywhere: WAV, one channel, 24 000 samples a second, 16 bits. That is 48 kB each second, all that a voice has, and every server and program reads it. Its `length` is known. An hour needs 173 MB of memory, so longer ones aren't for this function.

**Data in a `Media`.** `Media` gets a field `data: Bytes? = none`, and `Media.bytes(data)` makes one of a file that somebody has chosen. So `player.play(memo)` plays it, `await files.save_as("memo.wav", memo.data ?? [])` keeps it, `http` sends it, and the memory is free when nobody has the value any more. No address has to be given back. The address of such a `Media` is made of the data, so equal data is the same recording.

**Why the program asks** is `microphone_reason` in the `app` ([asks-the-system](asks-the-system.md)). Nothing about it is an argument here.

**Targets.** The rules are in `std/core/media.mos`, over the internal functions `microphone.open`, `microphone.close` and `microphone.news`. Pages: `getUserMedia` and a `MediaRecorder`, whose data the browser decodes to 24 000 samples, so no worklet is needed that a page's rules for scripts could refuse. Everything else: a side for input in `mosaic_media`: PulseAudio, PipeWire's own server for it, and ALSA; WASAPI; CoreAudio; AAudio.

**Tests.** Nothing is recorded, and time is that of the `clock`: the recording is silence as long as `record` was waiting. `TestMicrophone(fails: .refused)`, or `TestMicrophone(loudness: 40%)` answers with that. In a picture of a program for its developer it is the same, and in the playground of the web site it is `.unsupported`. A native program without a window hears the WAV file that `MOSAIC_MICROPHONE` names, for tests.

**Privacy.** The data of a recording stands in no log. A recorded run of a program has silence of the same length in its place.

**Rejected.** A stream of samples: nobody has asked for it, and it needs a thread of the program. The kind of file as an argument: then every server needs to know them all. `record` that gives a `Media?`: a person who has said no needs other words than one without a microphone. An app-wide permission service: the question belongs to the press that needs it.
