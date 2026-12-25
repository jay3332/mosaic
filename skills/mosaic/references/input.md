# Input, focus and accessibility

## What comes for free

- A view with `on click` is a control: it can be focused, reacts to Enter, Space and assistive technology, and shows a focus ring.
- It must have a name: the text inside, or `label: "Close"`. Pictures too: `label: "Ana smiling"`, or `label: .decorative`.
- Say so when it isn't a button: `role: .tab, selected: active`. Library components do.

## Events

`click(p)`, `double_click`, `long_press`, `context_menu`, `hover(inside)`, `pointer_down(p)`, `pointer_move(p)`, `pointer_up(p)`, `drag(d)`, `wheel(w)`, `key(k)`, `focus`, `blur`, `appear`, `resize(size)`, `drop(items)`.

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
    pad: space.md, radius: radius.md, background: color.surface_raised, border: color.line,
    offset_x: held?.x ?? 0px, offset_y: held?.y ?? 0px, z: if held == none { 0 } else { 1 },
    on click => open(),
    on drag(d) {
      held = if d.phase is .started | .moved { d.offset } else { none }
      if d.phase is .ended { put(d.offset) }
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
- A `drag` goes from `.started`, which comes with the press, to `.ended`, also when it was only a click. No click follows once a mouse has moved 3px, or a finger 10px. `d.x_ratio` is what a slider needs.
- A drag that ends isn't yet one that was meant: ask for more than 10px before you act on it, or a click with an unsteady hand does both.
- A `Drag` doesn't know which keys and which button are held. Where Shift, Alt or the right button mean something, use `pointer_down`, `pointer_move`, `pointer_up` and `pointer_cancel`, with a state for what is held.
- `wheel` doesn't say where the pointer is. To zoom to it, keep the place: `on pointer_move(p) => over = p.position`.
- A view with `on context_menu` needs `focusable: true` and a `label` too, or the menu key of the keyboard doesn't reach it.
- A `key` handler returns `true` when it used the key. Otherwise the key goes to the view around it. Events give no answer, so the component decides by itself, as with `way`, and tells the parent with an event.
- `k.shortcut("s")` is Command+S on Apple systems and Control+S elsewhere. Shortcuts of the whole app belong on its outermost view. A key that is pressed in a dialog or another `Layer` stays there, so a shortcut that has to work in both is handled in both.
- Letters as shortcuts, such as `p` for the pencil, are also heard while somebody types into a field. Keep a state for "is typing" in a service, with `on focus` and `on blur` on a `Box` around the field that stays when the field goes, and ask it first in `on key`. Test it: type such a letter into every field.
- Enter and Space, too: an `on key` around buttons that uses both leaves nobody a way to press one with the keyboard. Let `on focus` and `on blur` around the rows of buttons say that the keyboard is there, and answer `false` to these two keys then. Test it: `find(.button, "Undo").focus()`, then `press(.enter)`.
- Whatever can be done with a pointer must also work with the keyboard. `mosaic tree` reports what can't.

## Focus

- Tab goes in the order of the source. `focus_group: .vertical` makes a list one stop with arrow keys inside.
- `autofocus: true` is for the first field of a dialog or a search page.
- `focus.to("name")` with `consume focus` moves it to the view with `id: "name"`, such as the first field with a mistake. The `id` stands in the same component: on `VisitCard(id: "visit-3")` where that is used, not on something inside of `VisitCard`. If there is no such view, nothing happens and nothing is said, so try it.
- Dialogs and sheets take the focus and give it back when they close. For another place then, or for a view that only comes with the same change, wait for the change: `watch visits { focus.to("visit-3") }`.
- `focusable: true` on a `Section` and `focus.to` bring its beginning into view. That is how a list of contents works. A `Link(href: "#part")` leads nowhere.
- A page that scrolls and listens to keys: `on key` on the `Column`, and `focusable: true, autofocus: true` on the `Scroll` in it. Keys don't scroll what is inside of the view with the focus.
- A button that turns itself off or goes away with its own press loses the focus, and then no handler of the page hears a key. Say where it goes, with `focus.to`. When a row is deleted, that is the next row, or the one before if it was the last, or what stands there instead when the list is empty.
- `focus_ring: .clear` also takes the ring from everything inside. Set `focus_ring: color.focus` again there.
- In a grid or a calendar with one stop for Tab, the cell with `tab_index: 0` must be there and not disabled. Clamp its position at the start, with each key and when the page turns, and try it with Tab.

## Words

- Buttons say what happens: "Delete note", not "OK". Labels are nouns. Errors say what to do.
- `live: .polite` on a text that changes makes assistive technology read it.
- `Heading(level: …)` in order: one 1 per page, then 2.

## Gestures of your own

`drag` and `long_press` cover most needs. Offer another way too: not everyone can hold or swipe.

```mosaic
gesture Hold {
  event done()
  consume clock
  state since: Instant = Instant(0.0)
  when idle { on pointer_down { since = clock.now(); go down } }
  when down {
    on pointer_up {
      if clock.now().since(since) > 500ms { done() }
      go idle
    }
  }
}

component Safe {
  event open()
  Box(use Hold(on done => open()), role: .button, label: "Hold to open", pad: space.xl) { "Hold" }
}
```

- The first `when` is where it starts, `go name` changes the phase and ends the handler.
- It sees every press on its view, as do clicks, drags and scrolling around it, until one of them takes it. `claim()` does that: a drawing surface in `pointer_down`, a swipe once the finger has moved 10px sideways.
- When something else takes the press, the gesture goes back to its first phase.
