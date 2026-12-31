# Input, focus and accessibility

## What comes for free

- A view with `on click` is a control: it can be focused, reacts to Enter, Space and assistive technology, and shows a focus ring. A link, which is a view with an `href`, reacts to Enter and not to Space, which scrolls.
- It must have a name: the text inside, or `label: "Close"`. Pictures too: `label: "Ana smiling"`, or `label: .decorative`.
- Say so when it isn't a button: `role: .tab, selected: active`. Library components do. `mosaic docs Role` lists the roles.

## Events

`click(p)`, `double_click`, `long_press`, `context_menu`, `hover(inside)`, `pointer_down(p)`, `pointer_move(p)`, `pointer_up(p)`, `drag(d)`, `wheel(w)`, `key(k)`, `key_up(k)`, `focus`, `blur`, `appear`, `resize(size)`, `drop(items: List<DropItem>)`, `paste(items)`. A `Scroll` also has `change(position)` and `pull(p)`.

Something that goes to another place, such as a card, a row or a file, needs no `drag`. One view has `carry`, another takes it with `drop`:

```mosaic
import std.ui.{CardButton}

struct Task { id: string, title: string, stage: string }

component Lane {
  property stage: string
  property tasks: List<Task>
  event open(id: string)
  event put(task: Task, before: Task?)

  Column(
    height: .fill,
    gap: space.sm,
    role: .group,
    label: stage,
    when targeted { set background = color.accent_soft },
    on drop(task: Task, before: Task?) => put(task, before),
  ) {
    for task in tasks key task.id {
      CardButton(carry: task, when carried { set shadow = shadow.lg }, on click => open(task.id)) {
        task.title
      }
    }
  }
}
```

