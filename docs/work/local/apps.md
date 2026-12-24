# Programs by somebody new
Status: ready
Updated: 2026-12-24 20:13 UTC
Paths: as on the board: new folders in `examples/apps/`

On [the third machine](machine-3.md).

## Done

| Program | What it is | Lines | `mosaic check` |
| --- | --- | --- | --- |
| `examples/apps/board` | A board with cards that are dragged between columns, or moved with the keyboard | 715 | No problems |
| `examples/apps/player` | A music player: records, queue, a waveform to seek in | 749 | One error, `Router`, see 10 |
| `examples/apps/calendar` | A calendar with a week, a month, events that repeat, and a form | 824 | No problems |
| `examples/apps/sheet` | A spreadsheet with formulas, formats, copying and undo | 1004 | No problems |
| `examples/apps/chat` | A chat with rooms that loads older messages while one scrolls | 612 | No problems |
| `examples/apps/notes` | Notes with a small Markdown, search, tags and commands; saves while one writes | 830 | No problems |
| `examples/apps/commander` | A file manager with two panels for the terminal | 652 | No problems |
| `examples/apps/stack` | A game of falling pieces, with keys and swipes | 587 | No problems |

`sheet` is longer than the 800 lines that the task asks for. 304 of them are the formulas. I left it, because what makes it a spreadsheet is that they work.

## How it was tested

With `mosaic check`, a debug build, on the third machine while other jobs ran: entries 1 to 19 first with commit `167c800`, then all of them with the shared branch at `7289aa8`, where they are still the same. A check of a program with five files takes 0.06 to 0.1 s.

Nothing here has run: tests, themes, `app` and specs of the programs aren't checked yet, see 1. To see more in spite of 1, I also checked copies without tests, themes and `app`, which shows the warnings, and copies in which the tests are functions that get a `TestView`. All 71 tests pass that, except for `clock.advance` and the like, see 44. What stands behind `render` and `view.events` was left out there. Whether they pass when they run, nobody knows.

Every entry below was tried again with the program that is printed there, right before it was written down. I learned the language from `skills/` and from the command only. What I had to look up elsewhere is at the end. Some of the entries from 29 to 39 aren't mistakes that I made: I wrote what people from React, SwiftUI and CSS would write, to see where the messages lead.

For crashes I changed words at random in the programs (taken out, doubled, exchanged, one to four places), 1,000 times, and ran `check`, `fix --all` and `fmt` on each. No crash, no hang, and one run over 3 s, which was 20.

What was good, since a list of mistakes doesn't show it: refinement types say with an example what can go wrong, and their fixes were right. Fixes for imports, handlers, keywords, units and quotes from other languages were nearly always right. Services with `with { clock }` make tests short. And the checker is so fast that I ran it after every few lines.

## Questions

None. The first one is answered: this form, no files.

## For others

The entries are in the order of how much they hurt, in each part. The numbers stay the same when the order changes: 1 to 19 are from the first report, 20 to 44 are new. "Should" is a proposal.

The ten that hurt most: 28, 20, 29, 30, 2, 32, 31, 1, 33, 34. In all but two of them, a program that does the wrong thing has no problems, or the advice leads to one.

### Checker

**28. A variable that is called like a case means the case. Silently, a value is lost.**

```mosaic
enum Size {
  case s
  case m
  case l
}
func known(size: Size?) -> bool {
  if let m = size { return true }
  return false
}
```

`no problems in case, 1 file`. As the checker reads it, `known(.s)` is `false`, since `m` is the pattern `.m` and not a new name. I found it in the game, where a piece is an `s`, because I used the variable: `if let s = shape { tint(s) }` says "there is no name `s` here", pointing at the `s` right behind the one that made it. `let s = size else { … }` does the same. `for s in sizes` is at least refused, with "this pattern doesn't match every value". The danger grows with time: a new case `case note` in an enum changes what `if let note = found` means in every place where `found` is of that enum.

After `let`, `if let` and `for`, a bare word should always be a new name, and a case be written `.m`. If it has to stay as it is, a bare case there should be an error: "`m` is a case of `Size` here. Write `if size == .m`, or choose another name."

**20. The fix for `await a.b().c()` makes a hundred `await`s.**

