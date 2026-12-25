#import "../lib/spec.typ": *

= Things in space <space>

A `Scene3D` shows things that have a place in space, as a camera sees them. This chapter says which views are things, and where they are seen.
The names are those of the standard module `scene3d` (#sec("declarations-prelude")).

== Two kinds of views <space-kinds>

A #term("flat view")[flat view] has a box in the window and the type `View`. A #term[thing] has a place in space and the type `ScenePart`. Every view is one or the other, and neither type converts to the other.

`Group` and `Mesh` are things. All other built-in views are flat. The children of a `Scene3D` and of things are things.

- _A component is what its root view is._ It is a thing if its root statement (#sec("components-instances")) can show one, with all branches of `if`, `match` and `provide`. If it can only show nothing or itself, it is flat.
- _Names alone decide this_, before any code is checked: those of components, of functions with their result types, and of slots, computed values and `let`s. If the root statement shows what comes out of anything else, such as an item of a list, that says nothing. A component with only such a root statement is flat, and `Group { … }` around the statement makes it a thing.
- _A slot_ whose type is `ScenePart`, `ScenePart?` or a function that returns `ScenePart` holds things. What #sec("components-properties") says about `View` in slots is true for it too.
- _In a block for things_, a string isn't a view.

#error-rule("space.outside")[A thing stands where a flat view belongs.]
#error-rule("space.flat")[A string or a flat view stands where a thing belongs.]
#error-rule("space.mixed")[The root statement of a component can show a thing and a flat view.]

Things accept the arguments in #sec("appendix-properties-things"), and no others. Layout doesn't know them, so they have no size.

#error-rule("space.argument")[A call of a thing has an argument or a handler that it doesn't accept, or `.stretch` or `.baseline` for `origin`. Or a component that is a thing uses `self.width` or `self.height`.]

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
- For a `Mesh` without `origin`, it is the middle of that box.
- A `Group` has no box, and its origin is 0.

== The camera <space-camera>

A camera with the angles $a$ (`turn`) and $b$ (`tilt`) looks at a place $m$ from the distance $D$. Its directions are $d$ from $m$ toward the camera, $r$ to the right in the picture, and $u$ up:

$ d = (sin a cos b, sin b, cos a cos b) quad r = (cos a, 0, -sin a) quad u = d times r $

Let $w$ and $h$ be the width and the height of the content box of the scene, and $f = min(w, h) \/ (2 tan 20 degree)$. For a place $p$, let $q = p - m$. Its _depth_ is $z = D - q dot.c d$, and it is seen at the point $(w\/2 + f (q dot.c r)\/z, h\/2 - f (q dot.c u)\/z)$, counted from the top left. With `parallel`, that point has $D$ in the place of $z$. What isn't deeper than 0 isn't seen.

- $m$ is `look_at`, or the middle of everything if that is `none`.
- $D$ is $F$ divided by `zoom`. With `shows`, $F$ is `shows` divided by $sin 20 degree$. Otherwise it is the smallest distance from which all of everything is seen, whatever `turn` is, to within 0.01%.

_Everything_ is an upright cylinder. It comes from the _corners_: those of the boxes around the shape of each `Mesh`, where they are in the scene.

#algorithm("Find everything", takes: [the corners, and the cylinder from before], gives: [a cylinder])[
  + If a thing has come or gone, forget the cylinder from before. If not, and no corner is outside of it, it is the result.
  + Take the smallest box along the three axes around all corners and the cylinder from before. The result has its middle and its height.
  + Its radius is the smallest one with which all corners and the cylinder from before are inside.
]

So everything doesn't become smaller while things only move. Without corners it is at 0, with the radius 1 and the height 0.

== Painting <space-painting>

The picture of a scene covers its box inside of the border, over the `background`. Things have no items in the accessibility tree (#sec("tests-accessibility")): the label of the scene says what it shows.

#choice[The colors of a picture are those of the reference implementation, `mosaic_3d`, with its middle quality.]
