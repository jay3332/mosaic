#import "../lib/spec.typ": *

= Things in space <space>

A `Scene3D` shows things that have a place in space, as a camera sees them. This chapter says which views are things, where they are seen, what they are told, and how assistive technology and tests find them.
The names are those of the standard module `std.scene3d` (#sec("declarations-library")).

== Two kinds of views <space-kinds>

A #term("flat view")[flat view] has a box in the window and the type `View`. A #term[thing] has a place in space and the type `ScenePart`. Every view is one or the other, and neither type converts to the other.

`Group`, `Mesh`, `Line`, `Light` and `Pin` are things. All other built-in views are flat. The children of a `Scene3D` and of things are things, except for those of a `Pin`, which are flat.

- _A component is what its root view is._ It is a thing if its root statement (#sec("components-instances")) can show one, with all branches of `if`, `match` and `provide`. If it can only show nothing or itself, it is flat. The root statement alone decides this, and for a function in it, the type of its result.
- _A slot_ whose type is `ScenePart`, `ScenePart?` or a function that returns `ScenePart` holds things. What #sec("components-properties") says about `View` in slots is true for it too.
- _In a block for things_, a string isn't a view.

#error-rule("space.outside")[A thing stands where a flat view belongs.]
#error-rule("space.flat")[A string or a flat view stands where a thing belongs.]
#error-rule("space.mixed")[The root statement of a component can show a thing and a flat view.]

Things accept the arguments and events in #sec("appendix-properties-things"), and no others. Layout doesn't know them, so they have no size.

#error-rule("space.argument")[A call of a thing has an argument or a handler that it doesn't accept, or `.stretch` or `.baseline` for `origin`, or an `offset_x`, `offset_y` or `collapse` in `enter` or `exit`. Or a component that is a thing uses `self.width` or `self.height`.]

#example[`Bar` is a thing, so it accepts `at` and `label`, though it declares neither.
```mosaic
import std.scene3d.{Mesh, Scene3D}
import std.num.{float3}

component Bar {
  property high: float
  Mesh(.box(0.6, high, 0.6), origin: .bottom)
}

component Chart {
  property values: List<float>
  Scene3D("Rain in mm") {
    for (i, value) in values.enumerated() {
      Bar(high: value, at: float3(i, 0, 0), label: "$value mm")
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

- $m$ is `look_at`, or the middle of everything if that is `none`. With `follow`, if a thing in the scene has this `id`, $m$ is the place of its origin in the scene, plus `look_at` if there is one.
- $D$ is $F$ divided by `zoom`. With `shows`, $F$ is `shows` divided by $sin 20 degree$. Otherwise it is the smallest distance from which all of everything is seen, whatever `turn` is, to within 0.01%.

_Everything_ is an upright cylinder. It comes from the _corners_: those of the boxes around the shape of each `Mesh`, where they are in the scene, and the points of each `Line`. A `Light` has none, and neither has a `Mesh` with the material `.shadow`.

#algorithm("Find everything", takes: [the corners, and the cylinder from before], gives: [a cylinder])[
  + If a thing has come or gone, forget the cylinder from before. If not, and no corner is outside of it, it is the result.
  + Take the smallest box along the three axes around all corners and the cylinder from before. The result has its middle and its height.
  + Its radius is the smallest one with which all corners and the cylinder from before are inside.
]

So everything doesn't become smaller while things only move. Without corners it is at 0, with the radius 1 and the height 0. During a press that began in the scene, it stays as it was.

With a handler for `camera_change`, people move the camera. The scene asks for another one with this event, and shows the one that it is given.

#table(
  columns: (1.2fr, 1fr),
  table.header[What people do][What changes],
  [press beside what hears of it, or on a thing without `drag`, and move], [`turn` by 180deg for the width of the scene, and `tilt` by 90deg for its height, from -89deg to 89deg],
  [the same with Shift, or with two fingers], [`look_at`: what is in the middle goes with the pointer, but not out of everything],
  [move two fingers apart or together; the wheel with Control or Command, or always with `wheel_zooms`], [`zoom`, from 0.25 to 8],
  [arrow keys while the slider has the focus (#sec("space-picture")), and the same with Shift], [`turn` and `tilt` by 15deg, and `look_at` by a tenth of the picture],
  [`+` and `-` there], [`zoom` by a quarter],
)

The press belongs to the camera after 3px, or 10px for a finger. A finger that moves up or down in a scene that something around it can scroll belongs to that.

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

== Lines <space-lines>

A `Line` goes from each of its `points` to the next, in what it is in, moved by its `at`. In the picture it is `width` wide from everywhere, on both sides of the points together, and round at its corners. If it has at least four points and the last one is equal to the first, there is a corner there too. Otherwise its ends are cut straight. One that is narrower than a pixel is a pixel wide, and covers what is behind it by the share of a pixel that it would take.

It has its `color`, whatever light there is, and covers what is behind it once by the opacity of that, also where it crosses itself. It keeps no light from anything. Each of its points is painted as if it were nearer to the viewer by twice what is as large as `width` there. So a line on a surface isn't hidden by it.

== Pictures on things <space-pictures>

The colors of the `picture` of a `Mesh` are multiplied with the color of its material, and its opacity with that of the color. It covers each side of a box, and the whole of a panel, a plane or a disc. It goes once around a ball, a cylinder, a cone, a capsule and a rod, from the back over the left side to the front. On `.triangles` its first pixel is everywhere. Until it is there, the thing has the picture from before, or none.

== Models <space-models>

`asset(path)` is a `ModelData` if the path ends with `.glb`. The file has the format glTF 2.0 and is complete by itself. The compiler reads it, and gives the names in it in the order of the file, each once. `low` and `high` are the corners of the box around it while nothing in it moves, and `size` is their difference.

A `Model` shows the default scene of its file. The 0 of the file lies at `at`, or the point of the box from `low` to `high` that `origin` names. In layout, focus and the accessibility tree it is there at once, with this box. It is seen once it is loaded, and so is what is in it. The models that a scene has when it is first painted are seen together.

- *Materials.* `materials` puts others in the place of those with these names. `colors` changes only the color of what is there then, and its opacity.
- *Movements.* `clip` runs again and again, from the moment in which it is first seen. Each entry of `poses` holds a movement at a part of its length, from 0 to 1. Several movements are mixed: each place, angle and size in the file is the mean of what they give it, and what a movement doesn't mention stays as the file has it.
- *In a program with less motion and in tests* a `clip` stands at its beginning.
- *Other files.* With another `data`, it is seen again once that is loaded.

A `ModelPart` stands for the node of the file with this name, the first one if there are several, in the innermost `Model` around it. Where the file and its movements put the node, the `at`, angles and `scale` of the `ModelPart` are applied within the node. Its `opacity` is multiplied with that of all that the node has in it. Its children are in the node, and move with it. In a `ModelPart` that stands in another, the name is still looked for in the whole model. If the file has no such node, or another `ModelPart` before it stands for that node, neither the part nor its children are seen.

#error-rule("space.name")[A name that is written out as the `clip`, or as a key in `poses`, `colors` or `materials` of a `Model`, or as the name of a `ModelPart`, isn't in the file, and the `data` of the model is an `asset` or a constant with one.]

At run time, names that the file doesn't have change nothing.

== Motion in space <space-motion>

#Sec("views-motion") holds for things and for scenes, with these additions.

#table(
  columns: (1fr, 1.4fr),
  table.header[Argument][What moves with `animate`],
  [`at`, `turn`, `tilt`, `roll`, `scale`, `opacity`, and `look_at` of a `Light`], [each number],
  [`shape`, and `kind` of a `Light`], [each number, if it is the same case. `.heights` and `.triangles` change at once],
  [`points` and `width` of a `Line`], [each number, if there are as many points as before],
  [`material`, and `color` of a `Light` or a `Line`], [each number and each color],
  [`environment`], [`strength` and `lamp`. The rest changes at once],
  [`clip`], [the share of each movement: the new one goes from 0 to 1, and those from before share the rest],
  [`poses`, `colors` and `materials`], [each number and each color, if the names are the same and in the same order],
  [`camera`], [see below],
  [all others], [nothing: they change at once],
)

- The place of a thing is its `at` alone. A change among its siblings moves nothing.
- In `enter` and `exit`, `rotate` is added to `turn`.

*The camera* moves with `animate` of the `Scene3D`. Let $m$ be what it looks at. It moves like a place, and `tilt` like a number. `turn` goes to the angle that differs from the new one by a multiple of 360deg and is nearest to the one that is shown. $D$ goes from $D_0$ to $D_1$ as $D_0 (D_1\/D_0)^p$. `parallel` changes at once, and so does all of the camera during a press that began in the scene. A thing that `follow` names takes $m$ along at once.

== What is hit <space-hit>

A press or a pointer that is in the box of a `Scene3D` hits this:

#algorithm("Hit in a scene", takes: [a point in the box of a `Scene3D`], gives: [a view])[
  + Go through the pins that are shown (#sec("space-pins")), from the front to the back. If a view in one is hit, and it or a view around it in the pin hears of presses, the pointer or the wheel, or can have the focus, that is the result.
  + Follow the ray from the camera through the point, to the first surface of a `Mesh` or a `Model`, as it stands now. Leave out what is `inert` or in something `inert`, what has the material `.shadow`, and flat shapes that are met from behind and whose material doesn't have `both_sides`.
  + If there is such a surface, the result is its `Mesh`. In a `Model` it is the innermost `ModelPart` whose node has the surface in it, or the `Model` if there is none.
  + Otherwise it is the scene.
]

The chain of a view in a pin goes on with the things around the pin. That of a thing goes on with the things around it, then the scene, and the views around that.

== Events of things <space-events>

#table(
  columns: (1fr, 1fr),
  table.header[Event][The handler gets],
  [`click`, `double_click`, `long_press`, `context_menu`], [a `Hit`],
  [`drag`], [a `Drag3D`],
  [`hover`, `key`, `focus`, `blur`, `increment`, `decrement`, `appear`, `disappear`], [the same as in a flat view],
)

They are offered as #sec("input-events") says. All other events pass things by.

*A hit.* Let $P$ be the place in the scene where the ray has met the surface. If a view in a pin was hit, it is the place of the pin. In the `Hit` that a thing gets, `at` is $P$ in the thing, `normal` is the direction in which the surface looks there, in the thing and with the length 1, `scene_at` is $P$, and `pointer` has positions and a size as for the scene. For a pin, `normal` leads to the camera.

*A drag.* All places in a `Drag3D` count in what the thing is in:

- `began` is the `at` that the thing had when the press began, and `taken` is $P$ of that moment.
- `eye` and `way` are the ray through the pointer now: where it begins, and its direction with the length 1.
- `over` is what is hit at the point where `began` was seen when the press began, moved by `offset`. Pins, the thing itself and what is in it are left out. It is `none` if no thing is hit there.
- `pointer` is what the scene would get.

*Without a pointer.* A key, assistive technology and tests press a thing at a point in the box of its picture. Divide that box into 16 by 16 equal parts. Of the middles of these parts where the thing or something in it is hit, the point is the one nearest to the middle of the box. If there is none, a key and assistive technology press it at its origin, and `normal` leads to the camera.

== Pins <space-pins>

The views in a `Pin` are laid out like those in a layer that belongs to no view, with the content box of the scene as their room. The point of their box that `origin` names, with `start` on the left, is where the place of the pin is seen. They are never scaled or turned.

They are painted after all things, those of deeper pins first, and those with `in_front` last. The scene cuts them only if it has `clip`.

A pin with the depth $z$ isn't _shown_ if $z <= 0$, or if a surface with a depth of less than $0.99 z$ is before it, unless `in_front` is set or something in the pin has the focus. This doesn't count surfaces that can be seen through, nor those of a closed shape in which the place of the pin is. A pin that isn't shown isn't painted or hit. It is in the accessibility tree.

== Boxes, focus and meaning <space-picture>

The #term("box of a picture")[box of the picture] of a thing is the smallest upright rectangle around everything in it as it is seen, cut at the box of the scene. If nothing of it is seen, it is the box of the scene. It is the box for a focus ring, `bounds`, and assistive technology.

The accessibility tree has things in the order of the program, whether they are seen or not. Their roles come after "any with `role`" in the table of #sec("tests-accessibility"):

#table(
  columns: (1.6fr, auto),
  table.header[Node][Role],
  [a `Scene3D` with a handler for `click`], [`.button`],
  [other `Scene3D` with a label that isn't empty, and with an item in it], [`.group`],
  [other `Scene3D` with a label that isn't empty], [`.image`],
  [a thing with a handler for `click`], [`.button`],
  [other things with a label that isn't empty], [`.group` if an item is in it, otherwise `.image`],
)

In the name of what is around it, the label of a thing with the role `.image` counts like that of a picture.

A `Scene3D` with a handler for `camera_change` has one more item before all others: a `.slider` with the label "Turn", which has no box of a thing. Its value is `turn` in degrees.

== Painting <space-painting>

The picture of a scene covers its box inside of the border, over the `background`. Boxes, pins and what is hit are always those of the picture that is shown.

#choice[The colors of a picture are those of the reference implementation, `mosaic_3d`, with its middle quality. In a window, a picture may come later than the frame it belongs to, and while something moves it may have fewer pixels. The picture that `matches_picture` compares has all of them.]

For tests, #sec("tests-searching") has these additions:

- Where it says that the mouse goes to the middle of a view, for a thing it goes to the point where the thing is pressed without a pointer. If there is none, the test fails with `test.gone`.
- `f.drag` moves the mouse by `px` in the window.
- Each frame of a test has its picture at once.