```mosaic
async func load(id: int) -> Result<string, string> needs { http } {
  let answer = await http.get("https://example.com/$id").map_error(e => e.message)?
  return .ok(answer.body)
}
```

```
error[async.task_value]: a task can only be named, awaited or left alone, not used as a value
maybe: wait for its result, a `Result<Response, HttpError>`
2 +   let answer = await await http.get("https://example.com/$id").map_error(e => e.message)?
```

`mosaic fix --all` writes 100 times `await` ("100 problems fixed in 1 file"), and the error is still there. In a program with three files it takes 5 s. The fix that works is `(await http.get("https://example.com/$id")).map_error(e => e.message)?`: the parentheses go around the call and not in front of it. `await http.get(url).json()`, which people write out of habit, ends the same way. Two more things follow. `fix` should give up on a place when its own fix brings back the same error there. And the skills should have the line with the parentheses, since every program that loads something needs it.

**29. The advice for changing an item of a list leads to a program that does nothing.**

```mosaic
struct Todo { text: string, done: bool }
component A {
  state todos = [Todo("Pack", false)]
  func finish_all() {
    for todo in todos { todo.done = true }
  }
  Button(on click => finish_all()) { "Finish ${todos.count}" }
}
```

```
error[assign.target]: `todo` is bound by a pattern, so it can't be assigned to
  = a `var` can start with its value: `var new = todo`
```

Whoever follows that writes `var new = todo` and `new.done = true`. This has no problems and changes nothing, because `new` is a copy. The same happens with a parameter (`func toggle(todo: Todo) { todo.done = … }`) and with `var item = todos.find(…) else { return }`. It is the first thing that somebody from JavaScript, Python, Swift with classes or Dart writes.

The message should say that `todo` is a copy, and show `for i in 0..<todos.count { todos[i].done = true }` or `todos = todos.map(t => t.with(done: true))`. And there should be a warning for a `var` that is changed and not read afterwards: "nothing reads `new` after this, so the change is lost".

**30. A lost error isn't mentioned.**

```mosaic
component Save {
  property text: string
  consume files
  Button(on click => await files.write("note.txt", text)) { "Save" }
}
```

`no problems`. The `Result` says that saving failed, and nobody reads it. The person closes the window and the text is gone. `names.sorted()` as a statement gets "nothing uses this value", so the check exists, it only leaves out calls that do something. A dropped `Result` should be a warning, with `if let .error(e) = await …` as the way out and `let _ = await …` for those who mean it.

**2. The help for `int` instead of `Ratio` leads to a program that is always wrong.**

```mosaic
component A {
  property done: int
  property count: int
  Progress(label: "Steps done", value: done / count)
}
```

```
error[type.mismatch]: this is an `int`, and a `Ratio` is expected
  = a unit says what the number means: `(done / count) * 1x`
```

`(done / count) * 1x` is accepted, and shows 0% until everything is done, because `int / int` has no fraction. A share of something is the most common reason to need a `Ratio`. When the value is a division of two `int`s, it should propose `float(done) / float(count) * 1x`, or there should be something shorter, see 12.

**32. The answer of a `key` handler gets lost.** Three programs without an error, and in each of them the key goes on to the views around although it was used:

```mosaic
component A {
  state open = false
  func pressed(k: Key) -> bool {
    open = k.is(.enter)
    return open
  }
  Column {
    Column(on key(k) => if open { false } else { pressed(k) }) { Text("$open") }
    Column(on key(k) {
      open = !open
      pressed(k)
    }) { "b" }
    Column(on key(k) => "yes ${k.text}") { "c" }
  }
}
```

The only message is "nothing uses this value" for `false` in the first one. In the first, `=> if …` is a value everywhere else in the language, also in `func f() -> int = if …`, so it should be one here. In the second, a `return` is missing: a function with a result gets `function.missing_return` and the fix `return`, a `key` handler should too. In the third, a `string` is no answer to whether the key was used.

**31. A field without `on change` gets the fix that makes it useless.**

```mosaic
component A {
  state name = ""
  TextField(label: "Name", value: name)
}
```

