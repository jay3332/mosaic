#import "../lib/spec.typ": *

= Layout <layout>

Layout gives every view a box. This chapter defines the boxes by calculation, so that two implementations get the same ones.
It depends on nothing but the tree of views with their properties, the size of the window, the writing directions, and what #sec("text") says about the size of text.

#note[The calculation goes over the tree four times: content widths from the inside out, widths from the outside in, content heights from the inside out, then heights and positions from the outside in. A width never depends on a height, except on one given in `px` together with a ratio, and in a `layout`, whose program can use the heights of its children for its width. So the time is linear in the number of views, and every box is a result of adding, comparing and dividing.]

== Extents <layout-extents>

All lengths are real numbers in `px`. A #term[box] is a place $(x, y)$ and a size $(w, h)$. The place is relative to the box of the view around it, with $x$ from the start edge and $y$ from the top edge.
From outside to inside a box consists of the border, the padding, and the #term[content box]. There are no margins. `width` and `height` are the size of the whole box, with padding and border.

For a view $v$:

#table(
  columns: (auto, 1fr),
  table.header[Name][Value],
  [$"inset"_x (v)$], [padding and border at the start and the end, added up],
  [$"inset"_y (v)$], [padding and border at the top and the bottom, added up],
  [$"frame"_x (v)$, $"frame"_y (v)$], [the same as the inset, but for a `Scroll` only the border, because its padding scrolls with the content],
  [$"limit"_x (v, w)$], [$max(min(w, "max_width"), "min_width", "frame"_x (v))$, where limits that are unset are left out],
  [$"limit"_y (v, h)$], [$max(min(h, "max_height"), "min_height", "frame"_y (v))$, likewise],
)

In words: a minimum beats a maximum, and no box is smaller than its border and padding.
Every length, weight and percentage that a program gives counts as 0 if it is NaN or below 0, and as $10^9$ if it is above that. No $w$ or $h$ in the table is above $10^9$ either.
So children can't overlap because of a `gap`. It is pointed out where one is written that is below 0 whatever happens. They do overlap where each stands in a `Box` that is smaller than the child.

#error-rule("style.gap", severity: "warning")[A `gap` or `line_gap` between children is a constant below 0, or a token with `-` in front.]

`min_width`, `max_width`, `min_height`, `max_height`, `aspect` and `align_self` are unset unless the program sets them; a limit that is NaN is unset too. Setting `min_width: 0px` isn't the same as leaving it out.

A limit is written like an extent (below), but it can't be a share of the free space:

