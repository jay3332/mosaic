#import "../lib/spec.typ": *

= Specs and budgets <specs>

A spec states what is always true of a component, whatever it is given and whatever people do with it. An implementation must prove it or find a case in which it is false.
This chapter defines what such a statement says about the machine of #sec("execution"), what the answers mean, and when a changed spec says less than before.

== Clauses <specs-clauses>

`spec { … }` is a member of a component, a `layout` or a `draw`. A component can have several; they count as one with all their clauses.

#table(
  columns: (auto, 1fr),
  table.header[Clause][Meaning],
  [`given e`], [Only what satisfies `e` has to be considered],
  [`assert e`], [`e` is true in every painted frame of every run that is considered],
  [`budget m <= c on p`], [The measure `m` is at most `c` on the device `p` (#sec("specs-budgets"))],
)

The expressions after `given` and `assert` have the type `bool` and are pure. They can't use `print`, services, or anything that waits. In them, `self` is the component: a view with the facts of #sec("specs-facts").

- `given` can use the properties, consumed contexts, `self.width`, `self.height`, and the cells of the window. It can't use anything that the component decides itself.
- `assert` can use everything that code in the component can read, and all facts. The name of a `state` means its value in the frame.
- In a `layout` or `draw` the parameters take the place of properties, and there are no states.

#error-rule("spec.given")[A `given` uses a state, a computed value that depends on one, or a fact other than `self.width` and `self.height`.]
#error-rule("spec.contradiction")[No value satisfies all `given`s of a component together. Every assertion would be true, about nothing. If this can't be decided, the code is #code-ref("spec.unknown").]
#error-rule("spec.outside")[A fact such as `self.children`, `self` without a member name, or a function with a parameter for views or components, is used outside of a spec.]

#example[
```mosaic
import std.ui.{Base}

component PriceTag {
  property label: string
  property cents: int
  Row(width: 100%, gap: space.sm, pad: space.md) {
    Text(label, fill: true, overflow: .ellipsis)
    Text("${cents / 100}.${(cents % 100).padded(2)}")
  }
  spec {
    given cents in 0..1000000
    given self.width in 200px..2000px
    assert forall a, b in self.children where b.index == a.index + 1 {
      a.right <= b.left
    }
    assert forall t in self.texts {
      t.width >= t.natural_width || t.overflow is .ellipsis
    }
  }
}
```]

== Meaning of an assertion <specs-meaning>

An #term[environment] of a component $C$ is everything that it doesn't decide itself:

- the values of its properties and consumed contexts at the start, and how its owner changes them later;
- the theme, one of those that the program can use, and the cells of the window;
- the width and height that its root view gets, where the root view doesn't decide them itself;
- the results of services and foreign functions: any values of their types, after any time or never;
- the causes of turns: any events that a person, assistive technology or the platform can send to the views that are there (#sec("input"));
- the fonts: for each text and font any #t[natural width] $n >= 0$ and any #t[least width] $l$ with $0 <= l <= n$. Equal texts in the same font have the same widths. The height of a line is the one of the font token.

An environment is _allowed_ if all `given`s are true in it at every moment, and all values are of their types, also refinement types. What isn't narrowed by a `given` or a type can be anything.

#term("run of a component")[A _run_] of $C$ in an environment is what the machine does if $C$ is the only thing in a window. It is a sequence of configurations, one for each painted frame and one after each turn.

#judgment($C tack.rr p$)[For each allowed environment of $C$, $p$ is true in each painted frame of its run.]

This is what `assert p` states. If evaluating $p$ would stop the program, $p$ isn't true.

The answer for an assertion is one of these:

#table(
  columns: (auto, 1fr),
  table.header[Answer][When it may be given],
  [*proved*], [Only if $C tack.rr p$ is established for all allowed environments, without exceptions],
  [*refuted*], [Only with an allowed environment and a painted frame in which $p$ is false, and only after running this case. The message shows it: the properties, the sizes, the events in order, and the views for which $p$ is false],
  [*unknown*], [In all other cases. The message names the expression that couldn't be decided, and what could be written to help],
)

#error-rule("spec.refuted")[An assertion is refuted.]
#error-rule("spec.unknown")[An assertion is neither proved nor refuted.]

*Sizes.* What the layout gives is rounded to numbers of 32 bits, so two edges that meet can be a tiny bit apart. Where a size, an edge or a position of a view takes part, $a <= b$, $a >= b$ and $a = b$ are also proved if the difference is at most 1/32 px, and nothing is refuted because of a difference below 1/16 px. `<`, `>` and `!=` get nothing of this, so a statement and its opposite are never both proved. Everything else is compared as the program compares it: constants, tokens, properties, state, and what is computed from them, with its rounding. So `0.1px + 0.2px == 0.3px` is false. A `given` has no tolerance.

*Themes.* An assertion holds in all themes that the component can be in: those of the `app`, or those of the program without one, and each one that the program names with `theme:`. If `terminal` is among the targets, it also holds in the themes of a terminal.

*Tested* is a fourth word, for what was only tried with some inputs, such as a kernel with `verify sampled(n)`. It can't be given for an `assert`, and nobody may call it proved.

`spec.unknown` says something about the implementation and not about the program. It is the one case, with #code-ref("kernel.unknown"), in which an implementation can reject a program that another one accepts. So there is a part of the language where the answer can't be _unknown_:

+ the component is made of `Row`, `Column`, `Box`, `Text`, `Image` with a given size, `Icon` and calls of components of the same kind, without recursion;
+ extents, gaps and padding are constants, or linear in properties and `self.width`;
+ conditions and subjects of `if`, `match` and `when` are properties of the types `bool`, enum or optional, linear comparisons of numbers, or combinations of these;
+ there is no `for`, or only one over a range or list with a constant length of at most 32;
+ in each `Row`, at most one child that isn't a constant can shrink;
+ the assertion is made of linear comparisons of the left and right edges, the widths and the natural widths of views, `is`, `==`, `!`, `&&`, `||`, and quantifiers over `children`, `descendants`, `texts`, `controls` and `images`. It can also compare tops, bottoms and heights if no `Text` can take more than one line.

States can stand in the same places as properties. The answer can't be _unknown_ then if the assertion is true for all values of their types.

#choice[Whether an assertion outside of this part is decided, and how. Which of several cases is shown for a refuted assertion: it should be small, and it must be true.]

#choice[A command that only runs a program or its tests may leave out the proofs, if it says so.]

*Induction.* Assertions about states are usually proved like this. $I$ is a condition on configurations that the implementation finds, $op("Init")$ are the configurations after the instance is made, and $C --> C'$ is one turn in an allowed environment.

#infer(
  name: "P-Induction",
  $forall C in op("Init"): I(C)$,
  $forall C --> C': I(C) => I(C')$,
  $forall C: I(C) => p(C)$,
  $C tack.rr p$,
)

In words: if $I$ is true at the start, each turn keeps it true, and $I$ implies $p$, then $p$ is always true.

== Facts <specs-facts>

*Views.* `v` is a node that is on the screen in the frame. Edges are measured from the start and top edge of the component's root view, in `px`, so `self.left` and `self.top` are 0. Where the start is, the direction of the root view says.