`event.unhandled`: "maybe: handle it", `TextField(label: "Name", value: name, on change(_) { })`. That is accepted, and a field in which nobody can type. When `value` is a `state` of this component, or an `event …_change` belongs to the property, the fix is `value: bind name`. The same for `Checkbox`, `Slider`, `Select` and one's own components with `value` and `change`.

**1. "No problems" is also said about what wasn't looked at.** Belongs to what isn't finished: tests, themes, `app`, specs and `use`. But the message is what misleads. Somebody new believes it.

```mosaic
component A {
  consume clock
  Button(use Nonsense, on click {}) { "Go" }
}
theme Quay { look { hue = "red"; shoe = 5.0 } }
test "a" {
  let view = render A(nothing: 3)
  view.find(.nonsense, 5).fly()
}
```

`no problems in silent, 1 file`. There are seven mistakes in it. Besides, one test, theme, `app` or `use` in a file silences all warnings about that file, also those about its other parts: here that nothing uses `clock`. So a program with tests never hears of an unused name or import. Until that is done, it should say `no problems in silent, 1 file. Not checked yet: 1 test, 1 theme, 1 template`.

**33. A `watch` that changes what it watches stops itself.**

```mosaic
component A {
  consume http
  state unsent: List<string> = []
  watch unsent {
    for text in unsent {
      if await http.post("https://example.com", body: text) is .ok { unsent.remove(at: 0) }
    }
  }
  Button(on click => unsent.push("a")) { "Send" }
}
```

`no problems`. As I read section 7 of `language.md`, `remove` starts the watch again and stops the run that is going on, which has begun to send the second text by then. So the second one may be sent twice. I haven't seen it, since nothing runs yet. `notes` had this in the queue for saving; now it counts changes in a second state and watches that. A warning would help: "this changes `unsent`, which starts this `watch` again and stops what it still does".

`watch count { count += 1 }` has no problems either, and can only end in `turn.endless`.

**44. When tests are checked, `clock.advance` will be refused.** Belongs to 1, and is meant for whoever does it now. In a function, the checker says this already:

```mosaic
service store {
  async func load() -> string
}
service FakeStore for store {
  state asked: int = 0
  async func load() -> string {
    asked += 1
    return "a"
  }
}
func f() -> int {
  let clock = TestClock()
  clock.advance(1s)
  let store = FakeStore()
  return store.asked
}
```

"`TestClock as clock` has no member `advance`", "`TestClock as clock` has no members", and the same for `asked`. A fake with something of its own to ask for is what nearly every test in the skills and here uses.

**34. What was loaded is used without looking whether it is there, and the message doesn't say how.**

```mosaic
component A {
  consume files
  async computed names = files.list("/")
  Column {
    for name in names { Text(name) }
  }
}
```

"`for` can't go through a `Load<List<string>, FileError>`", "lists, sets, maps, texts and ranges of integers have items". `names.count` gives "`Load<List<string>, FileError>` has no member `count`", without any help. Everybody writes this at first. Both should say: "`names` is loading, loaded or failed: `match names { case loading => … case ready(names) => … case failed(e) => … }`, or `names.value ?? []`", with the names of the cases as they are.

**3. An event with an answer gets a message that doesn't lead anywhere.**

```mosaic
component Card {
  event step(k: Key) -> bool
  Box(role: .button, label: "Card", on key(k) => step(k))
}
```

```
error[syntax.same_line]: expected an operator or a new line, but found `->`
```

It should say that events have no answer, and what to do instead. The obvious next try, `property step: (Key) -> bool`, fails too, with `effect.hidden`: a function with a result can't have effects. That message is good, but it leaves the question open that everybody has who wraps a view with `on key`: how does the component tell its root view that the key was used? The answer that I found: a pure `func way(k: Key) -> Direction?` decides, and an event does it. Skills and `mosaic explain effect.hidden` should show that.

**4. The proposed `key` is wrong when the items change.**

```mosaic
struct Step { text: string, done: bool = false }
component Steps {
  state steps = [Step("Pack")]
  Column {
    for (i, item) in steps.enumerated() {
      Checkbox(label: item.text, value: item.done, on change(v) => steps[i].done = v)
    }
  }
}
```

```
maybe: use `item` to tell the items apart
5 +     for (i, item) in steps.enumerated() key item {
```