- The parent puts it there: `tasks.place(task.with(stage: "Done"), before: before, by: t => t.id)`. `before` is the item behind the place, `none` the end.
- The mouse, fingers, Alt with Up or Down, the room between the others, scrolling at the edges and what a screen reader says all come with it. Add no keys and no `offset_x` for it. Items of a `lazy` column work too.
- The type decides what fits, so it is always written. `on drop(task: Task)` takes it onto the view as a whole, such as a bin. `on drop(task: Task, before: Task?) if tasks.count < 3 => …` only while the condition holds, which can't use `before`.
- `carry: if is_locked { none } else { task }` keeps one in its place. Between two items the order is that of one `for`, directly in a `Column`, `Row`, `Flow` or `Grid`.
- `Grip(label: "Move ${task.title}")` in the item is a handle, which a finger can move at once. Without one it has to rest for half a second. Any view is a handle with `grip: true`, also a `MenuItem`. A row that isn't a button should have one.
- In a test: `view.find(.button, "Write").drag(to: view.find(.button, "Read"))`.
- The innermost view with `on click` gets the click. The ones around it don't.
- `p.kind` says what pressed: `.mouse`, `.touch`, `.pen`, `.keyboard` for Enter and Space, `.assistive` for a screen reader. Ask for the kind you mean, as in `p.kind == .touch`, and let everything else be the general case.
- A `drag` begins with the press and ends also when it was only a click, so ask how far it went. No click follows once a mouse has moved 3px, or a finger 10px. `d.x_ratio` is what a slider needs.
- A `Drag` doesn't know which keys and which button are held. Where these mean something, use `pointer_down`, `pointer_move`, `pointer_up` and `pointer_cancel`, with a state for what is held.
- `on wheel(w)` uses the wheel, so nothing around it scrolls. With a condition, it only does if that holds: `on wheel(w) if w.modifiers.control => …`. `w.position` is where the pointer is. Two fingers on a trackpad that move apart are a wheel with Control and less than `0px` in `w.delta.y`.
- To enlarge a picture, a plan or a table with two fingers, take `Zoomable`. For a canvas or a map of your own: `use Pinch(pulls: .both, on change(p) => zoom = zoom.after(p))` with `state zoom = Zoom()`, which has `times` and `offset`, `by(1.5, at: middle)` for a button, `inside(size)` for no empty edges, and `place(at)`. Tests: `found.pinch(2)`.
- Say with `if` which keys a handler is for: `on key(k) if k.is(.escape) => close()`, `on key(k) if let to = way(k), to != at => go(to)`. If the condition holds, the key is used, and the body gives no value and may `await`. If not, the next handler is asked. A view can have any number of them, and after them one without a condition. Only `wheel` and `drop` can have one too: `on click => if ready { … }`.
- A `key` handler without a condition returns `true` when it used the key. Otherwise the key goes to the view around it. Events give no answer, so the component decides by itself, and tells the parent with an event.
- `on pull(p)` of a `Scroll` tells how far a finger pulls it down beyond its start, as `p.distance`, and once with `p.let_go` when the finger is lifted. A mouse can't do that, so something else has to do the same. `PullToRefresh` is that, with a button. Tests do it with `found.pull(150px)`.
- `on key_up(k)` runs once in the view whose `key` handler used the key, when it is let go, or earlier when the window or the view loses the keyboard. So it ends what `key` began: `on key_up(_) => speed = 0`. It needs an `on key` that gives `true` beside it.
- `window.active` is true while the window has the keyboard, `window.visible` while it isn't minimized or in a tab or app in the background. Both are values as `self.width` is, also in a service. To pause: `watch window.active { if !window.active { is_paused = true } }`. To save before a phone stops the app: `watch window.visible { … }` with `storage`.
- `window.set_full_screen(on)` fills the screen. Show what `window.full_screen` says, because people can leave it without the program. In a browser it works only right after a press.
- To keep the screen on, have a small component whose `mount` waits with `await window.keep_awake()`, and show it while it matters: `if is_playing { Awake() }`. It ends only when that doesn't work, with `unsupported` or `refused`: say so.
- `haptics.tap(.success)`, with `import std.haptics.{haptics}` and `consume haptics`, is a short tap that a finger feels on a phone: `.selection` for each step of a choice, `.impact` for what snaps into place, `.success`, `.warning`, `.error`. It does nothing elsewhere and never says so, so show the same on the screen. In a test, `TestHaptics()` has `taps`. `Switch`, `Slider` at its ends, `PullToRefresh` and `SwipeRow` do it by themselves for a finger on a phone, so don't add one there. `provide control_taps = false` in the `app`, with `import std.ui.{control_taps}`, leaves these out. A view with `carry` that a finger picks up by resting on it always taps on a phone.
- `await speech.say("Peel the onions", language: "en")`, with `import std.speech.{speech}` and `consume speech`, reads a text aloud and ends with it: `.ok`, or `.error(problem)` with a `problem.message` for people. Cancelling the task stops the voice, so put it into the `mount` of a component that is there as long as it reads. Without `language` it is that of the program. Browsers want a press on the page before. In a test, `TestSpeech(waits: true)` has `said`, `languages`, `now` and `finish()`. It isn't for screen readers.
- `window.announce("Moved to Done")` has a screen reader say what isn't on the screen, `urgent: true` at once. For a text that is on the screen, use `live: .polite`.
- `k.shortcut("s")` is Command+S on Apple systems and Control+S elsewhere, `k.shortcut("z", shift: true)` the same with Shift, `k.types("p")` a letter alone. Shortcuts of the whole app belong on its outermost view. A key that is pressed in a dialog or another `Layer` stays there.
- What has a name and a shortcut is a `Command`: `computed save = Command("Save", icon: .check, keys: Shortcut("s"), disabled: !is_changed, run: () => write())`. Then `Button(command: save)`, `IconButton(command: save)` or `MenuItem(command: save)` has the text, the click, the keys and `disabled`. Write no `on click` and no `on key` for it. Any other view takes `command: save` too, and gives its own look.
- The keys of a command are heard in the whole window while a view with it is there. Those of a closed menu, of the palette or of nothing on the screen go to the outermost view: `Column(commands: [find, save])`. In a row that can be pressed, a command is for the row with the focus: `Shortcut.types("e")` archives that mail. A letter that is typed into a field runs no command. Give no command of the whole window a letter alone: take `Shortcut("e")` there.
- Before a command runs, a field with the focus gets `blur` and then `focus`, and keeps the focus, so what it stores `on blur` is there for `save`. An `on focus` that opens something looks at `self.focused` in `on blur`, which is `true` only then.
- `Shortcut("s")` is a value that `save.fits(k)` asks for in a handler, and `keys: save` shows in a `Tooltip` as ⌘S or Ctrl+S. `Shortcut.types("n")` is a letter alone, `Shortcut.key(.f5)` a key with a name. Other texts at the end of a `MenuItem` are its `detail`.
- What is typed into a field goes to the field, never to an `on key` around it. So `on key(k) if k.types("n") => add()` on a page takes no letter out of its fields: don't ask whether somebody is typing. On the field itself a handler comes before typing: `TextField(…, on key(k) if k.types(",") => add_tag())`. All other keys (Enter, Escape, Tab, Backspace, arrows, shortcuts) go to the handlers around a field first.
- An `on key` around a button hears Enter and Space before it, and if it uses them, they never press the button. Leave them alone, or know with `on focus` and `on blur` around the buttons when one of them has the focus.
- Gamepads: `import std.gamepad.{gamepad}`, `consume gamepad`. An ordinary program writes `mount { await gamepad.as_keys() }` in its first component: the cross and the left stick are arrow keys that go from view to view, `south` is Enter, `east` is Escape or goes back, and the shoulder buttons are Tab and Shift+Tab. A game calls that only in its menu, and otherwise reads once per frame: `let pad = gamepad.read()`, then `pad.left.x`, `pad.right_trigger`, `pad.holds(.south)`. Write no dead zone. `await gamepad.listen(press => …)` hears presses. Buttons are places, so show `pad.sign(.south)` of one in `gamepad.pads`, never a letter of your own. `mosaic try 'pad right; pad south'` presses them, and `'hold pad south; wait 500ms; release pad south'` holds one, as `hold right` and `release right` do with a key.
- Whatever can be done with a pointer must also work with the keyboard. `mosaic tree` reports what can't.

