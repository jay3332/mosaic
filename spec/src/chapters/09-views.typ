#import "../lib/spec.typ": *

= Views <views>

A view block says which views to show, given the values that the program has now. This chapter defines what such a block may contain,
how the views of one moment are matched with those of the moment before, which views are built in, and what every view accepts.

== View blocks <views-blocks>

A #term[view block] is the body of a component, the braces after a call of a component, each block of an `if`, `match`, `for`, `key` or `provide` in another view block, and the body of a function or lambda whose result is a `View`.
It isn't run like the body of a function. It describes a list of views, in the order in which they are written.

#table(
  columns: (1.1fr, 2fr),
  table.header[Statement][Shows],
  [an expression of type `View`], [That view, or whatever the value holds: a slot can hold none or many],
  [an expression of type `string`], [`Text(e)`. An empty string gives a `Text` that is as high as one line],
  [`let p = e`], [Nothing. The names can be used in the statements after it],
  [`if`, `if let`, `match`], [The views of the branch that is chosen, or nothing without one],
  [`for p in e key k { … }`], [The views of the block for each item, one after the other],
  [`key e { … }`], [The views of the block, which are other ones as soon as $e$ changes: `for _ in [e] key e { … }`],
  [`provide c = e { … }`], [The views of the block, which see the value (#sec("components-contexts"))],
)

In a block for things in space, the views have the type `ScenePart`, and a string isn't one of them (#sec("space-kinds")).
An expression that converts to `string` or `View` only through an interpolation isn't enough: `count` is wrong where `"$count"` is right.
A `View?` is unwrapped with `if let`. An arm of `match` may have a single statement after `=>` instead of a block.

The code in a view block is pure (#sec("statements-purity")): it assigns nothing, calls no events and doesn't wait. It can use everything in the component, the names around it and the tokens.
How often it is evaluated isn't observable, except with `print`.

#error-rule("view.statement")[A view block contains `var`, `let … else`, `return`, `while`, `break`, `continue`, `defer`, `expect`, `go` or an assignment.]
#error-rule("view.type")[An expression in a view block has a type other than `View` and `string`.]

Built-in views, components, layouts, drawings and platform views are all called in the same way. A pure function that returns `View` can be called as well. It has no state of its own, and what its views hold belongs to the places where they are shown.

#example[
```mosaic
import std.ui.{Base}

component Report {
  property title: string
  property lines: List<string>
  Column(gap: space.sm) {
    title
    if lines.is_empty { "Nothing to report" }
    for (i, line) in lines.enumerated() key line {
      let number = i + 1
      Row(gap: space.sm) {
        "$number."
        line
      }
    }
  }
}
```]

== Identity and keys <views-identity>

After a change, the program evaluates its view blocks again. Each view of the new result is either the same as one from before, which is then kept and updated, or new.
State, focus, scroll positions, text selections, running tasks and motions belong to a view or an instance. They last exactly as long as it is kept.

The #term[identity] of a view in a block is a path. Going from the block to the view, it has one step for each of these:

#table(
  columns: (1fr, 1.6fr),
  table.header[On the way through][Step],
  [a statement], [where it stands in the program],
  [an `if` or `match`], [which branch or arm is chosen],
  [a `for` with `key`], [the key $k$ of the item, and the number of items before it with an equal key],
  [a `for` without `key`], [the item's position],
  [a slot or a function that returns `View`], [where the value was written, and the instance that its code belongs to],
)

#judgment($v tilde.op v'$)[The view $v$ of now is the same as the view $v'$ from before.]

#infer(
  name: "V-Same",
  $op("place")(v) tilde.op op("place")(v')$,
  $op("identity")(v) = op("identity")(v')$,
  $op("component")(v) = op("component")(v')$,
  $v tilde.op v'$,
)

In words: a view is the same if the view or window it is directly in is the same, its identity there is equal, and it is a call of the same component with the same type arguments.
Nothing else counts. Two calls at different places in the program never give the same view, even if they look alike, and other arguments don't make a view new.

#table(
  columns: (1.4fr, 1fr),
  table.header[What happens][What becomes of the state inside],
  [An argument changes, or a style, or the owner's state], [kept],
  [Another branch of `if` or `match` is chosen, and later the first again], [lost],
  [A `match` goes from `failed("a")` to `failed("b")`, the same arm], [kept],
  [An item of a `for` with keys moves], [kept, moves along],
  [An item is removed or its key changes], [lost],
  [Items without keys move], [stays at the position, and so belongs to another item],
  [A slot is shown at another place, as when a component changes its layout], [lost],
  [A view is wrapped in a new container], [lost],
)

*Keys.* The expression after `key` is evaluated for each item, with the names that the `for` binds. Its type must be `Equatable`. Keys are compared with `==`, among the items of the same `for`.

A single view that shows another thing would keep its state, too: the draft for one room would stand in the next one. `key e { … }` begins anew. It means exactly `for _ in [e] key e { … }`, so the same rules hold for $e$, and `exit` and `enter` run when it changes. As a `for`, it can't be the root view of a component.

#example[Whoever goes to another room finds an empty draft there.
```mosaic
import std.ui.{TextField}

struct Room { id: int, name: string }

component Draft {
  property to: string
  state text = ""
  TextField(label: to, value: bind text)
}

component Chat {
  property room: Room
  Column {
    key room.id { Draft(to: room.name) }
  }
}
```]

Without `key`, a `for` is an error if its block can hold something that would then belong to the wrong item, and what it goes through isn't a range of integers or the `indices` of a list, whose numbers are the positions. A block can hold something if one of these is in it, also inside the components that it uses:

- a component with a `state`, `async computed`, `watch` or `mount`,
- a `TextInput`, a `Scroll` or a `Layer`,
- a view with `exit` or `shared`, or with an `enter` that doesn't repeat `.forever` in every case,
- a gesture with a `state`, or a `provide` that makes a service with one,
- a slot of the component around it, or another value of the type `View` that comes from outside of the component.

Views that are arguments count too, also in a list or as the result of a function: `Holder(content: Counter())` is like `Holder { Counter() }`.

#error-rule("view.key")[A `for` whose block can hold something has no `key`.]

As the table above says, equal keys in one `for` are told apart by counting: the first item with key 7 is $(7, 0)$, and the second is $(7, 1)$. The program goes on, but this is most likely a mistake:

#error-rule("view.duplicate_key", severity: "warning")[Two items of the same `for` have equal keys when its views are made or updated. Development builds and tests report this while the program runs, once for each `for`.]

#example[Without `key`, the text of the second row would move up when the first row is removed, but what was typed in it would stay behind with the row.
```mosaic
import std.ui.{TextField}

struct Guest { id: int, name: string }

component Guests {
  state guests: List<Guest> = []
  Column {
    for (i, guest) in guests.enumerated() key guest.id {
      TextField(label: guest.name, value: bind guests[i].name)
    }
  }
}
```]

== Updating the tree <views-updating>

#Sec("execution-updates") says when views are updated. This is what an update of a block does.

#algorithm("Update a view block", takes: [the views from before, and the block with its new values])[
  + Go through the statements in order.
  + For a call that is the same as before, set the new arguments. If a property gets a value that differs, or that contains a function or a view, the instance's own views are updated then, before the next statement.
  + For an `if` or `match` with the same branch as before, set the names that it binds, and update its block. With another branch, remove the old block's views, then make the new ones.
  + For a `for`, compute all keys. Remove the items that are gone, from last to first. Then make the new ones, in the order of the items. Then update those that were kept, in the same order. The views are then in the order of the items.
  + For a slot, compare where its value was written and the instance it belongs to. If both are equal, update it. Otherwise remove its views, and make those of the new value.
]