With this, a step that is checked off is another item: the checkbox goes away and comes back without focus and motion. Two steps with the same text and state are the same key. For a struct without an `id` it should propose the position `i` when there is one, and say what a key has to be: the same for as long as it is the same thing. For a struct with an `id` it proposes `item.id` already, and that is right.

The first line of the message is hard to read as well: "this shows `StageColumn`, which holds `IconButton`, which holds `Tooltip`, which holds a `Layer`, which can be open, and nothing says which item it belongs to". It could begin with what to do: "the items of this loop need a `key`, because `Layer` in `StageColumn` remembers whether it is open".

**35. Conditions in a view, as React and Swift write them.**

```mosaic
component A {
  property count: int
  Column {
    Text("a")
    count > 3 && Text("many")
  }
}
```

Two errors, "this is a `bool`, and only views and texts can be shown" and "a condition is a `bool`, and this is a `View`", and no way out. `a ? b : c` has a fix that is right, so this one could have one too: `if count > 3 { Text("many") }`.

```mosaic
component A {
  state user: string? = none
  Column {
    if user { Text(user) }
    if !user { Text("Nobody") }
  }
}
```

The fix for the first is `if user != none { Text(user) }`, and then `Text(user)` still fails, since the test doesn't change the type. `if let user = user { Text(user) }` is right. For the second it proposes `!(user != none)`: `user == none`.

**21. `await` in a handler that says whether the key was used.** Ctrl+S that saves:

```mosaic
component Editor {
  consume storage
  state text = ""
  async func save() { storage.set("text", text) }
  Column(on key(k) {
    if k.shortcut("s") {
      spawn save()
      return true
    }
    return false
  }) { TextField(label: "Text", value: bind text) }
}
```

"`spawn` can only stand in code that can wait, such as an `async` function", and the same for `await`. `mosaic explain async.no_wait` says that both "stand in an `async func`, a handler, a `watch` or a `mount`", so this handler should do. What works is `save()` alone, which looks like a forgotten `await`. The message should say: "a `key` handler answers at once. Write `save()`, it goes on by itself."

**5. An empty `draw` or `layout`, or one with a wrong name inside, is accepted.**

```mosaic
draw Bars(levels: List<float>) {
  func painting(canvas: Canvas, size: Size) {}
}
layout Lanes(gap: px) {
  func place(children: Children, limits: Limits) -> Size = Size(1px, 1px)
}
component A {
  Lanes(gap: space.sm) { Bars(levels: [1.0]) }
}
```

`no problems in draw_empty, 1 file`. It should say that `Bars` needs `func paint(canvas: Canvas, size: Size)`, and `Lanes` needs `func arrange(children: Children, limits: Limits) -> Size`. This would also teach the form, which stands nowhere in the skills, see 11.

**25. There is no way to say that a view shows another thing now.**

```mosaic
component Room {
  property id: string
  state draft = ""
  TextField(label: "Message", value: bind draft)
}
component A {
  state chosen = "a"
  Column {
    Button(on click => chosen = "b") { "Other room" }
    Room(id: chosen) key chosen
  }
}
```

Without `key chosen`, the draft for room `a` stands in room `b`, a well-known mistake in React. With it, the fix is `Room(id: chosen); key; chosen`. `Room(id: chosen, key: chosen)` gives "`key` is an event". What works is a loop with one item, `for id in [chosen] key id { Room(id: id) }`, as in `chat`. It should be possible to write it as above, or the messages should show the loop. A warning would be good too: a component with `state` whose property `id` changes.

**36. `Dialog(open: open)`** gives "`Dialog` has no property `open`", "it has `title`, `children`, `actions`, `cancel`, …". The same for `Sheet`. Every other toolkit has it. For `visible:` the message is right, "show a view only sometimes with `if visible { … }`", and `open:` should get the same.

**37. A button with only an icon passes.** `Button(icon: .trash, on click => count = 0)` without a text has no name for a screen reader, and no message. `Row(on click => …) { Icon(.trash) }` does get `access.no_label`, "this can be used, and has no name for people who only hear the program". Proposal: the same here, with the fix `IconButton(icon: .trash, label: "…", …)`.

