#import "../lib/spec.typ": *

= Things in space <space>

A `Scene3D` shows things that have a place in space, as a camera sees them. This chapter says which views are things, and where they are seen.
The names are those of the standard module `scene3d` (#sec("declarations-prelude")).

== Two kinds of views <space-kinds>

A #term("flat view")[flat view] has a box in the window and the type `View`. A #term[thing] has a place in space and the type `ScenePart`. Every view is one or the other, and neither type converts to the other.

`Group`, `Mesh` and `Light` are things. All other built-in views are flat. The children of a `Scene3D` and of things are things.

- _A component is what its root view is._ It is a thing if its root statement (#sec("components-instances")) can show one, with all branches of `if`, `match` and `provide`. If it can only show nothing or itself, it is flat. The root statement alone decides this, and for a function in it, the type of its result.
- _A slot_ whose type is `ScenePart`, `ScenePart?` or a function that returns `ScenePart` holds things. What #sec("components-properties") says about `View` in slots is true for it too.
- _In a block for things_, a string isn't a view.

#error-rule("space.outside")[A thing stands where a flat view belongs.]
#error-rule("space.flat")[A string or a flat view stands where a thing belongs.]
#error-rule("space.mixed")[The root statement of a component can show a thing and a flat view.]

Things accept the arguments in #sec("appendix-properties-things"), and no others. Layout doesn't know them, so they have no size.

#error-rule("space.argument")[A call of a thing has an argument or a handler that it doesn't accept, or `.stretch` or `.baseline` for `origin`, or an `offset_x`, `offset_y` or `collapse` in `enter` or `exit`. Or a component that is a thing uses `self.width`, `self.height`, `self.hovered`, `self.pressed` or `self.focused`.]

#example[`Bar` is a thing, so it accepts `at`, though it doesn't declare it.
```mosaic
import scene3d.{Mesh, Scene3D}

component Bar {
  property high: float
  Mesh(.box(0.6, high, 0.6), origin: .bottom)
}

component Chart {
  property values: List<float>
  Scene3D("Rain in mm") {
    for (i, value) in values.enumerated() {
      Bar(high: value, at: float3(i, 0, 0))
    }
  }
}
```]

== Places and angles <space-places>

A #term("place in space")[place] is a `float3` $(x, y, z)$: $x$ grows to the right, $y$ up, and $z$ toward the viewer. This is so in a window from right to left, too. Lengths in space are numbers without a unit.

A thing with the place $p$ (`at`), the angles $a$ (`turn`), $b$ (`tilt`) and $c$ (`roll`) and the size $s$ (`scale`) puts what is at $q$ in it at $p + s dot.c T_a (U_b (R_c (q)))$ in what it is in:

#table(
  columns: (1fr, 1.3fr),
  table.header[Angle][Takes $(x, y, z)$ to],
  [$R_c$ goes clockwise as seen from the front], [$(x cos c + y sin c, y cos c - x sin c, z)$],
  [$U_b$ raises the front], [$(x, y cos b + z sin b, z cos b - y sin b)$],
  [$T_a$ turns the front to the right side], [$(x cos a + z sin a, y, z cos a - x sin a)$],
)

Places in a thing count from its _origin_:

- For a `Mesh` with `origin`, it is a point of the box around its shape, in the thing's own directions: `start` is the smallest $x$, `end` the largest, `bottom` the smallest $y$ and `top` the largest. It is in the middle in each direction that the name leaves out, and in $z$.
- For a `Mesh` without `origin`, it is the middle of that box. For the shapes `.rod`, `.triangles` and `.heights`, it is the 0 of their own places.
- A `Group` has no box, and its origin is 0.

== The camera <space-camera>

A camera with the angles $a$ (`turn`) and $b$ (`tilt`) looks at a place $m$ from the distance $D$. Its directions are $d$ from $m$ toward the camera, $r$ to the right in the picture, and $u$ up:

$ d = (sin a cos b, sin b, cos a cos b) quad r = (cos a, 0, -sin a) quad u = d times r $