- a length is the limit itself;
- a percentage is that part of the space that a width or height in percent would be a part of, and unset where such a size counts as `.auto`;
- `.hug` is as large as the content where there is room for it: $min(N(v), max(L(v), S))$ for a width in the space $S$, and $H(v)$ for a height (#sec("layout-intrinsic"));
- `.auto` is unset.

In a rule, any of them replaces any other. A minimum beats a maximum here too.
For the natural width of a view, $S$ is unlimited, and for its least width it is 0. A ratio (#sec("layout-pictures")) only goes by limits that are lengths.
Where a rule below asks whether a limit is set, it is, whatever it is, unless the rule asks for a length. What it asks for then is the length that the limit stands for, or 0 for a percentage that is unset.

#example[The button never breaks because the sentence beside it is long. Only if it is wider than the whole row, its words go to several lines.
```mosaic
Row(gap: space.md) {
  Text(sentence)
  Button("Write to us", min_width: .hug, on click => write())
}
```]

#error-rule("style.limit")[A limit is `.fill` or a weight.]

An #term[extent] says how large a view wants to be along an axis:

#table(
  columns: (auto, 1fr),
  table.header[Written][Meaning],
  [`.auto`], [as large as the content, or as the space if the parent stretches its children. The default],
  [`.hug`], [as large as the content],
  [`.fill`, `2fr`], [a share of the free space along the main axis of the parent, with a weight; across it, all the space. `.fill` is `1fr`],
  [`320px`], [this size],
  [`50%`], [a part of the parent's content box],
)

*Main axis.* A parent shares its space among its children along its main axis. It is horizontal for `Row`, `Flow` and a horizontal `Scroll`, and vertical for `Column`, `Layer` and a `Scroll` that is vertical or goes both ways.
`Box` and `Grid` have cells instead: each child has a cell for itself, so it can fill in both directions. In a `layout`, no direction can be filled.

#algorithm("What a view asks for", takes: [a view $v$ and the main axis of its parent], gives: [extents $X$ and $Y$])[
  + Start with $X = $ `width` and $Y = $ `height`. If $v$ is an `Icon`, a length is that of its drawing: add $"inset"_x$ to that of $X$ and $"inset"_y$ to that of $Y$.
  + If `fill` is more than 0: if the parent's main axis is horizontal or it has cells, $X$ becomes `fill`. If it is vertical or it has cells, $Y$ becomes `fill`.
  + If $v$ has a ratio (#sec("layout-pictures")), apply it. This can turn $X$ into a length, and $Y$ into "by width".
  + If $X$ is still `.auto` and $v$ _fills sideways_, $X$ becomes `1fr`.
  + If $Y$ is still `.auto` and $v$ _fills upright_, $Y$ becomes `1fr`.
]

A view fills because something inside it does:

- $v$ fills sideways if it is a `Grid` whose columns are a count, `.fit`, `.fill`, or a list with an `fr`; or if it is a `Row`, `Column`, `Flow`, `Layer` or vertical `Scroll`, and one of its children asks for a weight as $X$.
- $v$ fills upright if it is a `Row`, `Column`, `Layer` or horizontal `Scroll`, and one of its children asks for a weight as $Y$.
- A `Box` fills along an axis if it has children and all of them ask for a weight there. If only some do, the others say how large the box is, and those that fill are as large as that.
- A `Layer` that belongs to a view (#sec("layout-layer")) never fills because of its children.
- If a component uses its own size along an axis, its root view is _contained_ along it (#sec("layout-container")). A contained view always fills along that axis, whatever is in it.

#example[`Spacer` is a `Box` with `fill: true`. In this row it asks for `1fr`. So the row fills sideways, and is as wide as its parent though nothing says so.
```mosaic
Row {
  "Title"
  Spacer()
  Button(on click => save()) { "Save" }
}
```]

*Direction.* The writing direction of a window is that of the language in which the program is shown there (#sec("declarations-languages")), whatever the one of the system is: a program that only knows English runs from left to right everywhere. A view with the argument `direction` has another one, and so has everything inside of it (#sec("style-direction")). `start` is left when it is left to right, and right otherwise. Everything here is calculated from the start. In a parent that runs from right to left and has the width $W$, a child at $x$ with the width $w$ is $W - x - w$ from the left.
Where a view is, beside others or in a cell, goes by the direction of its parent. By its own go its padding, its border, its corners, its `offset_x` and what is in it. Texts, pictures, the angles of gradients and what a `draw` paints aren't mirrored. An `Icon` is if its data says `mirrored: true`, as those of `.arrow_forward`, `.send` and `.undo` do, and its `mirror` isn't `false`: then it is painted the other way round in its place, together with its `rotate`: turned first, and mirrored then, so that a `.chevron_forward` with `rotate: 90deg` points down in both directions. An icon of the standard library whose name has `left` or `right` in it shows that side everywhere. Those for the way along a line are `arrow_back`, `arrow_forward`, `chevron_back` and `chevron_forward`.
`offset_x`, `offset_y`, `scale` and `rotate` change where a view and its contents are painted and hit, and no box.

*Offsets.* `offset_x` and `offset_y` take an `Offset(`$l, p$`)`: a length $l$ and a part $p$ of the view's *own* box, with its padding and border and before `scale` and `rotate`. A box with the width $w$ and the height $h$ is moved by $l_x + p_x w$ toward its end and by $l_y + p_y h$ down. So `offset_x: -50%` puts the middle of a view where its start would be, however wide it is, while `width: 50%` is a part of the parent. When the box changes its size, the view moves with it. A rule that sets `offset_x: 4px` replaces both, the length and the part.

*Percentages.* A width in `%` counts as the content's while the parent that hugs finds its own size, and is then a part of the result. For heights, #sec("layout-row-heights") says when a percentage is used.

== Intrinsic sizes <layout-intrinsic>

Every view has a #term[natural width], which it takes when nothing limits it, and a #term[least width], below which its content would stick out. Both include padding and border.
$N(v)$ and $L(v)$ are those of the content. $n(v)$ and $l(v)$ are what $v$ counts for in its parent.

#table(
  columns: (auto, 1fr, 1fr),
  table.header[View][$N(v) - "inset"_x$][$L(v) - "inset"_x$],
  [`Text`], [width without wrapping (#sec("text-measuring"))], [widest part that can't be broken, or 0 (#sec("text-overflow"))],
  [`TextInput`], [160], [0],
  [`Row`], [sum of $n(c)$ and the gaps], [sum of $l(c)$ and the gaps],
  [`Flow`], [sum of $n(c)$ and the gaps], [largest $l(c)$],
  [`Column`, `Box`, `Layer`, vertical `Scroll`], [largest $n(c)$], [largest $l(c)$],
  [horizontal `Scroll`], [sum of $n(c)$ and the gaps], [$L(v)$ is the border alone],
  [`Scroll` both ways], [largest $n(c)$], [$L(v)$ is the border alone],
  [`Grid`], [see #sec("layout-grid")], [see #sec("layout-grid")],
  [`layout`, `draw`, `platform`], [see #sec("layout-custom")], [see #sec("layout-custom")],
  [`Scene3D`], [320], [0],
  [`Image`, `Icon`], [see #sec("layout-pictures")], [see #sec("layout-pictures")],
)

Here $c$ goes through the children that aren't a `Layer`, in all of this chapter. "The gaps" are `gap` times the number of children less one. A sum or a largest value of nothing is 0.

If `clip` is true, $L(v) = "frame"_x (v)$ for every view but an `Image` or `Icon`: what doesn't fit is cut, so nothing sticks out.

If $v$ is contained sideways (#sec("layout-container")), $N(v) = L(v) = "frame"_x (v)$, whatever it is and whatever is in it.

If $X$ of $c$ is a length $w$, then $n(c) = l(c) = "limit"_x (c, w)$. Otherwise $n(c) = "limit"_x (c, N(c))$ and $l(c) = "limit"_x (c, L(c))$. There are three exceptions:

- In a `Box`, if $X$ is a weight, and $X$ of another child isn't: $n(c) = l(c) = "limit"_x (c, 0)$. The content of a view that fills has no say in how large the box is, unless all children fill.

- In a `Box`, if $X$ isn't a length and `min_width` is set, $l(c) = max("min_width", "frame"_x (c))$.
- In a horizontal `Scroll`, if $X$ is a weight, and in a `Scroll` both ways, if $X$ is neither a length nor a percentage: $n(c) = N(c)$, unless `min_width` is set. Where space is unlimited, nothing is narrower than its content.

*Heights.* $H(v)$ is the height of the content with padding and border, at the width that $v$ has. The sections on the containers and pictures define it. For a `Text` or `TextInput` it is the height of its lines (#sec("text-measuring")) and $"inset"_y$, for a `draw` it is $"inset"_y$, and for a `Scene3D` it is 240 and $"inset"_y$.
If $v$ is contained upright, $H(v) = "frame"_y (v)$, unless $Y$ is "by width".
The #term[own height] of a view is what it has when nothing around it decides: $h(v) = "limit"_y (v, y)$ if $Y$ is the length $y$, and $h(v) = "limit"_y (v, H(v))$ otherwise.

*Shrinking.* A view _holds a scroll_ if it is a `Scroll` that is vertical or goes both ways, if it is contained upright (#sec("layout-container")), or if it is a `Row`, `Column`, `Box`, `Layer`, horizontal `Scroll`, or a `Grid` with an `fr` in its `rows`, with a child that holds one and whose $Y$ is `.auto`, `.hug` or a weight.

A view _can be cut short_, which means that it can be less high than its content, if one of these is true:

- It holds a scroll.
- Its `clip` is true, and it isn't an `Image` or `Icon`.
- It is a `TextInput` with `multiline`, which scrolls what doesn't fit.
- It is a `Row`, `Column`, `Box`, `Layer`, horizontal `Scroll`, or a `Grid` with an `fr` in its `rows`, with a child that can be cut short and whose $Y$ is `.auto`, `.hug` or a weight. In a parent whose main axis isn't vertical, the child must also be stretched (#sec("layout-row-heights")), because otherwise it doesn't follow the height of its parent.

== Row and Column <layout-row>

=== Sharing a length <layout-share>

Children along a line start at a base size. What is left over goes to those that fill, and what is missing is taken from those that can shrink.

#algorithm("Share", takes: [a space $S$, and for each item $i$ a base $b_i$, an inset $e_i$, limits $m_i$ and $M_i$, a weight $g_i$, and whether it can shrink], gives: [sizes $s_i$])[
  + Raise $b_i$ and $m_i$ to at least $e_i$. Let $"clamp"_i (s) = max(min(s, M_i), m_i)$, and $s_i = "clamp"_i (b_i)$.
  + Let $T$ be the sum of the $s_i$. If $T < S$, the line grows, and $w_i = g_i$. If $T > S$, it shrinks, and $w_i = b_i - e_i$. If $T = S$, stop.
  + Freeze the items that can't change: when growing, those with $g_i = 0$ or $b_i > s_i$; when shrinking, those that can't shrink or have $b_i < s_i$.
  + Let $F$ be $S$ less the $s_i$ of frozen items and the $b_i$ of the others. Let $F_0$ be this first $F$.
  + While some items aren't frozen:
    + Let $W$ be the sum of their $w_i$. Let $R = F$; but if the line grows, $W < 1$ and $|F_0 W| < |F|$, let $R = F_0 W$.
    + For each of them, let $t_i = b_i + R w_i \/ W$, or $t_i = b_i$ if $W = 0$, and let $s_i = "clamp"_i (t_i)$.
    + Let $D$ be the sum of their $s_i - t_i$. If $D = 0$, freeze them all. If $D > 0$, freeze those with $s_i > t_i$. If $D < 0$, freeze those with $s_i < t_i$.
    + Calculate $F$ again as in step 4.
]

#note[This is "resolving flexible lengths" of CSS flexbox, written so that nothing else is needed. Weights that add up to less than 1 leave a part of the space free.]

=== Widths in a Row <layout-row-widths>

Let $S$ be the width of the content box. The widths of the children are the result of Share for $S$ less the gaps, with an item for each child $c$. $e = "frame"_x (c)$ and $M$ is `max_width`, or unlimited.

#table(
  columns: (auto, auto, 1fr, auto, auto),
  table.header[$X$][Base][$m$, unless `min_width` is set][Weight][Shrinks],
  [`px`], [the length], [0], [0], [no],
  [`%`], [the part of $S$], [0], [0], [no],
  [`.auto`, `.hug`], [$N(c)$], [$min(L(c), M)$], [0], [yes],
  [`fr`], [0], [$min(L(c), M)$], [its weight], [yes],
)

If `min_width` is set, it is $m$. So a `Text` in a row can be told to become narrower than its longest word.
For a `Text` without `max_width` whose $X$ is neither a length nor a percentage, $M = S$, except in a `Scroll`. So a row makes room for the longest word of a text as long as there is any, and a word that is longer than the whole row breaks.

=== Heights in a Row <layout-row-heights>

A row places each child up and down in one of these ways: at the top, in the middle, at the bottom, stretched, or by its baseline.

#algorithm("Placement up and down", takes: [a child $c$ and the `align` of its parent], gives: [a placement])[
  + If $Y$ is a weight: stretched.
  + If $Y$ is `.auto`, $c$ holds a scroll, and `align_self` and `max_height` are unset: stretched.
  + Otherwise the upright part (below) of `align_self`, or if that is unset, of the parent's `align`. But "stretched" becomes "at the top" if $Y$ isn't `.auto`, and "by its baseline" becomes "at the top" if $Y$ is a percentage.
]

#table(
  columns: (1.3fr, 1fr, 1fr, 1fr, 1fr),
  table.header[`Align`][Sideways][Upright][Upright in a `Box`][Sideways in a `Grid`],
  [`.top_start`], [start], [top], [top], [start],
  [`.top`], [middle], [top], [top], [middle],
  [`.top_end`], [end], [top], [top], [end],
  [`.start`], [start], [top], [middle], [stretched],
  [`.center`], [middle], [middle], [middle], [stretched],
  [`.end`], [end], [bottom], [middle], [stretched],
  [`.bottom_start`], [start], [bottom], [bottom], [start],
  [`.bottom`], [middle], [bottom], [bottom], [middle],
  [`.bottom_end`], [end], [bottom], [bottom], [end],
  [`.stretch`], [stretched], [stretched], [stretched], [stretched],
  [`.baseline`], [start], [baseline], [top], [stretched],
)

The last two columns take the place of the ones before them for the children of a `Box` (#sec("layout-box")) and of a `Grid` (#sec("layout-grid")). In a `Box`, `.start` is the middle of the side at the start, so that the first nine names are nine places.
In a `Grid`, `.start`, `.center`, `.end` and `.baseline` are only about the height, as in a `Row`, and the six names with `top` and `bottom` are places in the cell.

Let $A$ be the largest distance from the top to the baseline (#sec("layout-baselines")) of the children that are placed by it, each with its own height, and $B$ the largest distance from the baseline to the bottom.
The height of the line is the largest of $A + B$ and the own heights of the other children. $H$ of a row is that and $"inset"_y$.

When the row has its height, let $S$ be the height of its content box. The line is then as high as $S$. A child is given this height:

- stretched: $"limit"_y (c, S)$,
- $Y$ is a percentage $p$, and the height of the row is _given_: $"limit"_y (c, p S)$,
- otherwise its own height.

With the height $h$, it is at $y = 0$ if it is at the top or stretched, at $(S - h) \/ 2$ in the middle, at $S - h$ at the bottom, and by its baseline at $A$ less its own baseline. $y$ is negative if a child is higher than its row: it then sticks out, in the middle on both sides.

A height is #term("given height")[given] if it doesn't come from the content: the view is stretched, or $Y$ is a length, "by width", or a percentage that was used. A child of a `Column`, `Layer` or `Scroll` that places it like a column also has a given height if the height of that parent is given. The outermost view has one. For the children of a `Scroll` the height of the scroll counts as given.
A percentage of a height that isn't given is not used, and the child has its own height.

=== Placing along the line <layout-justify>

Let $f$ be the space that is left: $S$ less the sizes of the children and the gaps, along the main axis. Let $k$ be the number of children.
The first child is at $a$, and each following one at the end of the one before, plus `gap`, plus $d$.

#table(
  columns: (1fr, 1fr, 1fr),
  table.header[`justify`][$a$][$d$],
  [`.start`, or $f <= 0$], [0], [0],
  [`.center`], [$f\/2$], [0],
  [`.end`], [$f$], [0],
  [`.between`], [0], [$f\/(k - 1)$, or 0 if $k = 1$],
  [`.around`], [$f\/(2k)$], [$f\/k$],
  [`.evenly`], [$f\/(k + 1)$], [$f\/(k + 1)$],
)

What doesn't fit sticks out at the end. It isn't cut, unless `clip` says so, and the parent doesn't grow. `mosaic check` reports it:

#error-rule("layout.overflow", severity: "warning")[There are values and a size of the window for which the children of a `Row`, `Column` or `Flow` stick out at its end. The message shows them.]

#choice[For which values and sizes an implementation looks for this. It only reports what happens when the program runs with those that it shows.]

=== Column <layout-column>

A column isn't quite a row on its side, because widths come first.

*Widths.* Each child has the width for one that doesn't share its line, in the space $S$, the width of the content box:

#algorithm("Width alone", takes: [a child $c$, a space $S$, and whether it is stretched], gives: [a width])[
  + If $X$ is a length, let $w$ be that. If it is a percentage $p$, let $w = p S$. If it is a weight, or if it is `.auto` and $c$ is stretched, let $w = S$.
  + Otherwise, if $c$ is a `Text`, let $w = min(N(c), S)$. A word that is longer than that breaks (#sec("text-overflow")).
  + Otherwise let $w = min(N(c), max(L(c), S))$.
  + The width is $"limit"_x (c, w)$.
]

A child is stretched if the sideways part of `align_self`, or if that is unset, of the column's `align`, is "stretched".
It is at $x = 0$, at $(S - w) \/ 2$ if that part is "middle", and at $S - w$ if it is "end".

*Content height.* $H$ of a column is the sum of the own heights and the gaps, and $"inset"_y$.

*Heights.* When the column has its height, let $S$ be the height of the content box. The heights of the children are the result of Share for $S$ less the gaps. $e = "frame"_y (c)$ and $M$ is `max_height`, or unlimited.

#table(
  columns: (auto, 1fr, auto, auto, auto),
  table.header[$Y$][Base][$m$, unless `min_height` is set][Weight][Shrinks],
  [`px`], [the length], [0], [0], [no],
  [`%`, column's height is given], [the part of $S$], [0], [0], [no],
  [`%` otherwise, by width], [$H(c)$], [0], [0], [no],
  [`.auto`, `.hug`], [$H(c)$], [$q$], [0], [if it can be cut short],
  [`fr`], [0 if the column's height is given, otherwise $H(c)$], [$q$], [its weight], [yes],
)

$q = min(h, M)$ if $c$ is a `TextInput` with `multiline` that isn't contained upright, where $h$ is the height of one line and $"inset"_y$. Otherwise $q = 0$ if $c$ can be cut short or is an `Icon`, and $q = min(H(c), M)$ for all others. If `min_height` is set, it is $m$.
In words: in a column, only what scrolls or cuts something becomes less high than its content, and what has such a view inside.

Positions follow from `justify` (#sec("layout-justify")). The default of `align` is `.center` for `Row` and `Flow`, and `.stretch` for everything else.

*The outermost view* is laid out as the only child of a `Column` that is as large as the window. The height of that column is given, so `height: 100%` is the height of the window.

#example[A `Row` that is 320 wide, with `pad: 16px` and `gap: 12px`. Its content box is 288 wide, and 264 are left without the two gaps.
```mosaic
import std.ui.{Avatar, Button}

component InviteRow {
  property name: string
  event invite()
  Row(pad: raw 16px, gap: raw 12px) {
    Avatar(name: name, diameter: 40px)
    Text(name, fill: true, min_width: 48px, overflow: .ellipsis)
    Button(min_width: 44px, max_width: 160px, height: 44px, on click => invite()) { "Invite" }
  }
}
```
Say that the button's text makes $N = 90$. The bases are 40, 0 and 90. 134 are left over, and all of it goes to the text: the widths are 40, 134 and 90, at 16, 68 and 214. The content is 44 high, so the row is 76 high. The avatar is at $y = 16 + (44 - 40)\/2 = 18$.]

=== Baselines <layout-baselines>

The #term[baseline] of a view is the distance from its top to the line on which text stands. It is defined for a view that has its size, with everything in it in place:

- `Text` and `TextInput`: that of the first line (#sec("text-measuring")), and the padding and border above it. The line of a `TextInput` without `multiline` is in the middle of the content box: if the view is $h$ high, and $h_0$ is the height of the line and $"inset"_y$, then $(h - h_0) \/ 2$ is added, also where that is negative. With `multiline` it isn't below the bottom of the visible part, as for a `Scroll`.
- Containers: $y$ of one child plus the baseline of that child. The child is the first one that is placed by its baseline on the first line of a `Row`, `Flow`, `Grid` or horizontal `Scroll`, or if there is none, the first child.
- `Scroll`: the same as if it weren't scrolled, but not above the lower edge of its top border, and not below the bottom of its visible part. That counts as at least as high as its padding here.
- Everything else, a `layout`, and containers without children: the height of the view, that is, its bottom edge. A `Scroll` limits this in the same way.

== Box <layout-box>

A `Box` puts each child into the same cell, its content box. $H$ is the largest own height, and $"inset"_y$. If $Y$ is a weight for some children and isn't for others, those that fill count as $"limit"_y (c, 0)$ instead: they are as high as the others make the box.

Widths are those of "Width alone" in the width of the cell.

#algorithm("Place in a cell", takes: [a child $c$ and a cell with the size $(C_x, C_y)$], gives: [its height and place])[
  + If $Y$ is a percentage $p$, the height is $"limit"_y (c, p C_y)$. If $c$ is stretched up and down (#sec("layout-row-heights")), it is $"limit"_y (c, C_y)$. Otherwise it is the own height.
  + Take `align_self`, or if that is unset, the parent's `align`. $x$ is 0 at the start or if $c$ is stretched, $(C_x - w) \/ 2$ in the middle, and $C_x - w$ at the end.
  + $y$ is 0 at the top or by its baseline, $(C_y - h) \/ 2$ in the middle, and $C_y - h$ at the bottom. It is 0 if $c$ is stretched and $Y$ is `.auto`.
]

So a child that fills but is limited by `max_height` is placed by the alignment, in the space that it leaves.

#example[Something colored in front of a card. Nothing says how large the box is, so the text does, and the second child covers it exactly. If both filled, the box would fill too.
```mosaic
Box(background: color.surface_raised) {
  Text(name)
  Box(fill: true, background: color.accent.faded(20%))
}
```]

== Grid <layout-grid>

*Columns.* `columns` gives a list of tracks. Each is a length, a weight, or hugs.

- A count $k$ is $max(k, 1)$ tracks of `1fr`.
- `.fit(min: m)` is as many tracks of `1fr` as fit. With the content width $S$ and $m' = min(max(m, 1), max(S, 1))$ there are $max(1, floor((S + "gap") \/ (m' + "gap")))$, but at most `most` if that is more than 0. To find the content widths of the grid, it is one track.
- `.fill(min: m)` is the same, but tracks that no child covers when the cells are filled are left out. If the grid has no children, one is left.
- In a list, `px` and `fr` are lengths and weights. Every other extent hugs. An empty list is one track of `1fr`.

*Rows.* `rows` is such a list for the rows from the top. A row that isn't in it hugs. There are as many rows as the children cover, and at least as many as the list has.

*Cells.* A child covers `column_span` columns, but at least 1 and at most all, and `.all` covers all. In a grid with `.fit` or `.fill`, nobody knows how many columns there are, so a view covers one of them or `.all`. A greater number that is only known when the program runs covers all columns too. It covers `row_span` rows, at least 1.

#algorithm("Fill cells", takes: [the children and the number of columns $k$], gives: [a first column and row for each])[
  + Start at row 0 and column 0.
  + For each child, with $s$ columns to cover:
    + If fewer than $s$ columns are left in the row, go to column 0 of the next row.
    + If an earlier child covers any of the $s$ cells from here on in this row, go to the column after the last of these, and do step a again.
    + Put the child here, and go on after its last column.
]

Cells that are left out are never filled later. `z` and `align_self` don't change the order.

#error-rule("layout.column_span")[A number above 1 is written as the `column_span` of a view in a `Grid` whose `columns` are `.fit` or `.fill`, whichever condition holds.]

#note[So with `.fill`, all columns stay as soon as one child covers more than one, and otherwise there are at most as many as there are children.]

*Sizes of tracks that hug.* The same steps are used for columns and for rows. Each child $c$ needs three sizes: a given one, a least one and a natural one.

#algorithm("Widen", takes: [tracks and the needs of the children], gives: [a size for each track that hugs])[
  + Start each track that hugs at 0.
  + For each child in a single track that hugs, raise the track to the child's natural need. Such a track is settled.
  + For $s = 2, 3, ...$, take the children that cover $s$ tracks, of which at least one hugs.
    + For each of the three needs in turn, first the given ones:
      + For each of these children, let $r$ be its need, less the sizes of its tracks and the gaps between them. If $r > 0$, divide $r$ equally among its tracks that hug and aren't settled, or if there are none, among all of its tracks that hug.
      + Then add to each track the largest of the parts that it got.
    + All tracks that these children cover are settled.
]

*Widths.* The needs for columns are:

- natural: $n(c)$. Least: $l(c)$.
- given: $l(c)$ if $X$ is a length, otherwise $max("min_width", "frame"_x (c))$.

Children that cover a column with a weight are left out: such columns give way.
With the content width $S$, let $f$ be $S$ less the lengths, the hugging columns and the gaps, but at least 0, and let $W$ be the sum of the weights. A column with the weight $g$ is $f g \/ max(W, 1)$ wide.
A child has the width of "Width alone" in the space of its columns and the gaps between them.

*Content widths.* Let the columns with weights be 0 wide, and $G$ the sum of all columns and gaps. For each child $c$ that covers such columns, with the weight $W_c$ together, let $u_c$ be $n(c)$ less its tracks and the gaps between them, divided by $max(W_c, 1)$. Let $u$ be the largest $u_c$, or 0.
Then $N = G + u W$ and $L = G$, each with $"inset"_x$. With `.fit` and `.fill`, $L$ is at least the largest $l(c)$, calculated as in a `Box`.

*Heights.* Children are placed up and down as in a row (#sec("layout-row-heights")). Those placed by their baseline and starting in the same row are moved down so that their baselines are at the largest one, $A$. Let $z(c)$ be this move, $A$ less the child's baseline, and 0 for the others.
The needs for rows are:

- least and natural: $h(c) + z(c)$.
- given: the same if $Y$ is a length, otherwise $max("min_height", "frame"_y (c)) + z(c)$.

Children that cover a row with a weight are left out, as for columns. The gap between rows is `line_gap`, or `gap` if that is unset.
The height of the content is that of the content widths: with the natural needs in place of $n(c)$, $H = G + u W$, and $"inset"_y$.

When the grid has its height, let $S$ be the height of the content box, and $f$ be $S$ less the lengths, the hugging rows and the gaps, but at least 0. A row with the weight $g$ is $f g \/ max(W, 1)$ high.
If something is left over then, and the `align` of the grid is `.stretch`, it is divided equally among the rows that aren't in `rows`.
Each child is then placed in its cell as in a `Box`, and moved down by $z(c)$.

#note[So rows with a weight give way to their content, and what is higher than its row sticks out. A `Scroll` in one can be cut short, so it scrolls. If the height of the grid follows from its content, `rows: [1fr, 1fr]` makes both rows as high as the higher one needs to be.]

#example[A page with a head, a part that takes the rest, and a foot. The scroll is as high as what the other two leave.
```mosaic
import std.ui.{Button, Heading}

component Letter {
  property text: string
  Grid(columns: 1, rows: [.hug, 1fr, .hug], gap: space.md, height: .fill) {
    Heading("Letter")
    Scroll { text }
    Button(on click => {}) { "Answer" }
  }
}
```]

== Flow <layout-flow>

A `Flow` is a row that goes on in the next line.

#algorithm("Break into lines", takes: [the children as items of a `Row`, and the content width $S$], gives: [lines])[
  + Start a line with the first child that is left.
  + While the line, the gap and the next child fit into $S$, add that child. The width that counts is the item's base, limited: $"clamp"(b)$.
  + Go on with step 1 until no child is left.
]

A line has at least one child, even if that is too wide. Each line shares its width as a row does (#sec("layout-row-widths")), and places its children by `justify`.
A line is as high as in #sec("layout-row-heights"). When the height of the flow is given, a percentage $p$ counts as $p S$ there, also as a limit, where $S$ is the height of the content box.
Children are placed up and down in their line. `line_gap`, or `gap` if that is unset, is between the lines, and what is left over stays below the last one. $H$ is the sum of the lines and the gaps, and $"inset"_y$.

A flow fills sideways if a child does, but never upright, and it can't be cut short.

== Scroll <layout-scroll>

A `Scroll` lays its children out like a `Row` or a `Column` with unlimited space along its axis. It has no `gap`, `align` or `justify`: the gap is 0, children start at the start, and across the axis they are stretched. A child that is larger than the room for it begins at the start, whatever its `align_self` says, because nobody can scroll to what is before that.

- *Vertical*: a column, with a height that counts as given and children that don't shrink. So $q = min(H(c), M)$ for all of them but icons, and a child that fills is at least as high as its content, and as high as the visible part if there is room. If its `min_height` is set, that takes the place of $q$, and the base is $H(c)$ instead of 0: it can make the child higher, but never less high than its content.
- *Horizontal*: a row in which nothing shrinks. $m$ of a child that fills is $N(c)$, for pictures too, unless `min_width` is set. Then the child can be narrower than its content on one line, whose lines break. Children are stretched up and down as in a row with `align: .stretch`.
- *Both*: like vertical. But a child whose $X$ is neither a length nor a percentage is at least $N(c)$ wide, unless its `min_width` is set.

*What can be scrolled.* The size of the content goes from the edges of the children at the start and the top to those farthest from them, with the scroll's padding around. It is at least the scroll's own box without the border. Across its axis, a scroll that has only one has content of exactly that size, whatever sticks out. The visible part has the size of the box without the border.
The position along an axis goes from 0 to the size of the content less the visible part. When the content becomes smaller, the position is limited again. With `stick_to_end`, a scroll that was within 1px of the end is at the end afterwards. With `.both` that is the end at the bottom, however far the scroll is sideways.

*Holding on.* When a layout gives something in a scroll another place, the scroll moves up or down as far as the view that it _holds_, so that this stays where it is on the screen. It isn't so at the top, where the scroll stays at the top, with `stick_to_end` at the end, while a `position` leads the scroll somewhere, while something is carried, and never sideways.
Which view that is goes by the boxes before the layout, without what is new, leaves, is in a layer, or is `sticky`: from the scroll inward, each time the first child that ends more than 1px below the upper edge of the visible part. It ends at a view that begins at that edge or below, at a `Text`, another `Scroll`, and one without such a child. If children have another order than before, it ends at the view around them, so that sorting carries nobody away. A `Column` with `lazy: true` holds on to its items by itself.
A page leaves this to the browser, which has the same rule in most cases. It doesn't hold on when a length of a view around the held one changes, like its padding, and may follow a view that is sorted. A browser without scroll anchoring doesn't do it at all. In a page, a scroll with a `Column` with `lazy: true` holds on to its items only when those change.
A scroll that a `layout` leaves out keeps its position, and it is limited when the scroll is placed again.

*Where the program wants it.* With `position`, the program says where a scroll is. A value does something when it is new: the first one, and each that differs from the one before. A value with the goal `.nowhere` is what a scroll has told. If its `offset` is within 1px of the one that this scroll told last, it does nothing. Otherwise the scroll goes to this offset, and `change` isn't called for the new offset alone.
A new value leads the scroll somewhere, after layout and before painting, in the first frame too:

- `.start` and `.end` are the ends along the axis; with `.both`, at the top and at the bottom.
- `.at(x: …, y: …)` is a distance from the start side and from the top. Across the axis it does nothing.
- `.item(name)` is the first view in the order of the tree that is in the scroll, in no layer, and has this `id`. With `.nearest`, the scroll moves as little as needed to show all of the view, or its start if it is larger than the visible part. With `.start`, `.center` and `.end`, the view is there in the visible part. If it is larger, `.center` is `.start`. The visible part is without the height of what is `sticky: .top` and stands beside the view, or beside something around it, in the scroll.

The value can also have the goal `.at` and a `name`. Then it is the distance until there is a view with this `id`, and the view from then on, as with `.item`.

The position is limited as always. If the scroll gets less far than the value says, because there isn't so much content or no such view, it *waits*: after each layout it tries again. `.end` waits until something can be scrolled. The waiting ends when the scroll is there, when the program gives another value that does something, or when somebody scrolls: a person, or the focus that brings its view into sight. A value that does nothing doesn't end it.
What a `Column` with `lazy: true` hasn't made isn't in the scroll.

Content outside the visible part isn't painted and can't be hit.

*Sticky views.* A view with `sticky` is moved to stay in sight while the nearest `Scroll` around it is scrolled. The move is made when painting and hitting, and changes no box.
Let the view reach from $a$ to $b$ along the axis, the content box of its parent from $p$ to $q$, and the visible part from $u$ to $v$, all in the coordinates of the content. If views around it have `sticky` too, all of these are where those have been moved to.

- `.top` and `.start`: the view moves forward by $max(0, min(u - a, q - b))$.
- `.bottom` and `.end`: it moves back by $max(0, min(b - v, a - p))$.

In words: it stops at the edge of what is visible, but never leaves its parent. If the parent is the scroll itself, $p$ and $q$ are the ends of all content without the padding.
`sticky` has no effect if there is no `Scroll` around the view in its window or layer, or if the nearest one doesn't scroll along the axis of the edge, even if another one further out does.

== Layer <layout-layer>

A `Layer` takes no part in the layout of its parent. It doesn't count as a child there, also not for gaps. Its own children are laid out like those of a `Column` without a gap and `justify`, with its `align`.

*Anchor.* The anchors `.window`, `.window_top` and so on refer to the window. All others except `.pointer` refer to the parent: the view that the layer is directly in, with its box as painted, after scrolling and offsets.
A layer _belongs to a view_ if its anchor doesn't refer to the window, so also with `.pointer`. What fills in such a layer doesn't make the layer fill (#sec("layout-extents")): it is as wide as its content asks, at most the room, unless its own `width` is a weight.

*Room.* The room for a layer is the window without the parts that the system covers: the clock, rounded corners, the keyboard on the screen. Where a layer is placed, "the window" means this too. For `.window`, twice the `gap` is taken off its width and height. For the anchors that name an edge of the window, one `gap` is taken off along the axis of each edge that is named.

*Size.* $X$ and $Y$ are found as in a parent with a vertical main axis.

+ A percentage is of the box of the parent for the anchors that refer to it, and otherwise of the room.
+ A weight is all of the room. `.auto` and `.hug` give the width $min(N, max(L, "room"))$ and the height $H$.
+ The size is then limited to at most `max_width` and the room, and after that to at least `min_width` and $"frame"_x$; likewise for the height.

*Place.* Everything here is mirrored if the view that the layer is in runs from right to left, whatever the direction of the layer itself is.

#table(
  columns: (auto, 1fr),
  table.header[Anchor][Place, for a layer of the size $(w, h)$],
  [`.window`], [in the middle of the window],
  [`.window_top`, `.window_bottom`], [in the middle sideways, `gap` away from the edge],
  [`.window_start`, `.window_end`], [in the middle up and down, `gap` away from the edge],
  [`.window_top_start`, `.window_top_end`, `.window_bottom_start`, `.window_bottom_end`], [`gap` away from both edges],
  [`.below`, `.above`], [below or above the parent, `gap` away, with the same start],
  [`.below_end`], [below the parent, `gap` away, with the same end],
  [`.below_center`, `.above_center`], [below or above the parent, `gap` away, with the same middle],
  [`.after`, `.before`], [after the end or before the start of the parent, `gap` away, with the same top],
  [`.caret`], [as `.below`, for the line with the caret instead of the parent, `gap` away, and its start at the caret. That is the `TextInput` with the focus, if it is in the parent. If there is none, it is `.below`],
  [`.pointer`], [its top start corner `gap` after the pointer sideways, and at the height of the pointer. The pointer counts where it was when the layer was made],
)

*Flipping.* For the anchors that refer to the parent or the caret, and sideways for `.pointer`, let $r$ be the space on the side that is asked for, from there to the edge of the window, less `gap`, and $r'$ the space on the opposite side, also less `gap`. If the layer is larger than $r$ and $r' > r$, it goes to the opposite side.

*Staying inside.* At last $x$ becomes $max(0, min(x, W - w))$ for the width $W$ of the window, and $y$ likewise. If the layer is larger than the window, its top start corner is in sight.

== Pictures and icons <layout-pictures>

A view has a #term[ratio] $rho$, its width divided by its height, in these cases:

- `aspect` is set and more than 0: $rho$ is `aspect`, and applies to the whole box.
- An `Image` whose size is known, without `aspect`: $rho$ is that of the picture, and applies to the content box.
- An `Icon` without `aspect`: 1. It applies to the content box. So `size` is the size of the drawing, and padding comes on top of it.

An `Icon` that isn't told its size is as large as the text around it: its _own size_ is `line` of its font, or the height of a cell in a terminal. The `size` of its data only says in which numbers the path is written.

A ratio counts as at least $10^(-6)$ and at most $10^6$.

Let $"wide"(h)$ be the width that goes with a height: $rho h$, or for the content box $rho dot.c max(0, h - "inset"_y) + "inset"_x$. Let $"high"(w)$ be the reverse.

*Asking.* This is step 3 of "What a view asks for", for a view with a ratio:

+ If $X$ is `.auto` or `.hug` and `height` is a length $y$ (for an `Image`: and $Y$ is still this length), $X$ becomes the length $"wide"("limit"_y (y))$.
+ If $Y$ is `.auto` or `.hug`, it becomes "by width".

Then for an `Icon`: if $X$ is still `.auto` or `.hug`, it becomes the length of its own size and $"inset"_x$. And for an `Image`, with or without a ratio: if $Y$ is a weight or a percentage, the picture _covers_. If $X$ is `.auto` or `.hug` then, it becomes `1fr`.

If the view is contained sideways (#sec("layout-container")), none of this changes $X$: it may need the width itself. And the ratio of a picture is part of what an `Image` shows. So if an `Image` without `aspect` is contained upright, a $Y$ that is `.auto` or `.hug` becomes `1fr` before all of this, also while the picture isn't known yet.

A picture that covers takes the space that it is given and doesn't ask for any: $N = L = "inset"_x$ and $H = "inset"_y$. It doesn't make its parent fill (#sec("layout-extents")) across the parent's main axis, nor in a cell.

*Sizes.* "By width" means $H = "high"(w)$ for the width $w$ that the view has. For an `Icon` whose $Y$ is something else, $H$ is its own size and $"inset"_y$.
$N$ and $L$ are $"inset"_x$ and the following, for an `Image` the width of the picture and 0, for an `Icon` its own size and 0, and for every other view what #sec("layout-intrinsic") says. If the view isn't contained sideways, the following then changes them:

+ For an `Image` with a ratio, if $Y$ is a length, $N = "wide"(h(v))$.
+ An `Image` or `Icon` _gives way_ if $X$ is a percentage, or $X$ is a weight and the parent's main axis isn't horizontal, or `max_width` isn't a length. If it doesn't, $L = N$.
+ If $Y$ is "by width", the limits of the height become limits of the width, so that the ratio stays. $N$ becomes $max(min(N, "wide"("max_height")), "wide"(max("min_height", "frame"_y)))$, where unset limits are left out. $L$ likewise, unless the picture gives way.

*In a line.* For an `Image` or `Icon`, $m$ in the table of #sec("layout-row-widths") is 0 unless `min_width` is set. For an `Image` without `max_width` whose $X$ is neither a length nor a percentage, except in a `Scroll`, $M$ is the content width of the parent. In a `Box`, and for `.fit` and `.fill`, $l(c)$ is $max("min_width", "frame"_x)$ if $X$ isn't a length.
In a `Scroll` both ways, a picture whose `min_width` is set, and that is neither a weight nor stretched, is $"limit"_x (N)$ wide.

An `Image` whose size isn't known yet is 0 by 0, without a ratio. When it is known, layout runs again.
`fit` says how the picture is painted into the content box, and changes no box: `.cover` fills the box and cuts what is outside, `.contain` shows all of the picture, both with its own ratio; `.fill` stretches it; `.natural` paints it in its own size, and cuts it at the box.
The `align` of an `Image` says where: the point that it names in the picture lies on the same point of the content box. With `.top`, the upper edges are one, and what is too much is cut at the bottom. It is `.center` unless it is set, and `.stretch` and `.baseline` are the same as that. Start and end change places from right to left.
An `Icon` whose data says `mirrors` is painted mirrored in a window from right to left: left and right of the drawing change places. Its box is the same.

== Rounding <layout-rounding>

Layout doesn't round. When a frame is painted on a screen with $k$ device pixels to a `px`, each edge of a box is moved to the nearest device pixel: an edge at $e$, measured from the window, is painted at $floor(k e + 1\/2) \/ k$.
Because edges are rounded and not sizes, two boxes that meet still meet. A border that is wider than 0 is painted at least one device pixel wide. Views with `scale` or `rotate` aren't rounded.

`self.width`, `resize` and the boxes that tests see are not rounded. One thing is: a scroll moves what is in it by whole device pixels, and tests see it there.

*Terminal.* One cell is 8px wide and 16px high. Before layout, every length in the layout properties of a view is rounded to whole cells, along its axis: to the nearest one, and up from the middle.
Widths, heights, limits, tracks and borders that are more than 0 become at least one cell. Padding and gaps can become 0. Percentages and shares can still end between cells. Their edges are rounded when painting, as on any screen.

#choice[An implementation may calculate with binary32 numbers instead of real ones, in any order of additions. Then every edge must be within 1/64px of the exact result, for windows up to 16384px and trees whose exact result doesn't change by more than that when an input does. When it decides whether something fits into a line, of a `Flow` or of text, or how many tracks `.fit` and `.fill` have, it may accept up to 1/64px too much.]

== Container size <layout-container>

In a component, `self.width` and `self.height` are the size of the box that its root view was given in the last layout. #Sec("execution-size") says what they are before the first one.
A component whose root statement shows nothing now has the size that it had last.

A `draw`, a `layout` and a `gesture` have neither: `paint` and `pixel` get the size as a parameter, `arrange` gets the limits and gives the size, and a pointer brings the size of its view.

#error-rule("layout.no_component")[`self.width` or `self.height` stands in a `draw`, a `layout` or a `gesture`.]

A component may show something else for each size. So a size that it uses never depends on what it shows:

*Contained views.* If a component uses `self.width` (#sec("execution-size")), its root view is #term[contained] sideways. If it uses `self.height`, its root view is contained upright. If the root view is a call, so is the root view of the component that is called.

- A view that is contained sideways takes the width that there is, and asks for none: it fills sideways (#sec("layout-extents")), and for the widths of what is around it only its padding, its border and its limits count (#sec("layout-intrinsic")). The padding of a `Scroll` doesn't, because it is part of what scrolls.
- A view that is contained upright does the same with its height. It also holds a scroll, so a column can make it less high than what it shows.

#note[In CSS this is `contain: inline-size`, which `container-type: inline-size` brings along.]

#example[In a `Row`, `Total` gets what the other views leave, and shares it with those that fill too. Neither text has a say in that. So the choice between them can't change the width by which it was made.
```mosaic
component Total {
  property amount: string
  computed words = if self.width > 240px { "All together: $amount" } else { amount }
  Text(words, fill: true, overflow: .ellipsis)
}
```]

*Conditions.* `self.width` and `self.height` can be used only if the root view says how large it is along that axis:

+ Every root view that the root statement can show says its `width` as a length, a percentage or a weight, or has a `fill` that is more than 0. For `self.height`, its `height`.
+ A call of the component doesn't replace this by `.auto`, by `.hug` or by a `fill` that is 0.
+ If the root view is a call of another component, this must hold for it, with these arguments.
+ What gives the root view its `width`, `min_width`, `max_width` and `fill`, and what decides whether it does, doesn't need `self.width`: neither directly, nor through the other size, a property, a context or a theme. It is likewise for the height.
+ No limit of the root view along that axis, by its own arguments, its rules or those of a call around it, is `.hug`.
+ If the condition or subject of the root statement needs the size, `width`, `min_width`, `max_width` and `fill` are written in the same way for all root views that it can show; likewise for the height, if `self.height` is used. For a call, what its own root views say counts, with the arguments of the call on top.

`fill: true` on the root view counts for both axes, because it is the parent that decides which one it is about. The view fills along the other one because it is contained.

#error-rule("layout.cyclic")[`self.width` or `self.height` is used, in the component or in a `when` of a template for it, and one of these conditions doesn't hold.]

A view that hugs is only as wide as what is in it asks to be. A component that is contained asks for nothing, so it gets nothing there either, unless something beside it does:

#error-rule("layout.cyclic")[A component that uses `self.width` fills, but it is in a view with the `width` `.hug`, or in a `Layer` that belongs to a view and has no `width`, and gets no more than its own padding and border there, whatever values the program has. The error is at the call. Likewise for heights.]

#choice[For which programs an implementation finds this. It must find it if there is nothing in the view that hugs but `Row`s, `Column`s, `Box`es, `Text`s and such calls, all written in the same component, and what they say about their size is constant.]

After a layout, `self.width` and `self.height` are set for each component that uses them and whose root view has another size now. Everything that depends on them follows, and the tree is laid out again, all before anything is painted. #Sec("execution-layout") says how often this can happen in a frame.

== Custom layouts and drawing <layout-custom>

*`layout`.* A call of a `layout` is a view whose children are placed by the program, with the function `func arrange(children: Children, limits: Limits) -> Size`.
`limits.width` and `limits.height` are the size of the content box, or `px.unlimited`, which is $10^9$. The result is the size that the content takes. The function is pure except for calls of `place`.

#table(
  columns: (auto, 1fr),
  table.header[For a child][Does],
  [`child.natural_width`], [gives $n(c)$, found as in #sec("layout-intrinsic")],
  [`child.measure(width: w)`], [gives the size at the width $"limit"_x (c, w)$, and its own height there. Without `width`, $n(c)$ is used],
  [`child.place(x: x, y: y, width: w, height: h)`], [measures the child in the same way, and puts it at $(x, y)$ in the content box. With `height`, it is $"limit"_y (c, h)$ high, and that height is given. If it is placed twice, the last time counts],
  [`child.width`, `child.height`], [the size that it was placed with, and 0 before],
)

In the children, weights and percentages give no size: the natural width and the own height are used instead. `align_self` has no effect either.
A child that isn't placed is _hidden_: it and everything inside it have the box $(0, 0, 0, 0)$, and it isn't painted, can't be hit or have the focus, and isn't in the accessibility tree. It keeps its state.
A width or height that `arrange` gives is limited like every length (#sec("layout-extents")). A place that is NaN counts as 0, and none is further away than $10^9$.

The function is run in three cases:

+ For the content widths, with both limits unlimited. $N$ is the width of the result, but at least the largest $l(c)$; if the result is $10^9\/2$ or more, it is the largest $n(c)$ instead. $L$ is the largest $l(c)$. Both get $"inset"_x$.
+ When its width is known, with that width and an unlimited height. $H$ is the height of the result and $"inset"_y$. If that height is $10^9\/2$ or more, it is the largest own height of the children that were placed instead, at the widths that they got.
+ When its height is known, and isn't the one from this result, with both. The places come from the last run.

At most 64 `layout`s can be inside each other. In a deeper one, `arrange` isn't run, the content is empty and all children are hidden.
#limit("`layout`s inside each other", "64")[`arrange` runs for at most 64 `layout`s that are inside each other.]

#choice[An implementation may run `arrange` more often, or leave out a run whose result it knows.]

*`draw`.* A call of a `draw` is a view without children. Its content is 0 by 0, so its size comes from its extents, limits and parent.
`paint(canvas, size)` is run when the view is painted, with the size of the content box, whenever its arguments, its size or its theme have changed. It is pure except for calls of the canvas (#sec("statements-purity")). What it paints isn't cut at the box, unless `clip` says so.

Places on a canvas are relative to the content box. What is painted later covers what was painted before:

#table(
  columns: (auto, 1fr),
  table.header[On a canvas][Does],
  [`fill_rect(rect, paint, radius)` \ `fill_circle(center, radius, paint)`], [fills a rectangle, whose corners are round if there is a `radius`, or a circle],
  [`stroke_rect(rect, stroke, radius)` \ `stroke_circle(center, radius, stroke)`], [paints a line around it, half of it inside and half outside],
  [`line(from, to, stroke)`], [paints a straight line],
  [`arc(center, radius, start, sweep, stroke)`], [paints a part of a circle, from the angle `start` on and as long as the angle `sweep`. 0deg points right, and angles grow clockwise],
  [`fill_path(path, paint, fill_rule)`], [fills what is inside of a path. Where a path goes around something more than once, `fill_rule` decides, as in SVG],
  [`stroke_path(path, stroke)`], [paints a line along a path],
  [`text(text, at, font, color, align)`], [paints a text with its baseline at `at`. It starts, ends or has its middle there],
  [`measure(text, font)`], [gives the width of a line of text],
  [`image(source, rect)`], [paints a picture that covers a rectangle, as with `.cover`. What sticks out is cut],
  [`sprites(sheet, list, smooth)`], [paints parts of one picture, in the order of the list],
  [`translate(by)` \ `rotate(by)` \ `scale(by)`], [moves, turns or scales what is painted after this. `Point.zero` stays where it is when something is turned or scaled],
  [`clip(area, radius, fill_rule)`], [cuts what is painted after this at the edge of a rectangle or a path. `clip_rect(rect, radius)` and `clip_path(path, fill_rule)` do the same for one of them],
  [`save()` \ `restore()`], [`restore` takes back what the functions in the two rows above have done since the last `save`. Pairs can be inside of each other],
)

Each `Sprite` in the list of `sprites` stretches a part of the picture `sheet` to its `rect`:

- `part` is in `px` of the natural size of the picture, and `none` is all of it. It is cut at the edges of the picture, and its edges are rounded to whole pixels of the picture, with at least one pixel in each direction. If nothing is left, nothing is painted. No pixel beside the part has an influence on what is painted.
- With `mirrored`, left and right change places. Then it is turned clockwise by `rotate`, around the middle of `rect`.
- Red, green, blue and alpha are multiplied by those of `tint`, as parts of 255, and alpha also by `opacity`.
- If the sides of the rectangle are upright and level on the screen after that, also after quarter turns, it covers the device pixels whose middle is in it, and at least one in each direction. So two rectangles that share an edge neither overlap nor leave a gap there. Other rectangles have smooth edges, as shapes have.
- With `smooth: false`, each device pixel gets the color of one pixel of the picture where the part is enlarged. Where it is made smaller, and with `smooth: true`, colors are mixed as for `image`.

A `draw` can have `func pixel(at: Point, size: Size) -> Color` instead. It gives each place of the content box its color: a device pixel gets that for its middle, as a place relative to the content box in `px`. `size` is the size of the content box. With a third parameter of the type `Layer`, the `draw` is a _visual effect_, or an effect for short in this section, and `pixel` also gets what is behind it:

- `behind.at(p)` is the color at the place $p$ of the content box of what was painted before the effect. Between the middles of device pixels it is mixed from the four nearest ones. Only pixels of the content box count, and beyond its edges the outermost ones go on, as for a picture.
- The colors of an effect take the place of what is behind it. Those of other drawings are painted over it, as with `covered`. An `opacity` of the view mixes both with what was there.
- Something around the effect that has an `opacity` below 100%, a `blur` or a `blend` is painted by itself first, and then as a whole. The effect only sees what is in the innermost such view, and nothing where that is empty yet. This is also so for the `blur` and `blend` of the effect itself, and for its `opacity` if the view paints something else too, such as a `background`. The same holds for `backdrop_blur`.
- When something behind an effect changes, the effect is painted again.
- In a terminal, an effect shows nothing, and what is behind it stays.

`pixel` can read pictures: parameters of the `draw` with the type `image`, also inside of structs and tuples.

- `picture.at(x, y)` is the color at a place, where `x` and `y` are parts of the width and the height of the picture, from 0 to 1. Beyond its edges, its outermost pixels go on. The color is mixed from those of the four pixels whose middles are nearest, in proportion to their distances, and with `smooth: false` it is that of the pixel at the place. Of a picture made with `image.values`, it is a gray, from 0 for black to 1 for white.
- `picture.value(x, y)` is the number at a place of a picture made with `image.values`, found in the same way. Of other pictures it is the red of `at`, divided by 255.
- As long as a picture isn't loaded, and if it can't be, `at` is clear and `value` is 0. When it is loaded, the view is painted again.

`pixel` runs on the graphics card if there is one, for many pixels at the same time. So neither it nor anything that it calls can do everything:

#error-rule("gpu.unsupported")[A function `pixel`, or a function that it calls, uses something else than numbers with at most 32 bits, `float`, `bool`, dimensions, colors, pictures, enums whose cases hold nothing, structs, tuples and lists of these whose number of items is known when compiling, and what the language and the library do with them. It uses `while`, or calls itself. What it reads besides its parameters doesn't fit into 39 numbers of 32 bits, or 49 without `Layer`, where an integer, a color or a picture takes two, or there are more than 4 pictures. It makes a picture, or compares some. Or `at` or `value` of a picture is used anywhere else than in such functions, or a `Layer` is used for something else than `at` and being passed to a parameter of the type `Layer`.]

A function in a module, in an `extend` or in the `draw` can have a parameter of the type `Layer`, and so help an effect. It can't be `async` or give the parameter a default. Nothing else can have the type `Layer`.

A pixel whose function stops (#sec("execution-stopping")) doesn't stop the program. In a development build it is `#ff00ff`, and the message and the place are shown. In a release build it is clear.

#stop-rule("gpu.too_long")[The loops of one pixel take more than 65,536 rounds together.]

#choice[On a graphics card, `float` has 32 bits, and the last digits of a result may differ from #sec("types"). Arithmetic that gives NaN, such as `0.0 / 0.0`, may give any number there. What is NaN is compared as in #sec("expressions-operators"), also by `min`, `max`, `clamp`, `match` and `is_nan`, except in a browser whose WebGL or WebGPU has no NaN, which their standards allow. Where `pixel` runs on the processor, loops may go on for longer.]

#error-rule("layout.function")[A `layout` has no function `arrange`, or a `draw` neither `paint` nor `pixel`, or its parameters or its result have other types than above. The names of the parameters are free.]
Other functions of a `layout` or `draw` are for itself. One that nothing in it uses gets the warning #code-ref("name.unused"). In a `draw` with both `paint` and `pixel`, `paint` counts, and `pixel` gets this warning.

*`platform`.* A platform view (#sec("interop")) reports its content widths, its height at a width and its baseline like a `Text`.

#example[Columns of equal width. Each child goes into the lowest one.
```mosaic
import std.drawing.{Children, Limits, Size}

layout Masonry(columns: int, gap: px) {
  func arrange(children: Children, limits: Limits) -> Size {
    let column = (limits.width - gap * (columns - 1)) / columns
    var heights = List.filled(columns, 0px)
    for child in children {
      let i = heights.index_of_min()
      child.place(x: (column + gap) * i, y: heights[i], width: column)
      heights[i] += child.height + gap
    }
    return Size(limits.width, max(heights.max() - gap, 0px))
  }
}
```
With an unlimited width it returns that width, so its natural width is that of its widest child.]

#example[Everything behind it seen through waves.
```mosaic
import std.drawing.{Point, Size}

draw Water(time: Duration, height: px = 4px) {
  func pixel(at: Point, size: Size, behind: Layer) -> Color {
    let push = height * (at.y / 12px + time / 300ms).sin()
    return behind.at(Point(at.x + push, at.y))
  }
}
```]
