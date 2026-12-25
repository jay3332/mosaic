# Chapters 12 and 13, text and input: where the program does something else

Two readers compared chapters 12 and 13 of the specification with the checker, the interpreter, the layout and the painter, one of them sentence by sentence, the other one with programs that try to break it. A third one tried to refute each finding, joined those that say the same, and refuted 2. **What stands here is what was left: 89 findings.** On 25 December 2026 all of them ran once more with `ab4539ea`, and what stands below is what came out. Two exceptions: 10 need a finger, the clipboard or another system, and only ran with a driver that is older (see below), and 12-13.54 is by reading. Two are left out because they stand in other files: 12-13.55, a layer in a layer, is 11.46 and 9-10.45, and 12-13.64, a `set` that does nothing for a `Span`, is 9-10.43.

*Serious* means that a program is accepted, and then does or shows something wrong. It is *normal* if only rare programs get there or little is wrong, if a right program has no way out, or if a fix leads into the next error or changes what was meant. *Small* are messages, rare cases, and sentences of the specification where the program is right and the sentence isn't. No correction was tried, so how many lines one takes is an estimate.

Under each heading stand the crate and the place in the code, the sentence of the specification, a program with its command, what happens, what should happen, and a correction. In what a test prints, `left` is what the program gives and `right` what the test wants. **Where the crate is `spec`, the program is right.** If its test fails, it wants what the chapter says today, and has to be turned around with the sentence.

Names such as `c/go_key.mos` are programs in [`chapter-12-13-programs.txt`](chapter-12-13-programs.txt), whose first lines say how to unpack it. Line numbers are those of `ab4539ea` too. Files such as `13-input.typ` are in `spec/src/chapters`, and `additions.md` 9 is part 9 of `docs/design/additions.md`. Numbers such as 9-10.43 are findings in the files of those chapters.

**The driver.** Tests have one pointer and no fingers, and can't see what is copied. So the commands of 12-13.7, 12-13.19, 12-13.34, 12-13.35, 12-13.37, 12-13.43, 12-13.46, 12-13.47, 12-13.50, 12-13.65, 12-13.69, 12-13.73 use a small program, `driver/main.rs`, which is in the programs file too: it gives the component `App` of a file raw input, one step after the other, and prints beside each step what the program prints. `driver help` lists the steps. It was built with `dcc1c2a2`. By reading, three lines have to change for `ab4539ea`: `setup.look.rtl = Some(true)`, and `over: None` in both `Input::Compose`. The files that these findings name are the same in both states, but for one line in crates/mosaic_interp/src/runtime/events.rs that has nothing to do with them.

| | Serious | Normal | Small |
| --- | --- | --- | --- |
| `spec` |  | **2**: 14, 17 | **34**: 19 to 27, 36 to 50, 52 to 54, 68 to 74 |
| `mosaic_check` | **3**: 1, 3, 63 | **8**: 8, 9, 16, 30, 33, 56, 67, 82 | **12**: 10, 12, 28, 29, 31, 83 to 89 |
| `mosaic_scene` | **4**: 2, 32, 57, 62 | **7**: 13, 34, 35, 58, 61, 65, 66 | **5**: 15, 51, 80, 90, 91 |
| `mosaic_text` | **1**: 59 | **1**: 60 | **4**: 76 to 79 |
| `mosaic_interp` | **1**: 4 | **2**: 5, 6 | **1**: 7 |
| `mosaic_syntax` |  | **1**: 81 | **1**: 11 |
| `std` |  | **1**: 18 | **1**: 75 |

In this table and the next one, 9 is 12-13.9. A finding stands once, where most of its correction belongs. These have a sentence for the specification as well: 1, 2, 6, 7, 13, 16, 33 to 35, 51, 57, 61, 62, 80.

Files where three findings or more meet that need other code, so that whoever changes one of them can take the others along:

| File | Here | In other chapters |
| --- | --- | --- |
| `crates/mosaic_check/src/body/view/args.rs` | 82 to 84, 86 | 9-10.49, 9-10.80, 9-10.84, 9-10.86 |
| `crates/mosaic_check/src/comps/rules/labels.rs` | 33, 56, 82, 88 | 7-8.1 |
| `crates/mosaic_check/src/body/view/text.rs` | 63, 84, 88 | 9-10.43 |
| `crates/mosaic_interp/src/runtime/events.rs` | 4, 6, 7 | 9-10.5, 9-10.22, 9-10.44 |
| `crates/mosaic_scene/src/edit/field.rs` | 61, 62, 80 | 9-10.24 |
| `crates/mosaic_scene/src/input/hit.rs` | 32, 34, 51 |  |
| `crates/mosaic_scene/src/input/press.rs` | 2, 34, 35 |  |
| `crates/mosaic_text/src/paragraph/lines.rs` | 59, 76, 77 |  |
| `std/core/style.mos` | 56, 62, 75 |  |

## Serious

### 12-13.1 A key that a gesture answers with `go` also clicks the view, or closes the dialog around it