Let $w$ and $h$ be the width and the height of the content box of the scene, and $f = min(w, h) \/ (2 tan 20 degree)$. For a place $p$, let $q = p - m$. Its _depth_ is $z = D - q dot.c d$, and it is seen at the point $(w\/2 + f (q dot.c r)\/z, h\/2 - f (q dot.c u)\/z)$, counted from the top left. With `parallel`, that point has $D$ in the place of $z$. What isn't deeper than 0 isn't seen.

- $m$ is `look_at`, or the middle of everything if that is `none`.
- $D$ is $F$ divided by `zoom`. With `shows`, $F$ is `shows` divided by $sin 20 degree$. Otherwise it is the smallest distance from which all of everything is seen, whatever `turn` is, to within 0.01%.

_Everything_ is an upright cylinder. It comes from the _corners_: those of the boxes around the shape of each `Mesh`, where they are in the scene. A `Light` has none, and neither has a `Mesh` with the material `.shadow`.

#algorithm("Find everything", takes: [the corners, and the cylinder from before], gives: [a cylinder])[
  + If a thing has come or gone, forget the cylinder from before. If not, and no corner is outside of it, it is the result.
  + Take the smallest box along the three axes around all corners and the cylinder from before. The result has its middle and its height.
  + Its radius is the smallest one with which all corners and the cylinder from before are inside.
]

So everything doesn't become smaller while things only move. Without corners it is at 0, with the radius 1 and the height 0.

== Light <space-light>

The `environment` of a scene gives light from all sides, and has a lamp of its own. Each `Light` adds one. It stands at its `at` and shines to its `look_at`, both in what it is in, or straight down if they are the same place.

#table(
  columns: (1fr, 2fr),
  table.header[`kind`][Its light at the distance $r$ from it],
  [`.sun`], [the same everywhere, from the direction in which `at` lies from `look_at`],
  [`.point(reach: R)`], [to all sides, $(R\/r)^2$ times as strong as at the distance $R$, where it makes a white thing white. With `fades: false` it is as strong everywhere],
  [`.spot(angle: a, reach: R)`], [the same, in a cone that is $a$ wide],
)

A light and a thing keep light from what is behind the thing, unless the light has `shadows: false` or the material is `lit: false`.

== Pictures on things <space-pictures>

The colors of the `picture` of a `Mesh` are multiplied with the color of its material, and its opacity with that of the color. It covers each side of a box, and the whole of a panel, a plane or a disc. It goes once around a ball, a cylinder, a cone, a capsule and a rod, from the back over the left side to the front. On `.triangles` its first pixel is everywhere. Until it is there, the thing has the picture from before, or none.

== Motion in space <space-motion>

#Sec("views-motion") holds for things and for scenes, with these additions.

#table(
  columns: (1fr, 1.4fr),
  table.header[Argument][What moves with `animate`],
  [`at`, `turn`, `tilt`, `roll`, `scale`, `opacity`, and `look_at` of a `Light`], [each number],
  [`shape`, and `kind` of a `Light`], [each number, if it is the same case. `.heights` and `.triangles` change at once],
  [`material`, and `color` of a `Light`], [each number and each color],
  [`environment`], [`strength` and `lamp`. The rest changes at once],
  [`camera`], [see below],
  [all others], [nothing: they change at once],
)

- The place of a thing is its `at` alone. A change among its siblings moves nothing.
- In `enter` and `exit`, `rotate` is added to `turn`.

*The camera* moves with `animate` of the `Scene3D`. Let $m$ be what it looks at. It moves like a place, and `tilt` like a number. `turn` goes to the angle that differs from the new one by a multiple of 360deg and is nearest to the one that is shown. $D$ goes from $D_0$ to $D_1$ as $D_0 (D_1\/D_0)^p$. `parallel` changes at once.

== Painting <space-painting>

The picture of a scene covers its box inside of the border, over the `background`. Things have no items in the accessibility tree (#sec("tests-accessibility")): the label of the scene says what it shows.

#choice[The colors of a picture are those of the reference implementation, `mosaic_3d`, with its middle quality. In a window, a picture may come later than the frame it belongs to, and while something moves it may have fewer pixels. The picture that `matches_picture` compares has all of them.]