#table(
  columns: (auto, auto, 1fr),
  table.header[Fact][Type][Value],
  [`left` `right` `top` `bottom`], [`px`], [Edges of the box from layout, moved by `offset_x` and `offset_y` (#sec("layout-extents")), without `scale` and `rotate`. `left` is the smaller one of the horizontal edges, also where all runs from right to left. In a part that runs against the root view, the first child has the largest `left`],
  [`width` `height`], [`px`], [Size of the box],
  [`natural_width` `natural_height`], [`px`], [The size it would take if nothing limited it (#sec("layout-intrinsic")). For the height, at the width that it has],
  [`index`], [`int`], [Position among the children of its parent, from 0],
  [`parent`], [a view], [The view it is directly in. For the root view, this is itself],
  [`children`], [list of views], [The nodes directly in it, from first to last. A call of a component counts as its root view],
  [`descendants`], [list of views], [All nodes in it at any depth, in tree order, without itself],
  [`texts` `images`], [list of views], [Those of it and its descendants that are a `Text`; an `Image` or `Icon`. So a component whose root view is a text has that one, too],
  [`controls`], [list of views], [Those of it and its descendants that are controls (#sec("input-controls"))],
  [`role` `label`], [`Role?` `string`], [What assistive technology is told; `""` without a label],
  [`overflow`], [`Overflow`], [For a `Text`, how it is cut. `.wrap` for others],
  [`visible`], [`bool`], [It is painted: its box isn't empty, nothing around it hides or clips it completely, and its opacity multiplied with that of everything around it isn't 0],
  [`contrast`], [`float`], [For a `Text` or `Icon`, the contrast of its color with what is painted behind it (#sec("style-contrast")). For others the least contrast of the texts and icons in it, and 21 without any],
  [`overlaps(w)`], [`bool`], [The boxes share an area greater than 0],
  [`inside(w)`], [`bool`], [Each edge of its box is within the content box of `w`, or on its edge. Along an axis in which `w` scrolls, nothing is outside. For a `Layer`, the window takes the place of `w`],
  [`handles(e)`], [`bool`], [It listens to the event with the name `e`, as in `handles(click)`, and isn't disabled],
  [`reachable_by_keyboard`], [`bool`], [The focus can get to it with the keys of #sec("input-focus")],
)

The view behind a slot of the component itself is anything that a caller could pass: any number of nodes for `View`, with any sizes and any content. Its `descendants`, `texts` and so on aren't part of the facts, because the component isn't responsible for them. For its root nodes only size and position are known.

*The component.* `self` has the facts of its root view, and these:

#table(
  columns: (auto, 1fr),
  table.header[Fact][Value],
  [`self.states`], [All states that the component can be in, in any run in an allowed environment],
  [`self.transitions`], [All turns that can happen in such a run, except the first one],
  [`self.update_time` `self.memory`], [Measures, only for `budget`],
)

A #term("state of a component")[_state_] here is a configuration between two turns. `s` offers:

#table(
  columns: (auto, 1fr),
  table.header[Fact][Value],
  [`s is P`], [Whether the value of a state cell of the component matches the pattern `P`. It is the only cell of the component whose type has a case with this name],
  [`s.reaches(P)`], [From this configuration there is a continuation, with the properties as they are, in which `s is P` is true after some turn or already. The continuation may choose the events that a person sends, and the results of services and foreign functions, as it likes],
  [`s.handles(e)`], [Some view listens to the event `e`, isn't disabled and can be reached: no modal layer is in front of it],
)

A #term[transition] `t` is one turn, from one state to the next:

#table(
  columns: (auto, 1fr),
  table.header[Fact][Value],
  [`t.from` `t.to`], [The states before and after],
  [`t.event`], [The name of the event that caused the turn, such as `click`, or `timer`, `result` or `change` for a timer, an operation that finished, and a changed property],
  [`t.calls(f)`], [In this turn, a function of a service is called, such as `payments.charge`],
)

#error-rule("spec.which_state")[The pattern in `s is P` or `s.reaches(P)` fits more than one state cell of the component, or none. The message lists them.]
#error-rule("spec.fact")[A fact is used that the value doesn't have.]

`s.reaches(P)` doesn't say that $P$ _will_ happen, but that it always stays possible. With `forall s in self.states`, it says that people can't get stuck.

#example[In `paying`, the service may answer with an error or never. It can also answer with `.ok`, so `.paid` is reachable. If the button for another try were missing, the state `failed` would refute the first assertion.
```mosaic
import std.ui.{Button}

enum Step { case review, case paying, case failed(string), case paid }

service payments {
  async func charge(cents: int) -> Result<void, string>
}

component Checkout {
  consume payments
  state step: Step = .review
  Column {
    match step {
      case review => Button(on click => pay()) { "Pay" }
      case paying => "One moment"
      case failed(e) => Button(on click => pay()) { "$e. Try again" }
      case paid => "Thank you"
    }
  }
  async func pay() {
    step = .paying
    let answer = await payments.charge(100)
    step = if let .error(e) = answer { .failed(e) } else { .paid }
  }
  spec {
    assert forall s in self.states { s is paid || s.reaches(.paid) }
    assert forall t in self.transitions where t.calls(payments.charge) {
      t.from is .review || t.from is .failed
    }
  }
}
```]

#note[Finite state graphs. `self.states` is usually infinite. To decide such assertions, an implementation can put states that agree on the cases of all enums, optionals and booleans, and on the conditions in the program, into one class. A step between classes is _possible_ if some state of the first can make it, and _certain_ if each can. "Never" needs the possible steps, and `reaches` the certain ones.]

*Functions about components.* A pure function can have parameters of the types `Component`, for `self`, and `ViewFacts`, for a view. The library has these:

```mosaic-part
/// Nothing sticks out of its container, and no text is cut without a sign.
func fits(c: Component) -> bool =
  (forall v in c.descendants { v.inside(v.parent) })
    && (forall t in c.texts { t.width >= t.natural_width || t.overflow != .clip })

/// Everyone can perceive and use everything.
func accessible(c: Component) -> bool =
  (forall x in c.controls { x.label != "" && x.reachable_by_keyboard })
    && (forall x in c.texts { x.contrast >= 4.5 })

/// From every state something leads on.
func no_dead_ends(c: Component) -> bool =
  forall s in c.states { exists t in c.transitions { t.from == s && t.to != s } }
```

== Always checked <specs-always>

These are checked in every component, without a spec:

#table(
  columns: (1.3fr, 1fr),
  table.header[Rule][Code],
  [A control has a label], [#code-ref("access.no_label")],
  [A list whose rows can be pressed or chosen has a `label`], [`access.no_label`],
  [An `Image` has a `label`, which may be `""` for a decoration], [`access.no_label`],
  [Colors of a theme can be read], [#code-ref("theme.contrast")],
  [`match` covers every value], [#code-ref("match.missing")],
  [Events that aren't optional have a handler], [#code-ref("event.unhandled")],
  [A control of the library isn't made too small], [`access.small_target`],
  [Other views that can be pressed aren't too small, a warning], [`access.small_view`],
  [What is as high as a line of a terminal is only for terminals, a warning], [`access.line_height`],
  [No control is inside of a picture, a warning], [`access.in_picture`],
  [A `Divider` can be seen, a warning], [`layout.no_size`],
  [Something shows who has the focus, a warning], [`access.focus_ring`],
  [Colors that are written out can be read, a warning], [`access.contrast`],
  [What is said for people who only hear the program is heard, a warning], [`access.no_effect`],
  [A control is called what is written on it, a warning], [`access.other_name`],
  [Whatever is dragged can also be done in another way, a warning], [`access.only_drag`],
  [Children fit into their line, a warning], [#code-ref("layout.overflow")],
)

#error-rule("access.small_target")[A call of a control of the library sets a constant `width`, `height`, `size`, `max_width` or `max_height` below 24px. In a program whose `app` has `terminal` as its only target, a height of 16px is enough, which is one line there.]
#error-rule("access.small_view", severity: "warning")[A view with a handler for `click` always has a size that isn't enough for a control of the library either. Nothing makes it larger, sticks out of it, or takes the click around it. `Text`, and views with the role `.separator`, are left out.]
#error-rule("access.line_height", severity: "warning")[The same as in the two rules before, but only a height is too small, it is at least 16px, and `terminal` is one of several targets of the program's `app`, or the `app` has a `terminal_theme`. Then this is reported in their place.]
#error-rule("access.in_picture", severity: "warning")[Something that can be pressed or changed is inside of a view with the role `.image`.]
#error-rule("layout.no_size", severity: "warning")[A `Divider` has the length 0: a horizontal one directly in a `Row` or `Flow`, or in a `Column` with an `align` that isn't `.stretch`, or a vertical one directly in a `Column`, without an argument that gives it a length.]
#error-rule("access.focus_ring", severity: "warning")[The `focus_ring` of a view with a handler for `click` or an `href`, or of a control of the library, is always transparent, and neither it nor something around or inside it has a rule with `focused` or `focus_visible` or a handler for `focus` or `blur`. A `TextInput` is left out, because it has a caret.]
#error-rule("access.contrast", severity: "warning")[A `Text` always has a contrast below 4.5 to the opaque `background` that is directly behind it, or below 3 if it is large or something that the code doesn't decide can make it large, and at least one of the two colors isn't one of the theme's. A text is large from 24px, and from 18.66px with a weight of at least 700. Its font is the one that is written at it or around it, and otherwise `font.body`.]
#error-rule("access.no_effect", severity: "warning")[A `label` that isn't empty is given to a view inside of a control whose label comes from its texts (#sec("tests-accessibility")). The view is neither a control itself nor an `Image` or `Icon`. Or `value_text` is given to a `TextInput`.]
#error-rule("access.other_name", severity: "warning")[A control that takes its label from its texts (#sec("tests-accessibility")) has a `label` instead, and all texts in it are constant. At least one of them has two letters, together they have at most 60 characters, and the `label` contains none of them. Only letters and digits are compared, without a difference between large and small ones.]
#error-rule("access.only_drag", severity: "warning")[A handler for `drag` changes state of its component, and no handler for something else in the component changes any of the same state. Dragging, moving, hovering and the focus aren't something else. A handler that reads `start`, `position` or `claimed` is left out, because a press alone does the same there, and so is one that sends an event or uses a service, and one of a `Canvas` or of a view with a drawing in it.]
#error-rule("access.heading_jump", severity: "warning")[Two headings follow each other in the views of a component, in tree order and with those of the components that it uses, and both levels are constant. The level of the second one is larger by more than 1. If the first one depends on the program, this is so for each that it can be. What is `hidden` is left out, a `Layer` begins anew, and so does what follows a view that the code doesn't decide. A level that the library writes is never reported.]

The last nine are reported where the code decides it for every size of the window and every theme. What depends on more is found when a window is painted.

`mosaic check --strict` adds `given self.width in 320px..7680px` and `assert fits(self)` to each component that has no `given` for its width. A text may be cut without a sign there if a property of the component of the type `Overflow` is `.clip`: then the component that gives it that value is asked about the text. The codes are then #code-ref("spec.refuted") and #code-ref("spec.unknown").

== Budgets <specs-budgets>

A budget has the form `budget self.m <= c on .p`, where `m` is a measure, `c` a constant of its type, and `p` a #term[device profile]. Without `on`, it is the machine on which the measuring runs.

#table(
  columns: (auto, auto, 1fr),
  table.header[Measure][Type][Value],
  [`self.update_time`], [`Duration`], [The longest time that a turn of the component and the layout after it take],
  [`self.memory`], [`ByteSize`], [The most memory that an instance holds between two turns, with everything in it],
)

#error-rule("budget.form")[A budget isn't a comparison with `<=` or `<` of one measure with a constant, or names a profile that the implementation doesn't have.]

Budgets are measured and not proved. They don't make a program wrong, so checking a program only checks their form. The measuring must do this:

+ Use a release build with the settings of the app, on the device of the profile or a model of it.
+ Run each `test` of the program that renders the component, and record its turns.
+ Repeat each turn at least 100 times, and take the median of its times. `update_time` is the largest median.
+ `memory` is the largest amount after any turn, less the amount before the instance was made.

The answer is _kept_ or _exceeded_, with the turn that decided it. A component with a budget and without a test has no answer, and this is reported.

#choice[Which profiles there are besides `.mid_android`, and what devices they stand for. An implementation documents them.]

== Weakening <specs-weakening>

Only a person can weaken a spec. So when a program is changed, the specs of the old version are compared with those of the new one.

#error-rule("spec.weakened")[The spec of the new version isn't at least as strong as the old one, and nobody has approved this. The message shows the clauses of the old version that no longer follow.]

This error is about a change, not about a program. It is given when an old version is known.

#choice[Which version is the old one. Usually it is the last one in version control, or the one that a change is to be merged into.]

An approval is an action of a person, which an implementation must not let a program or a script perform without one. It holds for one component and one text of its spec. `mosaic approve` records it in `mosaic.lock`, with a hash of the text and who has approved it.

*The comparison* must be the same everywhere, so it follows rules and not a prover. First, each `given` and `assert` is put into a normal form:

+ Constants, and calls of pure functions that aren't recursive, are replaced by their definitions, each from its own version.
+ Bound names are numbered from the outside in. Constant expressions are computed.
+ $a > b$ becomes $b < a$, and $a >= b$ becomes $b <= a$. $x "in" a..b$ becomes $a <= x and x <= b$.
+ Comparisons of numbers and dimensions become $s <= t + c$ or $s < t + c$ with one constant $c$, where the summands of $s$ and $t$ are in a fixed order.
+ $forall x in e "where" c: p$ becomes $forall x in e: not c or p$, and $exists x in e "where" c: p$ becomes $exists x in e: c and p$.
+ $not$ is moved inward through $and$, $or$, $forall$, $exists$ and $not$.

#judgment($p lt.eq.slant q$)[$p$ is at least as strong as $q$: whenever $p$ is true, so is $q$.]

#rules(
  infer(inline: true, name: "W-Same", $p = q "up to the order of" and, or, ==$, $p lt.eq.slant q$),
  infer(inline: true, name: "W-Bound", $c <= d$, $s <= t + c lt.eq.slant s <= t + d$),
  infer(inline: true, name: "W-Strict", $c <= d$, $s < t + c lt.eq.slant s < t + d$),
  infer(inline: true, name: "W-Strict-1", $c <= d$, $s < t + c lt.eq.slant s <= t + d$),
  infer(inline: true, name: "W-Strict-2", $c < d$, $s <= t + c lt.eq.slant s < t + d$),
  infer(inline: true, name: "W-And-L", $p_i lt.eq.slant q$, $p_1 and p_2 lt.eq.slant q$),
  infer(inline: true, name: "W-And-R", $p lt.eq.slant q_1$, $p lt.eq.slant q_2$, $p lt.eq.slant q_1 and q_2$),
  infer(inline: true, name: "W-Or-L", $p_1 lt.eq.slant q$, $p_2 lt.eq.slant q$, $p_1 or p_2 lt.eq.slant q$),
  infer(inline: true, name: "W-Or-R", $p lt.eq.slant q_i$, $p lt.eq.slant q_1 or q_2$),
  infer(inline: true, name: "W-All", $p lt.eq.slant q$, $forall x in e: p lt.eq.slant forall x in e: q$),
  infer(inline: true, name: "W-Some", $p lt.eq.slant q$, $exists x in e: p lt.eq.slant exists x in e: q$),
  infer(inline: true, name: "W-Not", $q lt.eq.slant p$, $not p lt.eq.slant not q$),
  infer(inline: true, name: "W-Limits", $p = code("false") "or" q = code("true")$, $p lt.eq.slant q$),
)

In words: a comparison gets stronger when its limit gets tighter, a conjunction when it has more parts, a disjunction when it has fewer, and a quantifier when what it says does. `where` counts as a condition on the left of an implication, so looking at more things is stronger.
The premises of each rule are smaller than its conclusion, so trying all rules ends. If none of them establishes $p lt.eq.slant q$, the comparison treats it as not established, also if it is true.

A `given` works the other way round: a new one makes the spec say less. Let $G$, $A$ and $B$ be the clauses of the old spec, and $G'$, $A'$ and $B'$ those of the new one. The conditions of the refinement types of properties are in $G$ and $G'$.

#infer(
  name: "W-Spec",
  $and.big G lt.eq.slant g' "for each" g' in G'$,
  $and.big A' lt.eq.slant a "for each" a in A$,
  $B' lt.eq.slant b "for each" b in B$,
  $(G', A', B') "is at least as strong as" (G, A, B)$,
)

In words: every new `given` follows from the old ones, every old `assert` follows from the new ones, and for every old budget there is a new one with the same measure and profile and no higher limit.

- A `given` about a property that the old version didn't have doesn't count.
- A component with a spec that isn't there any more, also because it was renamed, is weakened.
- For a kernel, `verify exhaustive` and `verify solver` are equally strong, and stronger than `verify sampled(n)`, which is stronger the larger $n$ is. `keep` is stronger the larger its factor is.
- A refinement type that a spec uses is replaced by its condition, like a function.

#choice[An implementation may accept a new spec that these rules don't establish, if it has a proof that in each environment that the old `given`s allow, the new assertions imply the old ones, whatever the component is.]

#example[Changes to `given self.width in 320px..7680px` and `assert forall t in self.texts { t.height >= 20px }`:
#table(
  columns: (1.5fr, auto),
  table.header[New][Weaker],
  [`given self.width in 200px..8000px`], [no],
  [`given self.width in 480px..7680px`], [yes],
  [`given dark` in addition], [yes],
  [`assert forall t in self.texts { t.height >= 24px }`], [no],
  [`assert forall t in self.texts where t.visible { t.height >= 20px }`], [yes],
  [`assert forall v in self.descendants { v.height >= 20px }`], [reported, though it says more],
)]