`mosaic_check`. crates/mosaic_check/src/body/gesture.rs:79-82 (`Const::Bool(false)`), crates/mosaic_check/src/body/view/answer.rs:145-178 (`go` isn't an answer)

13-input.typ:292, Gestures, `go`: "A handler for `key` that is left in this way has used the key."

```mosaic
gesture Opens {
  when closed {
    on key(k) {
      if k.is(.enter) { go open }
      return false
    }
  }
  when open {}
}
export component App {
  state clicks = 0
  Box(label: "box", use Opens(), on click => clicks += 1) { Text("$clicks", id: "clicks") }
}
test "a key that is left with go is used" {
  let view = render App()
  view.find(.button).focus()
  view.press(.enter)
  expect view.by_id("clicks").text == "0"
}
```

`mosaic test c/go_key.mos`.

**Happens.** left "1", right "0": the gesture goes to `open`, and the same Enter clicks the view too. In the same way, a gesture that ends its mode with Escape also closes the dialog around it (c/go_escape.mos). `check` says nothing.

**Should.** The key is used. The code is wrong: the sentence is newer, and with `false` no handler could change the phase and use the key, because `go` leaves it.

**Correction.** `true` instead of `false`, and a `go` counts like a `return` for `function.missing_return`; about 5 lines, and the case "keys" in crates/mosaic_check/tests/cases/gestures.txt and `Page` in crates/mosaic_check/tests/lowered.txt. Sentence in 13-input.typ:171: "If there is such a `return`, or a `go`, the end of the block gives `false`."

### 12-13.2 A press that disables its own view never ends for those who heard it begin: a gesture stays in its phase, and a drag never ends

`mosaic_scene`. crates/mosaic_scene/src/input/press.rs:396-401 (`is_path_off`), 568-575 (`raise_cancel`), 625-628 (`drag_data`)

13-input.typ:299, Phases: "so that a gesture never waits for a press that is gone", and 13-input.typ:18, Events: "If a view in the chain, or one around the layer, is `disabled` or became `inert` during the press, then no view in the chain gets"

```mosaic
gesture Hold {
  event down()
  event up()
  when idle {
    on pointer_down {
      down()
      go held
    }
  }
  when held {
    on pointer_up {
      up()
      go idle
    }
  }
}
export component App {
  state busy = false
  state log = ""
  Column {
    Box(id: "card", size: 40px, disabled: busy, use Hold(on down { log += "down "; busy = true }, on up => log += "up "))
    Button(on click => busy = false) { "ready" }
    Text(log, id: "log")
  }
}
test "each press begins with down" {
  let view = render App()
  view.by_id("card").click()
  view.find(.button).click()
  view.by_id("card").click()
  expect view.by_id("log").text == "down down "
}
```

`mosaic test c/gone_press.mos`.

**Happens.** left "down up ", right "down down ". The press turns its own view off, and then the gesture hears neither `pointer_up` nor `pointer_cancel`. It stays in `held`, so the next press does nothing. A `drag` never ends either (c/gone_drag.mos): its last phase is "moved", and neither `.ended` nor `.cancelled` comes. A button that disables itself while it saves is the usual case.

**Should.** Who has heard the beginning also hears the end. As soon as something in the chain is disabled or inert during a press, the press is taken: `pointer_cancel` for all that got `pointer_down`, `.cancelled` for the drag, and nothing after that. The code and the sentence change.

**Correction.** At the end of a turn, look at the chains of the presses that go on; about 20 lines and a test for each of both. Sentence in *Events*: "If that happens during a press, the views that got `pointer_down` first get `pointer_cancel`, and a drag gets `.cancelled`."

### 12-13.3 `on key(k) => k.is(.enter) && await ask()` is accepted, and the answer is lost

`mosaic_check`. crates/mosaic_check/src/body/view/handler.rs:231-243 (`answers_later` only sees an `await` that is the whole expression)

13-input.typ:172, Keyboard: "A handler that contains `await` can't give a value, so it doesn't use the key"

```mosaic
async func ask() -> bool = true
export component App {
  state log = ""
  Column(on key(_) { log += "around "; return false }) {
    Box(id: "box", focusable: true, size: 40px, on key(k) => k.is(.enter) && await ask())
    Text(log, id: "log")
  }
}
test "the answer counts" {
  let view = render App()
  view.by_id("box").focus()
  view.press(.enter)
  expect view.by_id("log").text == ""
}
```

`mosaic test c/await_inside.mos`.

**Happens.** `check` has no problems. The test: left "around ", right "": the key goes on to the view around, although `ask()` gives `true`. `!await ask()` is silent too, and `if await ask() { true } else { false }` only gets `statement.unused`.

**Should.** `async.no_wait`, as `on key(k) => await ask()` gets it.

**Correction.** Report the first `await` whenever the expression after `=>` is a `bool`, or an `if` or `match` with such ends; about 10 lines and four cases.

### 12-13.4 `claim()` can take a press that ended on a disabled button, and then the next click is lost

`mosaic_interp`. crates/mosaic_interp/src/runtime/events.rs:145-150 (`is_old` also asks for `is_over`)

13-input.typ:305, Claiming a press: "every press that began in the view of the gesture, isn't over, and hasn't been claimed"

```mosaic
gesture Grab {
  when idle { on hover => claim() }
}
export component App {
  state clicks = 0
  Row(label: "row", on click => clicks += 1, use Grab()) {
    Button(disabled: true, on click {}) { "off" }
    Text("$clicks", id: "clicks")
  }
}
test "the next click counts" {
  let view = render App()
  view.find(.button, "off").drag(by: Point(0px, 200px))
  view.by_id("clicks").click()
  expect view.by_id("clicks").text == "1"
}
```

`mosaic test c/claim_stays.mos`.

**Happens.** left "0", right "1": the click on the row is lost. The press before it began on the disabled button, and `claim()` took it. Nothing in such a chain hears of its end, so the interpreter still remembers it as claimed, and the next press of the mouse counts as the same one.

**Should.** A press that is over can't be claimed. A new `pointer_down` of a pointer ends what is remembered of the one before.

**Correction.** Forget every press of the same pointer there; 1 line and a test.

### 12-13.32 `inert: true` on a modal dialog opens the page behind it to Tab, Enter and the mouse

`mosaic_scene`. crates/mosaic_scene/src/input/hit.rs:87-92 (`is_only_seen` begins with the layer itself), crates/mosaic_scene/src/input/focus.rs:244-251 (`front_modal`), crates/mosaic_scene/src/access/walk.rs:265-270 (`front`)

13-input.typ:71, Inert views: "it is never hit, never has the focus, and isn't in the tree for assistive technology", for a modal `Layer` that is `inert` itself

```mosaic
export component App {
  state log = ""
  Column {
    Button(id: "page", on click => log = "page") { "Delete everything" }
    Text(log, id: "log")
    Layer(anchor: .window, modal: true, inert: true) { "Saving" }
  }
}

test "nobody can use what is behind a dialog that saves" {
  let view = render App() at (300px, 300px)
  view.press(.tab)
  view.press(.enter)
  expect view.by_id("log").text == ""
}
```

`mosaic test c/inert_dialog.mos`.

**Happens.** left "page", right "": with `inert: true` on the dialog, Tab and Enter use the page behind it, and so does the mouse (c/inert_layer.mos). For assistive technology and for `tree`, the page is still taken out (c/inert_layer2.mos: the button that has the focus isn't found). So `inert: saving` on a dialog, the usual way to stop a second press, opens the page behind it.

**Should.** The layer is modal and shown, so nothing behind it can be used. Hit testing leaves out layers that "are attached to something `inert`": this one isn't. Seeing and using have to agree.

**Correction.** Both functions of the input look at `inert` only around the layer. What is in an `inert` layer is still never hit, and a modal one is hit itself; about 8 lines and a test. No test wants what happens now.

### 12-13.57 A link in a `Text` that has the keyboard focus shows no ring

`mosaic_scene`. crates/mosaic_scene/src/paint.rs:233 (a `Span` is left out), 605-629 (`ring`)

13-input.typ:277, Focus: "While a view is `focus_visible`, a ring is painted around it", for a link in a `Text`

```mosaic
export component App {
  Text(pad: 20px) { "See the " Span(text: "terms", href: "https://example.com/") }
}
```

`mosaic tree c/span_ring.mos --after 'press tab'; mosaic render c/span_ring.mos --size 200x64 --scale 4 --after 'press tab'`.

**Happens.** `mosaic render --after 'press tab'` paints the same picture as without the key: "terms" has the focus, as `tree` says, and nothing shows it. Who uses the keyboard can't see which of several links in a text Enter would follow. Neither `check` nor the notes of `tree` say it.

**Should.** A ring around the letters, one on each line that they are on. A browser draws one there. docs/work/local/pages.md on `local/pages-2` names the same gap for others to close.

**Correction.** `span_bounds` in crates/mosaic_scene/src/access/walk.rs:352-384 finds the letters already; about 30 lines and a picture as test. Sentence: "For a `Span`, it goes around its letters on each line."

### 12-13.59 In a wrapped field with Hebrew and English, Left goes round and never reaches the start

`mosaic_text`. crates/mosaic_text/src/paragraph/lines.rs:114 (`rtl: self.rtl()`), 870-878 (spaces at the end get the direction of the paragraph as `level` only), crates/mosaic_text/src/paragraph/edit.rs:73-79 (`cells` goes by `rtl`)

12-text.typ:214, Editing, table: "one cluster, as seen on the screen": Left in a wrapped text of both directions

```mosaic
export component App {
  state x = "ab \u{5d0}\u{5d1} 12"
  TextInput(label: "a", value: bind x, multiline: true, width: 40px, font: raw Font(family: "system_mono", size: 10px, line: 20px))
}

test "Left leads from the end to the start" {
  let view = render App()
  view.press(.tab)
  view.press(.end, Modifiers(control: true))
  for _ in 1..20 { view.press(.left) }
  view.type("|")
  expect view.find(.text_field, "a").value == "|ab \u{5d0}\u{5d1} 12"
}
```

`mosaic test c/bidi_left.mos`.

**Happens.** left "ab אב |12", right "|ab אב 12": after 20 times Left from the end, the caret still goes round in the second half. The start of the text can't be reached with Left. With the usual font, an English sentence with two Hebrew words and widths from 60 to 400px in steps of 4px, it happens at 19 of 86 widths (c/stuck.py).

**Should.** Left visits every place once, as in a text without a break: the test `moving_right_visits_every_place_once` asserts it for one line.

**Correction.** A space at the end of a line that ends in Hebrew is drawn at the side of the paragraph, and its two sides are taken the wrong way round. `cells` goes by the direction of `level`; about 10 lines, and the test above with several lines.

### 12-13.62 `TextInput(input: .password)` shows the password, although the library says that it hides it

`mosaic_scene`. crates/mosaic_scene/src/edit/field.rs:104-122 (`shown` asks for `secure` alone), std/core/style.mos:616-624, std/ui/fields.mos:133, 158

12-text.typ:230, Secure: "is shown for each grapheme cluster, the text can't be copied or cut", and `InputKind` of the library, std/core/style.mos:616: "both hide what is typed"

```mosaic
export component App {
  state x = "secret"
  TextInput(label: "Password", value: bind x, input: .password)
}
```

`mosaic check c/password.mos; mosaic tree c/password.mos`.

**Happens.** No problems, and `TextInput "Password" value "secret"`: the password stands on the screen, can be copied, and is told to assistive technology. `mosaic docs InputKind` promises for `.password` and `.new_password`: "both hide what is typed". Only `TextField` keeps that promise, because it sets `secure` itself.

**Should.** The library's sentence is the better one: whoever writes `input: .password` means a hidden text, as in HTML.

**Correction.** Without a `secure` of its own, a `TextInput` with one of these two hides its text, and `secure: false` shows it; about 10 lines and a test. Sentence at *Secure*: "`input: .password` and `.new_password` set it, unless `secure` is given."

### 12-13.63 `Text(color: color.accent, text: "a") { "b" }` loses the text "a" without a word

`mosaic_check`. crates/mosaic_check/src/body/view/text.rs:37-41 (`given.args.first()`)

12-text.typ:178, Spans, rule `text.children`: "a `Text` has both `text` and children"

```mosaic
export component App {
  Text(color: color.accent, text: "a") { "b" }
}
```

`mosaic check c/text_lost.mos; mosaic tree c/text_lost.mos`.

**Happens.** No problems, and `Text "b"`: the text "a" is lost without a word. With `text: "a"` as the first argument there is an error.

**Should.** The same error wherever `text` stands.

**Correction.** Look at every argument that is named `text`, and at the first one if it has no name; 3 lines and a case.

## Normal

### 12-13.5 A page can't be scrolled over a gesture that has `on wheel` in only one of its phases

`mosaic_interp`. crates/mosaic_interp/src/runtime/make.rs:423-441 (`listen` notes the events of all phases), crates/mosaic_scene/src/input/wheel.rs:72-79

13-input.typ:290, Gestures: "the view has a handler for an event if one of its gestures has one in the phase that it is in"

```mosaic
gesture Zoom {
  when idle { on pointer_down => go held }
  when held {
    on wheel {}
    on pointer_up => go idle
  }
}
export component App {
  Scroll(height: 100px) { Box(id: "a", height: 500px, use Zoom()) }
}
test "the page scrolls while the gesture is idle" {
  let view = render App()
  view.by_id("a").scroll(by: Point(0px, 10px))
  expect view.by_id("a").bounds.y == -10px
}
```

`mosaic test c/wheel_phase.mos`.

**Happens.** left 0px, right -10px. In `idle` the gesture has no handler for `wheel`, and the page still can't be scrolled over it: the view counts as one that takes the wheel in every phase.

**Should.** In a phase without `on wheel`, the `Scroll` around it moves.

**Correction.** A handler for `wheel` will be able to answer with a `bool` (docs/work/board.md, row `space`). With that, a gesture without a handler in its phase answers `false`; about 5 lines and a test.

### 12-13.6 `focus.to` in a gesture never finds a view

`mosaic_interp`. crates/mosaic_interp/src/runtime/events.rs:345-356 (`request_focus`)

13-input.typ:267, Focus: "that has this `id` and belongs to the component that calls", and 13-input.typ:287, Gestures: "`consume` finds the contexts and services that a component in the place of the view would find"

```mosaic
gesture Next {
  consume focus
  when idle { on pointer_up => focus.to("next") }
}
export component App {
  Column {
    Box(id: "a", size: 40px, use Next())
    Button(id: "next", on click {}) { "Next" }
  }
}
test "the gesture moves the focus" {
  let view = render App()
  view.by_id("a").click()
  expect view.by_id("next").focused
}
```

`mosaic test c/focus_in_gesture.mos`.

**Happens.** Nothing gets the focus, and nothing says so. The same call in a handler of the view works. The gesture itself counts as the component that calls, and it has no views.

**Should.** It finds the views of the component in which `use Next()` stands. (With `additions.md` 19, it goes on to the components around that one.)

**Correction.** For a gesture, take the component that its view belongs to; about 5 lines and a test. Sentence: "In a gesture, this is the component that attaches it."

### 12-13.8 The certain fix for `claim` without parentheses writes a function that nobody calls

`mosaic_check`. crates/mosaic_check/src/body/gesture.rs:152-158 (`want` is unknown here and counts as an action)

13-input.typ:315, Gestures, rule `gesture.claim`: "`claim` is used outside of a gesture, or for something else than a call."

```mosaic
gesture Hold {
  when idle { on pointer_down { claim; go held } }
  when held { on pointer_up => go idle }
}
export component App { Box(use Hold()) }
```

`mosaic check c/claim_word.mos; mosaic fix c/claim_word.mos; mosaic check c/claim_word.mos`.

**Happens.** The certain fix writes `() => claim(); go held`. What is left is a warning, `statement.unused`, whose proposal is right at last: until somebody follows it, the gesture never claims anything. For `on pointer_down => claim` (c/claim_word2.mos), `mosaic fix` says that it repairs 1 and changes nothing.

**Should.** As a statement or as the whole of a handler, the fix is `claim()`. The lambda is only right where a function is expected.

**Correction.** Without an expected type, write `claim()`; about 5 lines and two cases.

### 12-13.9 For `on pointer_leave` in a gesture the proposal is `pointer_move`, which does something else

`mosaic_check`. crates/mosaic_check/src/comps/gesture.rs:268-286 (`meant`, then `similar`)

13-input.typ:313, Gestures, rule `gesture.handler`: "A phase has a handler for another event than those above"

```mosaic
gesture Hold {
  when idle { on pointer_down => go held }
  when held { on pointer_leave => go idle }
}

export component App {
  Box(use Hold())
}
```

`mosaic check c/leave_in_gesture.mos; mosaic fix --all c/leave_in_gesture.mos; mosaic check c/leave_in_gesture.mos`.

**Happens.** It proposes `pointer_move`. After `fix --all` there are no problems, and the gesture ends with the first movement instead of when the pointer leaves.

**Should.** It names what is meant: `on hover(inside) { if !inside { go idle } }`. Outside of gestures it does so for `on mouse_enter`.

**Correction.** Take `pointer_leave`, `pointer_enter`, `mouse_leave` and the like into `meant`, with a note instead of a new name; about 8 lines and a case.

### 12-13.13 End in a `lazy` list goes to the last item that exists by then, not to the last one

`mosaic_scene`. crates/mosaic_scene/src/input/order.rs:64-117 (`stops_in`), 236-278 (`focus_in_group`), crates/mosaic_scene/src/lazy.rs:539-548 (`ask_for_items`), 648 (`held_items`)

13-input.typ:264, Focus groups: "Home and End go to the first and the last", in a list with `lazy`

```mosaic
export component App {
  Scroll(height: 100px) {
    Column(lazy: true, focus_group: .vertical) {
      for i in 1..100 { Box(id: "$i", label: "$i", focusable: true, height: 40px) }
    }
  }
}

test "End goes to the last" {
  let view = render App()
  view.press(.tab)
  view.press(.end)
  expect view.by_id("100").focused
}
```

`mosaic test c/lazy_end.mos`.

**Happens.** `there is no view with the id "100"`: 14 of the 100 items are made, and End goes to item 8, the last one that exists by then. Shift Tab from behind such a list stops at an item in its middle in the same way (c/lazy_tab.mos).

**Should.** The last item gets the focus. 09-views.typ:164 says that "The list is laid out as if all items existed", and docs/design/cores.md:776 wants these keys to reach rows "that don't exist yet". The specification says nothing about both together.

**Correction.** Ask the list for the item that the key leads to, hold it, and give it the focus when it is there; about 60 lines, together with what `additions.md` 9, rule 4, needs anyway. Sentence: "The items of a `lazy` list are all there for this."

### 12-13.14 A group in a group is a stop of its own, and the chapter says that both are one

`spec`. crates/mosaic_scene/src/input/order.rs:64-117 (`stops_in`), std/ui/lists.mos:148-149

13-input.typ:256, Focus groups: "A view with `focus_group` and what is inside form one stop."

```mosaic
export component App {
  Column {
    Row(focus_group: .horizontal) {
      Button(id: "a", on click {}) { "a" }
      Row(focus_group: .horizontal) {
        Button(id: "b", on click {}) { "b" }
      }
      Button(id: "c", on click {}) { "c" }
    }
    Button(id: "after", on click {}) { "after" }
  }
}

test "a view with focus_group and what is inside form one stop" {
  let view = render App()
  view.press(.tab)
  view.press(.tab)
  expect view.by_id("after").focused
}

test "the group inside is one of the stops that would be in it otherwise" {
  let view = render App()
  view.press(.tab)
  view.press(.right)
  expect view.by_id("b").focused
}
```

`mosaic test c/group_in_group.mos`.

**Happens.** Both tests fail: Tab goes from `a` to `b` and not to `after`, and Right goes from `a` to `c`, past `b`. A view with `focus_group` that can have the focus itself is a stop of its own before its items (c/group_itself.mos).

**Should.** So it is meant: the test `groups_in_groups` in crates/mosaic_scene/src/tests/input/focus.rs and `ChoiceRow` of the library (arrows from row to row, Tab to the buttons in one) rely on it. The sentences say something else twice.

**Correction.** Sentences: "A group in a group is a stop of its own, and the arrows of the outer one pass it by. A view with `focus_group` that can have the focus itself isn't one of its items: it is a stop before them, or an item of the group around it."

### 12-13.16 `on click` and `href` of a `TextInput` do nothing, and nothing says so

`mosaic_check`. crates/mosaic_scene/src/input/mod.rs:307-309 (`can_click`)

13-input.typ:124, Clicks and controls: "`click` also runs when the control has the focus and Enter or Space goes down", at a `TextInput`

```mosaic
export component App {
  state name = ""
  state log = ""
  Column {
    TextInput(label: "Name", value: bind name, on click => log += "click", href: "/x")
    Text(log, id: "log")
  }
}

test "a press" {
  let view = render App()
  view.find(.text_field, "Name").click()
  expect view.by_id("log").text == "click"
}
```

`mosaic check c/field_click.mos; mosaic test c/field_click.mos`.

**Happens.** No problems, and then left "", right "click". A `TextInput` is never clicked, neither by the mouse nor by a key, and its `href` is never followed. Nothing says so.

**Should.** Right in the scene: a press there places the caret, and Enter submits. The checker should say it, because `on click` at a field is usual in HTML, to select everything.

**Correction.** A warning at `on click`, `on double_click` and `href` of a `TextInput`, with `on focus` or `on pointer_down` as the way out; about 15 lines, a code and a case. Sentence in *Clicks and controls*: "A `TextInput` gets no `click` and follows no `href`."

### 12-13.17 The table of keys says that arrows only move the focus in `RadioGroup`, `Segments` and `Rating`, and they choose

`spec`. std/ui/fields.mos:558-577, 657-691 (`by_arrow`), std/ui/panes.mos:826-834

13-input.typ:227, What built-in controls do, table: "Arrows: move the focus. Enter or Space: choose", and the note, 13-input.typ:236: "Here the focus moves alone, because choosing can load a page."

```mosaic
export component App {
  state radio: string? = "one"
  state part: string? = "left"
  state tab = "first"
  state stars = 2
  Column {
    RadioGroup("Radio", options: ["one", "two"], name: x => x, value: bind radio)
    Segments("Part", options: ["left", "right"], name: x => x, value: bind part)
    Tabs("Tab", options: ["first", "second"], name: x => x, value: bind tab) { "Page" }
    Rating(value: bind stars)
    Text("${radio ?? "-"} ${part ?? "-"} $tab $stars", id: "log")
  }
}

test "arrows move the focus alone" {
  let view = render App()
  view.press(.tab)
  view.press(.down)
  view.press(.tab)
  view.press(.right)
  view.press(.tab)
  view.press(.right)
  view.press(.tab)
  view.press(.right)
  expect view.by_id("log").text == "one left first 2"
}

test "Up in Rating too" {
  let view = render App()
  for _ in 1..4 { view.press(.tab) }
  view.press(.up)
  expect view.by_id("log").text == "one left first 2"
}
```

`mosaic test c/arrows_choose.mos`.

**Happens.** left "two right first 2" and "one left first 3": the arrows choose in `RadioGroup` and `Segments`, and Up gives one star more in `Rating`, where Left and Right move the focus alone. Only `Tabs` does what the table says.

**Should.** So it was decided: docs/work/local/look.md:54 says "The arrow keys choose in `RadioGroup` and `Segments`. Before, they only moved the focus." The table is older.

**Correction.** Three rows: `RadioGroup`, `Segments`: "Arrows: choose the next or the previous one". `Tabs`: as now. `Rating`: "Left, Right: move the focus. Up, Down: one star more or less. Enter or Space: choose". And the note: "Only `Tabs` waits for Enter, because a tab can load a page."

### 12-13.18 `RadioGroup` and `Segments` send `change` twice for one click after an arrow key that did nothing

`std`. std/ui/fields.mos:558-577 (`RadioGroup`), 657-691 (`Segments`)

`RadioGroup` and `Segments` of the library, no sentence of the specification

```mosaic
export component App {
  state size: string? = none
  state log = ""
  Column {
    RadioGroup("Size", options: ["S", "M"], name: x => x, value: size, on change(v) {
      size = v
      log += v
    })
    Text(log, id: "log")
  }
}

test "one click sends change once" {
  let view = render App()
  view.press(.tab)
  // The group is vertical, so this key does nothing.
  view.press(.right)
  view.find(.radio, "M").click()
  expect view.by_id("log").text == "M"
}
```

`mosaic test c/change_twice.mos`.

**Happens.** left "MM", right "M". Right does nothing in a vertical group, but it is remembered as "an arrow key is about to move the focus". The next press gives the focus to "M", which chooses it, and the click chooses it again. `Segments` has the same with Up and Down (c/segments_twice.mos).

**Should.** One click sends `change` once.

**Correction.** Look only at the arrows of the group's axis, and forget them with `on pointer_down => by_arrow = false` at the group; about 4 lines and a test.

### 12-13.30 `k.shortcut("Cmd+S")` is accepted and never true

`mosaic_check`. crates/mosaic_check/src/body/shortcuts.rs:206 (`shortcut_given`), called in crates/mosaic_check/src/body/call.rs only where a `Shortcut` is made

13-input.typ:200, Keyboard: "So `"s"` is the same key with and without Shift", and the rule `shortcut.text`, 13-input.typ:215

```mosaic
export component App {
  state saved = 0
  Column {
    Box(id: "box", label: "a", focusable: true, on key(k) {
      if !k.shortcut("Cmd+S") { return false }
      saved += 1
      return true
    })
    Text("$saved", id: "saved")
  }
}

test "the shortcut saves" {
  let view = render App()
  view.press(.tab)
  view.shortcut("s")
  expect view.by_id("saved").text == "1"
}
```

`mosaic check c/shortcut_text.mos; mosaic test c/shortcut_text.mos`.

**Happens.** No problems, and left "0", right "1": `k.shortcut("Cmd+S")` can never be true. The same for "ctrl+s", "⌘S" and "Enter". `Shortcut("Cmd+S")` gets `shortcut.text` and a certain fix.

**Should.** The same message and fix: `k.shortcut("s")`. (`k.shortcut("S")` is no mistake: it holds with Shift.)

**Correction.** Call it for `Key.shortcut` too, for texts with more than one character; about 10 lines and a case.

### 12-13.33 `check` takes the text of a tooltip, or the label of a field inside, for the name of a button

`mosaic_check`. crates/mosaic_check/src/comps/rules/labels.rs:305-333 (`view`, `node`), against crates/mosaic_scene/src/access/walk.rs:66-108 (`texts`)

13-input.typ:110, rule `access.no_label`: "A control has no name: neither a `label` nor text inside."

```mosaic
export component App {
  state clicks = 0
  state name = ""
  Column {
    Box(size: 24px, on click => clicks += 1) {
      Icon(.trash)
      Layer(anchor: .above, hover_only: true) { Text("Delete") }
    }
    Box(on click => clicks += 1) { TextInput(label: "Name", value: bind name) }
    Box(on click => clicks += 1) { Box(role: .image, label: "Dog", size: 24px) }
  }
}
```

`mosaic check c/no_name.mos; mosaic tree c/no_name.mos`.

**Happens.** In `tree`, none of the three buttons has a name, and there is a note for two of them. `check` only says that nobody hears the label "Dog". For it, the text of the tooltip, the `label` of the `TextInput` and "Dog" are names. So a button with only a picture and a tooltip passes, and whoever listens never hears what it does.

**Should.** The rule of the scene for both: what is in a layer is no name, and the `label` of something inside is only one if that is an `Image` or an `Icon`.

**Correction.** In `labels.rs`, skip layers, and take the `label` of a child only from `Image` and `Icon`; about 6 lines and three cases. Sentence behind the rule: "What is in a layer isn't the name of what the layer is attached to."

### 12-13.34 Under a `scale`, `offset` of a drag counts in other coordinates than `position`, so what is dragged doesn't stay under the pointer

`mosaic_scene`. crates/mosaic_scene/src/input/hit.rs:219-225 (`movement` is that of the window), crates/mosaic_scene/src/input/press.rs:625-647 (`drag_data`)

13-input.typ:42, Events: "Positions in `Pointer` and `Drag` are in the coordinates of the view that gets the event, from its top start corner, with its transforms undone"

```mosaic
export component App {
  state x = 0px
  Box(scale: 0.5, transform_origin: .top_start) {
    Box(id: "card", size: 100px, offset_x: x, on drag(d) => x = d.offset.x)
  }
}

test "the card stays under the pointer" {
  let view = render App() at (400px, 200px)
  let before = view.by_id("card").bounds.x
  view.by_id("card").drag(Point(100px, 0px))
  expect view.by_id("card").bounds.x == before + 100px
}
```

`mosaic test c/drag_scaled.mos; mosaic test c/drag_scaled2.mos; driver c/scroll_scaled.mos --size 300x300 -c 'down 10,90 touch;move 10,70 touch;move 10,50 touch;up 10,50 touch;tree'`.

**Happens.** left 50px, right 100px: under a view with `scale: 0.5`, a card that follows `d.offset` goes half as far as the pointer. In c/drag_scaled2.mos, `position - start` is 40px and `offset` is 20px: two scales in one value. A `Scroll` in a scaled view follows a finger at the wrong speed for the same reason: in c/scroll_scaled.mos, the finger goes 30px after the press is claimed, and the content 15px.

**Should.** `offset`, `delta` and `velocity` are in the coordinates in which the view's `offset_x` counts, those of the view around it. Then `offset_x: x + d.offset.x`, the pattern of the language, is right under every transform.

**Correction.** Turn the movement back with the transforms around the view; about 20 lines and a test beside `transforms_are_undone`. Sentence: "`offset`, `delta` and `velocity` are in the coordinates of the view around it, so that a view whose `offset_x` and `offset_y` follow them stays under the pointer."

### 12-13.35 A long press and the secondary button close no layer, so two menus stand open side by side

`mosaic_scene`. crates/mosaic_scene/src/input/press.rs:307 (`!press.long`), 242-245 (the secondary button), 719-740 (`hold_presses`)

13-input.typ:130, Closing layers: "A press with the primary button or a finger that isn't claimed also closes layers", after a `long_press`

```mosaic
export component App {
  state open = true
  Column {
    Box(id: "a", label: "a", size: 40px, on long_press {})
    Box { if open { Layer(anchor: .window_bottom, on dismiss => open = false) { Text("Menu") } } }
    Text("$open", id: "log")
  }
}

test "a press outside that nobody has claimed closes the layer" {
  let view = render App() at (300px, 300px)
  view.by_id("a").drag(Point(0px, 0px), over: 600ms)
  expect view.by_id("log").text == "false"
}
```

`mosaic test c/long_press_layer.mos; driver c/two_menus.mos --size 400x300 -c 'down 10,10 touch;wait 600;up 10,10 touch;down 80,10 touch;wait 600;up 80,10 touch;tree'; driver c/two_menus.mos --size 400x300 -c 'down 10,10 secondary;up 10,10 secondary;down 80,10 secondary;up 80,10 secondary;tree'`.

**Happens.** left "true", right "false": a press that has become a `long_press` closes nothing. In c/two_menus.mos, two long presses with a finger open two menus side by side, and so do two clicks with the secondary button, which the sentence leaves out.

**Should.** One menu at a time. The layers close when the long press happens, before its handler runs, so that a menu that it opens stays. The same for the secondary button, before `context_menu`.

**Correction.** Call `close_layers` before both events are raised; about 15 lines and two tests. Sentence: "A press with the secondary button or a `long_press` closes them before its handler runs."

### 12-13.56 A control with `label: .decorative` can be reached with Tab, and assistive technology doesn't know of it

`mosaic_check`. crates/mosaic_check/src/comps/rules/labels.rs:387 (what is decorative is left out), std/core/style.mos:67

13-input.typ:108 and 110, Clicks and controls, rule `access.no_label`: `label: .decorative` on a control

```mosaic
export component App {
  state count = 0
  Column {
    Box(id: "a", size: 24px, label: .decorative, on click => count += 1)
    Text("$count", id: "log")
  }
}

test "Tab goes to something that nobody hears of" {
  let view = render App()
  view.press(.tab)
  view.press(.enter)
  expect view.by_id("log").text == "0"
}
```

`mosaic check c/decorative.mos; mosaic test c/decorative.mos`.

**Happens.** No problems, and left "1", right "0": Tab stops there and Enter clicks it, and assistive technology has never heard of it. Whoever listens is on something without a name and without a role.

**Should.** An error: a control is never decorative. Checkers for HTML report `aria-hidden` on something that can have the focus in the same way.

**Correction.** `access.no_label` also for `.decorative` on a control or on something `focusable`; about 5 lines and two cases.

### 12-13.58 A link in a long text isn't scrolled into sight when it gets the focus, and a test can't click it

`mosaic_scene`. crates/mosaic_scene/src/input/wheel.rs:295-314 (`reveal` takes `box_of`, the box of the whole `Text`), crates/mosaic_interp/src/testing/hands.rs:100-112, crates/mosaic_interp/src/testing/tree.rs:100-107

13-input.typ:280, Focus: "When a view gets the focus by a key or from code, every `Scroll` around it moves as little as needed to show all of it"

```mosaic
export component App {
  state log = ""
  Column {
    Scroll(height: 100px, on scroll(p) => log = "${p.offset.y}") {
      Text {
        for i in 1..20 { "line $i\n" }
        Span(text: "terms", on click => log += " click")
      }
    }
    Text(log, id: "log")
  }
}

test "the link with the focus is scrolled into sight" {
  let view = render App()
  view.press(.tab)
  expect view.find(.button, "terms").focused
  expect view.by_id("log").text != ""
}

test "a test clicks it, as it clicks a button that is out of sight" {
  let view = render App()
  view.find(.button, "terms").click()
  expect view.by_id("log").text != ""
}
```

`mosaic test c/span_far.mos`.

**Happens.** The first test: the link in the 21st line has the focus, and the `Scroll` hasn't moved. The second: `the button "terms" has no size, so nothing of it can be reached`. It is only scrolled out, and a `Button` in its place is scrolled into sight.

**Should.** The letters of the `Span` count for both, as they do for assistive technology and for hits.

**Correction.** `reveal` takes the rectangle of the letters, and tests go through it; about 15 lines and a test.

### 12-13.60 In a narrow field, Right skips the start of the next line

`mosaic_text`. crates/mosaic_text/src/paragraph/edit.rs:169-176 (`keep_inside`), 491-545 (`sideways`)

12-text.typ:208, Caret and selection: "a caret moves over a whole cluster", "otherwise the start of the next line"

```mosaic
export component App {
  state x = "ab cd"
  TextInput(label: "a", value: bind x, multiline: true, width: 12px, font: raw Font(family: "system_mono", size: 10px, line: 20px))
}

test "three times Right" {
  let view = render App()
  view.press(.tab)
  view.press(.home, Modifiers(control: true))
  for _ in 1..3 { view.press(.right) }
  view.type("|")
  expect view.find(.text_field, "a").value == "ab |cd"
}
```

`mosaic test c/right_skips.mos`.

**Happens.** left "ab c|d", right "ab |cd": three times Right goes over four characters. The space hangs out of the box, both of its sides are drawn at the edge, and the start of the next line is skipped.

**Should.** Right visits the start of "cd". In a narrow field, one can't get there with the arrows now, only from the other side.

**Correction.** Compare places before they are kept inside, and go to the start of the next line before going beyond it; about 10 lines and a test.

### 12-13.61 If the program changes a text of which a part is selected, the selection can grow to all of it

`mosaic_scene`. crates/mosaic_scene/src/edit/field.rs:269-305 (`set_value`, `moved`)

12-text.typ:202, Editing: "`value` can be changed at any time", with a selection

```mosaic
export component App {
  state x = "1234"
  TextInput(label: "a", value: bind x, on key(k) {
    if k.is(.f1) { x = "abcd"; return true }
    return false
  })
}

test "a new text leaves the caret behind the change" {
  let view = render App()
  view.press(.tab)
  view.press(.home)
  view.press(.right, Modifiers(shift: true))
  view.press(.f1)
  view.type("|")
  expect view.find(.text_field, "a").value == "abcd|"
}
```

`mosaic test c/selection_grows.mos`.

**Happens.** left "|", right "abcd|": one of four letters was selected, the program set another text, and now all of it is selected. The next letter replaces everything. A field for money that writes its number in another way does this.

**Should.** The comment in the code: "What is selected doesn't grow." The chapter says nothing.

**Correction.** A selection with an end in the part that has changed becomes a caret at the end of this part, as the test `values_from_the_program` has it for a caret; about 3 lines and a test. Sentence in *Editing*: "If the program changes what is selected, nothing is selected, and the caret is behind the change."

### 12-13.65 Control A and Control C also copy text that is `inert`

`mosaic_scene`. crates/mosaic_scene/src/edit/texts.rs:49-68 (`all_around`), 97-142 (`nearest`)

13-input.typ:71, Inert views: "`inert: true` takes a view, everything in it and the layers attached to it out of all that a person can do", and copying

```mosaic
export component App {
  state typed = ""
  Column {
    Text("first", id: "first", selectable: true)
    Box(inert: true) { Text("second", selectable: true) }
    TextInput(id: "field", label: "field", value: bind typed)
  }
}
```

`driver c/inert_copy.mos --size 300x200 -c 'click 10,10;key a control;key c control;asks'`.

**Happens.** After a click on "first", Control A and Control C copy "first\nsecond": the text that is `inert` is selected too, and dragging selects it as well.

**Should.** Only "first". An inert part is there to be seen, such as a page that goes out.

**Correction.** Both leave out what is `inert`; 2 lines each, and a test.

### 12-13.66 `underline: false` of a `Span` does nothing in a `Text` that is underlined

`mosaic_scene`. crates/mosaic_scene/src/paint.rs:392-396 (`own.underline || span.underline`), crates/mosaic_scene/src/cells/mod.rs:582-583

12-text.typ:175, Spans: "A `Span` can set `color`, `font`, `underline`, `strikethrough`", to `false`

```mosaic
export component App {
  Text(underline: true) { "ab " Span(text: "cd", underline: false) " ef" }
}
```

`mosaic render c/span_no_line.mos --size 120x24 --scale 4`.

**Happens.** The line goes on under "cd", though its `Span` has `underline: false`. The value does nothing, and nothing says so.

**Should.** "What it leaves out is that of the `Text`": what it sets is its own.

**Correction.** Know whether a `Span` has set it, and then take its value; about 8 lines and a test. The other way out is a sentence: "Lines of the `Text` go through all of it."

### 12-13.67 A missing font isn't reported, and a font in the package isn't loaded

`mosaic_check`, `mosaic_interp`. crates/mosaic_check/src/codes/tests/checked.rs:12 (`NOT_YET`), crates/mosaic_interp/src/runtime.rs:199-200 (`Options::fonts`, which only tests set), crates/mosaic_rt/src/front/mod.rs:112-119

12-text.typ:38, rule `asset.font`: "`family` in a theme is a constant that is neither one of the four names nor the family of a font that comes with the program"

```mosaic
theme Mine: Base {
  font { body = Font(family: "Nowhere Sans", size: 14px, line: 20px) }
}

app Fonts {
  id = "org.example.fonts"
  title = "Fonts"
  fidelity = .exact
  theme = Mine
  window Main(title: "Fonts") { "Hello" }
}
```

`mosaic check c/font_missing.mos; mosaic tree c/own_font`.

**Happens.** No problems: nothing gives the rule. Nor is there a font "that comes with the program": in the package c/own_font with crates/mosaic_text/tests/fonts/ligatures.ttf in its folder `fonts` (its family is "Amiri"), a text in "Amiri" is as wide as one in `system` (86px for "xoxoxoxo" at 20px, and about 77px expected), without a word. The explanation of the rule says "Put the file of the font into the package".

**Should.** Fonts in the folder `fonts` of a package are loaded and go into programs, and the rule looks there. docs/work/local/site.md:753 asks where they belong, and docs/work/board.md wants an answer in the documentation. That nothing would load them isn't known.

**Correction.** First decide on the place. Then the interpreter and the builders load the files, and the checker reads the names in them; several hundred lines. Until then, the explanation must not send people there.

### 12-13.81 The certain fix for `Text("Add") on click { … }` gives the click to the column around the text

`mosaic_syntax`. crates/mosaic_syntax/src/parser/foreign/block.rs:157-233 (`claim_strays` gives it to the view around the block)

13-input.typ:108, Clicks and controls: a handler behind a view, `Text("Add") on click { … }`

```mosaic
export component App {
  state n = 0
  Column {
    Text("Add") on click { n += 1 }
    Text("$n")
  }
}
```

`mosaic check c/handler_behind.mos; mosaic fix c/handler_behind.mos; mosaic check c/handler_behind.mos`.

**Happens.** `` `on click` goes in the parentheses: `Column(on click => …)` ``, with a certain fix. After it there are no problems, and the whole column is clicked instead of the text.

**Should.** The handler stands behind `Text("Add")` on the same line, so it belongs to this view: `Text("Add", on click { … })`.

**Correction.** If a view ends right before it on the same line, put the handler into the parentheses of that one; about 10 lines and two cases.

### 12-13.82 The certain fix for `TextInput("Name", …)` makes the name a placeholder, and then the name is missing

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:345-408 (`for_another`), crates/mosaic_check/src/comps/rules/labels.rs (the note)

13-input.typ:110, Clicks and controls, rule `access.no_label`: `TextInput("Name", value: bind x)`

```mosaic
export component App {
  state x = ""
  TextInput("Name", value: bind x)
}
```

`mosaic check c/field_without_label.mos; mosaic fix c/field_without_label.mos; mosaic check c/field_without_label.mos`.

**Happens.** The certain fix names the text `placeholder`. Then `access.no_label` says "put a text inside, or say what it is with `label: "…"`". A `TextInput` can have no text inside, and a placeholder is no name.

**Should.** `label: "Name"`: that is what the first text of every field of the library is, and what the rule asks for.

**Correction.** For a `TextInput`, a text without a name is its `label`, if it has none; and the note leaves out "put a text inside" there; about 6 lines and two cases.

## Small

### 12-13.7 A `claim()` that takes the press of one finger also stops the event of another

`mosaic_interp`. crates/mosaic_interp/src/runtime/events.rs:166-179 (`claims` counts those of all presses)

13-input.typ:309, Claiming a press: "If `claim()` is called while an event is being offered, the event goes no further."

```mosaic
gesture Both {
  when idle { on pointer_up => claim() }
}
export component App {
  Box(size: 200px, on drag {}, on pointer_up(p) => print("up ${p.id}"), use Both())
}
```

`driver c/other_finger.mos --size 200x200 -c 'down 50,50 touch #1;move 80,50 touch #1;up 80,50 touch #1'; driver c/other_finger.mos --size 200x200 -c 'down 50,50 touch #1;move 80,50 touch #1;down 20,150 touch #2;up 80,50 touch #1'`.

**Happens.** After `down 50,50 touch #1;move 80,50 touch #1;up 80,50 touch #1` it prints "up 1": the press belongs to the drag, and `claim()` takes nothing. With `down 20,150 touch #2` before the `up`, nothing is printed: `claim()` takes the press of the second finger, and the event of the first one goes no further.

**Should.** Only the press that is claimed is hidden. The sentence also says that an event stops if `claim()` takes nothing, which is wrong and not so.

**Correction.** Look only at the press of the event, about 5 lines. Sentence: "If a call of `claim()` takes the press of the event that is being offered, the event goes no further."

### 12-13.10 `go(held)` only gets "there is no name `go` here"

`mosaic_check`. crates/mosaic_check/src/names.rs:75-79 (the message), crates/mosaic_check/src/body/meant.rs:36 (`report_meant`, where a proposal belongs)

13-input.typ:292, Gestures: "`go x` makes x the phase and leaves the handler, as `return` does"

```mosaic
gesture Hold {
  when idle { on pointer_down => go(held) }
  when held { on pointer_up => go idle }
}
export component App { Box(use Hold()) }
```

`mosaic check c/go_call.mos`.

**Happens.** "there is no name `go` here" and "there is no name `held` here". `go .held` only gets the first one, and `go "held"` gets "expected `on` or `}`, but found `"held"`".

**Should.** Write `go held`. The name of the phase is known.

**Correction.** A call of `go` in a gesture whose only argument is a name gets the certain fix `go held`; about 10 lines and a case.

### 12-13.11 `when .idle`: the message expects `when` and has found `when`

`mosaic_syntax`. crates/mosaic_syntax/src/parser/component.rs:257 (`p.at(T::When) && p.same_line_name(1)`)

13-input.typ:289, Phases: "`when name { … }` declares a phase"

```mosaic
gesture Hold {
  when .idle { on pointer_down => go held }
  when held { on pointer_up => go idle }
}
export component App { Box(use Hold()) }
```

`mosaic check c/when_dot.mos`.

**Happens.** "expected `event`, `state`, `func`, `when` or `}`, but found `when`": it expects what it has found.

**Should.** A phase is a name without a dot, with the certain fix `when idle`.

**Correction.** In a gesture, also take `when .name {` there, and report the dot; about 8 lines and a case.

### 12-13.12 `k.is(.up || .down)` gets no proposal

`mosaic_check`. crates/mosaic_check/src/body/implied.rs:60-120 (`unknown_implied`)

13-input.typ:166, Keyboard: `k.is` with several keys

```mosaic
export component App {
  Box(focusable: true, on key(k) => k.is(.up || .down))
}
```

`mosaic check c/key_or.mos`.

**Happens.** Two errors: `bool` has nothing named `.up`, and the same for `.down`.

**Should.** Propose `k.is(.up) || k.is(.down)`. In other languages, keys are joined in this way.

**Correction.** Where an argument is `a || b`, a `bool` is wrong and both sides have the type that is expected, write the call twice; about 15 lines and a case.

### 12-13.15 With a `tab_index`, Tab and Home take different items for the first of a group

`mosaic_scene`. crates/mosaic_scene/src/input/order.rs:202 (`.or(items.first())`, not sorted)

13-input.typ:256-260, Focus groups: "The one that Tab goes to is the first of these that exists", and the third is "the first item"

```mosaic
export component App {
  Column(focus_group: .vertical) {
    Button(id: "a", on click {}) { "a" }
    Button(id: "b", tab_index: 1, on click {}) { "b" }
  }
}

test "Home goes to the first" {
  let view = render App()
  view.press(.tab)
  view.press(.home)
  expect view.by_id("b").focused
}

test "Tab goes to the first item" {
  let view = render App()
  view.press(.tab)
  expect view.by_id("b").focused
}
```

`mosaic test c/group_first.mos`.

**Happens.** The first test passes: Home goes to `b`, which has a `tab_index` above 0. The second one fails: Tab goes to `a`.

**Should.** Both go to the same first item. The items are the stops, and their order is that of `tab_index`.

**Correction.** Take the smallest by `Stop::key`, as line 262 does; 1 or 2 lines and a test.

### 12-13.19 A finger gives the focus when it is lifted, and the chapter says when it comes down

`spec`. crates/mosaic_scene/src/input/press.rs:235-241 (`kind != PointerKind::Touch`), crates/mosaic_scene/src/input/click.rs:131-152

13-input.typ:86, Pressing, when a press starts, 3: "the innermost view of the chain that can be focused gets the focus"

```mosaic
export component App {
  Box(label: "a", size: 40px, on pointer_down => print("down"), on focus => print("focus"), on click => print("click"))
}
```

`driver c/finger_focus.mos --size 200x100 -c 'down 10,10 touch;wait 100;up 10,10 touch'`.

**Happens.** In the driver, `down 10,10 touch` prints "down", and only `up 10,10 touch` prints "focus" and "click". With the mouse, "focus" comes with `down`. A finger that goes on to scroll gives no focus.

**Should.** So it is meant, with the test `a_finger_moves_the_focus_when_it_is_lifted`: otherwise the keyboard of a phone would open whenever somebody scrolls.

**Correction.** Sentence behind step 3: "With a finger, this waits until it is lifted without having scrolled, before the click, or until it has been held for 500ms."

### 12-13.20 A `focus.to` that finds nothing counts as no call, and the chapter says otherwise

`spec`. crates/mosaic_interp/src/runtime/events.rs:359-391 (`move_focus`)

13-input.typ:267, Focus, moving it from code: "If there is none, nothing happens.", against 13-input.typ:268: "If there is no call, the first new view with `autofocus` gets the focus." and 13-input.typ:86: "If no handler has called `focus.to`"

```mosaic
export component App {
  consume focus
  state open = false
  Column {
    Button(id: "a", on click { open = true; focus.to("nowhere") }) { "a" }
    if open { Button(id: "b", autofocus: true, on click {}) { "b" } }
  }
}

test "there is a call, so autofocus doesn't count" {
  let view = render App()
  view.by_id("a").click()
  expect view.by_id("a").focused
}
```

`mosaic test c/focus_nowhere2.mos`.

**Happens.** `b` has the focus: a call that finds nothing counts as none, and `autofocus` gets its turn. In the same way, a press still moves the focus after such a call (c/focus_nowhere.mos).

**Should.** That is better than what the letter says: an `id` that is gone doesn't stop anything else. The warning `focus.no_view`, which `additions.md` 2 plans, will tell of it.

**Correction.** Sentence: "A call that finds no view counts as if it hadn't been made."

### 12-13.21 If the first view with `autofocus` can't have the focus, the next one gets it, and the chapter says that nobody does

`spec`. crates/mosaic_scene/src/input/focus.rs:381-398 (`focus_wanted`)

13-input.typ:268, Focus, moving it from code: "the first new view with `autofocus` gets the focus. If that can't have it, the first view in it that can is taken"

```mosaic
export component App {
  state open = false
  Column {
    Button(id: "a", on click => open = true) { "a" }
    if open {
      Button(id: "b", autofocus: true, disabled: true, on click {}) { "b" }
      Button(id: "c", autofocus: true, on click {}) { "c" }
    }
  }
}

test "the first new view with autofocus can't have the focus" {
  let view = render App()
  view.by_id("a").click()
  expect !view.by_id("c").focused
}
```

`mosaic test c/autofocus_second.mos`.

**Happens.** The first one is disabled and has nothing in it, and then the second one gets the focus. By the sentences, nobody gets it.

**Should.** What happens is what one wants: of several fields with `autofocus`, the first that can be used.

**Correction.** Sentence: "If there is no call, the first new view with `autofocus` gets the focus that can have it, or has a view in it that can: then the first of these is taken."

### 12-13.22 The table of keys has another order for fields and groups than the sections

`spec`. crates/mosaic_scene/src/input/keys.rs:40-71, crates/mosaic_scene/src/input/order.rs:236-278

13-input.typ:176, Keys that nobody uses, table: "the first line of this table that fits applies", and 13-input.typ:185: "plain arrows, Home, End in a focus group"

```mosaic
export component App {
  state name = "Ada"
  Column(focus_group: .vertical) {
    TextInput(id: "name", label: "Name", value: bind name)
    Button(id: "next", on click {}) { "Next" }
  }
}

test "Down on the last line goes to the end" {
  let view = render App()
  view.by_id("name").focus()
  view.press(.down)
  expect view.by_id("name").focused
}
```

`mosaic test c/field_in_group.mos; mosaic test c/slider_in_group.mos`.

**Happens.** Down goes from a one-line field to "Next" and not to the end of the text, though the line about a `TextInput` stands above. And Right changes a `Slider` in a vertical group (c/slider_in_group.mos: left "6", right "5"), though the line about groups stands above `increment`.

**Should.** Both are right: the section on groups says "only Up and Down do this" for a one-line field, and a group only uses the arrows of its axis. Only the table is wrong, and it is what people look at.

**Correction.** A first line, "plain Up and Down in a `TextInput` with a single line, in a focus group: move the focus inside the group", and "the plain arrows of its axis, Home, End in a focus group" for the line about groups.

### 12-13.23 Where the caret is when a field gets the focus is written nowhere

`spec`. crates/mosaic_scene/src/input/focus.rs:138-147, crates/mosaic_scene/src/input/keys.rs:114-120

12-text.typ:208, Caret and selection: "Positions are between grapheme clusters", and where the caret is when a field gets the focus

```mosaic
export component App {
  state name = "Ada"
  TextInput(id: "name", label: "Name", value: bind name)
}

test "Tab selects everything" {
  let view = render App()
  view.press(.tab)
  view.type("x")
  expect view.by_id("name").value == "x"
}

test "from code, the caret is where it was last, and at the end at first" {
  let view = render App()
  view.by_id("name").focus()
  view.type("x")
  expect view.by_id("name").value == "Adax"
  view.press(.home)
  view.by_id("name").focus()
  view.type("y")
  expect view.by_id("name").value == "yAdax"
}
```

`mosaic test c/field_caret.mos`.

**Happens.** The tests pass: Tab selects the whole text. From code, the caret is at the end at first, and later where it was last. No chapter says any of it.

**Should.** A program that opens a field depends on it: whether the next letter replaces everything. docs/design/typing.md:598 has the rest of the decision: "has its caret at the end, or its `selection`".

**Correction.** Sentence in chapter 12: "Tab selects the whole text of a `TextInput` that it reaches. A field that gets the focus from code has the caret where it was last, and at the end if it never had one."

### 12-13.24 How far keys scroll is written nowhere

`spec`. crates/mosaic_scene/src/input/wheel.rs:13 (`LINE`), 253-290 (`step_for`)

13-input.typ:188, Keys that nobody uses: "scroll the innermost `Scroll` around the focused view that can still move in this direction", "With Space it is one page"

```mosaic
export component App {
  state name = ""
  state log = ""
  Column {
    Scroll(height: 100px, on scroll(p) => log += "${p.offset.y} ") {
      TextInput(id: "name", label: "Name", value: bind name, height: 30px)
      Box(id: "a", label: "a", focusable: true, height: 500px)
    }
    Text(log, id: "log")
  }
}

test "how far keys scroll" {
  let view = render App()
  view.by_id("a").focus()
  view.press(.down)
  view.press(.page_down)
  view.press(.space)
  view.press(.space, Modifiers(shift: true))
  expect view.by_id("log").text == "40px 100px 160px 100px "
}

test "a one-line field doesn't use Page Down" {
  let view = render App()
  view.by_id("name").focus()
  view.press(.page_down)
  expect view.by_id("log").text == "60px "
}
```

`mosaic test c/keys_scroll.mos`.

**Happens.** The first test passes: an arrow scrolls by 40px, Page Down and Space by the visible part less 40px (at least half of it), Shift Space back. The chapter gives no distance and doesn't name Shift Space. The second test fails, left "": in a field with one line, Page Down does nothing.

**Should.** The distances belong in the chapter, because a program with its own list has to do the same. For the field, `additions.md` 13 decides that these keys go outward.

**Correction.** Sentence: "An arrow scrolls by 40px, a page by the visible part less 40px, but by at least half of it, and Shift Space goes back." The field comes with `additions.md` 1 and 13.

### 12-13.25 What `context_menu` gets from the menu key is written nowhere

`spec`. crates/mosaic_scene/src/input/keys.rs:157-178 (`open_menu`)

13-input.typ:124, Clicks and controls: `context_menu` by the menu key or Shift F10

```mosaic
export component App {
  state log = ""
  Column(on context_menu(p) => log += "${p.position.x} ${p.position.y} ${p.kind.name} ${p.button.name} ${p.clicks}, ") {
    Button(id: "a", width: 40px, height: 30px, on click {}) { "a" }
    Text(log, id: "log")
  }
}

test "the middle of the view with the focus" {
  let view = render App() at (300px, 200px)
  view.by_id("a").focus()
  view.press(.menu)
  expect view.by_id("log").text == "20px 15px mouse secondary 1, "
}

test "without one, the middle of the view that keys go to" {
  let view = render App() at (300px, 200px)
  view.press(.f10, Modifiers(shift: true))
  expect view.by_id("log").text == "150px 27px mouse secondary 1, "
}
```

`mosaic test c/menu_key.mos`.

**Happens.** The tests pass: the position is the middle of the view with the focus, or without one that of the view that keys go to, `kind` is `.mouse`, `button` is `.secondary` and `clicks` is 1. The chapter only describes a click by a key.

**Should.** A menu that opens at `p.position` needs to know it.

**Correction.** Sentence: "The menu key and Shift F10 run `context_menu` of the view with the focus, or else of the view that keys go to. `position` is its middle, `button` is `.secondary` and `clicks` is 1." `local/library-2-core` makes `kind` `.keyboard` there.

### 12-13.26 After a press on a text, Tab goes on from there, and the chapter doesn't say so

`spec`. crates/mosaic_scene/src/input/order.rs:209-233

13-input.typ:270, Focus: "Tab then goes on from its place in the tree", when nothing has the focus

```mosaic
export component App {
  Column {
    Button(id: "a", on click {}) { "a" }
    Text("text", id: "text")
    Button(id: "b", on click {}) { "b" }
  }
}

test "nothing has the focus, so Tab goes to the first stop" {
  let view = render App()
  view.by_id("text").click()
  view.press(.tab)
  expect view.by_id("a").focused
}
```

`mosaic test c/tab_after_press.mos`.

**Happens.** Tab goes to `b`, the next stop behind the text that was pressed. The chapter only knows a view that is gone.

**Should.** Right, and decided in `additions.md` 19: a press moves the place from which Tab goes on.

**Correction.** Sentence: "If nothing has the focus, Tab goes on from the place where it was last, or from the view that was pressed last, whichever is later. At first it goes to the first stop."

### 12-13.27 The focus also returns from a layer that didn't take it by itself, and the chapter doesn't say so

`spec`. crates/mosaic_scene/src/input/focus.rs:276-304

13-input.typ:273, Focus, layers: "When it goes away, and the focus is in it or nowhere, the focus returns to the view that had it before"

```mosaic
export component App {
  state open = false
  Column {
    Button(id: "a", on click => open = true) { "a" }
    if open {
      Layer(anchor: .window_bottom) {
        Button(id: "b", on click => open = false) { "b" }
      }
    }
  }
}

test "this layer hasn't taken the focus" {
  let view = render App()
  view.by_id("a").click()
  view.by_id("b").click()
  expect !view.by_id("a").focused
}
```

`mosaic test c/layer_returns.mos`.

**Happens.** `a` has the focus again. The layer is neither modal nor has it an `autofocus`, so it never took the focus: a click in it did. By the text, "it" is a layer that takes the focus.

**Should.** Right, and decided in `additions.md` 21: "A layer that closes gives the focus back, unless the program has moved it".

**Correction.** Sentence: "When any layer goes away, and the focus is in it or nowhere, it returns to the view that had it before it went into the layer."

### 12-13.28 `tab_index` and `autofocus` on a text do nothing, and nothing says so

`mosaic_check`. crates/mosaic_check/src/comps/rules (no rule looks at it)

13-input.typ:252, Focus: "These are the views that can have the focus and whose `tab_index` isn't negative"

```mosaic
export component App {
  Column {
    Text("a", tab_index: 3)
    Text("b", autofocus: true)
  }
}
```

`mosaic check c/no_focus_here.mos`.

**Happens.** No problems. Neither text can have the focus, so `tab_index` and `autofocus` do nothing. In HTML, `tabindex` alone makes something focusable, so people will write this.

**Should.** A warning, with `focusable: true` as the proposal.

**Correction.** At a view of the program that is no control, isn't `focusable` and has nothing in it that could be: about 25 lines, a code and a case.

### 12-13.29 `focus("a")` gets no proposal

`mosaic_check`. crates/mosaic_check/src/body/arguments.rs:121 (the message)

13-input.typ:267, Focus: "*Moving it from code.* `focus.to("id")` acts when the views have been updated"

```mosaic
export component App {
  consume focus
  Column {
    Button(on click => focus("a")) { "go" }
    Button(id: "a", on click {}) { "a" }
  }
}
```

`mosaic check c/focus_call.mos`.

**Happens.** "`focus` takes no arguments, and is given 1", and a warning that nothing uses the value.

**Should.** Propose `focus.to("a")`, as for `focus.focus("a")` and `focus.set("a")`.

**Correction.** For a service that is called with arguments, name its functions, and `to` for `focus`; about 8 lines and a case.

### 12-13.31 Names from the web such as `k.ctrl`, `p.x` and `w.deltaY` get no proposal or a wrong one

`mosaic_check`. crates/mosaic_check/src/suggest/values.rs (names from elsewhere), crates/mosaic_check/src/members.rs:480 (`type.unknown_member`), crates/mosaic_check/src/body/implied.rs:60-120 (`unknown_implied`)

13-input.typ:42, 154 and 196, what `Key`, `Pointer`, `Drag` and `Wheel` have: names from other systems

```mosaic
export component App {
  state x = 0px
  Column {
    Box(focusable: true, on key(k) => k.ctrl && k.key == "s")
    Box(focusable: true, on key(k) => k == .enter)
    Box(focusable: true, on key(k) => k.is("a"))
    Box(on pointer_move(p) => x = p.x)
    Box(on drag(d) => x = d.dx)
    Box(on wheel(w) => x = w.deltaY)
  }
}
```

`mosaic check c/key_members.mos`.

**Happens.** Seven errors, and only one proposal, which is wrong: `w.deltaY` gets `delta`, a `Point`. `k.ctrl`, `k.key`, `p.x` and `d.dx` have no member with this name; `Key` has nothing named `.enter`; `k.is("a")` is a `string` where a `NamedKey` is expected.

**Should.** Name what is meant: `k.command`, `k.text == "s"` or `k.shortcut("s")`, `k.is(.enter)`, `p.position.x`, `d.offset.x`, `w.delta.y`. `messages-6` on docs/work/board.md has only `k.key`.

**Correction.** Entries for these members, and notes for the two comparisons; about 40 lines, most of them a table, and a case for each.

### 12-13.36 `scroll` also runs when only the size of the content has changed, and the chapter doesn't say so

`spec`. crates/mosaic_scene/src/scroll.rs:213-235 (`tell_scrolls`)

13-input.typ:156, Wheel and scrolling: "A `Scroll` that has moved calls `scroll` with its new position"

```mosaic
export component App {
  state rows = 20
  state log = ""
  Column {
    Button(on click => rows += 1) { "More" }
    Scroll(height: 100px, on scroll(p) => log += "${p.offset.y} ") {
      Column { for i in 0..<rows { Text("$i") } }
    }
    Text(log, id: "log")
  }
}

test "a Scroll that hasn't moved doesn't call scroll" {
  let view = render App()
  view.find(.button, "More").click()
  expect view.by_id("log").text == ""
}
```

`mosaic test c/scroll_resized.mos`.

**Happens.** left "0px ", right "": the content became longer, nothing moved, and `scroll` runs.

**Should.** Right: a list that loads more needs to hear of it, and `ScrollPosition` has `content` and `viewport`.

**Correction.** Sentence: "A `Scroll` that has moved, or whose content or visible part has another size than before, calls `scroll` …"

### 12-13.37 A finger that stops a moving list doesn't click, and the chapter doesn't say so

`spec`. crates/mosaic_scene/src/input/press.rs:213-215 (`hold_scrolls`), crates/mosaic_scene/src/input/click.rs:12-14

13-input.typ:112, Clicks and controls: "When a press with the primary button or a finger ends without a claim", for a finger that stops a list

```mosaic
export component App {
  Scroll(height: 200px) {
    Box(id: "a", label: "a", height: 4000px, on pointer_down => print("down"), on pointer_up => print("up"), on focus => print("focus"), on click => print("click"))
  }
}
```

`driver c/glide.mos --motion --size 200x200 -c 'down 10,180 touch;wait 16;move 10,150 touch;wait 16;move 10,120 touch;wait 16;move 10,90 touch;up 10,90 touch;wait 32;down 10,100 touch;wait 50;up 10,100 touch;wait 2000;down 10,100 touch;wait 50;up 10,100 touch'`.

**Happens.** In the driver with `--motion`: after a finger has thrown the list, `down 10,100 touch;wait 50;up 10,100 touch` prints "down" and "up". Two seconds later, when it rests, the same prints "focus" and "click" too.

**Should.** Right, as on every phone, and with a test: whoever stops a list doesn't mean the row under the finger. The chapter doesn't say it, and another implementation would click.

**Correction.** Sentence: "A finger that stops a `Scroll` that still moves is no click. It gives no focus and closes no layer either."

### 12-13.38 A layer that `pointer_down` opens isn't closed by the end of the same press, and the chapter says that it is

`spec`. crates/mosaic_scene/src/input/press.rs:211-212, crates/mosaic_scene/src/input/click.rs:102-128

13-input.typ:130, Closing layers: "It is outside a layer if neither its start nor its end hit something in the layer"

```mosaic
export component App {
  state open = false
  state log = ""
  Column {
    Box(id: "a", label: "a", size: 40px, on pointer_down => open = true)
    Box { if open { Layer(anchor: .window_bottom, on dismiss => log = "dismiss") { Text("Menu") } } }
    Text(log, id: "log")
  }
}

test "neither the start nor the end of the press is in the layer" {
  let view = render App() at (300px, 300px)
  view.by_id("a").click()
  expect view.by_id("log").text == "dismiss"
}
```

`mosaic test c/layer_by_press.mos`.

**Happens.** left "", right "dismiss": the layer that `pointer_down` has opened stays open when the same press ends.

**Should.** Right, and with a test: otherwise a menu that opens on `pointer_down` would close at once.

**Correction.** "Before the click, go through the layers that were shown when the press began, from the front to the back:"

### 12-13.39 Selecting text claims the press, and the chapter doesn't list it

`spec`. crates/mosaic_scene/src/input/press.rs:513-520 (`Claim::Text`)

13-input.typ:94, Presses and claims: "One of them can claim it, and only once: a view as above, a gesture with `claim()`, or the system"

```mosaic
export component App {
  state log = ""
  Column {
    Row(label: "row", on click => log += "click", on pointer_cancel => log += "cancel") {
      Text("a text to select", id: "text", selectable: true)
    }
    Text(log, id: "log")
  }
}

test "nothing in the list has claimed the press, so it is a click" {
  let view = render App() at (300px, 300px)
  view.by_id("text").drag(Point(30px, 0px))
  expect view.by_id("log").text == "click"
}
```

`mosaic test c/select_claims.mos`.

**Happens.** left "cancel", right "click": selecting text with the mouse claims the press, 3px from the start. The list in the chapter doesn't have it.

**Should.** Right: who selects a part of a clickable row doesn't click it.

**Correction.** In step 2 of a movement: "The first view that takes part in the drag, that is a `TextInput` or a `selectable` text in which a mouse or a pen selects, or that is a `Scroll` …"

### 12-13.40 A scroll bar takes presses from what is under it, and no chapter says that there is one

`spec`. crates/mosaic_scene/src/input/press.rs:205-209 (`press_on_top`), crates/mosaic_scene/src/input/bars.rs

13-input.typ:49, Hit testing: "The view that is hit is the topmost one at a point", at a scroll bar

```mosaic
export component App {
  state log = ""
  Column {
    Scroll(width: 100px, height: 100px) {
      Column(align: .end) {
        Box(id: "a", label: "a", width: 10px, height: 20px, on click => log = "click")
        Box(height: 300px)
      }
    }
    Text(log, id: "log")
  }
}

test "the topmost view under the pointer is clicked" {
  let view = render App() at (300px, 300px)
  view.by_id("a").click()
  expect view.by_id("log").text == "click"
}
```

`mosaic test c/thumb.mos`.

**Happens.** left "", right "click": the click falls on the scroll bar, which takes 12px at the edge of a `Scroll`. The view under it gets nothing, not even `pointer_down`.

**Should.** Right for a scroll bar. The chapter never says that there is one.

**Correction.** A `choice` in *Wheel and scrolling*: "Whether there are scroll bars is up to the platform. A press of the mouse on one moves it and reaches no view."

### 12-13.41 A point on the border of a view with `clip` hits it, and the chapter says that it doesn't

`spec`. crates/mosaic_scene/src/input/hit.rs:115-128

13-input.typ:58, Hit testing: "If the view is a `Scroll` or has `clip`, and the point isn't in the part that it shows, the result is nothing."

```mosaic
export component App {
  state log = ""
  Column {
    Box(align: .top_start, size: 60px, label: "behind", on click => log = "behind") {
      Box(id: "a", label: "a", size: 40px, clip: true, border: raw Border(#000000, 20px), on click => log = "a")
    }
    Text(log, id: "log")
  }
}

test "a point on the border isn't in the part that is shown" {
  let view = render App() at (300px, 300px)
  view.by_id("a").click()
  expect view.by_id("log").text == "behind"
}
```

`mosaic test c/border_hit.mos`.

**Happens.** left "a", right "behind": a point on the border of a view with `clip` hits this view.

**Should.** Right: the border belongs to a button with `clip` as much as to one without.

**Correction.** Step 3: "If the view is a `Scroll` or has `clip`, and the point isn't inside of its border, leave out the next step."

### 12-13.42 A layer inside of one with `hover_only` is never hit either, and the chapter says that it is

`spec`. crates/mosaic_scene/src/input/hit.rs:87-92 (`is_only_seen`)

13-input.typ:52, Hit, step 1: "leaving out those that have `hover_only` or are attached to something `inert`", for a layer inside of such a layer

```mosaic
export component App {
  state log = ""
  Column {
    Box(id: "a", label: "a", size: 40px, focusable: true) {
      Layer(anchor: .below, hover_only: true) {
        Text("tip")
        Box { Layer(anchor: .window_bottom) { Button(id: "deep", on click => log = "deep") { "deep" } } }
      }
    }
    Text(log, id: "log")
  }
}

test "a layer without hover_only that is inside of one with it" {
  let view = render App() at (300px, 300px)
  view.press(.tab)
  view.by_id("deep").click()
  expect view.by_id("log").text == "deep"
}
```

`mosaic test c/hover_layer.mos`.

**Happens.** `the button "deep" can't be reached`: a layer inside of one with `hover_only` is left out as well.

**Should.** Right: the pointer would leave what shows the outer one, and both would close.

**Correction.** "leaving out those that have `hover_only`, are inside of one that has it, or are attached to something `inert`".

### 12-13.43 From right to left, a box still includes its left edge, and the chapter says its start edge

`spec`. crates/mosaic_scene/src/input/hit.rs:264-268 (`contains`)

13-input.typ:63, Hit testing: "A box includes its top and start edges and excludes the bottom and end ones."

```mosaic
export component App {
  Row {
    Box(label: "a", size: 40px, on click => print("a"))
    Box(label: "b", size: 40px, on click => print("b"))
  }
}
```

`driver c/rtl_edge.mos --size 400x300 --rtl -c 'click 360,10;click 359.9,10;click 400,10'`.

**Happens.** In a window from right to left that is 400px wide, `a` goes from 360 to 400. A click at 360 prints "a", one at 359.9 "b", and one at 400 nothing. So the edge at the end is included, and the one at the start isn't.

**Should.** Left and right are better here: points and pixels are counted in this way, and so are browsers.

**Correction.** "A box includes its top and left edges and excludes the bottom and right ones."

### 12-13.44 Which way a wheel scrolls that turns diagonally is written nowhere

`spec`. crates/mosaic_scene/src/input/wheel.rs:39-45 (`along`), 65-69, 85-94

13-input.typ:153, Wheel and scrolling: "a `Scroll` which can still move in this direction. The view gets the event, or the `Scroll` moves."

```mosaic
export component App {
  state log = ""
  Column {
    Scroll(id: "a", height: 100px, on scroll(p) => log += "${p.offset.y} ") {
      Box(height: 1000px)
    }
    Text(log, id: "log")
  }
}

test "a trackpad that moves to the side and down" {
  let view = render App()
  view.by_id("a").scroll(Point(20px, 10px))
  expect view.by_id("log").text == "10px "
}
```

`mosaic test c/wheel_two_ways.mos`.

**Happens.** left "", right "10px ": a movement by 20px to the side and 10px down moves a vertical `Scroll` not at all. The longer part decides. With Shift, the wheel of a mouse goes sideways, and a handler for `wheel` still gets the movement as it was. The chapter says none of this.

**Should.** Right: a trackpad never moves exactly in one direction, and both rules have tests (`a_wheel_goes_by_its_larger_direction`, `shift_turns_a_wheel_sideways`).

**Correction.** Sentences: "*This direction* is the axis of the longer part of the movement. A `Scroll` that moves gets all of it, as far as it has these axes. While Shift is held, a wheel that only turns up and down moves a `Scroll` sideways."

### 12-13.45 A disabled view with `on wheel` lets the page scroll, and the chapter says that nothing moves

`spec`. crates/mosaic_scene/src/input/wheel.rs:64, 72

13-input.typ:153, Wheel and scrolling: "the first view decides that has a handler for `wheel`", if it is `disabled`

```mosaic
export component App {
  state log = ""
  Column {
    Scroll(height: 100px, on scroll(p) => log = "scroll ${p.offset.y}") {
      Box(id: "a", label: "a", disabled: true, height: 1000px, on wheel => log = "wheel")
    }
    Text(log, id: "log")
  }
}

test "the first view with a handler decides, and nobody gets the event" {
  let view = render App()
  view.by_id("a").scroll(Point(0px, 10px))
  expect view.by_id("log").text == ""
}
```

`mosaic test c/wheel_disabled.mos`.

**Happens.** left "scroll 10px", right "": the `Scroll` around the disabled view moves. By *Events* and this sentence, the disabled view decides, gets nothing, and nothing moves.

**Should.** Right: a page with a disabled map in it can be scrolled everywhere.

**Correction.** Sentence: "If a view in the chain is `disabled`, handlers for `wheel` don't count, and a `Scroll` still moves."

### 12-13.46 During a press the wheel goes to what is under the pointer, and the chapter says that everything goes to the pressed view

`spec`. crates/mosaic_scene/src/input/wheel.rs:63 (`path_at`)

13-input.typ:80, Presses and claims: "During a press, everything goes to the chain that was hit at its start, wherever the pointer is."

```mosaic
export component App {
  Row {
    Box(id: "a", size: 100px, on pointer_down => print("a down"), on wheel => print("a wheel"))
    Box(id: "b", size: 100px, on wheel => print("b wheel"))
  }
}
```

`driver c/wheel_in_press.mos --size 200x100 -c 'down 10,10;move 110,10;wheel 110,10 0,10;up 110,10'`.

**Happens.** `down 10,10;move 110,10;wheel 110,10 0,10` in the driver prints "a down" and "b wheel": the wheel goes to the view under the pointer.

**Should.** Right: the wheel isn't a part of the press, and while one drags a card to the end of a list, the list has to scroll.

**Correction.** "During a press, every event of its pointer goes to the chain that was hit at its start, wherever the pointer is. The wheel and `drop` go to what is under it."

### 12-13.47 A `Scroll` moves 10px less than the finger, and the chapter doesn't say so

`spec`. crates/mosaic_scene/src/input/press.rs:532-533

13-input.typ:96, Presses and claims: "a `Scroll` moves with the finger"

```mosaic
export component App {
  Scroll(height: 100px, on scroll(p) => print("${p.offset.y}")) { Box(height: 1000px) }
}
```

`driver c/finger_scroll.mos --size 200x100 -c 'down 10,90 touch;move 10,70 touch;up 10,70 touch'`.

**Happens.** After `down 10,90 touch;move 10,70 touch` in the driver, the finger went 20px and the content 10px: the way until the press was claimed isn't scrolled.

**Should.** Right, and better than a jump. A program that measures needs to know it, because `offset` of a drag does contain that way.

**Correction.** "a `Scroll` moves with the finger from there on, without the 10px before".

### 12-13.48 `double_click` goes to the view in which the press began and ended, and the table says something else

`spec`. crates/mosaic_scene/src/input/click.rs:27-57 (`both`)

13-input.typ:29, Events, table: `double_click` is offered to the first, "after `click`, if `clicks` is even"

```mosaic
export component App {
  state log = ""
  Column(align: .start) {
    Box(label: "outer", width: 200px, on double_click => log += "outer") {
      Box(id: "inner", label: "inner", size: 40px, on double_click => log += "inner")
    }
    Text(log, id: "log")
  }
}

test "the first view of the chain gets it, and the press began in the inner one" {
  let view = render App()
  view.by_id("inner").click()
  view.by_id("inner").drag(Point(60px, 0px))
  expect view.by_id("log").text == "inner"
}
```

`mosaic test c/double_beside.mos`.

**Happens.** left "outer", right "inner": the second press begins in the inner box and ends beside it, and the outer one gets the `double_click`.

**Should.** Right: it follows `click`, which goes to what is in the chains of the start and of the end. Only the table says otherwise.

**Correction.** The row: "first of the views that are in the chain at the start and at the end".

### 12-13.49 That `hover` comes before `pointer_move` is written nowhere

`spec`. crates/mosaic_scene/src/input/press.rs:261-275 (`pointer_moved`)

13-input.typ:24, 27 and 69, Events, table, and Hovering: the order of `hover` and `pointer_move`

```mosaic
export component App {
  state log = ""
  Column {
    Box(id: "a", label: "a", size: 40px, on hover => log += "hover ", on pointer_move => log += "move ")
    Text(log, id: "log")
  }
}

test "hover comes before pointer_move" {
  let view = render App()
  view.by_id("a").hover()
  expect view.by_id("log").text == "hover move "
}
```

`mosaic test c/hover_order.mos`.

**Happens.** The test passes: `hover(true)` comes before the `pointer_move` that caused it. The chapter only says that hovering is checked "when the pointer moves".

**Should.** As it is: a view hears first that the pointer is there, and then where it goes.

**Correction.** In *Hovering*: "This is checked when the pointer moves, before `pointer_move`, and after every frame …"

### 12-13.50 A disabled view with `on drop` isn't `hovered`, and the chapter says that it is

`spec`. crates/mosaic_scene/src/input/hover.rs:137-144 (`drop_target`)

13-input.typ:73, Hovering: "the innermost view of the chain that has a handler for `drop` is `hovered`"

```mosaic
export component App {
  Column(on drop => print("outer")) {
    Box(id: "a", size: 40px, disabled: true, on drop => print("inner"))
  }
}
```

`driver c/drop_off.mos --size 200x100 -c 'over 10,10;tree'`.

**Happens.** While something is dragged over the disabled view (`over 10,10` in the driver), neither it nor the one around it is `hovered`.

**Should.** Right, and with a test: what doesn't take a `drop` doesn't look as if it did.

**Correction.** "… is `hovered`, if it would get the `drop`".

### 12-13.51 Enter on a link in a text gives the middle of the whole text as the position

`mosaic_scene`. crates/mosaic_scene/src/input/hit.rs:185-194 (`box_of`), 228-231 (`middle_of`), crates/mosaic_scene/src/input/click.rs:83-99

13-input.typ:124, Clicks and controls: "Then `position` is the middle of the view", for a `Span`

```mosaic
export component App {
  state log = ""
  Column {
    Text(font: raw Font(family: "system_mono", size: 20px, line: 24px)) {
      "aa "
      Span(text: "bb", on click(p) => log += "${p.position.x} ")
      " cc"
    }
    Text(log, id: "log")
  }
}

test "a click with the mouse, and one with Enter" {
  let view = render App() at (300px, 300px)
  view.find(.button, "bb").click()
  view.press(.enter)
  expect view.by_id("log").text == "48px 150px "
}
```

`mosaic test c/span_click.mos`.

**Happens.** The test passes: a click with the mouse gives 48px, the middle of "bb" in its `Text`. One with Enter gives 150px, the middle of the `Text`, where "bb" isn't.

**Should.** A `Span` has no box, so positions count from its `Text`. By a key, it is the middle of the Span's letters on their first line.

**Correction.** Use the rectangles of the letters, which crates/mosaic_scene/src/access/walk.rs:352-384 finds already; about 10 lines. Sentence: "For a `Span`, positions are in the coordinates of its `Text`."

### 12-13.52 `"mailto:"` alone leads nowhere, and by the chapter it is a right address

`spec`. crates/mosaic_abi/src/address.rs:29-32 (`is_whole`)

13-input.typ:117, Clicks and controls: "or an address that begins with `http:`, `https:`, `mailto:`, `tel:` or `sms:`"

```mosaic
export component App {
  Column {
    Link("a", href: "mailto:")
    Link("b", href: "https:")
    Link("c", href: "https://")
    Link("d", href: "https:x")
  }
}
```

`mosaic check c/whole_address.mos`.

**Happens.** `link.nowhere` for "mailto:" and "https:", which begin like this. "https://" and "https:x" pass.

**Should.** Right: something has to follow, and it is easy to say.

**Correction.** "… in small or capital letters, with something behind it that isn't a space."

### 12-13.53 What `return` without a value means in a handler for `key` is written nowhere

`spec`. crates/mosaic_check/src/body/stmt.rs:551-564 (`return_`), crates/mosaic_check/src/body/view/answer.rs:141-145 (the comment)

13-input.typ:171, Keyboard: "In a block, `return e` gives `e`. If there is such a `return`, the end of the block gives `false`."

```mosaic
export component App {
  state log = ""
  Column(on key(_) { log += "around "; return true }) {
    Box(id: "a", label: "a", focusable: true, size: 24px, on key(k) {
      if k.is(.enter) { return }
      return true
    })
    Text(log, id: "log")
  }
}

test "a return without a value" {
  let view = render App()
  view.by_id("a").focus()
  view.press(.enter)
  expect view.by_id("log").text == ""
}
```

`mosaic test c/key_return.mos`.

**Happens.** `check` has no problems, and Enter goes on to the view around (left "around ", right ""). So a `return` without a value gives `false`. It isn't said.

**Should.** Right, like the end of the block.

**Correction.** "… the end of the block and a `return` without a value give `false`."

### 12-13.54 A line of a wheel is 20px on the web and 33.3px in native programs

`spec`. crates/mosaic_rt/src/front/keys.rs:67-68 (`LINE`), crates/mosaic_shell/src/windows/input.rs:186

13-input.typ:154, Wheel and scrolling: "A wheel that counts lines or pages is converted with 20px and the height of the window."

```mosaic
export component App {
  Scroll(height: 100px, on scroll(p) => print("${p.offset.y}")) { Box(height: 1000px) }
}
```

**Happens.** Native programs take 33.3px for a line, so that three lines are 100px, and on Windows a page is 20 lines and not the height of the window. The scripts of the web do what the sentence says. This was read in the code, and not tried with a real wheel.

**Should.** One rule for all, or a map that zooms with the wheel does it at another speed on every system. Three lines for 100px is what browsers do, says the comment in the code.

**Correction.** Either 20px everywhere, two lines, or the sentence: "A wheel that counts lines moves by 100px for three of them, and one that counts pages by the height of the window."

### 12-13.68 The corners of a focus ring, and what covers it, aren't as the chapter says

`spec`. crates/mosaic_paint/src/geom.rs:346-366 (`spread`), crates/mosaic_scene/src/paint.rs:563-601

13-input.typ:277, Focus ring: "2px thick, 2px away from its box, with corners that are 2px rounder on the inside, over its siblings"

```mosaic
export component App {
  Row(pad: 20px, gap: 20px, background: #ffffff, focus_ring: #ff0000) {
    Box(label: "a", focusable: true, size: 40px, background: #0000ff)
    Box(label: "b", focusable: true, size: 40px, background: #0000ff, radius: 2px)
  }
}
```

`mosaic render c/ring_corners.mos --size 200x80 --scale 4 --after 'press tab'; mosaic render c/ring_below.mos --size 200x80 --scale 4 --after 'press tab'`.

**Happens.** The ring around a box without `radius` has sharp corners, and around one with 2px they grow by less than 2px. In c/ring_below.mos, a sibling with `z: 1` covers the ring.

**Should.** Both are right, and the second has a test (`rings_over_siblings`). A sharp box with a round ring would look wrong.

**Correction.** "… 2px away from its box, over its siblings without a higher `z`, and cut only by … Its corners grow as those of a shadow do in CSS: a sharp one stays sharp, and a small one grows by less."

### 12-13.69 A selection goes over several texts, and the chapter doesn't say how they are copied

`spec`. crates/mosaic_scene/src/edit/texts.rs:49-68 (`all_around`), 329-346 (`copied`)

12-text.typ:168, Overflow: "`selectable` lets the user select what is shown, and copy it."

```mosaic
export component App {
  state typed = ""
  Column(align: .start) {
    Row(gap: space.sm) {
      Text("one", id: "one", selectable: true)
      Text("two", selectable: true)
    }
    Text("not selectable")
    Text("three", selectable: true)
    TextInput(id: "field", label: "field", value: bind typed)
  }
}
```

`driver c/select_across.mos --size 300x200 -c 'key a control;key c control;asks;click 10,10;key a control;key c control;asks'`.

**Happens.** Control A and Control C do nothing before a press. After one, `Copy("one two\nthree")`: a selection goes over all `selectable` texts of the layer, with a space between those that are beside each other and a line break between the others.

**Should.** As it is. Whoever sets `selectable` in a list has to know that its texts are copied together, and in which order.

**Correction.** Sentence: "A selection can go over several of these texts in the same layer, in the order of the tree. When it is copied, those beside each other are joined by a space, and the others by a line break."

### 12-13.70 A soft hyphen at the end of a text, or one that doesn't fit, isn't shown, and the chapter says that it is

`spec`. crates/mosaic_text/src/paragraph/lines.rs:355-360 (`tail`)

12-text.typ:64, Break a hard line: "If it ends in a soft hyphen (U+00AD), a hyphen is shown there, and its width counts."

```mosaic
const mono = Font(family: "system_mono", size: 10px, line: 20px)

export component App {
  Column(align: .start, font: mono) {
    Text("ab\u{ad}")
    Text("ab-")
    Text("ab\u{ad}cd", width: 17px)
    Text("ab\u{ad}cd", width: 18px)
  }
}
```

`mosaic tree c/soft_hyphen.mos`.

**Happens.** A text that ends in a soft hyphen is 12px wide, as wide as without it. At 17px, "ab" fits and the hyphen doesn't: the line is broken there, and no hyphen is shown.

**Should.** Both are right: a word that isn't divided has no hyphen.

**Correction.** "If it ends in a soft hyphen (U+00AD) and the hard line goes on, a hyphen is shown there, and its width counts. If only the hyphen doesn't fit, it is left out."

### 12-13.71 Characters without a width get no `tracking`, and the chapter says that all do

`spec`. crates/mosaic_text/src/shape/mod.rs:114-141 (`track`)

12-text.typ:41, Fonts: "`tracking` is added after each grapheme cluster (UAX 29), also after the last one"

```mosaic
export component App {
  Column(align: .start, font: raw Font(family: "system_mono", size: 10px, line: 20px, tracking: 5px)) {
    Text("ab")
    Text("a\u{200b}b")
  }
}
```

`mosaic tree c/tracking_zero.mos`.

**Happens.** Both texts are 22px wide. The second one has a third cluster, U+200B, which has no width and gets no `tracking`. By the sentence it is 27px wide.

**Should.** As it is, and as in CSS.

**Correction.** "… after each grapheme cluster (UAX 29) that has a width, …"

### 12-13.72 Which characters are spaces for line breaking is written nowhere

`spec`. crates/mosaic_text/src/paragraph/block.rs:553-566

12-text.typ:71, Line breaking: "Spaces at the end of a line hang"

```mosaic
const mono = Font(family: "system_mono", size: 10px, line: 20px)

export component App {
  Column(align: .start, font: mono) {
    Text("ab cd", width: 12px)
    Text("ab\u{2003}cd", width: 12px)
    Text("ab\u{3000}cd", width: 12px)
    Text("ab\u{1680}cd", width: 12px)
    Text("ab\u{200b}cd", width: 12px)
    Text("ab\tcd", width: 12px)
    Text("ab\u{a0}cd", width: 12px)
  }
}
```

`mosaic tree c/spaces_hang.mos`.

**Happens.** With U+0020, U+2003, U+3000, U+1680 or a tab, the text is 12x40: the space hangs. With U+00A0 it is 12x60. The chapter never says what a space is here. For `.justify` it names two characters, and U+00A0 is one of them.

**Should.** As it is. It should be a list, because every implementation has to break in the same places.

**Correction.** "Spaces are here U+0020, the tab, U+1680, U+2000 to U+2006, U+2008 to U+200A, U+205F and U+3000, unless a mark stands on them. U+00A0, U+2007 and U+202F keep words together and aren't among them."

### 12-13.73 On Windows, moving by a word also stops before punctuation, and the chapter doesn't say so

`spec`. crates/mosaic_text/src/paragraph/edit.rs:433-449 (`next_word_start`)

12-text.typ:226, Editing: "Moving by a word goes to its end, or back to its start. On Windows it goes to the start of the next word."

```mosaic
export component App {
  state name = "one, two"
  TextInput(label: "Name", value: bind name, autofocus: true, on change => print(name))
}
```

`driver c/word_keys.mos --size 300x100 --system windows -c 'key home' -c 'key right control' -c 'type "|"' -c 'key right control' -c 'type "|"' -c 'key right control' -c 'type "|"'`.

**Happens.** With Control Right and a "|" in turns, it becomes "one|, |two|" on Windows: it also stops before the comma, and at the end of the text. On other systems it is "one|, two|".

**Should.** As it is, and as Windows does it.

**Correction.** "On Windows it goes to the start of the next word or punctuation mark, or to the end of the hard line."

### 12-13.74 With `.exact`, `system_serif` and `system_rounded` are the same font as `system`, and nothing says so

`spec`. crates/mosaic_text/src/font/mod.rs:55-70 (`Generic`), crates/mosaic_text/src/assets.rs:15-27

12-text.typ:30, Finding a font: "They stand for the platform's own fonts, and with `.exact` for fonts that come with the implementation."

```mosaic
export component App {
  Column(align: .start) {
    Text("Hamburg", font: raw Font(family: "system", size: 40px, line: 50px))
    Text("Hamburg", font: raw Font(family: "system_serif", size: 40px, line: 50px))
    Text("Hamburg", font: raw Font(family: "system_rounded", size: 40px, line: 50px))
  }
}
```

`mosaic tree c/serif.mos`.

**Happens.** Three times 162x50, with the same letters: only two fonts come with the implementation, so with `.exact`, in tests and in `render`, `system_serif` and `system_rounded` are `system`. Nothing says so.

**Should.** Say it. Two more fonts would make every program larger.

**Correction.** "… for fonts that come with the implementation: one for `system_mono`, and another one for the other three." And the comment at `family` in std/core/style.mos.

### 12-13.75 The library says 100 to 900 for `weight`, the chapter 1 to 1000

`std`. std/core/style.mos:138

12-text.typ:28, Fonts: "`weight` to 1–1000", and `mosaic docs font`

```mosaic
export component App {
  Text("a", font: raw Font(weight: 1000))
}
```

`mosaic docs font`.

**Happens.** The library says "100 to 900.", and the chapter and CSS have 1 to 1000. `check` has no problems with 1000.

**Should.** The same numbers in both.

**Correction.** "1 to 1000. Most fonts have some between 100 and 900." 1 line.

### 12-13.76 A line break in a larger font doesn't make its line higher

`mosaic_text`. crates/mosaic_text/src/paragraph/lines.rs:526-537 (`finish_line` only looks at what has glyphs)

12-text.typ:129, Measuring: "The font of a `Span` on it only counts if its `line` is larger than that of the text", for a line feed

```mosaic
const small = Font(family: "system_mono", size: 10px, line: 20px)
const tall = Font(family: "system_mono", size: 10px, line: 36px)

export component App {
  Column(align: .start) {
    Text(font: small) { "one" Span(text: "\n", font: tall) "two" }
    Text(font: small) { "one" Span(text: "\u{200b}", font: tall) "\ntwo" }
  }
}
```

`mosaic tree c/feed_font.mos`.

**Happens.** 18x40 and 18x56: a `Span` that only has a line feed in a larger font doesn't count, and one with a character without a width does.

**Should.** Both 56px high: the line feed is on the line that it ends.

**Correction.** Also look at the font of the line break; about 5 lines and a test.

### 12-13.77 If a word is cut to fit, the space at the end of the line counts for its width

`mosaic_text`. crates/mosaic_text/src/paragraph/lines.rs:719-731 (`cut_word`: without an ellipsis, `ink` is `end`)

12-text.typ:71, Line breaking: "Spaces at the end of a line hang", in a word that is cut

```mosaic
export component App {
  Column(align: .start, gap: space.sm, font: raw Font(family: "system_mono", size: 20px, line: 40px)) {
    Text("Bonjour !", width: 100px, text_align: .end, background: color.accent_soft)
    Text("Bonjour a", width: 100px, text_align: .end, background: color.accent_soft)
  }
}
```

`mosaic render c/cut_space.mos --size 120x170 --scale 4`.

**Happens.** With `.end`, "Bonjour" of the first text ends 12px before the edge, and that of the second one at the edge. "Bonjour !" can't be broken, so it is cut between two clusters, and then the space at the end of the line counts as ink.

**Should.** Both end at the edge. In French, a space stands before `!`, `?`, `:` and `;`.

**Correction.** Trim the spaces there too; 2 lines and a test.

### 12-13.78 `\r` and `\n` in two strings of a `Text` are two breaks

`mosaic_text`. crates/mosaic_text/src/paragraph/mod.rs:262 (looks only into the same span)

12-text.typ:55, Line breaking: "A carriage return followed by a line feed is one break."

```mosaic
export component App {
  Column(align: .start) {
    Text("a\r\nb")
    Text { "a\r" "\nb" }
  }
}
```

`mosaic tree c/crlf_spans.mos`.

**Happens.** 10x48 and 10x72: with "\r" and "\n" in two strings of a `Text`, it is two breaks.

**Should.** One, because "All of them are joined to a single text".

**Correction.** Remember the carriage return for the next span; about 5 lines and a test.

### 12-13.79 An infinite `line` makes a text without height

`mosaic_text`. crates/mosaic_text/src/style.rs:53-65 (`cleaned`)

12-text.typ:28, Fonts: "Its numbers are limited before they are used: … `line` to 0px–100000px"

```mosaic
export component App {
  let zero = 0.0
  Column(align: .start) {
    Text("ab", font: raw Font(family: "system_mono", size: 10px, line: 200000px))
    Text("ab", font: raw Font(family: "system_mono", size: 10px, line: 1px / zero))
  }
}
```

`mosaic tree c/endless_font.mos`.

**Happens.** 200000px becomes 100000, and an infinite `line` becomes 0: the text has no height.

**Should.** The limit, as everywhere in the layout: infinite is more than 200000px. Only what isn't a number is 0.

**Correction.** `if v.is_nan() { 0.0 } else { v.clamp(low, high) }`; 2 lines and a test.

### 12-13.80 In an empty field with `text_align: .end` the caret stands before the placeholder

`mosaic_scene`. crates/mosaic_scene/src/edit/field.rs:104-122 (`shown` gives the placeholder, and position 0 of it is the caret)

12-text.typ:143, Measuring: the caret of an empty `TextInput` with `text_align: .end`

```mosaic
export component App {
  state x = ""
  state y = "a"
  Column(pad: 20px, gap: 10px, width: 200px, font: raw Font(family: "system_mono", size: 20px, line: 40px)) {
    TextInput(label: "a", value: bind x, placeholder: "0.00", text_align: .end, autofocus: true, background: color.accent_soft)
    TextInput(label: "b", value: bind y, placeholder: "0.00", text_align: .end, background: color.accent_soft)
  }
}
```

`mosaic render c/empty_end.mos --size 200x130 --scale 4`.

**Happens.** The caret stands at the left of the placeholder "0.00", 48px before the edge. The first letter that is typed then ends at the edge.

**Should.** The caret is where the first letter will be, at the edge. Fields for money look like this.

**Correction.** Place the caret as in an empty line; about 8 lines and a test. Sentence: "The placeholder doesn't move the caret."

### 12-13.83 `align_text` gets `align_self`, and `action` gets `active`

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:553-563 (`similar`), 566-602 (`as_handler`)

12-text.typ:145, Alignment, and 13-input.typ:112, Clicks: `align_text`, `action`, and other names that aren't there

```mosaic
export component App {
  Text("a", align_text: .center)
}
```

`mosaic check c/align_text.mos; mosaic fix --all c/align_text.mos; mosaic check c/align_text.mos`.

**Happens.** It proposes `align_self`, and after that there are no problems and the text stands elsewhere. `Button(action: () => n += 1)` gets `active`, a `bool` (c/action.mos), and after `fix --all` it is an error of another kind; that one is 9-10.49 too. For `TextInput(password: true)`, `TextInput(text: bind x)`, `wrap: false`, `strike: true` and `focus_group: true`, nothing is proposed.

**Should.** `text_align`, which has the same words, and `on click => n += 1`. For the others, `input: .password`, `value`, `.off`, `strikethrough` and `.vertical`.

**Correction.** Names of the same words in another order are nearer than others. A function is never offered to a property that takes none, and `action`, `handler` and `callback` mean `on click`; about 25 lines and a case for each.

### 12-13.84 For `bold` at a `Span`, the note lists arguments that a `Span` can't have

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:560 (`what_it_has`), crates/mosaic_check/src/body/view/text.rs:73-94

12-text.typ:175, Spans: how to say `bold` for a `Span`

```mosaic
export component App {
  Text { "a" Span("b", bold: true) }
}
```

`mosaic check c/bold_span.mos`.

**Happens.** The note: "it has `text`, `wrap`, `raise`, `underline`, `strikethrough`, and the arguments that every view takes, such as `width` and `pad`". These two are errors at a `Span`.

**Should.** `font: font.body.bold`, as at a `Text` (9-10.84), and the list of the rule `text.children`.

**Correction.** For a `Span`, both notes take the list from one place; about 6 lines and a case.

### 12-13.85 `font.body.italic` and `font.body.size(20px)` get no proposal

`mosaic_check`. crates/mosaic_check/src/body/mismatch.rs, crates/mosaic_check/src/body/call.rs (`call.not_callable`)

12-text.typ:28, Fonts: `font.body.italic`, `font.body.size(20px)`

```mosaic
export component App {
  Column {
    Text("a", font: font.body.italic)
    Text("a", font: font.body.size(20px))
  }
}
```

`mosaic check c/italic.mos`.

**Happens.** "this is a `bool`, and a `Font` is expected", and "`size` is a `px`, not a function". Nothing says how it goes. `font.body.bold` works, so people try these.

**Should.** `font.body.with(italic: true)` and `font.body.with(size: 20px)`.

**Correction.** A field of a record where the record is expected, or that is called with one value: propose `.with(field: …)`; about 20 lines and two cases.

### 12-13.86 For `Text("a", font.title)` the proposal is `children`

`mosaic_check`. crates/mosaic_check/src/body/view/args.rs:326-336

12-text.typ:30, Finding a font: `Text("a", font.title)`

```mosaic
export component App {
  Text("a", font.title)
}
```

`mosaic check c/font_without_name.mos; mosaic fix --all c/font_without_name.mos; mosaic check c/font_without_name.mos`.

**Happens.** "maybe: name it `children`". After that there are two errors.

**Should.** "name it `font`": this is the one property that takes a `Font`.

**Correction.** Take the free property that the type fits, never `children`, and propose nothing if there are several; about 8 lines and a case.

### 12-13.87 For `opacity: 0` the proposal is `0x`, which can't be read

`mosaic_check`. crates/mosaic_check/src/body/mismatch.rs:665-673, crates/mosaic_check/src/body/pattern_values.rs:267-276

13-input.typ:64, Hit testing: "One with `opacity: 0%` is."

```mosaic
export component App {
  Text("a", opacity: 0)
}
```

`mosaic check c/zero_ratio.mos; mosaic fix --all c/zero_ratio.mos`.

**Happens.** "give it the unit `x`", with `opacity: 0x`, which can't be read: it begins a number in base 16. `fix --all` changes nothing and doesn't say so. The same in a pattern.

**Should.** `0%`.

**Correction.** For a `Ratio`, a literal 0 gets `%`; 2 lines in both places and two cases. The first place is also that of 9-10.52, `opacity: 50`.

### 12-13.88 Messages at a `Span` propose what a `Span` can't have

`mosaic_check`. crates/mosaic_check/src/comps/rules/labels.rs (the note), crates/mosaic_check/src/body/view/text.rs:22-34, 73-94

12-text.typ:178, Spans, rule `text.children`, and 13-input.typ:110, rule `access.no_label`: messages at a `Span`

```mosaic
export component App {
  Text { "See " Span(text: " ", href: "/terms") }
}
```

`mosaic check c/span_no_name.mos; mosaic check c/span_no_name2.mos; mosaic check c/span_in_span.mos; mosaic check c/span_words.mos`.

**Happens.** "put a text inside, or say what it is with `label: "…"`": a `Span` can have neither, and with a `label` the next message is that it does nothing (c/span_no_name2.mos). For a `Span` in a `Span`, it proposes a `Text` in a `Span`, which is wrong too (c/span_in_span.mos). The list of what a `Span` takes lacks `wrap` and `raise` (c/span_words.mos).

**Should.** "give it a `text` with a word in it", "put one beside the other", and the whole list.

**Correction.** About 15 lines and three cases.

### 12-13.89 An address that leads nowhere isn't found in a `match` or a constant

`mosaic_check`. crates/mosaic_check/src/body/address.rs:40-61 (`address`)

13-input.typ:119, rule `link.nowhere`: "An address is written out, or begins with something that is, and leads nowhere, whatever follows."

```mosaic
const site = "ftp://example.org"

export component App {
  property a: bool
  Column {
    Text("1", href: if a { "nope" } else { "/x" })
    Text("2", href: match a { case true => "nope"  case false => "/x" })
    Text("3", href: site)
  }
}
```

`mosaic check c/nowhere_match.mos`.

**Happens.** One warning, for the `if` in line 6. None for the `match` in line 7 and for the constant in line 8, which `tree` finds.

**Should.** All three are written out.

**Correction.** Look into the cases of a `match` and at the value of a constant; about 10 lines and two cases.

### 12-13.90 `tree` says that a turned text has too little contrast, though it is nearly black

`mosaic_scene`. crates/mosaic_scene/src/dump/contrast.rs:32 (`PART`), 282-288 (`low`)

Notes of `tree` on contrast, for a text that is turned

```mosaic
export component App {
  Column(pad: 40px, align: .start) { Text("one two", rotate: 10deg) }
}
```

`mosaic tree c/turned_contrast.mos`.

**Happens.** "Text "one two" has a contrast of 2.34:1 (#a6a8ab on #fdfdff)": the text is nearly black. Its thin lines are smoothed, and hardly a pixel has the full color.

**Should.** No note: the contrast of two colors doesn't depend on how a text is turned.

**Correction.** For a view under a `rotate`, compare the color that is set with what is behind it; about 10 lines and a test.

### 12-13.91 Two notes of `tree` give the size before `scale`, and the name of the inner view

`mosaic_scene`. crates/mosaic_scene/src/dump/problems.rs:354-362, 258-280 (`called`)

Notes of `tree` on what is too small, and on what has no name

```mosaic
export component App {
  Column(pad: 40px, align: .start) { Box(label: "a", width: 60px, height: 40px, scale: 0.5, on click {}) }
}
```

`mosaic tree c/small_scaled.mos; mosaic tree c/row_button.mos`.

**Happens.** "Box button "a" is 60x40px, too small to hit. Make it at least 24px": the tree says 30x20, because of `scale: 0.5`. And "Row button has no name" (c/row_button.mos), where the tree and the program say `Button`.

**Should.** The size on the screen, with "because of `scale`", and the name that the tree uses.

**Correction.** Take the rectangle in the window, and the name of the component; about 8 lines and two tests.

## Refuted

So that nobody looks for them again:

- 13-input.typ:158, Wheel and scrolling: "`position` is always between the limits", and `offset.x` from right to left: It is as described: -700px where the sentence has 700px. But docs/work/local/agents-2.md names the other sign on the web, and `additions.md` 9 decides that the scene "must send `offset.x` from 0 up from right to left". So it is known and has its place in a task.
- 13-input.typ:102, Presses and claims: "A view is `pressed` from `pointer_down` to the end of the press, if it is in the chain", for a view that is `disabled`: c/pressed_disabled.mos shows that it is never `pressed`. The chapter says so too: by *Events*, no view of a chain with something `disabled` in it gets `pointer_down`, and `pressed` begins with that. The test `nothing_disabled_hears_anything` wants it. The sentence for c/gone_press.mos can name `pressed` as well.

## Tests that are missing

Some of them would have found what stands above. The others are for sentences that hold today, where no test would notice if they broke.

- `pointer_cancel` in a gesture without a handler for it: the first phase comes back. And the exception: a gesture that has claimed another press, which isn't over, stays in its phase.
- Gestures with `wheel`, `hover` and `key` in only one of two phases, and that a `key` that one handler of the view has used isn't offered to the next.
- `inert` around a view with a layer in it: the layer is never hit and never gets the focus, what is behind it can be hit, and `when disabled` doesn't hold in it.
- The last call in a turn wins: `focus.to("a")` then `focus.clear()`, and the other way round. And that a call wins against `autofocus` of a view that is made in the same turn.
- The rows for `Segments`, `Rating` and `Tabs` in the table of built-in controls, once it is right: which arrows choose, and which only move the focus.
- The limits of the numbers of a `Font`: `size` 10000px, `line` 100000px, `tracking` 10000px on either side, `weight` 1 and 1000, each with a value beyond it, a negative one, an infinite one, and one that isn't a number.
- Tabs: the next multiple of 8 spaces, and the one after if less than half a space is left (109px and 205px at a tracking of 0.857px and 0.86px in a font of 10px); a tab at the start of a broken line; one in a `Span` with a larger font, which still goes by the font of the `Text`.
- All seven characters that end a hard line, with a vertical tab, a form feed, U+0085 and U+2029 among them: "a\u{b}b\u{c}c\u{85}d\u{2029}e" has five lines.
- Where the glyphs of two `Span`s are in a run from right to left, for hits, for positions of `Pointer`, and for lines under them.
- A line that is wider than the box starts where its paragraph does: with `.clip` and with one long word, for `.end` and `.center`, in both directions.
- `.justify` with U+00A0 among the spaces, and with two hard lines, of which each has a last line that isn't stretched.
- Chinese and Japanese punctuation: a sign with a combining mark is no sign; 39% and 41% of empty width; ink in the middle; a sign of 0.79 times the font size; wide and narrow U+2018 and U+201C.
- The ellipsis is in the font of the last character that is shown, if that is in a `Span` with a larger font or another color.
- `max_lines: 0` and `max_lines: -1` with each of the three values of `overflow`.
- `focus.to` from a `watch`, after an `await`, and from a function that a handler calls.
- The random edits in crates/mosaic_text/tests, with narrow boxes, wrapped lines and both directions: that found c/bidi_left.mos and c/right_skips.mos. Left and Right have to visit every place once, on all lines.
- Random texts of brackets, ideographs, spaces, hyphens and `Span`s of three sizes, against a small model of *Break a hard line* and of the three rules for punctuation.
- Random presses with up to three fingers, claims and disabled views, against a small model of *Presses and claims*: that found c/claim_stays.mos and c/other_finger.mos. After the last finger is up, no gesture is outside of its first phase and nothing is `pressed`.
