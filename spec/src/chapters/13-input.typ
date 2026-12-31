#import "../lib/spec.typ": *

= Input, focus and gestures <input>

This chapter says which view an input goes to, what the view is told, and what happens if no handler uses it.
Inputs are handled one after the other, in the order in which they happened.

== Events <input-events>

The #term[chain] of a view is the view itself, the view around it, and so on, up to the outermost view of the window or up to the `Layer` that it is in, including that. So nothing that happens inside a layer reaches the view that the layer is attached to.

Most events are _offered_ to a chain in one of two ways:

- to _all_: every view in the chain that has a handler gets it, from the inside out;
- to the _first_: only the innermost view that has a handler gets it.

Each view that gets an event is one turn (#sec("execution-turns")). In it run the handlers of its gestures, in the order in which the gestures are written, and then its own (#sec("views-arguments")). A view that is gone when its turn comes is left out.
If a view in the chain, or one around the layer, is `disabled` or became `inert` during the press, then no view in the chain gets `click`, `double_click`, `long_press`, `context_menu`, `drag`, `wheel`, `drop`, `paste`, `key`, `increment`, `decrement` or a `pointer_` event. If that happens during a press, the views that got `pointer_down` first get `pointer_cancel`, and a drag gets `.cancelled`.

#table(
  columns: (auto, auto, 1fr),
  table.header[Event][Offered to][When],
  [`pointer_down`], [all], [a button of a mouse goes down while no other is, or a finger or pen touches],
  [`pointer_move`], [all], [the pointer has moved, pressed or not. A finger only while it touches],
  [`pointer_up`], [all], [the last button goes up, or the finger or pen is lifted],
  [`pointer_cancel`], [all], [the press has been taken away (#sec("input-claims"))],
  [`hover`], [see #sec("input-hit")], [a pointer that can hover has entered or left the view],
  [`click`], [first, or a link], [see #sec("input-controls")],
  [`double_click`], [first], [after `click`, if `clicks` is even. It goes to a view that is in the chains of both the start and the end of the press],
  [`long_press`], [first], [the primary button or a finger has been down for 500ms, and never more than 10px away from where it started],
  [`context_menu`], [first], [the secondary button, or the menu key or Shift F10 on the focused view],
  [`drag`], [first], [see #sec("input-claims")],
  [`wheel`], [first], [see #sec("input-wheel")],
  [`pull`], [the `Scroll` that the finger moves], [see #sec("input-wheel")],
  [`drop`], [first], [something is released over the view],
  [`paste`], [first], [the user pastes, see #sec("input-paste")],
  [`key`], [see #sec("input-keyboard")], [a key goes down, or repeats],
  [`key_up`], [the view that used the key], [the key is let go, see #sec("input-keys")],
  [`focus`, `blur`], [see #sec("input-focus")], [the view or something in it has got or lost the keyboard focus],
  [`increment`, `decrement`], [the view], [assistive technology asks for the next or the previous value, or see #sec("input-keyboard")],
)

`appear`, `disappear` and `resize` follow from the tree and its layout (#sec("views-updating"), #sec("execution-layout")), and `change` of a `Scroll` from #sec("input-wheel"). `change` and `submit` of fields are defined in #sec("text-editing").

Positions in `Pointer` and `Drag` are in the coordinates of the view that gets the event, from its top start corner, with its transforms undone. `x` grows toward the end. `offset`, `delta` and `velocity` of a `Drag` are in the coordinates of the view around it, so that a view whose `offset_x` and `offset_y` follow them stays under the pointer.
`clicks` counts presses with the same button that follow each other within 500ms and 10px, or within what the user has set in the system. It starts at 1.

#choice[An implementation may join movements of a pointer or a wheel that arrive before the next frame into one, with the last position and the sum of the deltas.]

== Hit testing <input-hit>

The view that is _hit_ is the topmost one at a point. It doesn't matter whether it has a handler or paints anything.

#algorithm("Hit", takes: [a point in the window], gives: [a view, or nothing])[
  + Go through the layers from the front to the back, leaving out those that have `hover_only`, are inside of one that has it, or are attached to something `inert`. If something in the layer is hit, that is the result. If the layer is `modal`, the result is the layer itself.
  + Otherwise the result is what is hit in the outermost view of the window.
]
#algorithm("Hit in a view", takes: [a view and a point], gives: [a view, or nothing])[
  + If the view is `inert`, the result is nothing.
  + Undo the view's `rotate`, `scale`, `offset_x` and `offset_y`, and its movement by motion or `sticky`, on the point.
  + If the view is a `Scroll` or has `clip`, and the point isn't inside of its border, leave out the next step.
  + Go through the children that aren't layers in the reverse order of painting (#sec("views-builtin")). If something in a child is hit, that is the result.
  + If the point is in the view's box, the result is the view. Otherwise it is nothing.
]

A box includes its top and left edges and excludes the bottom and right ones. So a box without width or height is never hit, and two boxes that meet are never both hit. The corners that `radius` cuts off don't belong to the box.
A view that is on its way out (#sec("views-motion-enter")) or that a `layout` hides is never hit. One with `opacity: 0%` is.
A view that sticks out of its parent can be hit there, unless something clips it.

*Hovering.* A mouse or a pen that doesn't touch hovers over the chain of the view that it hits. A finger never hovers.
When the chain changes, first the views that were left get `hover(false)`, from the inside out, then those that were entered get `hover(true)`, from the outside in. Views in both get nothing.
This is checked when the pointer moves, before `pointer_move`, and after every frame that has changed boxes or layers. While a press is claimed (#sec("input-claims")), the chain stays as it is.

*Inert views.* `inert: true` takes a view, everything in it and the layers attached to it out of all that a person can do: it is never hit, never has the focus, and isn't in the tree for assistive technology. It is still laid out and painted, and `when disabled` doesn't hold in it. What is behind it can be hit through it, unless it is a modal layer: that one keeps everybody from what is behind it.

While something is dragged over a window from another program, the view that would get it is `targeted` (#sec("input-carry")). It isn't `hovered` for this, and gets no `hover`.

A `Layer` with `hover_only` is shown while the innermost view around the pointer or the focus that such a layer is attached to is the one that it is attached to: 400ms after the pointer has come, or at once when somebody brings the focus to a view in it, with Tab, an arrow key or assistive technology. It isn't shown for a focus that the program moves (`focus.to`, `autofocus`, a route), that goes into a layer which opens, or that comes back from one which closes. It goes away when the pointer or the focus leaves, and on any press. The pointer hasn't left while it is on the layer that it has made appear, or beside it in the `gap` towards the view that it is attached to, though what is behind the layer is hit. The other sides of the layer don't count. While such a layer is shown, Escape closes it and is given to nothing else.

== Presses and claims <input-claims>

A #term[press] is the time from `pointer_down` to `pointer_up` or `pointer_cancel` of one pointer. Each finger has its own.
During a press, every event of the press goes to the chain that was hit at its start, wherever the pointer is. This is _capture_, and needs no code. The wheel and `drop` go to what is under the pointer.

When a press starts:

+ `pointer_down` is offered to all.
+ With the primary button or a finger, and if nothing has claimed the press by now, `drag` with the phase `.started` is offered to the first. A view takes part in one drag at a time.
+ If no handler has called `focus.to` or `focus.clear` in the meantime, the innermost view of the chain that can be focused gets the focus. If that one has a `command` and a `TextInput` has the focus, it stays there (#sec("input-commands")). It also stays there if the press is in a layer at its caret (#sec("layout-layer")) and not on another `TextInput`. If there is none, nothing has it. With a finger, this waits until a long press does something, after 500ms, or until the finger is lifted, which is before the click. If something claims the press earlier, the focus stays where it is.

When the pointer has moved during a press:

+ `pointer_move` is offered to all.
+ If nothing has claimed the press, and the pointer is more than 3px away from the start, or 10px for a finger or a pen, go through the chain from the inside out. The first view that takes part in the drag, that has a `carry` (#sec("input-carry")), that is a `TextInput` or a `selectable` text in which a mouse or a pen selects, or that is a `Scroll` that can move in this direction, claims the press. A `Scroll` only claims those of fingers. "This direction" is the axis along which the pointer is farther away.
+ The view that takes part in the drag gets `drag` with the phase `.moved`.

Several things can want the same press: a scroll, a drag, a gesture, a click. One of them can #term[claim] it, and only once: a view as above, a gesture with `claim()` (#sec("input-claim-call")), or the system at any time, for example to switch to another window. What isn't claimed at the end can be a click. When a press is claimed:

- It belongs to the one that has claimed it, wherever the pointer goes. The view of a drag or a gesture goes on getting its events, and a `Scroll` moves with the finger from there on, without the 10px before.
- Everyone else that `pointer_down` has reached gets `pointer_cancel`, from the inside out, and nothing more of this press. The view that took part in the drag then gets `drag` with the phase `.cancelled`, if it isn't the one that has claimed the press.
- There is no `click`, `double_click`, `long_press` or `context_menu` for this press.

With `pointer_up`, the view that takes part in the drag gets `.ended`, after the `pointer_` event. `offset` counts from the start, `delta` from the last report, and `velocity` is the movement in the last 100ms, divided by the time that it took. `claimed` is `true` from the moment that the drag has claimed the press: before that, the press can still become a click.

A view is `pressed` from `pointer_down` to the end of the press, if it is in the chain, the button is the primary one, and no other view has claimed the press.

#choice[Where the system scrolls by itself, as browsers do, it decides how far a finger must move before a `Scroll` claims the press, and it may do so before `pointer_move` is offered.]

== Clicks and controls <input-controls>

A #term[control] is a `TextInput`, a view with a handler for `click`, or a view with `href`. A control can have the focus. Unless it sets a `role`, it has `.link` if it has an `href`, and otherwise `.button`; a `TextInput` has `.text_field`.

#error-rule("access.no_label")[A control has no name: neither a `label` nor text inside, or its `label` is `.decorative` and Tab goes to it. The `label` of something inside counts if that is a picture, and what is in a layer doesn't. Or a view has no `label` and the role `.list_box` or `.tree`, or the role `.table` with a `focus_group`: the texts in it are those of its rows. For a component, this is checked where it can be decided from the code, and otherwise reported by `mosaic check` and in development.]

A view with a `command` (#sec("input-commands")) is a control as well: its handler for `click` runs that command first.

When a press with the primary button or a finger ends without a claim and without a `long_press`, let $C$ be the views that are both in its chain and in the chain of the view that is hit at the end. The innermost control in $C$ that isn't a `TextInput` is clicked:

+ If it has a handler for `click`, that runs.
+ If it then has an `href`, the link is followed: a path goes to `router.push`, as a turn of its own, and anything else is opened by the system. A program that doesn't use the service `router` ignores paths.

An `href` that is followed is either a path, which begins with `/` and not with `//` or `/\`, or `#` with something behind it for a part of the page that is shown, or an address that begins with `http:`, `https:`, `mailto:`, `tel:` or `sms:`, in small or capital letters, with something behind it that isn't a space. Spaces around it don't count. With any other address, or one that contains a control character, a link leads nowhere: a click does only what its handler does. This holds on every target, also where the target would follow such a link by itself, because programs show addresses that others have written.

#error-rule("link.nowhere", severity: "warning")[An address is written out, or begins with something that is, and leads nowhere, whatever follows. This is the value of an `href`, or of the argument of `window.open_url`, which opens no path either. The `to` of a `Redirect` leads nowhere if it is outside of the program. An empty text is allowed: there is no link then.]

So a press can be taken back by moving away before letting go. A button inside a link or a clickable row is clicked alone, and the link isn't followed.
If the platform opens links in another window or tab with a modifier key, it does that instead of both steps.

The control that has the focus is also clicked when Enter goes down, when Space does and it isn't a link that is followed (#sec("input-keyboard")), and when assistive technology presses it. Then `position` is the middle of the view, `button` is `.primary` and `clicks` is 1. `kind` is `.keyboard` for a key and `.assistive` for assistive technology. A `context_menu` that a key asks for is `.keyboard`, too.
Such a click has no `pointer_down` and no `pointer_up`, and doesn't make the view `pressed`.
Some assistive technology presses views as a mouse or a finger does. Then nobody can tell the difference, and it is such a press.

With a finger, a long press without a handler for `long_press` in the chain runs `context_menu`. After a `long_press` or a `context_menu` by a finger there is no click.
A finger that stops a `Scroll` that still moves is no click. It gives no focus and closes no layer either.
If a handler for `context_menu` has run, the system's own menu isn't shown.
The menu key and Shift F10 offer `context_menu` to the chain of the view with the focus, or else of the view that keys go to (#sec("input-keyboard")). `position` is the middle of that view, `button` is `.secondary` and `clicks` is 1.

*Closing layers.* A press with the primary button or a finger that isn't claimed also closes layers. It is _outside_ a layer if neither its start nor its end hit something in the layer. The view that the layer is attached to counts as a part of it here if the layer isn't modal and is placed next to this view: its `anchor` isn't `.pointer` and doesn't begin with `window`. Before the click, go through the layers that were shown when the press began, from the front to the back:

+ If the press isn't outside the layer, or if the layer is modal and another one has been told to close in this way, stop.
+ If the layer has a handler for `dismiss`, run it.
+ If the layer is modal, stop.

The click then happens as usual. A press with the secondary button, or one that becomes a `long_press`, closes them in the same way before its handler runs, so a menu that this handler opens stays. So a press next to a menu closes the menu and also does what it does there; behind a modal layer it does nothing, because nothing there is hit.

#example[The inner button is clicked alone.
```mosaic
import std.ui.{Button}

component Mail {
  property subject: string
  event open()
  event remove()
  Row(label: subject, on click => open()) {
    Text(subject, fill: true)
    Button(on click => remove()) { "Delete" }
  }
}
```]

== Wheel and scrolling <input-wheel>

A wheel or trackpad goes to the chain of the view that is hit. From the inside out, each view that has a handler for `wheel` is offered the event, and a `Scroll` that can still move in this direction moves. The first view that uses the event, or that moves, is the last one that gets it.

A handler for `wheel` uses it. It can have a condition, as one for `key` (#sec("input-keys")): `on wheel(w) if w.modifiers.control => …`. If the condition is false, the next handler is asked, and then the views around. A call of a view, or a phase of a gesture, can have any number of these handlers, and after them one without a condition. A handler that has used the wheel is the last one of its view that gets it, too.

"This direction" is the axis of the longer part of the movement. A `Scroll` that moves gets all of it, as far as it has these axes. While Shift is held, a wheel that only turns up and down moves a `Scroll` sideways. A handler still gets the movement as it was.
If a view in the chain is `disabled`, handlers for `wheel` don't count, and a `Scroll` still moves.
`delta` is in `px`. A wheel that counts lines moves by 100px for three of them, and one that counts pages by the height of the window. `position` is where the pointer is, relative to the top start corner of the view.

*Two fingers on a trackpad* that move apart or together are a wheel with Control, whether the key is held or not. `delta.y` is $-100 ln f$ px, where $f$ is how many times as far apart they are as before. No `Scroll` moves while Control is held. If no handler uses such a wheel, nothing happens in a window, and a browser makes the page larger.

#choice[A system that doesn't tell programs about two fingers on a trackpad sends nothing for them.]

A `Scroll` whose position, content or visible part is another one than it has told last calls `change` with its position, once a frame at most, before the frame is painted. If something changes again in the same frame, because of what `change` has done, it calls it in the next one. This is also so if it moved because its content became smaller, or through `focus` or `position` (#sec("layout-scroll")). `x` counts from the start side. What it gives has the goal `.nowhere`.
A new `Scroll` counts as one that has told a position and sizes of 0. So it calls `change` after its first layout, also at its start, in a turn of its own after the `mount`s, and it does so with the place to which `position`, `stick_to_end` or a kept position has led it. With `position: bind place`, `place` says from then on where it is. One without content and without a size has nothing to tell, and one that a `layout` leaves out tells nothing until it is placed.
How a scroll goes on after the finger is lifted, or bounces at its ends, is up to the platform. A `TextInput` with more text than room does the same, but never bounces. `position` is always between the limits of #sec("layout-scroll").

*Pulling.* A `Scroll` with a handler for `pull` that isn't `.horizontal` can also be moved down by a finger while it is at its start, and also when its content isn't higher than its visible part. The content follows the finger less the further it is, on every platform, and also if the user wants less motion. `distance` says how far the content has moved. The `Scroll` calls `pull` when that has changed, also with `0px` when the finger has brought the content back.
When the last finger that moves it is lifted while the content is pulled, it calls `pull` with the last `distance` and `let_go: true`. If the press is taken away instead, `distance` is `0px` in this call. After that the content goes back by itself, and `pull` isn't called for it.
A mouse, a wheel and keys never pull.

#example[A list that people pull down to get what is new. The button is for everybody without a touchscreen:
```mosaic
import std.ui.{Button}

component News {
  state pulled = 0px
  event refresh()
  Column {
    Button("Refresh", on click => refresh())
    Scroll(
      height: 400px,
      on pull(p) {
        if p.let_go && p.distance >= 64px { refresh() }
        pulled = if p.let_go { 0px } else { p.distance }
      },
    ) {
      if pulled >= 64px { "Let go to refresh" }
      "Nothing new"
    }
  }
}
```]

#choice[Whether there are scroll bars is up to the platform. A press of the mouse on one moves it and reaches no view.]

== Carrying views <input-carry>

A view with `carry: value` can be taken to another place, and brings the value there. A view with a handler for `drop` takes things. The handler says with the type of its first parameter what it takes, and nothing happens in the program before the view is let go.

#example[A list whose rows people put in another order:
```mosaic
import std.ui.{Base}

struct Song {
  id: int
  title: string
}

component Queue {
  state songs: List<Song> = [Song(1, "Blue"), Song(2, "Green")]
  Column(gap: space.xs, on drop(song: Song, before: Song?) => songs.place(song, before: before, by: s => s.id)) {
    for song in songs key song.id {
      Row(carry: song, pad: space.sm, when carried { set shadow = shadow.lg }) { song.title }
    }
  }
}
```]

*What is carried.* The value of `carry` has a type that is `Equatable`. With `none`, the view can't be carried now. A `List` is never carried.

*What is taken.*

#table(
  columns: (auto, 1fr),
  table.header[Written][Takes],
  [`on drop(task: Task)`], [a view that carries a `Task`, onto the view as a whole],
  [`on drop(task: Task, before: Task?)`], [the same, at a place between its items. `before` is the item behind the place, and `none` if it is the last place. It can have another type than what is carried],
  [`on drop(items: List<DropItem>)`], [files and text from other programs],
)

Only this very type counts: a `Task?` as the value of `carry` is a `Task`, and nothing else is converted.
The handler can have a condition, as those for `key` (#sec("input-keys")): `on drop(task: Task) if !is_full => …`. It has no effects, and can use the first parameter, but not `before`, nor the items from other programs, which are only known once they are let go (#code-ref("event.guard")).
A call can have any number of these handlers. The first one that takes the type and whose condition holds gets the view. The handlers of a component's own outermost view come before those of its call.

*Picking up.* A press on a view with `carry` picks it up and claims the press (#sec("input-claims")) once the pointer is more than 3px away from the start, or 10px for a pen. A finger picks it up when it has rested for 500ms. If the finger is then let go within 10px of the start, nothing has moved, and the innermost view with a handler for `long_press` gets that, or else the one for `context_menu`; on a view with `carry`, both always wait for the end of the press.
`grip: true` on a view is a handle: there, a finger picks up after 10px. It picks up the innermost view around it that has a `carry`, also out of a layer. A `disabled` view isn't picked up.

*Without a button.* A click on a view with `grip`, Enter or Space on it, and the action "move" of assistive technology pick up as well, and so does Alt with Up or Down for the innermost view with a `carry` around the focus (#sec("input-key-defaults")). The view is then _kept_. What a grip picks up is decided when it is pressed. It is picked up at the end of the turn, when layers have closed and the focus has gone back, so a menu can have an item with `grip: true`.
A kept view is at its old place at first. All keys go to it, before every handler:

#table(
  columns: (auto, 1fr),
  table.header[Key][Does],
  [Up, Down], [go to the nearest place on the line before or after. At the edge of the target, they go to the nearest place of the nearest target in that direction],
  [Left, Right], [go to the place beside this one on its line, and at the edge to another target in the same way],
  [Tab, Shift Tab], [go to the next or the previous target, and from the last to the first],
  [Home, End], [go to the first or the last place of the target],
  [Enter, Space], [put it down. They do nothing if they repeat],
  [Escape], [cancels],
  [others], [do nothing],
)

A line is what stands side by side in a `Row`, `Flow` or `Grid`. In a `Column` each place has its own. Alt with an arrow that picks up a view goes on by one place at once, and Alt can still be held for the next arrows. The view is shown at its place, and each key scrolls that into sight. Assistive technology says which view it is, the target and the place: "Offline maps, In progress, 3/5".
A mouse moves a kept view too, and a press puts it down, or cancels where no target is. A finger scrolls, and a tap puts it down.

*The focus.* A view with `carry` can have the focus. If something in it has `grip` and doesn't stand in a layer, that has the focus instead, unless the view is a control.

At most one view in a window is carried. Until it is put down, other fingers and buttons neither pick anything up nor move the focus. While it is, it is `carried` (#sec("style-conditions")).

If the view stands in an item of a list whose target takes it (see below), the whole item is on its way: all that the block of the `for` makes for it.

*On the way.* The view itself moves with the pointer: in front of everything else, not cut by what is around it, and with the size that it had. It isn't hit. If no target around it takes its value, its picture stays in its old place too.

The _target_ is the innermost view of the chain under the pointer that has a handler which takes the value. It isn't in the carried view, nor `disabled`. It is `targeted`.
The _items_ of a handler with `before` are those of the one `for` in the target whose items carry the type of `before`, at any depth, but not in another target with a handler for the same types. The view in which these items stand is a `Column`, `Row`, `Flow` or `Grid`.
An item that carries `none` now has no place in front of it. While the `for` isn't shown, because something else stands there for an empty list, there is only the last place.
The _place_ is found so: leave out the carried item. The corner of a place is the start corner of the item behind it, and for the last place the corner where one more item would begin. The corner of the place where the carried item comes from is the one that it had. The place with the corner that is closest to the start corner of the carried view counts, and the first of several.

Both are looked for in the _resting layout_: the one with the carried view in its old place, no room for it anywhere, no view `targeted`, and without motion. So what is shown on the way never changes where the view would go.
At the place, the list has room as large as the carried view, and its other items move there with their `animate`, or else with `motion.settle`.

*Scrolling.* While something is carried by a pointer, or dragged from another program, and the pointer is less than 48px away from an edge of the visible part of a `Scroll`, or less than a fifth of that part if this is smaller, the `Scroll` moves in this direction by `1.2 * (d - x) / d` px per millisecond, where $d$ is that distance and $x$ the one from the pointer to the edge. It is the innermost one under the pointer that can move this way.
In a lazy column, places between items that don't exist are found where these would be.

*Letting go.* When the press ends, the target and the place are found once more. The handler runs, as one turn, with the value that `carry` has now. Without a target, and at the place where the view comes from, nothing runs. Then the view moves from where it is to its box. If the program shows another view for it, that is the item of the target with the same `key`, which takes over. If there is none, it fades out.
Nothing runs either when it is cancelled: by Escape, by the system that takes the pointer away, or because the view was removed, was disabled or has no `carry` any more.

#example[A folder takes notes that aren't in it yet, and files from other programs:
```mosaic
import std.input.{DropItem}
import std.ui.{Base}

struct Note {
  id: int
  folder: string
}

component Folder {
  property name: string
  event put(note: Note)
  event read(files: List<DropItem>)
  Row(
    pad: space.md,
    when targeted { set background = color.accent_soft },
    on drop(note: Note) if note.folder != name => put(note),
    on drop(files: List<DropItem>) => read(files),
  ) { name }
}

component Shelf {
  state note = Note(1, "Mail")
  Column {
    Box(carry: note) { "A note" }
    Folder(name: "Old", on put(n) => note = n.with(folder: "Old"), on read(files) => print("${files.count}"))
  }
}
```]

#error-rule("carry.type")[The value of `carry`, or the type of what a `drop` takes, isn't `Equatable`.]
#error-rule("carry.drag")[A call has `carry` and a handler for `drag`.]
#error-rule("drop.type")[A handler for `drop` doesn't say the type of what it takes, or takes a `List` of something else than `DropItem`.]
#error-rule("drop.place")[The second parameter of a handler for `drop` isn't optional.]
#error-rule("drop.items")[A handler for `drop` has a second parameter, and the text shows that there are no places for it: no `for` in the view has items that carry its type, there are several such `for`s, the block of the `for` makes several views for an item, or the items stand in something else than a `Column`, `Row`, `Flow` or `Grid`.]
#error-rule("grip.alone")[A view has `grip`, and the text shows that no view around it has a `carry`. In an exported component, this is asked where the component is used.]
#error-rule("carry.nowhere", severity: "warning")[A view carries something for which the program has no `drop`.]
#error-rule("drop.nothing", severity: "warning")[A `drop` takes something that no view of the program carries.]
#error-rule("carry.plain", severity: "warning")[Two places of the program carry the same type, and it is a number, a `bool`, a `char`, a `string` or a `Color`. All of them go to the same targets.]
#error-rule("drop.copies", severity: "warning")[A `drop` with places and without a condition only changes a `List` in a `state` of its own component, of which there can be several. An item of another one can then be put here, and stays there as well.]

== Keyboard <input-keyboard>

A key goes to the chain of the view that has the focus. If none has it, it goes to the layer in front that is modal or has a handler for `dismiss`, or if there is none, to the outermost view of the window. So keys never go to a tooltip.

=== Handlers for keys <input-keys>

`key` is offered from the inside out until a handler gives `true`, which means that it has used the key.

What is _typed_ goes to the field first. A key types if it stands for a character or is Space, neither the shortcut key nor Control or Meta is held, and Alt isn't either, except on Apple systems, where it types other characters. AltGr isn't Alt. While a `TextInput` that can be changed has the focus, such a key is offered only to handlers _on the field_, and if none of them uses it, the field types it. Handlers of views further out never get it. On a field are:

- the handlers of the `TextInput` itself,
- those that the call of a component gives which is a field, as in `TextField(value: bind text, on key(k) if k.types(",") => add())`. A component _is a field_ if it has an event with the name `change`, and exactly one field among the views that it writes: a `TextInput`, or the call of a component that is a field. Of the branches of an `if` or a `match` the one with the most fields counts, and what a `for` or a slot with parameters contains counts as several.

All other keys are offered to every handler from the inside out before the field gets them: Enter, Escape, Tab, Backspace, Delete, the arrows, Home, End, Page Up, Page Down, and whatever is pressed with the shortcut key, Control or Meta. A field that is `read_only` or `disabled` types nothing, so there every key goes outward.

A key that a handler has used is _held_ by the view of this handler until it is let go. Then the view gets `key_up`, once, however often the key has repeated. Nobody else gets it: not the views around it, and no view for a key that nobody has used. The key counts as let go as soon as one of these happens:

- it goes up,
- the window loses the keyboard, or isn't visible any more (#sec("apps-windows")),
- after a turn, keys no longer go to the view: it isn't in the chain any more that a key would be offered to, or a view in this chain is `disabled` or `inert`.

`k` is the key as it was when it went down, with the same `text`, `base` and modifiers, but `repeated` is `false`. So the test that found the key in `key` finds it in `key_up`. A view that is removed gets nothing. If the focus moves, `blur` and `focus` come first.
The handler of `key_up` gives no value.

#choice[Where the platform doesn't tell when a key goes up, as in many terminals, it counts as let go right after `key`.]

#error-rule("key_up.unused", severity: "warning")[A view has a handler for `key_up`, but neither it nor one of its gestures has one for `key`. For a use of a component, the outermost view of the component counts as well, and nothing is reported if that isn't always the same one.]

The handler of a `key` is the only one that can give a value, of the type `bool`:

- After `=>`, an expression of the type `bool` is the value. An `if` and a `match` are such an expression if one of their blocks ends with a `bool`: then all of them have to, or leave. A statement, and a call without a result or of an async function, give `false`. A value of another type is an error (#code-ref("type.mismatch")).
- In a block, `return e` gives `e`. If there is such a `return`, or a `go` (#sec("input-gestures")), the end of the block and a `return` without a value give `false`. A block without one is an error, and so is one that ends with a value of the type `bool`, which would be lost (#code-ref("function.missing_return")).
- A handler that contains `await` can't give a value, so it doesn't use the key (#code-ref("async.no_wait")). One that has to wait for something calls an async function without `await`, which starts a task, and gives `true`.

A handler for `key` can have a condition: `on key(k) if k.is(.escape) => close()`. It is written as after `if`, so it can also give names, as in `on key(k) if let to = way(k), to != at => go(to)`.

- The condition is evaluated for each key that is offered to the handler. If it holds, the key is used, and then the body runs. If not, the next handler is asked.
- The body gives no value. `return` leaves it, and `return e` is an error (#code-ref("statement.return")). If it contains `await` or `spawn`, all of it is a task that starts with the key. In a phase of a gesture nothing can wait, there as elsewhere (#code-ref("gesture.handler")).
- A call of a view, or a phase of a gesture, can have any number of these handlers, and after them one without a condition, which gives a value as above. They are asked in the order in which they are written.

Handlers for `wheel` (#sec("input-wheel")) and `drop` (#sec("input-carry")) can have a condition too. Other events have none, because nobody else would get them if one were false (#code-ref("event.guard")).

#example[
```mosaic
import std.input.{Key}

component Game {
  state at = 0
  state open = true
  func way(k: Key) -> int? = if k.is(.right) { 1 } else if k.is(.left) { -1 } else { none }
  Box(
    on key(k) if let step = way(k) => at += step,
    on key(k) if k.is(.escape), open => open = false,
  ) { "$at" }
}
```]

=== Keys that nobody uses <input-key-defaults>

If no handler has used the key, the first line of this table that fits applies. "Plain" is without Control, Alt and Meta.

#table(
  columns: (auto, 1fr),
  table.header[Key][Does],
  [plain Up, Down in a `TextInput` with one line], [move the focus inside the group, if the field is in a focus group with these arrows and Shift isn't held (#sec("input-focus"))],
  [any, in a `TextInput`], [what #sec("text-editing") says, if it says something],
  [Alt with Up or Down], [picks up the innermost view with a `carry` around the focus (#sec("input-carry"))],
  [plain Enter, Space on a view with `grip`], [clicks it if it has a handler, and picks up what it is a grip for],
  [plain Enter], [clicks the focused control. If the key repeats, nothing happens],
  [plain Space], [the same, if the control has a handler for `click` and no `href` that is followed (#sec("input-controls"))],
  [plain Escape], [takes the layer in front that is modal or has a handler for `dismiss`, and runs that handler. A modal layer without one stays, and those behind it too],
  [plain Tab, Shift Tab], [moves the focus to the next or the previous stop],
  [plain arrows of its axis, Home, End in a focus group], [move the focus inside the group (#sec("input-focus"))],
  [plain Up, and the arrow to the end of a line], [run `increment` of the focused view, if it has a handler],
  [plain Down, and the arrow to the start of a line], [run `decrement`, likewise],
  [the keys of a command], [offers them to the commands (#sec("input-commands"))],
  [plain arrows, Page Up, Page Down, Home, End, Space], [scroll the innermost `Scroll` around the focused view that can still move in this direction. If there is none, it is the first one inside of the focused view that can. If nothing has the focus, the view that was pressed last takes its place, or else the layer in front or the window. An arrow scrolls by 40px. A page is the visible part less 40px, but at least half of it. Space scrolls by a page, and Shift Space goes back],
  [everything else], [what the platform does with it],
)

A key can so do one thing only. Left and Right are those of the keyboard, and Right leads to the end of a line where the view runs from left to right. Where it runs from right to left, Left does: it goes to the next view of a focus group and runs `increment`.

`k.leads_back(direction)` is true for the plain arrow that leads to the start of a line, and `k.leads_on(direction)` for the one that leads to its end. The library's `Slider`, `SplitPane`, `Tree` and calendars go by these, so that a key moves the focus or the thumb to where it points.

`Key.text` is what the key types with the modifiers that are held, or `""` if it types nothing. With the shortcut key it is what the key would type without that one.
`Key.base` is the character that the key stands for in shortcuts: what it types without modifiers. If that is no character of ASCII and the key is one that types a Latin letter or a digit on other keyboards, it is that letter or digit, so that `"c"` is the same key on a Greek keyboard. It is `""` if `text` is. Space has `named == .space` and the text `" "` in both.
`command` is whether Command is held on Apple systems, and Control elsewhere.

`k.shortcut(s, shift)` is `true` if `command` holds, and $s$ is `base` while Alt isn't held and Shift is held as `shift` says, or $s$ is `text` and that is another character than `base`. `shift` is `false` by default. So `k.shortcut("z")` and `k.shortcut("z", shift: true)` are two shortcuts, and `">"` is found on every keyboard, whatever has to be held to type it.
`k.types(s)` is `true` if $s$ is `text`, and neither `command` holds nor Control or Meta is held.

#note[A handler for the letter "s" around a text field doesn't get the letters that are typed there (#sec("input-keys")). One on the field does, and then they aren't typed.]

=== Shortcuts as values <input-shortcuts>

A `Shortcut` says which keys are meant: a `text` or a key with a name (`named`), and whether `command`, `shift` and `alt` are held. `Shortcut("s")` has `command`, `Shortcut.types("n")` and `Shortcut.key(.f5)` have not.

`s.fits(k)` is `true` if `k.command` is `s.command`, `k.named` is `s.named`, neither Control nor Meta is held beside the shortcut key, and one of these holds:

- `s.named` is `.character`, `k.base` isn't `s.text`, and `k.text` is. So a sign is found on every keyboard, whatever has to be held to type it.
- Otherwise `k.modifiers` has `shift` and `alt` as `s` has them, and `k.base` is `s.text` if `s.named` is `.character`.

`s.label()` is how the system writes it. On `macos` and `ios`, and on a page in a browser on Apple's systems, that is `⌥`, `⇧` and `⌘`, those that are held in this order, and the key, with nothing between them. Elsewhere it is `Ctrl`, `Alt` and `Shift` and the key, with `+` between them. A letter is written large.

#error-rule("shortcut.text")[The text in `Shortcut("s")` or `Shortcut.types("s")` is written out and isn't one small letter, one digit or one sign.]

=== Commands <input-commands>

A `Command` is something that a program can do: its `title`, `icon`, `keys` and `more_keys`, whether it is `disabled` now, and `run`. Every view can have these two arguments, besides a style and its handlers. They can't be in a `style`, and each only once.

`commands: list`, with a `List<Command>`, lets the keys of these commands be heard while the view is there.

`command: c`, with a `Command?`, makes the view the control for this command. If it is `none`, this is as if it weren't written, but the view stays a control. Otherwise:

- A click runs the command, and then the handler for `click`, if there is one. If the command changes while the view is pressed, the one that is there at the end runs.
- The view is `disabled` if the command is, or if its argument `disabled` is `true`. With `none`, it is so if there is neither an argument `disabled` nor a handler for `click`. That also holds for a use of a component with a property `command` whose `click` has to be handled if nothing else is given, such as `Button(command: c)`, unless it has an address.
- Its keys are heard as with `commands: [c]`.
- A press on the view leaves the focus where it is if a `TextInput` has it, also if the view is `disabled`. What an input method composes there is written first, and the field stores what was typed, as described below.
- Assistive technology says the first of its `keys`.

For a use of a component, the two arguments belong to its outermost view, as a handler does. If the component has a property `command`, the argument is that property. `Button`, `IconButton` and `MenuItem` have one, give it to their view, and take from it what isn't given: the text or the `label`, the icon (not `Button`), and the keys that are shown (`MenuItem`, and `IconButton` in its tooltip).

A property of a component whose default value reads its own property `command` has to be given in a use that has no argument `command`.

*Who hears a key.* A key comes to the commands when nothing before them in the table of #sec("input-key-defaults") has used it. If a `TextInput` has the focus, a key that types something doesn't come to them, and neither does Escape while it closes a layer. Letters and signs with Option on Apple's systems and with AltGr on others count as typed. With Alt on others they don't, because Alt types nothing there.

A view with commands is asked if

- it isn't on its way out, not hidden by a `layout`, and neither behind a modal layer nor in something `disabled` or `inert`. It isn't `disabled` itself either, after all styles, unless its `command` is. Then only this command is looked at, and not its `commands`,
- the innermost view around it that can have the focus contains the focus, or there is no such view. Around the content of a layer, only what is in that layer counts.

#note[So a button in a row that can be clicked is heard only while the focus is in this row, though every row has such a button. A button that stands anywhere else is heard wherever the focus is, and also if nothing has it.]

Go from the view with the focus outward, or if there is none, from the view that keys go to. In each, take the views in it that are asked, in the order of the tree, itself first. The first command that has the key counts. In one view, that is its `command`, and then the first in the list. No other is asked, and the platform does nothing with the key:

- If the command is `disabled`, nothing happens.
- If the key repeats and is plain Enter or Space, nothing happens. Any other key that is held runs the command again and again.
- Otherwise `run` runs, as a turn, and the handler for `click` doesn't. It can start something that waits.

A command has a key if one of its `keys` and `more_keys` fits it (#sec("input-shortcuts")).

*Keys in another window.* The window with the keyboard hears a key first. If it isn't the first window of the program, nothing in it has used the key, no `TextInput` there gets it as typed, and no view with `commands` in it has the role `.menu_bar`, the key goes on to the first window. There only the views with `commands` and this role are asked, by the rules above. `MenuBar` of `std/ui` has such a view on every target.

#note[So the keys of the program's menus work while its settings are in front, unless the settings have a use for them. This is about windows that the system shows. A window that covers the first one is a modal layer (#sec("apps-more-windows")), and nothing behind it hears a key.]

*What was typed is stored first.* Many fields give a value to the program only on `blur`. So if a `TextInput` has the focus, and it or a view around it has a handler for `blur`, this happens before a command runs, at a key that a command has, and at a press on a view with `command` as soon as the press begins:

+ The views of the chain of the field get `blur`, from the inside out, and then `focus` in the same order. Those that are strictly around the view with the command get neither, because the focus wouldn't leave them on its way there. The focus itself stays where it is, and `self.focused` stays `true` all the time.
+ The program is brought up to date. Then the command is looked for again, as above. It can be another one, or be `disabled` no longer. If the field has lost the focus by that, the same views as before are asked, in the same order, as far as they are still asked.

If no command has the key any more, nothing happens, and neither the field nor the platform gets it. If the view with the command is `disabled` for another reason than its command, nothing of this happens at a key.

#note[So "Save" by Ctrl+S saves the time that somebody has just typed, as it does when they leave the field first. Only in this case does `blur` come while `self.focused` is `true`. A handler that must know whether the focus is really gone can ask that.]

```mosaic
import std.input.{Command, Shortcut}
import std.ui.{IconButton}

struct Mail { id: int; subject: string }
component Inbox {
  property mails: List<Mail>
  event archive(mail: Mail)
  Column(focus_group: .vertical) {
    for mail in mails key mail.id {
      Row(label: mail.subject, on click => print("open ${mail.id}")) {
        Text(mail.subject, fill: true)
        IconButton(command: Command(
          "Archive",
          icon: .archive,
          keys: Shortcut.types("e"),
          run: () => archive(mail),
        ))
      }
    }
  }
}
```

#choice[Where a key comes from a browser, a key that this one or the system keeps for itself never comes to a program. An implementation says which ones it knows of.]

#error-rule("command.run", severity: "warning")[A handler for `click` only calls the `run` of a command, on a view that has neither of the two arguments. For a use of a component, this holds for the event `click` if the component has a property `command` of the type `Command?`.]
#error-rule("command.unheard", severity: "warning")[A `let` or a `computed` of a component is a command with keys that can be read in the program, and is only used as the `command` of a `MenuItem`. While the menu is closed, nobody hears them.]
#error-rule("shortcut.twice")[Two commands that are written in the same list have the same keys, and all of this can be read in the program.]
#error-rule("shortcut.browser", severity: "warning")[The app names `web` as a target, and the `keys` of a command that a view gets are kept by a browser: the shortcut key with W, T, N, Tab, Page Up, Page Down or F4, the shortcut key and Shift with W, T, N, P, Q or Tab, or Alt with F4. Or it names `web` or `macos`, and they are the shortcut key with Q, H or M. Its `more_keys` don't count.]

=== What built-in controls do <input-builtin>

The controls of `std/ui` are ordinary components. With the rules above and their own handlers for `key`, they do this:

#table(
  columns: (auto, 1fr),
  table.header[Control][Keys],
  [`Button`, `IconButton`, `Checkbox`, `Switch`, `MenuItem`], [Enter or Space: click],
  [`Link`, and any other of them that has an address], [Enter: follow],
  [`Slider`], [Up or Right: one step more. Down or Left: one step less. Page Up, Page Down: ten steps. Home, End: the lowest and the highest value],
  [`RadioGroup`, `Segments`], [Tab: to the one that is chosen. Arrows: choose the next or the previous one],
  [`Tabs`], [Tab: to the one that is chosen. Arrows: move the focus. Enter or Space: choose],
  [`Rating`], [Tab: to the star that is chosen. Left, Right: move the focus. Up, Down: one star more or less. Enter or Space: choose],
  [`Select`], [Enter, Space or Down: open. Inside, arrows move, Enter or Space chooses, and Escape closes and gives the focus back],
  [`Menu`], [arrows move, Escape closes and gives the focus back],
  [`Combobox`, `CommandPalette`], [Down, Up: the next or previous match, while typing goes on. Enter: choose. Escape: close],
  [`Calendar`], [arrows: a day or a week on or back. Page Up, Page Down: a month],
  [`Tree`], [Up, Down: move. Right, Left: open and close],
  [`Dialog`, `Sheet`], [Tab stays inside. Escape closes],
)

#note[Many systems choose a tab as soon as an arrow key reaches it. Here the focus moves alone, because a tab can load a page.]

=== Pasting <input-paste>

The shortcut key with V, or what else the system has for it, pastes what is on the clipboard if no handler for `key` has used it:

+ If there are files on it, `paste` is offered with a `DropItem.file` for each of them.
+ Otherwise, if there is a text, it goes into the text field that has the focus, and no view hears of it. Without one, `paste` is offered with a `DropItem.text`.
+ Otherwise, if there is a picture, `paste` is offered with a `DropItem.picture`, whose bytes are those of a PNG file. Pictures of other kinds are converted, and what can't be is as if it weren't there.

`paste` is offered to the first in the chain of the view that has the focus, or of the one that gets the keys without a focus (#sec("input-keys")). A field that has the focus does nothing with files and pictures. If no view has a handler for `paste`, only a text for a field is read.

#note[Spreadsheets and word processors copy a text together with a picture of it. `clipboard.read_picture()` gives the picture then.]

The bytes of a picture come from another program, and nobody has looked into them: `image.decode` finds out whether they are one. The clipboard is read while the program goes on, so the views hear of it in a later turn. A program that owns what is on the clipboard and doesn't answer is given up after a time that the implementation chooses.

== Focus <input-focus>

At most one view of an app has the _keyboard focus_. When the window loses the keyboard, the view keeps it.

A view can have the focus if it is a control, has `focusable: true` or is what keys pick up to carry something (#sec("input-carry")), and

- neither it nor a view around it is `disabled` or `inert`,
- it isn't on its way out and not hidden by a `layout`,
- it isn't behind a modal layer. What lies in front of one can have it.

`focused` holds for all of the chain of the view with the focus. When it moves, first those views get `blur` that are only in the old chain, from the inside out, and then those get `focus` that are only in the new chain, from the inside out. The views around a `TextInput` and itself can also get both without a move, before a command runs, so that they store what was typed (#sec("input-commands")).

#note[So a view around a form gets `focus` once when the user goes into the form, and `blur` once on leaving it, but nothing in between.]

*Order.* Tab goes through the _stops_. These are the views that can have the focus and whose `tab_index` isn't negative: first those with a `tab_index` above 0, in ascending order, then all others. Those that are equal are in the order of the tree, in which the content of a layer is where the layer is written.
`tab_index: -1` leaves a view out, and so does `focusable: false` on a control, whatever its `tab_index`. It can still get the focus by a press or by `focus.to`.
While a layer is modal, Tab goes through the stops in it and in the layers in front of it, and from the last of them to the first. In a window it may go to the controls of the system in between.

*Focus groups.* A view belongs to the innermost view with `focus_group` around it. The items of a group are the views that belong to it and would be stops otherwise, and together they are one stop.
A group in a group is a stop of its own, and the arrows of the outer one pass it by. A view with `focus_group` that can have the focus itself isn't one of its items: it is a stop before them, or an item of the group around it. #term[Rows] are groups that are items of another one. What is in a row is a stop only while Tab goes to that row, so a list has the stops of one row.
A group with a view around it that has the `role` `.cell` and is in another group, or that has this role itself, belongs to that one, unless it can have the focus itself. The two are one stop, and for the outer one, the inner one counts as one item: the one that Tab would go to in there.
The item that Tab goes to is the first of these that exists:

+ the item with the focus, or the one around it,
+ the first item that is `selected` or `checked`. A `.switch`, a `.checkbox` and a `.button` that are `checked` don't count, because they are on by themselves and not the one of several,
+ the item that had the focus last, or the one around that,
+ the first item.

A group that gets the focus from code, as below, or a view with a group in it whose first view with a possible focus is an item, gives it to the same one. If an item has it already, it stays there.

Inside, the items are in the order of the tree, whatever their `tab_index`. Down goes to the next one in a `.vertical` group, and Right in a `.horizontal` one. Up and Left go to the previous one. After the last item comes the first. Home and End go to the first and the last.

In a `.both` group, the arrows go where they point, by the boxes of the items in the window. Two items are in the same line if their boxes share at least half of the lower one's height, and in the same column if they share at least half of the narrower one's width.
- Left and Right go to the nearest item on that side in the same line. If there is none, they go to the previous and the next one in the order, or the other way round where one writes from right to left.
- Down and Up go to the nearest item in the same column that is in a line below or above. If the lines there have none in this column, it is the item of the nearest line whose middle is nearest to the side. After the last line comes the first. If all items are in one line, they go to the next and the previous one in the order.

If the focused item is a `TextInput`, only Up and Down do this, and only if it has a single line.

*Cells and rows.* In a group in a cell, a key goes to the item that it leads to there before views around this group hear it. Beyond its last item, and with keys that it has no use for, they hear it, and then the group around the cell goes on.
In a row and in a cell of a group, F2 moves the focus to the first item in there, and from an item to the next one. Enter goes in, too, if a row or a cell has the focus and Enter doesn't press it. They do this only if no command has used the key. Escape in there moves the focus back to the row, or to the cell if that can have it, before it is for a layer.

*Moving it from code.* `focus.to("id")` acts when the views have been updated at the end of the turn. It looks for the first view in the order of the tree that has this `id` and belongs to the component that calls, or that attaches the gesture that does: the views that it makes itself, in its layers too, and the root views of the components that it uses, as in `SearchField(id: "search")`, but nothing else inside of those. If there is none, it looks in the same way in the component whose code uses this one, then in the one around that, and so on. If the view that it finds can't have the focus, the first view in it that can is taken. If there is none, nothing happens.
#note[An `id` is a name in the component that writes it. What stands in the braces of a use belongs to the component that writes it there, and not to the one that shows it.]
#error-rule("focus.no_view", severity: "warning")[The `id` in a call of `focus.to` in a component is written out, and no view has it that the call could find. Nothing is reported if one of the `id`s that it looks at is computed, also in a component that can be around it, or if the outermost view of the component can get one from outside. In development and in tests, a call that finds nothing is reported when it happens, whatever its `id` is.]
The last call in a turn wins. If it finds no view, it is as if the turn had no call. Without a call, the first new view with `autofocus` gets the focus that can have it, or has a view in it that can: then the first of these is taken, as with `focus.to`. So `autofocus` works on a use of a component. It counts only when the view is made.

`focus.back()` gives the focus back to what had it last outside of the component that calls, if that is still there and can have it, or else to what had it before that. If nothing had it any more when the component got it, because somebody had pressed a place that can't have it or the program had called `focus.clear()`, nothing has it now, and Tab goes on where it would have then. Nothing happens if the focus is outside of the component already. It also works if the component goes away in this turn and takes the focus with it.

If the view with the focus is removed or can't have it any longer, nothing has the focus after the turn, and `focused` holds for no view. A view that is removed gets no `blur`. The place stays where it was: the views around it get their `blur` only when the focus goes to a view outside of them, and no `focus` if it goes to one inside. So a game that stops `on blur` goes on when its own button "Play" is gone.
`focus.is_typing` says whether a `TextInput` has the focus, and is a value that views can read. It changes before `blur` and `focus` run, and is `false` after a field with the focus is gone. With several windows it is about the one that has the keyboard.
From a view that isn't a stop, Tab goes on from its place in the tree. If nothing has the focus, it goes on from the place where it was last, or from the view that was pressed last, whichever is later. At first it goes to the first stop. When a layer goes away and what had the focus before it can't have it any longer, such as a row that a dialog has deleted, that is the place where it was. In a page, browsers do it by rules of their own, and many begin where the layer was.

*Layers.* When a layer is shown that is modal, or in which something has `autofocus`, it takes the focus: the first view with `autofocus`, or else the first stop, or else the layer itself.
When any layer goes away, and the focus is in it or nowhere, the focus returns to the view that had it before it went into the layer, if that can still have it.

*Before the next key.* What a turn does to the focus, by `focus.to`, `autofocus`, or a layer that comes or goes, is done before the next key, typed text or paste reaches a view, also if the window wasn't painted in between. So if a key opens a field, what is typed after it goes into the field, however fast it comes.

*When it is shown.* A view with the focus is `focus_visible` if the last thing that somebody did when it got the focus was not a press with a pointer. So a window that begins with a focused view shows its ring, and a button that somebody clicks doesn't.

*Focus ring.* While a view is `focus_visible`, a ring is painted around it in the color `focus_ring`, which is inherited: 2px thick, 2px away from its box, over its siblings without a higher `z`, and cut only by a `Scroll` or `clip` around it. Its corners grow as those of a shadow do in CSS: a sharp one stays sharp, and a small one grows by less. It takes no space. `.clear`, or any other color that can't be seen, paints none. It counts for the view itself only: what is inside inherits the ring that the view would have without it. So a list that takes the focus and shows it in its rows doesn't take the ring from the links in them. For a `Span`, it goes around its letters on each line.
The view should then show in another way that it has the focus.

When a view gets the focus by a key or from code, every `Scroll` around it moves as little as needed to show all of it, or its top start corner if it is too large. Of a `Span`, its letters count.

== Gestures <input-gestures>

A #term[gesture] is a machine that turns input into events. `use G(…)` in the arguments of a view attaches it. Its arguments and handlers are written as in a call of a component.

Each view that is made gets a gesture of its own, with its own state. It lives as long as the view. Parameters have the values of the last update.
`state`, `computed`, `consume` and `func` mean the same as in a component, and events are called in the same way (#sec("components-events")). `consume` finds the contexts and services that a component in the place of the view would find.

*Phases.* `when name { … }` declares a #term[phase]. A gesture is always in exactly one, and starts in the first one that is written. In the block are the handlers that count in this phase.
They can be for `pointer_down`, `pointer_move`, `pointer_up`, `pointer_cancel`, `wheel`, `hover` and `key`. For the rules above, the view has a handler for an event if one of its gestures has one in the phase that it is in. A `key` or a `wheel` that is used by one handler of the view isn't offered to the next.

*`go`.* `go x` makes $x$ the phase and leaves the handler, as `return` does. State isn't reset. A handler for `key` that is left in this way has used the key. `go` can only stand in the handlers of a phase, not in a function or lambda.
Handlers of the new phase are used from the next event on.

$ (p, s) quad limits(-->)^(e(v)) quad (p', s') $

In words: in the phase $p$ with the state $s$, the event $e$ with the values $v$ runs the handler of $p$ for $e$ to its end. $s'$ is what it has written, and $p'$ the target of the `go` that ended it, or $p$ if none did. Without such a handler nothing changes.

After a `pointer_cancel`, with or without a handler, $p'$ is always the first phase, so that a gesture never waits for a press that is gone. There is one exception: a gesture that has claimed another press, which isn't over, stays in its phase.

A gesture sees all fingers that are pressed in its view. A program tells them apart by `p.id`.

=== Claiming a press <input-claim-call>

`claim()` can be called in any handler or function of a gesture. It #t("claim")[claims] every press that began in the view of the gesture, isn't over, and hasn't been claimed. If there is none, nothing happens. A finger that comes down later starts a new press, which the gesture must claim again if it wants to.

From then on, no one but this gesture gets events of the press. The view's own handlers and its other gestures count as "everyone else" in #sec("input-claims"). They get `pointer_cancel` after the turn in which the press was claimed.

If `claim()` is called while an event is being offered, the event goes no further. So a gesture that claims in `pointer_down` hides the press from the views around it: they get neither `pointer_down` nor `pointer_cancel`, and no drag starts.

#error-rule("gesture.phase")[A gesture has no phase or two with the same name, or `go` names a phase that doesn't exist.]
#error-rule("gesture.unreachable", severity: "warning")[No `go` leads to a phase that isn't the first.]
#error-rule("gesture.handler")[A phase has a handler for another event than those above, or two for the same one, or a handler contains `await`.]
#error-rule("gesture.go")[`go` is used outside the handlers of a gesture's phases.]
#error-rule("gesture.claim")[`claim` is used outside of a gesture, or for something else than a call.]

#example[A press that moves far enough sideways. If a finger scrolls the list around it instead, the list claims the press, and the gesture is `idle` again.
```mosaic
import std.drawing.{Point}
import std.input.{Direction, claim}

gesture Swipe(threshold: px = 48px) {
  event end(direction: Direction)
  state origin: Point = .zero

  when idle {
    on pointer_down(p) {
      origin = p.position
      go pressed
    }
  }
  when pressed {
    on pointer_move(p) => if (p.position.x - origin.x).abs() > 10px {
      claim()
      go swiping
    }
    on pointer_up => go idle
  }
  when swiping {
    on pointer_up(p) {
      let moved = (p.position.x - origin.x).abs()
      if moved >= threshold { end(Direction.between(origin, p.position)) }
      go idle
    }
  }
}
```]