**38. A value that needs two lines.** I ran into this in three programs of eight:

```mosaic
struct Name {
  text: string
  computed short: string = {
    let parts = text.split(" ")
    return parts.first ?? ""
  }
}
```

The message is good, "a value that needs several statements is `run(() => { … })`". It could also be a fix, since it is only text around the braces. The next try, `computed short: string { … }` as in Swift, gives "expected `=`, but found `{`" without help. The skills never mention `run`. Better still, `computed short: string { … return … }` could be allowed: a `func` has both forms, `= value` and `{ … }`, and one expects that here as well.

**22. A keyword as a name gives seven errors.**

```mosaic
func go(to: int, extend: bool) -> int = if extend { to } else { 0 }
func a() -> int = go(1, extend: true) + go(2, extend: false)
```

Three of them say "`extend` is a keyword and can't be a name", four are follow-up errors in the body, and the fix `extend_` changes one place each. After a parameter is called like a keyword, the parser could take the word as that name for the rest of the function. The words that start only a declaration (`extend`, `trait`, `draw`, `layout`, `gesture`, `theme`, `window`, `route`, …) could be allowed as names of parameters altogether. `keep`, `given` and `window` are common ones.

**39. Messages for arguments from CSS that lead elsewhere.** `mosaic check` is very good at these (`margin`, `position`, `z_index`, `class`, `"10px"`). Four are not:

```mosaic
component A {
  Column(border: 1px) { Text("b", weight: .bold) }
}
```

- `weight` on a `Text`: "here it is written as `fill: 1fr`". For a `Text` it means `font: font.body.bold`.
- `border: 1px`: "this is a `px`, and a `Border` is expected", and a warning that "this color is written out", with `raw 1px` as the way out. It should say `border: color.line` or `Border(color.line, 1px)`, and nothing about a color.
- `shadow: true` and `radius: 50%` say which type is expected, and not `shadow.md` and `radius.full`.
- `Icon("trash")` and `Image("cat.png", …)`: "this is a `string`, and an `IconData` is expected". `.trash` would be the fix, and `asset("cat.png")` for the picture, see 26.

**23. `.ok` without a value.**

```mosaic
func check(age: int) -> Result<void, string> {
  if age < 0 { return .error("too small") }
  return .ok(())
}
```

"`()` is not a value; an expression is missing. A function without parameters is written `() => …`". It is `.ok()`, which stands neither in the message nor in the skills. `Result` with nothing in it is what every function that saves returns.

**6. `property` in a `draw` gives a message about the wrong place.**

```mosaic
draw Bars {
  property levels: List<float>
  func paint(canvas: Canvas, size: Size) {}
}
component A { Bars(levels: [1.0]) }
```

```
error[syntax.expected]: expected `func`, `spec` or `}`, but the line ends
 --> draw2.mos:1:12
1 | draw Bars {
  |            ^
error[component.unknown_argument]: `Bars` has no property `levels`
maybe: use `level`
```

`mosaic docs Sparkline` lists the parameters of a `draw` like properties of a component, so this is what one writes. It should point at `property`, say that what a `draw` takes stands in its parentheses, `draw Bars(levels: List<float>)`, and be quiet about its uses.

**7. For a distance or color that the theme has, `raw` is proposed.**

```mosaic
component A {
  Column(gap: 2px, pad: 4px) { Text("a") }
}
```

`maybe: say that it is meant to be the same in every theme`, `gap: raw 2px`. `mosaic fix --all` makes `raw` of all of them, which is the opposite of what the message wants. `2px` is `space.xxs` and `4px` is `space.xs`: these should be the proposals, and the closest token when none is equal. `raw` can be a second one.

**24. `?? return`.** `let name = names.get(3) ?? return "none"`, as in Kotlin, gives "expected an expression after `??`, but found `return`". It should show `let name = names.get(3) else { return "none" }`. The same for `break` and `continue`.

**8. `Ratio`, `Duration` and `deg` have no `clamp`.**

```mosaic
func f(a: Ratio, b: Ratio) -> Ratio = (a + b).clamp(0%, 100%)
func g(a: Duration) -> Duration = a.clamp(0s, 3s)
```

