# Input, focus and accessibility

## What comes for free

- A view with `on click` is a control: it can be focused, reacts to Enter, Space and assistive technology, and shows a focus ring. A link, which is a view with an `href`, reacts to Enter and not to Space, which scrolls.
- It must have a name: the text inside, or `label: "Close"`. Pictures too: `label: "Ana smiling"`, or `label: .decorative`.
- Say so when it isn't a button: `role: .tab, selected: active`. Library components do. `mosaic docs Role` lists the roles.

## Events

`click(p)`, `double_click`, `long_press`, `context_menu`, `hover(inside)`, `pointer_down(p)`, `pointer_move(p)`, `pointer_up(p)`, `drag(d)`, `wheel(w)`, `key(k)`, `key_up(k)`, `focus`, `blur`, `appear`, `resize(size)`, `drop(items)`. A `Scroll` also has `change(position)` and `pull(p)`.

A card that opens with a click, and moves with a pointer or with Alt and an arrow key:

```mosaic
/// Where a key moves a card, or `none` if it is for somebody else.
func way(k: Key) -> Direction? = match k.named {
  case left if k.modifiers.alt => .left
  case right if k.modifiers.alt => .right
  case _ => none
}

component TaskCard {
  property title: string
  event open()
  event put(by: Point)
  event shift(to: Direction)
  state held: Point? = none

  Box(
    pad: space.md,
    radius: radius.md,
    background: color.surface_raised,
    border: color.line,
    offset_x: held?.x ?? 0px,
    offset_y: held?.y ?? 0px,
    z: if held == none { 0 } else { 1 },
    on click => open(),
    on drag(d) {
      held = if d.phase is .started | .moved { d.offset } else { none }
      if d.phase is .ended && d.offset.distance(Point.zero) > 10px { put(d.offset) }
    },
    on key(k) {
      let to = way(k) else { return false }
      shift(to)
      return true
    },
  ) { title }
}
```

- The innermost view with `on click` gets the click. The ones around it don't.
- `p.kind` says what pressed: `.mouse`, `.touch`, `.pen`, `.keyboard` for Enter and Space, `.assistive` for a screen reader. Ask for the kind you mean, as in `p.kind == .touch`, and let everything else be the general case.
- A `drag` begins with the press and ends also when it was only a click, so ask how far it went. No click follows once a mouse has moved 3px, or a finger 10px. `d.x_ratio` is what a slider needs.
- A `Drag` doesn't know which keys and which button are held. Where these mean something, use `pointer_down`, `pointer_move`, `pointer_up` and `pointer_cancel`, with a state for what is held.
- `wheel` doesn't say where the pointer is. To zoom to it, keep the place: `on pointer_move(p) => over = p.position`.
- Say with `if` which keys a handler is for: `on key(k) if k.is(.escape) => close()`, `on key(k) if let to = way(k), to != at => go(to)`. If the condition holds, the key is used, and the body gives no value and may `await`. If not, the next handler is asked. A view can have any number of them, and after them one without a condition. No other event has a condition: `on click => if ready { … }`.
- A `key` handler without a condition returns `true` when it used the key. Otherwise the key goes to the view around it. Events give no answer, so the component decides by itself, as with `way`, and tells the parent with an event.
- `on pull(p)` of a `Scroll` tells how far a finger pulls it down beyond its start, as `p.distance`, and once with `p.let_go` when the finger is lifted: `on pull(p) => if p.let_go && p.distance >= 64px { refresh() }`. A mouse can't do that, so put a button for the same beside it. Tests do it with `found.pull(150px)`.
- `on key_up(k)` runs once in the view whose `key` handler used the key, when it is let go, or earlier when the window or the view loses the keyboard. So it ends what `key` began: `on key_up(_) => speed = 0`. It needs an `on key` that gives `true` beside it.
- `window.active` is true while the window has the keyboard, `window.visible` while it isn't minimized or in a tab or app in the background. Both are values as `self.width` is, also in a service. To pause: `watch window.active { if !window.active { is_paused = true } }`. To save before a phone stops the app: `watch window.visible { … }` with `storage`.
- `k.shortcut("s")` is Command+S on Apple systems and Control+S elsewhere, `k.shortcut("z", shift: true)` the same with Shift, `k.types("p")` a letter alone. Shortcuts of the whole app belong on its outermost view. A key that is pressed in a dialog or another `Layer` stays there.
- Where a shortcut is also shown, write it once as a value: `const save = Shortcut("s")`, `save.fits(k)` in the handler, and `keys: save` in a `MenuItem`, a `Tooltip` or a `Command`, which show ⌘S or Ctrl+S. `Shortcut.types("n")` is a letter alone, `Shortcut.key(.f5)` a key with a name. Other texts at the end of a `MenuItem` are its `detail`.
- An `on key` around a field or a button hears each key before it. A letter as a shortcut would be missing in the field: `TextField(…, on focus => typing = true, on blur => typing = false)`, and `if typing { return false }` first. Enter and Space would never press the button: leave them alone, or do the same with `on focus` and `on blur` around the buttons.
- Whatever can be done with a pointer must also work with the keyboard. `mosaic tree` reports what can't.

## Focus

- Tab goes in the order of the source. `focus_group: .vertical` makes a list one stop with arrow keys inside.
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