## Focus

- Tab goes in the order of the source. `focus_group: .vertical` makes a list one stop with arrow keys inside. A row in it with controls gets `focus_group: .horizontal`, and a cell `role: .cell`: then F2 leads in, Escape out, and Tab stops only in the current row.
- `autofocus: true` is for the first field of a dialog or a search page. What is typed right after the key that opens it goes into it. Dialogs and sheets take the focus and give it back when they close.
- `focus.to("email")` with `consume focus` moves it to the view with `id: "email"`, such as the first field with a mistake. The `id` stands in the same component: on `VisitCard(id: "visit-3")` where that is used, not on something inside of `VisitCard`. If there is no such view, nothing happens: `mosaic check` warns where the `id`s are written out, and where one is computed, `mosaic test` says it when it happens.
- `focus.to` also brings a `Section(…, id: …, focusable: true)` into view. That is how a list of contents works. A `Link(…, href: "#part")` goes there too, and puts the part into the address.
- `focus_ring: .clear` takes the ring from this view only. What is inside keeps its own, so set it on the `TextInput`, not on the box around it.
- A grid or a calendar of your own is one stop for Tab: the current cell has `tab_index: 0`, the others `-1`, arrow keys change which one it is, and `watch at { focus.to(at.iso) }` lets the focus follow. The current cell must be there and not disabled.

## Words

- Buttons say what happens: "Delete note", not "OK". Labels are nouns. Errors say what to do.
- `live: .polite` on a text that changes makes assistive technology read it.
- `Heading(level: …)` in order: one 1 per page, then 2, and no level left out. If it should look smaller, set its `font`.
- `[standards]` with `wcag = "2.2 AA"` in `mosaic.toml` makes every `access.…` warning an error. `mosaic explain <code>` names the criterion.

## Gestures of your own

`drag` and `long_press` cover most needs, and `mosaic docs gesture` shows how to write another one. Offer another way too: not everyone can hold or swipe. A gesture sees every press on its view, as do clicks, drags and scrolling around it, until one of them takes it. `claim()` does that: a drawing surface in `pointer_down`, a swipe once the finger has moved 10px sideways.