The first says "this is a `float`, and a `Ratio` is expected", because `clamp` is found at `float`, and proposes `((a + b).clamp(0%, 100%)) * 1x`. The second says that `Duration` has no member `clamp`. `px`, `int` and `float` have it, and `clamp(a, 0%, 100%)` works for all. Either all of them get it, or the message names `clamp(…)`.

**9. `lambda.stale` also warns where nothing can go wrong.**

```mosaic
func groups(sizes: List<int>) -> List<int> {
  var out: List<int> = []
  var group: List<int> = []
  for size in sizes {
    if size == 0 {
      out.append(sizes.map(n => n * group.count))
      group = []
    }
    group.push(size)
  }
  return out
}
```

"This lambda keeps the value that `group` has now", and "`group` gets another value here, which the lambda doesn't see". `map` calls the lambda at once and forgets it, so nothing is seen too late. A function type without effects can only be stale when it is kept: in a state, in a struct, in what is returned. Collecting in groups is the usual form of such loops.

**10. `Router()` isn't known.** Belongs to `app`, which isn't finished. `component Main { Router() }` gives "there is no name `Router` here", "maybe: use `router`". The proposal is wrong, and `mosaic docs Router` shows the service. `mosaic new --template site` makes a program with this error, so the first thing that somebody new sees is a mistake.

**40. Two values can't be exchanged.** `(x, y) = (y, x)` gives "this is the result of an expression, so nothing can be assigned to it", though `var (x, y) = pair` is fine. Turning a piece of the game needs it. Either allow it, or say "assign one after the other".

**27. `refine.unproved` names the bound that holds.**

```mosaic
type Minutes = int where self >= 0 && self <= 1440
struct Event { start: Minutes, length: Minutes }
func end(e: Event, shift: int) -> Minutes = min(e.start + shift, 1440)
```

"This can be at most 1440, and `Minutes` is only for `self >= 0 && self <= 1440`". The part that is missing is that it can be below 0. The example below it, -1, says so, and the fix is right. "This can be below 0" would be enough.

**41. `$HOME` in a text.** `"echo $HOME"` gives "there is no name `HOME` here", and for `$PATH` it proposes `$Path`. When the name isn't there, the message should add that a `$` is written `\$`.

### Language and library

**43. More that I missed**, in the second half of the programs. It goes on from 14.

| Missing | Where it hurt |
| --- | --- |
| A background for a `Span`. `text.children` says that it has no box | Marking what was searched for, in `notes`: it is colored and underlined now, and looks like a link |
| Telling a screen reader something that isn't on the screen | `stack` has a `Text` with `height: 0px` that names the next piece. I don't know whether that is read |
| `files`: whether something is a folder, its size and date, making a folder, renaming, copying | `commander` asks `list` of every name to find out what is a folder, and can't make one |
| `List.indices`, `take_while`, `drop_while`, and `upper` and `lower` of a `char` | Everywhere a little |
| A name for the parameters of a function type: `(place: Place, alone: bool) -> …`. The message is good | `sheet` has a comment instead |
| Passing events on. A component in the middle repeats every event of the one inside | `StageColumn` in `board` passes on seven |

**42. "1 cards".** Four of my eight programs had this mistake when I looked for it, all in texts like `"${tasks.count} cards"`. They now have the same `extend int { func of(one: string, many: string) -> string }`. Belongs to `languages` on the board, and is a reason not to leave plurals to those who translate. Neither the skills nor `language.md` say a word about texts in several languages.

**26. Pictures of one's own.** `language.md` has `asset("logo.png")`, and the checker says "there is no name `asset` here". The skills don't mention it, `mosaic docs asset` finds nothing, and `mosaic docs Image` names only `image.url` and `image.bytes`. So at the moment there is no way to put a picture file into a program that checks.

**14. Things that I missed.** Each made a program worse:

| Missing | Where it hurt |
| --- | --- |
| Dragging a view onto another one, or to another place in a list. `on drop` is for files and text | `board` measures every card with `on resize` and calculates the place itself: 60 lines |
| A way to scroll to something: `Scroll` tells where it is and can't be told | `calendar` can't open at 8 o'clock, so it folds away the hours before 7 |
| Sound. `mosaic docs audio` finds nothing | `player` only pretends to play |
| A field for a time of day. There is `DateField` and `Time` | `calendar` uses a `Combobox` with 96 quarters of an hour |
| A distance in parts of the parent for `offset_x`: only `px` | `calendar` reads `self.width` to put events side by side |

