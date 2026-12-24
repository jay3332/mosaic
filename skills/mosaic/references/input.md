# Input, focus and accessibility

## What comes for free

- A view with `on click` is a control: it can be focused, reacts to Enter, Space and assistive technology, and shows a focus ring for keyboard users.
- It needs a name: the text inside, or `label: "Close"`. Without one the program doesn't compile. Pictures too: `label: "Ana smiling"`, or `label: .decorative`.
- Say what it is when it isn't a button: `role: .tab, selected: active`, `role: .checkbox, checked: on`. Library components do this already.

## Events

`on click(p)`, `double_click`, `long_press`, `context_menu`, `hover(inside)`, `pointer_down(p)`, `pointer_move(p)`, `pointer_up(p)`, `drag(d)`, `wheel(w)`, `key(k)`, `focus`, `blur`, `appear`, `resize(size)`, `drop(items)`.

```mosaic
component Seek {
  property position: Ratio
  event seek(to: Ratio)
  Box(
    role: .slider, label: "Position", value_now: position * 100.0, value_min: 0.0, value_max: 100.0, focusable: true, height: 24px, align: .center, cursor: .pointer,
    on drag(d) => seek(d.x_ratio),
    on increment => seek(min(position + 5%, 100%)),
    on decrement => seek(max(position - 5%, 0%)),
    on key(k) {
      if k.is(.right) { seek(min(position + 5%, 100%)) } else if k.is(.left) { seek(max(position - 5%, 0%)) } else { return false }
      return true
    },
  ) {
    Box(height: 4px, width: position, align_self: .top_start, background: color.accent, radius: radius.full)
  }
}
```

- The innermost view with `on click` gets the click. The ones around it don't.
- A `key` handler returns `true` when it used the key. Otherwise the key goes to the view around it.
- `k.shortcut("s")` is Command+S on Apple systems and Control+S elsewhere. Put shortcuts of the whole app on its outermost view.
- Whatever can be done with a pointer must also work with the keyboard. `mosaic tree` reports what can't.

## Focus

- Tab goes in the order of the source. `focus_group: .vertical` makes a list one stop with arrow keys inside.
- `autofocus: true` for the first field of a dialog or a search page, not on ordinary pages.
- `focus.to("name")` with `consume focus` moves it to the view with `id: "name"` in this component, for example to the first field with a mistake.
- Dialogs, sheets and menus take the focus and give it back by themselves.
- Don't remove the ring. `focus_ring: .clear` is only for controls that show focus in another way.

## Words

- Buttons say what happens: "Delete note", not "OK". Labels are nouns. Errors say what to do.
- `live: .polite` on a text that changes makes assistive technology read it. `Toasts`, `ErrorNote` and `Field` do so.
- `Heading(level: …)` in order: one 1 per page, then 2.

## Gestures of your own

```mosaic
gesture Hold {
  event done()
  consume clock
  state since: Instant = Instant(0.0)
  when idle { on pointer_down(p) { since = clock.now()  go down } }
  when down {
    on pointer_up(p) {
      if clock.now().since(since) > 500ms { done() }
      go idle
    }
  }
}

component Safe {
  event open()
  Box(use Hold(on done => open()), role: .button, label: "Hold to open", pad: space.xl, background: color.surface_raised) { "Hold" }
}
```

- A gesture is a small machine: the first `when` is where it starts, `go name` changes the phase and ends the handler.
- It sees every press on its view, together with clicks, drags and scrolling around it. `claim()` takes the press over: from then on nothing else gets it. A drawing surface claims in `pointer_down`, a swipe once the finger has moved 10px sideways.
- When something else takes the press, the gesture goes back to its first phase by itself. Write `on pointer_cancel` only to clean up.

Most needs are covered by `drag` and `long_press`. Offer another way too: not everyone can hold or swipe.
