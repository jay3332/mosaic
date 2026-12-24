# Programs by somebody new
Status: question
Updated: 2026-12-24 19:54 UTC
Paths: as on the board: new folders in `examples/apps/`

On [the third machine](machine-3.md).

## Done

| Program | What it is | Lines | `mosaic check` |
| --- | --- | --- | --- |
| `examples/apps/board` | A board with cards that are dragged between columns, or moved with the keyboard | 710 | No problems |
| `examples/apps/player` | A music player: records, queue, a waveform to seek in | 749 | One error, `Router`, see 10 |
| `examples/apps/calendar` | A calendar with a week, a month, events that repeat, and a form | 819 | No problems |

Five more follow: a spreadsheet, a chat, notes, a file manager for the terminal, a game.

## How it was tested

With `mosaic check` from commit `167c800`, a debug build, on the third machine while other jobs ran. A check of a program with five files takes 0.06 to 0.1 s. Nothing here has run: tests, themes, `app` and specs of the programs aren't checked yet, see 1.

Every entry below was tried again with the program that is printed there, right before it was written down. I learned the language from `skills/` and from the command only. What I had to look up elsewhere is at the end.

## Questions

1. Are entries of this kind useful as they are, or do you want the small programs as files too? I go on in this form.

## For others

The entries are in the order of how much they hurt. The numbers stay the same when the order changes. "Should" is a proposal.

### Checker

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

With this, a step that is checked off is another item: the checkbox goes away and comes back without focus and motion. Two steps with the same text and state are the same key. For a struct without an `id` it should propose the position `i` when there is one, and say what a key has to be: the same for as long as it is the same thing. With an `id` in the struct, `key item.id`.

The first line of the message is hard to read as well: "this shows `StageColumn`, which holds `IconButton`, which holds `Tooltip`, which holds a `Layer`, which can be open, and nothing says which item it belongs to". It could begin with what to do: "the items of this loop need a `key`, because `Layer` in `StageColumn` remembers whether it is open".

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

### Language and library

**11. `context` needs a default, also when there is none that makes sense.**

```mosaic
context today: Date
```

"`context` needs a value: `today = …`". It should be `today: Date = …`, since the type is there already. I wrote `Date(1970, 1, 1)`, and a card that somebody shows without `provide` now has a wrong date instead of an error. `service.missing` finds a service that nobody provides. The same would be good here.

**12. The share of two numbers is long.** `float(task.finished) / float(task.steps.count) * 1x` for a progress bar of 2 out of 3. Something like `Ratio.of(2, 3)`, which gives 0% for 0 of 0, would be shorter and safer.

**13. `Heading` can't be cut.** `Heading(title, level: 1, overflow: .ellipsis, fill: true)` gives `component.unknown_argument`. The names of documents, songs and people are headings in bars and cards all the time, and the skills say that text in a row needs `overflow: .ellipsis`. What is left is `Text(title, role: .heading, level: 1, …)`. `overflow` and `max_lines` belong to `Heading`, and to `Link` as well.

**14. Things that I missed.** Each made a program worse:

| Missing | Where it hurt |
| --- | --- |
| Dragging a view onto another one, or to another place in a list. `on drop` is for files and text | `board` measures every card with `on resize` and calculates the place itself: 60 lines |
| A way to scroll to something: `Scroll` tells where it is and can't be told | `calendar` can't open at 8 o'clock, so it folds away the hours before 7 |
| Sound. `mosaic docs audio` finds nothing | `player` only pretends to play |
| A field for a time of day. There is `DateField` and `Time` | `calendar` uses a `Combobox` with 96 quarters of an hour |
| A distance in parts of the parent for `offset_x`: only `px` | `calendar` reads `self.width` to put events side by side |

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

**16. The example for services in `state.md` doesn't check.** `struct Product` is private and `export service cart` shows it: `export.private_type`, twice. It needs `export struct`, or a service without `export`.

**17. `draw` and `layout` are named, but their form isn't shown.** `components.md` says nothing about them, `mosaic-port` maps `Canvas` to `draw` and `GeometryReader` to `layout`, and `mosaic docs draw` finds `SidebarLayout`. One example of each in `style.md` would be enough. `gesture` has one, and that worked at once.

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