**11. `context` needs a default, also when there is none that makes sense.**

```mosaic
context today: Date
```

"`context` needs a value: `today = …`". It should be `today: Date = …`, since the type is there already. I wrote `Date(1970, 1, 1)`, and a card that somebody shows without `provide` now has a wrong date instead of an error. `service.missing` finds a service that nobody provides. The same would be good here.

**12. The share of two numbers is long.** `float(task.finished) / float(task.steps.count) * 1x` for a progress bar of 2 out of 3. Something like `Ratio.of(2, 3)`, which gives 0% for 0 of 0, would be shorter and safer.

**13. `Heading` can't be cut.** `Heading(title, level: 1, overflow: .ellipsis, fill: true)` gives `component.unknown_argument`. The names of documents, songs and people are headings in bars and cards all the time, and the skills say that text in a row needs `overflow: .ellipsis`. What is left is `Text(title, role: .heading, level: 1, …)`. `overflow` and `max_lines` belong to `Heading`, and to `Link` as well.

### Skills

**15. The skills write two statements on one line, and the parser refuses that.** `state.md` has `on click { saving = true  defer saving = false  await store.save(note) }` and `watch query { await clock.sleep(300ms)  run_search(query) }`. As a program:

```mosaic
component A {
  consume clock
  state query = ""
  state found = ""
  watch query { await clock.sleep(300ms)  found = query }
  Text("$found")
}
```

"Expected an operator or a new line, but found `found`", with the fix `;`. The fix is right. `;` is mentioned nowhere in the skills. Oddly, `since = clock.now()  go down` in `input.md` is accepted, and so are two views on a line.

**17. `draw` and `layout` are named, but their form isn't shown.** `components.md` says nothing about them, `mosaic-port` maps `Canvas` to `draw` and `GeometryReader` to `layout`, and `mosaic docs draw` finds `SidebarLayout`. One example of each in `style.md` would be enough. `gesture` has one, and that worked at once.

**16. The example for services in `state.md` doesn't check.** `struct Product` is private and `export service cart` shows it: `export.private_type`, twice. It needs `export struct`, or a service without `export`.

### Tools

**18. `mosaic docs`**

- `mosaic docs Column` prints the character U+FFFD in place of a line break: `removes them�again`.
- `mosaic docs TableColumn` prints `view: (T) -> View)? = none` and `order: (T, T) -> Order)? = none`. The first parenthesis is missing.
- `mosaic docs Ratio` and `fr` show other things that contain the word. `Codable`, `Equatable`, `.cases` and `while` aren't there either, though messages and signatures name them. The words of the language, such as `spec`, `gesture`, `draw`, `watch` and `defer`, find `Spacer`, `SidebarLayout` or nothing. Someone who writes them without the skills has nowhere to look.
- `NavItem` is "an entry of a `Sidebar`". That is called `SidebarLayout`.
- `List.insert` and `List.sorted` describe their parameters as `index` and `key`, and they are called `at` and `by`.

**19. The preview of a fix shows the wrong indentation.** For

```mosaic
service s {
  consume storage
  state a = 1
}
```

`mosaic check` shows `2 +     state a = 1` as what the fix leaves, with four spaces. `layout.cyclic` shows its `width: .fill` behind the last argument, on the line of a handler. `mosaic fix` formats afterwards, so the file is right and only the preview isn't.

### What I had to look up in `language.md`

| What | Why the skills weren't enough |
| --- | --- |
| The name and the parameters of the function in a `layout` | See 17. I had guessed right, but the checker accepted wrong names as well, so I couldn't know |
| Whether a `click` follows a drag, and when `.started` comes | `input.md` says that a gesture can `claim()`, but nothing about `on drag`. A card that opens on click and can be dragged is common |
| How a picture file gets into a program | See 26 |
| When a `watch` starts again, and what happens to the run before | `state.md` says "drops its previous run", and not that its own changes do that too, see 33 |