Making and removing follow #sec("components-life") and #sec("execution-life"). Handlers for `disappear` can write state; the turn then goes on as after any other write.

#note[Views are made in the same order in which one reads them. So a program that prints from the first values of its states prints the same lines on every target.]

== Built-in views <views-builtin>

These are implemented by each target. Everything else in the standard library is written in Mosaic with them. #Sec("appendix-properties") lists their properties.

#table(
  columns: (auto, 1fr, auto),
  table.header[View][Shows][Defined in],
  [`Row`, `Column`], [Children next to each other, or from top to bottom], [#sec("layout-row")],
  [`Box`], [Children on top of each other, the last in front; without any, a rectangle], [#sec("layout-box")],
  [`Grid`], [Children in columns], [#sec("layout-grid")],
  [`Flow`], [Children next to each other, on as many lines as they need], [#sec("layout-flow")],
  [`Scroll`], [A window onto children that may be larger], [#sec("layout-scroll")],
  [`Text`, `Span`], [Text, and a part of a text with a look of its own], [#sec("text")],
  [`TextInput`], [Text that can be edited], [#sec("text-editing")],
  [`Image`, `Icon`], [A picture, and a drawing in the text color], [#sec("layout-pictures")],
  [`Layer`], [Children in front of everything else in the window], [#sec("layout-layer")],
  [`Scene3D`], [Things in space, as a camera sees them], [#sec("space")],
  [`Router`], [The view of the current route], [#sec("apps-routes")],
)

Children are painted in order, so a later one covers an earlier one. A child with a higher `z` comes after all with a lower one. `z` compares children of the same view only. Layers are in front of all views that aren't in a layer. The `z` of a `Layer` is compared with that of all layers of the window. A layer inside of another counts with the highest `z` of its own and of those around it, so it is never behind them. Of layers with the same `z`, one that was made later is in front.

A `Span` can only stand directly in a `Text`. #Sec("text-spans") says what else can.

*Lazy columns.* With `lazy: true`, a `Column` that is inside a vertical `Scroll` makes the items of a `for` directly in it only when they come near the visible part. An item that is far from it is removed again, with its state, its tasks and its watches, but without a transition. One that has the focus, a press or a gesture in it, in which a drag has begun or that is carried, stays however far away it is, until that is over. The item before it and the one after it stay too, because Tab goes there, but not those between them and the visible part. When that is over, they are removed as soon as other items are made or removed. The list is laid out as if all items existed. When an item comes near again, it is made anew: its `mount` runs again. What must survive that belongs outside of the item.

Without a vertical `Scroll` around the column, the window takes its place. On views that aren't in a `for` directly in the column, `lazy` has no effect.
An implementation may make all items at once if an item isn't exactly one view.

#error-rule("view.lazy", severity: "warning")[An item of a `for` in a column with `lazy` isn't exactly one view, so all items are made at once.]

#choice[How far from the visible part an item is made and removed may differ, but an item that would be visible is always made before the frame is painted, and no item is removed that is closer than the height of the visible part. The height that is assumed for items that aren't made yet may differ too. It must be the average height of the items that are, or closer to their true height.]

== Universal arguments <views-arguments>

Every view with a box in the window, built in or not, accepts the #term("universal argument")[universal arguments], except for `Span`, which has no box of its own (#sec("text-spans")), and `Router`, which has no root view (#sec("apps-routes")). Things in space have a list of their own (#sec("appendix-properties-things")), for which the steps below are the same.

#table(
  columns: (auto, 1fr),
  table.header[Group][Arguments],
  [Size], [`width`, `height`, `size`, `min_width`, `max_width`, `min_height`, `max_height`, `fill`, `aspect`],
  [Place], [`align_self`, `offset_x`, `offset_y`, `z`, `column_span`, `row_span`, `sticky`],
  [Space], [`pad`, `pad_x`, `pad_y`, `pad_top`, `pad_bottom`, `pad_start`, `pad_end`],
  [Look], [`background`, `border`, `border_x`, `border_y`, `border_top`, `border_bottom`, `border_start`, `border_end`, `radius`, `shadow`, `opacity`, `blur`, `backdrop_blur`, `clip`, `cursor`, `blend`, `scale`, `rotate`, `transform_origin`],
  [Text], [`color`, `font`, `text_align`],
  [Motion], [`animate`, `enter`, `exit`, `shared`],
  [Meaning], [`role`, `label`, `hint`, `value_text`, `value_now`, `value_min`, `value_max`, `level`, `checked`, `selected`, `expanded`, `disabled`, `live`, `hidden`, `inert`, `href`],
  [Focus], [`focusable`, `autofocus`, `tab_index`, `focus_group`, `focus_ring`],
  [Theme], [`theme`],
  [Tools], [`id`],
  [Events], [those of "every view" in #sec("appendix-properties-events")],
  [Others], [`when c { … }`, `use` of a template (#sec("style-templates")) and `use` of a gesture (#sec("input-gestures"))],
)

An argument or handler named $a$ in a call of a component $C$ goes to the first of these that fits:

+ If $C$ declares a property $a$, or an event $a$ for a handler, it is for $C$ itself.
+ If $a$ is a universal argument or event, it is for the root view of $C$.
+ Otherwise the call is an error (#code-ref("component.unknown_argument"), #code-ref("event.unknown")).

If the root view is a call of another component $D$, the argument goes on as if it stood in that call: $D$ can take it for itself in step 1, and so on, until a built-in view gets it.
When the root statement has several branches, the arguments go to whichever root view is shown. They wait while none is.
Which of several values wins is defined in #sec("style-precedence").

*Handlers add up.* A handler that a call gives to a root view doesn't replace the root view's own handler for the same built-in event. Both run, the root view's own first. For `key`, the second runs only if the first hasn't used the key.

#example[In a call of `Tag`, `color` is the component's own property. `width` and the handler go to the `Row`.
```mosaic
component Tag {
  property color: Color
  Row(background: color, on click => print("tag")) { "tag" }
}

component Example {
  Tag(color: raw #cc0000, width: 80px, on click => print("example"))
}
```
A click prints `tag`, then `example`.]

== Motion <views-motion>

Motion changes only how frames look between two states of the program. For the program, a change has happened at once: cells have their new values, and a view that is leaving is gone.
Only what reports the boxes of a frame follows a motion: `self.width` and `self.height`, and the events `resize` and `scroll`.

=== Progress <views-motion-progress>

A `Motion` turns the time $t$ since its start into a progress $p(t)$, which goes from 0 to 1. Before its `delay` has passed, $p = 0$.

- *`.instant`*: $p(t) = 1$.
- *`.curve(`$D, x_1, y_1, x_2, y_2$`)`*: $p(t) = 1$ for $t >= D$. Before, it is the $y$ of the point with $x = t\/D$ on the Bézier curve with the control points $(0, 0)$, $(x_1, y_1)$, $(x_2, y_2)$, $(1, 1)$. $x_1$ and $x_2$ are first limited to 0 to 1.
- *`.spring(`$k, c, m$`)`*: $p(t) = 1 - x(t)$, where $x$ solves $m x'' + c x' + k x = 0$ with $x(0) = 1$ and $x'(0) = -v_0$. It ends, with $p = 1$, at the first time after which $|x|$ stays below 0.001. $v_0$ is the speed at the start, in distances per second, and is 0 unless the motion replaces another.
- *`.steps(`$n, D$`)`*: $p(t) = floor(n t\/D)\/n$ for $t < D$, and 1 after that. Between two steps nothing changes.

A motion with $D <= 0$, $n <= 0$, $k <= 0$, $c <= 0$ or $m <= 0$, or with a number in it that isn't finite, is `.instant`.

`m.length` is the time from the start of `m` to its end, with its delay, and 0 for one that is `.instant`. `m.after(d)` is `m` with $d$ added to its delay.

The value shown at progress $p$ between $a$ and $b$ is:

#table(
  columns: (1fr, 2fr),
  table.header[Kind][Value],
  [numbers, lengths, angles], [$a + (b - a) p$, then limited to what the property allows, such as 0 to 1 for `opacity`],
  [colors], [each of red, green and blue, as stored in the color and multiplied by the opacity, and the opacity, like numbers],
  [`Insets`, `Corners`, `Border`], [part by part: lengths and colors as above, and the style of a line at once],
  [`Offset`], [the length and the part each like a number, so from `8px` to `100%` nothing jumps],
  [`Paint`], [part by part, if both have the same case and the same number of stops or layers; otherwise $b$ at once],
  [`Shadow`], [layer by layer. A missing layer counts as one with only zeros and a transparent color. If `inset` differs, $b$ at once],
  [`Extent`], [of the same case, like numbers. Otherwise from the size that the view had to the size it gets, in `px`],
  [everything else], [$b$ at once],
)

=== Parts of a view <views-motion-parts>

What moves belongs to one of four parts:

#table(
  columns: (auto, 1fr),
  table.header[Part][What belongs to it],
  [`place`], [`offset_x`, `offset_y`, `scale`, `rotate`, the way of a view to another place within its parent, and that of `shared`],
  [`size`], [`width`, `height` and their limits, `pad`, `gap`, `line_gap`, the thickness of borders, `radius`, and `collapse`],
  [`color`], [`background`, `color`, the colors of borders, and `shadow`],
  [`opacity`], [`opacity`, `blur` and `backdrop_blur`],
)

A value of the type `Motions` has a `Motion?` for each part, and one for `all`. The motion of a part is its own, or else that for `all`. If both are `none`, a part of `animate` is `.instant`, and a part of a transition has the motion of the theme.
Where `Motions` are expected, a `Motion` $m$ becomes `Motions(`$m$`)`, which is the same for every part.

#error-rule("motion.part")[An argument of `Motions(…)` has the name of a property and not of a part, or a `Motion(…)` is written with parts. The message names the part.]

=== Changes of a view <views-motion-animate>

`animate: m` makes changes to the view itself gradual, each with the motion that $m$ has for its part:

- A change of a property that "moves" (#sec("appendix-properties-views")), whatever its cause: another argument, a `when` rule that starts or stops to hold, or another theme. If it is a property that affects layout, layout uses the value of the moment, and neighbors move along.
- A change of the view's place within its parent, when siblings came, went or changed their order. The view is painted displaced by the distance to its old place, and the distance goes to 0. This doesn't change any layout. If a sibling only changes its size, the view moves with it at once. The sibling's own `animate` makes that gradual.

It doesn't apply to what is inside the view, except that inherited values move with it. A size that changes because the content did changes at once.

If a new change comes while a motion runs, the new motion starts from the value shown at that moment. If it is a spring, each number keeps its speed. If it is a curve and the value goes back to where the running motion came from, it takes only a part of its duration: as large a part as the running one has done of its way. With $s$ for the part of its duration that the running motion takes, which is 1 if it didn't turn back itself, and $p$ for the part of its way that it has done, this is $|p s + 1 - s|$, and at most 1. A motion that runs goes on as it began when `animate` changes. The new one counts for everything that changes from then on, in the same frame too.

#example[While the finger holds the knob, it follows without delay. When the finger lets go, `animate` and `offset_x` change together, so the knob glides back.
```mosaic
import std.ui.{Base}

component Knob {
  state at = 0px
  state held = false
  Box(
    size: 40px,
    radius: radius.full,
    background: color.accent,
    offset_x: at,
    animate: if held { .instant } else { motion.settle },
    on drag(d) {
      held = d.phase is .started | .moved
      at = if held { d.offset.x } else { 0px }
    },
  )
}
```]

=== Views that come and go <views-motion-enter>

A `Transition` describes a look: `opacity` and `scale` are multiplied with the view's own, `offset_x`, `offset_y` and `rotate` are added. A part in `offset_x` or `offset_y` is one of the size that the view has at the moment (#sec("layout-extents")): `offset_y: 100%` is just below its place, however high it is.

*`enter`* goes from the look of the transition to the view's normal look, when the view is made. It runs only if one of these holds:

- the view that it is directly in was already there in the last frame,
- the transition has `with_parent: true`,
- the transition has `repeats` other than `.once`.

*`exit`* goes from the look that the view has to that of the transition, when the view is removed. It runs only if the view that it is directly in stays, or with `with_parent: true`. Meanwhile the view is painted at the place, relative to its parent, and with the size and contents that it had last. It takes part neither in layout nor in input nor in the accessibility tree. Then it is gone.

The code of `exit` runs once more when the view leaves, with the values that the cells have then. So one handler can say how a view goes and take it away: the view knows it already. The names that a `for`, an `if` or a `match` binds keep the values that they had last, because there is no new item for them. So do the properties of a component that leaves, because its call doesn't run again: only a state that the code of `exit` reads itself, or through a computed value, is the new one.
The conditions around the view may no longer hold then, so they prove nothing in this code (#sec("types-facts")). If it stops, the program goes on, and the view leaves with the value from before.

- The motion is `motion` of the transition, where each part can have its own. If that is `none`, it is the token `motion.enter` or `motion.exit`. `delay` is added to the motion's own.
- With `collapse: true`, the view's size along the main axis of its parent, and one gap next to it, are multiplied by the progress, and its contents are clipped. A leaving view with `collapse` keeps its place among its siblings until it is gone. In a parent without a main axis this is the height.
- With `.forever`, `enter` starts over as soon as it ends. With `.back_and_forth`, it runs forward and backward in turn. The delay counts only before the first run. It stops when the view is removed.
- If a view is made that has the same identity as one that is still leaving, the leaving one disappears, and `enter` starts from the look of the moment. The instance is new, with new state.

*`shared`* links two places. If a view with the name $s$ is removed, and in the same frame another one with the name $s$ is made, neither `exit` nor `enter` runs for the two.
Instead the new view is painted moved and scaled so that its box is where the old one was, and from there it goes to its own box. The motion is that of its `animate` for `place`, or `motion.settle` if that is `.instant`.
If several views have the same name, the last one removed and the first one made are linked. Of the views that one statement of a view block removes, the last one in the order of the tree counts as the last. An empty name links nothing. What is painted of the older of two views with one name while both are there, and whether it can be used then, isn't settled yet, so a program shouldn't rely on it.

*Reduced motion.* While `reduced_motion` is on, only opacity changes gradually. The offsets, `scale`, `rotate` and `collapse` of a transition are left out, so a leaving view fades where it is. All other changes are made at once, and nothing repeats: a repeating `enter` shows the view's normal look.

#example[The row grows from nothing when an item is added to a list that is there already. When the whole list appears for the first time, nothing moves.
```mosaic
import std.ui.{Base}

component Tasks {
  property tasks: List<string>
  Column(gap: space.xs) {
    for task in tasks key task {
      Row(enter: .expand, exit: .expand, animate: motion.settle) { task }
    }
  }
}
```]

#example[What is archived leaves to the right by the whole width of its row, and what is deleted to the left. `goes` is set in the same handler that removes the item.
```mosaic
import std.style.{Offset}
import std.ui.{Button}

component Inbox {
  state mails = ["one", "two"]
  state goes: Offset = 0px
  func remove(mail: string, to: Offset) {
    goes = to
    mails = mails.filter(m => m != mail)
  }
  Column {
    for mail in mails key mail {
      Row(exit: Transition(offset_x: goes)) {
        mail
        Button(on click => remove(mail, 100%)) { "Archive" }
        Button(on click => remove(mail, -100%)) { "Delete" }
      }
    }
  }
}
```]
