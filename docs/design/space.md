# `Scene3D`: things in space

**Everything here is designed, and nothing is built**, except for the renderer, [`mosaic_3d`](../../crates/mosaic_3d/README.md). The first part is for those who write programs, the [second one](#for-those-who-build-it) for those who build this.

## Six programs

In the first, `bind` lets people move the camera. In the second, the handler sets limits. In the third, the land and its material are functions, and the marker follows the hills without any geometry. The fourth is one large button, so a finger, Enter and a screen reader can all play it.

```mosaic
//! A chair to turn around, in three fabrics, with notes on its parts.

import std.scene3d.{Camera, Mesh, Model, Pin, Scene3D}
import std.drawing.{Point}
import std.num.{float3}
import std.ui.{Button, Callout, IconButton, Page, Segments}

struct Fabric { name: string, dye: Color }
struct Note { name: string, at: float3, text: string }

const fabrics = [Fabric("Sand", #cdb592), Fabric("Moss", #66754b), Fabric("Night", #2b3348)]
const notes = [
  Note("Joints", float3(0.31, 0.58, -0.22), "Glued without a screw."),
  Note("Seat", float3(0, 0.44, 0.12), "The cover comes off for washing."),
  Note("Feet", float3(-0.29, 0.03, 0.27), "Felt, for floors that scratch."),
]

export component ChairPage {
  event order?(fabric: string)
  state fabric = fabrics[0]
  state shown: Note? = none
  state camera = Camera(turn: 35deg)

  func show(note: Note?) {
    shown = note
    camera = camera.with(look_at: note?.at, zoom: if note == none { 1 } else { 2.2 })
  }

  Page(title: "Lounge chair") {
    Scene3D(
      "A chair with a cover in ${fabric.name}",
      camera: bind camera,
      animate: motion.settle,
      height: 480px,
    ) {
      Model(asset("chair.glb"), colors: ["Fabric": fabric.dye], animate: motion.quick) {
        for note in notes key note.name {
          Pin(at: note.at) {
            IconButton(icon: .plus, label: note.name, active: note == shown, on click => show(note))
          }
        }
      }
      Mesh(.disc(1.4), material: .shadow)
    }
    if let note = shown {
      Callout(title: note.name, text: note.text) {
        Button(use Quiet, on click => show(none)) { "Show the whole chair" }
      }
    }
    Segments(label: "Cover", options: fabrics, name: f => f.name, value: bind fabric)
    Button(use Primary, on click => order(fabric.name)) { "Order" }
  }
}

test "goes near to a part, and turns" {
  let view = render ChairPage() at (800px, 900px)
  view.find(.button, "Seat").click()
  expect view.text.contains("comes off for washing")
  let before = view.find(.button, "Joints").bounds.x
  view.find(.group, "A chair with a cover in Sand").drag(by: Point(80px, 0px))
  expect view.find(.button, "Joints").bounds.x != before
  expect view.matches_picture("chair")
}
```

```mosaic
//! Rain in three cities, as bars that can be turned.

import std.scene3d.{Camera, Group, Material, Mesh, Pin, Scene3D}
import std.num.{float3}
import std.ui.{Badge}

/// `rain` is in mm, for each month.
struct City { name: string, rain: List<float> }

const cities = [
  City("Rome", [67, 73, 58, 81, 53, 34, 19, 37, 73, 113, 115, 81]),
  City("Lisbon", [100, 85, 53, 68, 54, 16, 4, 6, 33, 101, 127, 127]),
  City("Oslo", [55, 41, 52, 48, 60, 79, 95, 102, 88, 92, 82, 56]),
]
const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

export component RainChart {
  state camera = Camera(turn: 32deg, tilt: 28deg)
  computed tints = [color.data_1, color.data_2, color.data_3]

  Scene3D(
    "Rain in three cities, month by month",
    camera: camera,
    // From below there is nothing to see.
    on camera_change(c) => camera = c.with(tilt: c.tilt.clamp(5deg, 80deg)),
    height: 420px,
    pad: space.xl,
  ) {
    for (row, city) in cities.enumerated() key city.name {
      Group(at: float3(0, 0, row * 2), role: .list, label: city.name, focus_group: .horizontal) {
        Pin(at: float3(-0.8, 0, 0), origin: .end) { Text(city.name, font: font.label) }
        for (i, mm) in city.rain.enumerated() key i {
          Bar(at: float3(i, 0, 0), month: months[i], mm: mm, tint: tints[row])
        }
      }
    }
    for (i, name) in months.enumerated() {
      Pin(at: float3(i, 0, 5), origin: .top) { Text(name, font: font.caption, color: color.text_muted) }
    }
  }
}

component Bar {
  property month: string
  property mm: float
  property tint: Color
  /// Whether somebody points at it, or went there with the arrow keys.
  state marked = false
  computed name = "$month: ${mm.round()} mm"

  Mesh(
    .box(0.7, mm / 25, 0.7),
    origin: .bottom,
    material: Material(if marked { tint.lighter(0.1) } else { tint }),
    animate: motion.settle,
    role: .list_item,
    label: name,
    focusable: true,
    on hover(inside) => marked = inside,
    on focus => marked = true,
    on blur => marked = false,
  ) {
    if marked {
      Pin(at: float3(0, mm / 25, 0), origin: .bottom, in_front: true) { Badge(name) }
    }
  }
}

test "tells the number of a bar" {
  let view = render RainChart() at (700px, 420px)
  expect view.find(.list, "Lisbon").find_all(.list_item).count == 12
  view.find(.list, "Oslo").find(.list_item, "Aug: 102 mm").hover()
  expect view.text.contains("Aug: 102 mm")
}
```

```mosaic
//! An island with hills. A slider lifts the sea, and a marker tells how high a place is.

import std.scene3d.{Camera, Material, Mesh, Pin, Scene3D, Shape, Surface}
import std.drawing.{Point}
import std.num.{float2, float3}
import std.ui.{Badge, Slider}

struct Hill { x: float, z: float, height: float, width: float }
struct Town { name: string, x: float, z: float }

const hills = [Hill(-1.1, 0.4, 0.9, 1.3), Hill(1.3, -0.7, 0.6, 1.6), Hill(0.5, 1.7, 0.35, 0.9)]
const towns = [Town("Port Ellis", 1.9, 1.6), Town("Highmoor", -0.4, -0.3), Town("Sandwick", -2.2, 1.7)]

/// How high the land is at a place. All lengths are in km.
func land(x: float, z: float) -> float =
  hills.map(h => h.height * (-float2(x - h.x, z - h.z).length.pow(2) / h.width.pow(2)).exp()).sum()

func in_meters(km: float) -> string = "${(km * 1000).round()} m"

/// Sand at the shore, rock where it is steep, and grass everywhere else.
func ground(s: Surface, sea: float) -> Material {
  let color = if s.at.y < sea + 0.03 { #d8c79a } else if s.normal.y < 0.8 { #82796d } else { #5f7d45 }
  return Material(color, roughness: 0.9)
}

export component Island {
  state camera = Camera(turn: 25deg, tilt: 35deg)
  state sea = 0.08
  state marked = float3(1.3, land(1.3, -0.7), -0.7)
  computed relief = Shape.land(width: 8, depth: 8, height: land)

  Column(width: .fill, height: .fill, gap: space.md) {
    Scene3D(
      "An island with three towns",
      camera: bind camera,
      environment: .sky(sun: float3(3, 4, 2)),
      fill: true,
    ) {
      Mesh(relief, surface: s => ground(s, sea: sea), label: "Land", on click(hit) => marked = hit.scene_at)
      Mesh(.plane(8, 8), at: float3(0, sea, 0), material: .glass(#2a7fa8.faded(60%)), inert: true)
      for town in towns key town.name {
        let height = land(town.x, town.z)
        Pin(at: float3(town.x, height, town.z), origin: .bottom) {
          Badge(if height > sea { town.name } else { "${town.name}, under water" })
        }
      }
      Mesh(
        .cone(0.12, 0.4),
        at: marked,
        origin: .bottom,
        material: Material(color.danger),
        label: "Marker",
        // It stays on the land while somebody drags it.
        on drag(d) => if let place = d.over { marked = place.at },
      ) {
        Pin(at: float3(0, 0.45, 0), origin: .bottom) { Text(in_meters(marked.y)) }
      }
    }
    Slider(label: "Sea level", value: bind sea, high: 0.6, step: 0.01, name: in_meters)
  }
}

test "the sea takes the low towns first" {
  let view = render Island() at (800px, 700px)
  expect !view.text.contains("under water")
  view.find(.slider, "Sea level").drag(by: Point(200px, 0px))
  expect view.text.contains("Sandwick, under water") && !view.text.contains("Highmoor, under water")
  expect view.matches_picture("island")
}
```

```mosaic
//! Slabs slide over a tower. A press lets one go, and what sticks out is cut off.

import std.scene3d.{Camera, Material, Mesh, Pin, Scene3D}
import std.num.{float3}
import std.style.{gradient, oklch}
import std.test.{TestClock}

/// Its edges, seen from above. Each is 1 high.
struct Slab {
  left: float = -3
  right: float = 3
  back: float = -3
  front: float = 3

  func moved(x: float = 0, z: float = 0) -> Slab = Slab(left + x, right + x, back + z, front + z)
  /// The part of it that lies on another one.
  func on(below: Slab) -> Slab? {
    let part =
      Slab(max(left, below.left), min(right, below.right), max(back, below.back), min(front, below.front))
    return if part.left < part.right && part.back < part.front { part } else { none }
  }
}

export component Tower {
  consume clock
  state tower = [Slab()]
  /// Since the last press.
  state time = 0s
  state playing = false
  computed top = tower.last ?? Slab()
  computed way = 9 * (360deg * (time / 3s)).cos()
  /// The one that moves, along X and along Z in turn.
  computed sliding = if tower.count % 2 == 1 { top.moved(x: way) } else { top.moved(z: way) }
  computed slabs = if playing { tower.concat([sliding]) } else { tower }

  watch playing {
    while playing {
      let passed = await clock.frame()
      time += passed
    }
  }

  func press() {
    if !playing {
      tower = [Slab()]
      playing = true
    } else if let landed = sliding.on(top) {
      tower.push(landed)
    } else {
      playing = false
    }
    time = 0s
  }

  Scene3D(
    if playing { "A tower of ${tower.count - 1} slabs" } else { "Start a tower" },
    camera: Camera(turn: 45deg, tilt: 30deg, look_at: float3(0, tower.count, 0), shows: 9),
    animate: motion.settle,
    background: raw gradient([#f6d6a8, #e88f7a]),
    fill: true,
    on click => press(),
  ) {
    for (level, slab) in slabs.enumerated() key level {
      Mesh(
        .box(slab.right - slab.left, 1, slab.front - slab.back),
        at: float3((slab.left + slab.right) / 2, level, (slab.back + slab.front) / 2),
        material: Material(oklch(0.72, 0.13, level * 9 % 360)),
      )
    }
    Pin(at: float3(0, tower.count + 3, 0), in_front: true) { Text("${tower.count - 1}", font: font.display) }
  }
}

test "a press at the right moment lands, and a miss ends it" {
  let clock = TestClock()
  let view = render Tower() with { clock } at (400px, 700px)
  view.find(.button, "Start a tower").click()
  clock.advance(750ms)
  view.find(.button, "A tower of 0 slabs").click()
  view.find(.button, "A tower of 1 slabs").click()
  expect view.has(.button, "Start a tower")
}
```

```mosaic
//! The first page of a product. Behind its words, shapes turn slowly, and lean toward the pointer.

import std.scene3d.{Camera, Material, Mesh, Scene3D, Shape}
import std.num.{float3}
import std.style.{linear}
import std.ui.{Button}

export component Landing {
  event start()
  state lean = 0.0

  Box(
    width: .fill,
    height: .fill,
    on pointer_move(p) => lean = p.window_position.x / max(window.width, 1px) - 0.5,
  ) {
    Scene3D(
      .decorative,
      camera: Camera(turn: if reduced_motion { 0deg } else { 10deg * lean }, shows: 3),
      animate: motion.page,
      opacity: 60%,
    ) {
      Turning(.ring(1.3, 0.76), at: float3(-3.6, 1.3, -1), tint: color.data_1)
      Turning(.box(1.5, 1.5, 1.5, radius: 0.25), at: float3(3.8, -1.2, -2), tint: color.data_2)
      Turning(.capsule(0.5, 2.2), at: float3(3.1, 2.1, -4), tint: color.data_4)
      Mesh(.sphere(0.7), at: float3(-3.2, -1.9, 1), material: .glass(color.data_6.faded(50%)))
    }
    Column(align: .center, justify: .center, gap: space.lg) {
      Text("Every note in its place", font: font.display)
      Button(use Primary, use Large, on click => start()) { "Start writing" }
    }
  }
}

component Turning {
  property shape: Shape
  property tint: Color

  Mesh(
    shape,
    material: Material(tint, roughness: 0.25, coat: 1),
    tilt: 65deg,
    roll: 25deg,
    enter: Transition(rotate: 360deg, motion: linear(60s), repeats: .forever),
  )
}

test "the words can be read, and the shapes say nothing" {
  let view = render Landing() at (1100px, 700px)
  expect !view.has(.image)
  view.find(.button, "Start writing").click()
  expect view.events.count == 1
  expect view.matches_picture("landing")
}
```

```mosaic
//! Shows what is in a glTF file: drop it here, turn it around, and play its clips.

import std.scene3d.{Camera, Mesh, Model, ModelData, Scene3D}
import std.binary.{Bytes}
import std.ui.{Button, DropZone, EmptyState, Select, Spinner}
import std.files.{File}

export component App {
  consume files
  state file: (string, Bytes)? = none

  async func open(chosen: File) {
    if let .ok(data) = await files.read_bytes(chosen.path) { file = (chosen.name, data) }
  }

  if let (name, data) = file {
    Preview(name: name, data: data, on close => file = none)
  } else {
    DropZone(
      title: "Drop a model here",
      text: "A file that ends in .glb",
      on files(items) => if let .file(chosen) = items.first { await open(chosen) },
    )
  }
}

component Preview {
  property name: string
  property data: Bytes
  event close()
  state camera = Camera(turn: 30deg)
  state clip: string? = none
  async computed model = ModelData.read(data)

  Column(width: .fill, height: .fill, gap: space.md) {
    match model {
      case loading => Spinner(label: "Reading $name")
      case failed(e) => EmptyState(title: "$name can't be shown", text: e.message, icon: .file_x)
      case ready(model) {
        Scene3D(name, camera: bind camera, wheel_zooms: true, fill: true) {
          Model(model, clip: clip, origin: .bottom)
          Mesh(.disc(model.size.length), material: .shadow)
        }
        Text("${model.triangles} triangles, ${model.materials.count} materials")
        if !model.clips.is_empty {
          Select(label: "Clip", options: model.clips.keys, name: c => c, value: bind clip)
        }
      }
    }
    Button(on click => close()) { "Take another file" }
  }
}

test "says why a file can't be shown" {
  let view = render Preview(name: "poem.glb", data: [1, 2, 3])
  expect view.text.contains("poem.glb can't be shown")
}
```

## Views

The names come from the standard module `std.scene3d`. A type that isn't named, such as that of `asset("chair.glb")`, needs no import.

A `Scene3D` is a flat view that holds **things**, and a `Pin` is a thing that holds flat views. **A component is what its outermost view is**, so `Bar` takes `at` without declaring it. A slot for things has the type `ScenePart`.

| View | Its own properties, the first one without its name |
| --- | --- |
| `Scene3D` | `label: Label`, `camera: Camera = Camera()`, `environment: Environment = .studio`, `wheel_zooms: bool = false`, `event camera_change?(camera: Camera)` |
| `Mesh` | `shape: Shape`, `material: Material = Material()`, `picture: image?` (multiplied with the color), `surface: ((Surface) -> Material)?`, `origin: Align?` |
| `Model` | `data: ModelData`, `colors: Map<string, Color>`, `materials: Map<string, Material>`, `clip: string?`, `poses: Map<string, float>`, `surface`, `origin` |
| `ModelPart` | `name: string`. In a `Model`, it is what the file calls so, with all that is in it there |
| `Line` | `points: List<float3>`, `color: Color`, `width: px = 2px` |
| `Light` | `kind: LightKind = .sun`, `look_at: float3 = .zero`, `color: Color = .white`, `shadows: bool = true` |
| `Pin` | `origin: Align = .center`, `in_front: bool = false` |
| `Group`, and every thing | `at: float3 = .zero`, `turn tilt roll: deg = 0deg`, `scale: float = 1`, `opacity`, `cursor`, `animate`, `enter`, `exit`, `id`, all of meaning and focus such as `label`, `role`, `inert` and `focus_group`, and [events](#events). `Light` and `Line` have only `at`, `animate`, `enter`, `exit` and `id`, and `Pin` has no angles, `scale` or events |

- What is in a thing moves, turns, grows and fades with it. Its places count from the `origin` of that thing.
- **`origin`** is the point of a thing that lies at its `at`, and stays there when it turns or grows. `.bottom` stands there. `none` is the middle, for land its ground, for `.rod` and `.triangles` the 0 of their places, and for a model that of the file. `.start` is the left side, also where one writes from right to left.
- A `Pin` keeps its own size and faces the viewer. What hides its place hides it too, unless `in_front` is set or it has the focus. Glass doesn't hide it, and neither does the ball in whose middle it is. What hears nothing in it lets presses through.
- A `ModelPart` adds its place, angles, `scale` and `opacity` to what the file says. So a door can have a name, be pressed or hold a pin. With `opacity: 0%, inert: true` it isn't there.

```mosaic
Model(asset("car.glb"), poses: ["Open": if open { 1 } else { 0 }], animate: motion.settle) {
  ModelPart("Left door", label: "Left door", expanded: open, on click => open = !open)
}
```

- A `Line` is as wide from afar as from near, and has exactly its color. A line with a body is a `Shape.rod`.
- `Tooltip`, `Menu` and other layers may stand in a thing, and open beside its picture.
- A scene without a size is 320 by 240 px. Things are fitted into the content box, so `pad` is room for names.
- Many equal things are a `for`, which the renderer paints with one call.

## Places and angles

- A place is a `float3`: X to the right, Y up, Z toward the viewer. **There is no unit**, because a chart counts months and a map kilometers. In files, 1 is a meter.
- `turn: 90deg` turns the front to the right side, `tilt: 90deg` raises it until it looks up, and `roll` goes clockwise as seen from the front. `roll` comes first and `turn` last. Another order is a `Group` in a `Group`: the earth is `Group(roll: 23deg) { Mesh(.sphere(1), turn: angle) }`. Angles are plain numbers, so 0deg to 360deg is a whole round.
- `float3` gets `cross`, and the `turn` and `tilt` of a direction: `turn: (goal - at).turn` looks at the goal. Its parts are 0 unless they are given: `float3(y: 1)`.

## The camera

`Camera(turn: 0deg, tilt: 15deg, zoom: 1, look_at: none, follow: "", shows: none, parallel: false)`

- `turn` and `tilt` say how far it has gone around what it looks at: 90deg is the right side, or straight above. `parallel` shows everything in the scale of the middle. `camera.toward` is the direction to the camera.
- **`shows` is what the program wants to be seen**: a ball with this radius. Without it, everything can be seen, from all sides. **`zoom` is how much closer people came**: 2 is half as far away.
- Without `look_at` it looks at the middle of everything. With `follow: "earth"` it goes along with the thing that has this `id`, without turning with it, and `look_at` counts from there.
- **Everything** is all that things took up since one last came or went. So the camera goes back when something would get out of the picture, and stands still while things move inside. It waits while a press is held. Lights, lines, pins and `.shadow` don't count.
- **There is exactly one camera**, so it is a value and not a thing: it can be bound, compared and tested. `environment` is one too.

**Hands.** With a handler for `camera_change`, which `bind` is, the scene asks for another camera, and shows the one that it is given:

- **Mouse and one finger** turn and tilt. A finger that goes up or down scrolls the page if it can.
- **Two fingers** come closer and move what is looked at, but never out of everything. The mouse with Shift moves it too.
- **The wheel** comes closer with Control or Command, and alone only with `wheel_zooms`, because pages have to scroll. That, one finger and two are the gesture `Pinch` of `std.ui`, which every view can have ([pinch.md](pinch.md)).
- **Keys:** a stop for Tab called "Turn", with the role `.slider`. Arrows turn, with Shift they move, and `+` and `-` come closer.

By themselves, hands stop at a tilt of -89 and 89deg, and at a zoom of 0.25 and 8. Other limits are one line, as in the second program.

## Shapes, materials, light, models

**`Shape`** has `.box(width, height, depth, radius: 0)`, `.sphere(radius)`, `.cylinder(radius, height)`, `.cone(radius, height)`, `.capsule(radius, height)`, and `.rod(from:, to:, radius:)` between two places; lying flat `.plane(width, depth)`, `.disc(radius, hole: 0)` and `.ring(radius, thickness)`, a donut; standing `.panel(width, height)`; and `.triangles(points, corners)`. `Shape.land(width:, depth:, steps: 128, height:)` makes land from a function. Sizes belong to the shape, and `scale` is one number, so round edges stay round.

`Material(color: .white, roughness: 0.5, metal: 0, coat: 0, glow: .black, lit: true, both_sides: false)`

- One sees through it where `color` isn't opaque. `roughness` goes from 0, a mirror, to 1, chalk. `coat` is a clear layer on top. `Material.glass(color)` lets light through, which takes the color, and `.shadow` shows only the shadows that fall on it.
- With `lit: false` it has exactly its color and casts no shadow: for data, and for a lamp around a light.
- **A flat shape is there only from its front**, for the eye, the pointer and the light. So one looks into a room through its walls, and they don't darken it. `both_sides` changes that.
- **A material is only numbers.** So it can move, be compared, be a choice in `Segments`, and be the result of a function. A picture belongs to the `Mesh`: a shader can't have one in a `Material` (tried).

**`surface`** says what the material is at each place. It gets a `Surface`: `at`, `normal` and `eye`, toward the camera, in the thing; `scene_at`; `time` since the thing came; and `material`, which is what `material:`, `picture:` or the file say there. So `s => s.material.with(color: …)` changes only the color.

- It has the limits of `pixel`, and at first reads no pictures of its own. If it reads `time`, it is painted in every frame.
- Whether one sees through it, `lit`, `both_sides` and its shadow are those of `material:`, which a card has to know before. A press hits the shape, whatever the function says.

**Light.** `.studio`, `.sky(sun: float3)` and `.even(color)` light from all sides, and **each brings a lamp with soft shadows**. An `Environment` has `strength: 1` and `lamp: 1`, and with `visible: true` it is seen behind everything. A `Light` is a `.sun`, a `.point(reach:)` or a `.spot(angle:, reach:)`. `reach` is the distance at which a white thing is white. `.point(reach: 9, fades: false)` is as strong everywhere, which a drawing of the planets needs.

**Models.** `asset("chair.glb")` is a `ModelData`. It has `clips` (each with its length), `materials` and `parts` by their names in the file, `size: float3` and `triangles`. The checker reads the file, so a broken one, or a name that isn't in it, is an error of the build. `await ModelData.read(bytes)` is for files that people bring, and gives a `Result` whose error has a `message`.

- `colors` changes the color of a material and leaves its pictures. `materials` replaces it.
- `clip` runs again and again. **`poses` holds clips at a moment**, from 0, the beginning, to 1, the end, several at once.
- The models that a scene begins with appear together, and later ones when they are there. One that can't be loaded is missing, and the log says why. The camera knows the size of an asset before.

## Motion

- Of [`Motions`](motion.md#1-a-motion-for-each-part), `place` moves `at`, angles, `scale` and `poses`, and for a scene its camera; `size` the numbers of a shape, and those that a `surface` reads; `color` those of a material, `colors`, the color of a light, and `strength` and `lamp`. All else of an environment changes at once, and `clip` is faded.
- The camera goes around the shorter way, to the nearest 360deg. What it becomes while `camera_change` is handled is shown at once.
- In `enter`, `exit` and `loop`, `rotate` is `turn`. Offsets in px, `shared` and `collapse` are errors at a thing. Once `loop` is built, a shape of the fifth program has `loop: Loop(rotate: [0deg, 360deg], motion: linear(60s))`.
- With less motion, and in tests without `motion: true`, everything is at its end at once, clips stand at their beginning, and `time` is 0s.

## Events

**`on click(hit)`**, and likewise `double_click`, `long_press` and `context_menu`, bring a `Hit`: `at` and `normal` in the thing that has the handler, so a `Pin(at: hit.at)` in it stands there; `scene_at`; and `pointer`, which is what flat views get.

**`on drag(d)`** brings a `Drag3D`. All its places keep what was taken under the pointer, and count as the `at` of the thing does, also in a `Group` that is turned:

| `on drag(d) => at = …` | |
| --- | --- |
| `d.place` | It stays on its level: a chair on the floor |
| `d.across(normal)` | It stays in the plane at a right angle to this: a picture on a wall, or with `camera.toward` the plane that one sees |
| `d.along(way)` | It stays on a line: a drawer |
| `d.over?.at ?? at` | It lies on what is behind it: a marker on hills, a cup on tables. Past the thing itself, and past what is `inert` |

`d.phase` and `d.pointer`, a `Drag`, are what flat views get.

- `hover`, `key`, `focus`, `blur`, `appear`, `disappear`, `increment` and `decrement` are as always. `wheel`, `resize`, `drop`, `pointer_down` and the like, and gestures are for the scene. `when hovered { set material = … }` works as in flat views.
- The nearest thing has an event first, then what is around it, the scene, and the views around that. A press that becomes a drag turns the scene and is no click.
- Each thing with `on click` is a stop for Tab. A `Group` with `focus_group: .both` makes one stop of many, whose arrows go by place in the picture. The one that has the focus has a ring around the box of its picture.

## Everywhere

- **Screen readers.** A scene is an image with its `label`. If people can turn it, or something in it can be used or has a `label`, it is a group. A thing with `on click` is a button and needs a name: a `label`, or a text in a pin. With only a `label` it is an image. Without either it is skipped, but not what is in it. The order is that of the program, also for what the camera doesn't see.
- **Terminals** show the picture as for an `Image`, at most 10 a second, with each `Pin` in cells above it.
- **Tests** find things, parts and pins by role and label. `click`, `hover` and `drag` go to a point where the thing can really be hit. `matches_picture` paints on the processor, which gives the same everywhere.
- **Painting.** On a card in every frame that needs it. On the processor beside the program, with fewer pixels while something moves. Without a change, or out of sight, nothing is painted.
- **Size.** A program without a scene has nothing of all this. The scene takes 77 kB, the painter for the processor 189, the one for cards 61, and models 218 (README, `opt-level = "s"`). Without a `Model` there are no models in it, and with `optimize = .size` no painter for cards. On a page, a scene that nobody can turn takes 7.1 kB of JavaScript and one with a camera and clicks 10.4, compressed with Brotli, and another 1.7 kB beside WebAssembly. That is 154 kB, or 236 with a `Model`, and a page loads it when the first scene comes into sight.

**Not at first:** environments from a picture, particles, tubes, extruded outlines, `on drop` with a place, an outline around what is chosen, a view while a model is loaded, a function from a place to a point, relief maps, flat views on a surface, haze, physics.

# For those who build it

The [report](../work/local/space.md) has what the renderer lacks and the lines of the compiler that change. Beside it is [the library](../work/local/space-scene3d.mos), written out.

## The library

- `Scene3D` is written in Mosaic around a built-in view, as `TextField` is around `TextInput`. So hands, their numbers, "Turn" and the distance of the camera are the same on every target. The built-in view gets angles, a middle and a distance, and tells how large the picture is and what is in it: an upright cylinder around everything. The distance is the smallest one that shows it from all sides (compared in 1,000 cases), so turning doesn't change it.
- `label`, `role`, `animate`, `background` and `on click` of a scene belong to the built-in view. "Turn" lies behind all things and is as large as the scene, so a press beside them gives it the keyboard.
- The gesture claims a press one `pointer_move` after its threshold, so things with `on drag`, controls in a `Pin` and the page come first.
- `mosaic_space`, a new crate, keeps the tree of things, says which of their numbers move, and gives pictures, hits, pins and boxes. The motion itself is that of `mosaic_scene`, as for flat views: one clock, one order, and `enter`, `exit` and `reduced_motion` without a second version of each. It needs only `mosaic_3d` and `mosaic_abi`. `mosaic_scene` keeps handlers, focus and roles, and knows it by a trait. The interpreter and `mosaic_rt` use both, and pages `mosaic_space` as WebAssembly, in `mosaic_stage`. How numbers move is in `mosaic_motion`, which `mosaic_scene` and `mosaic_stage` share.

## A picture

- **A picture belongs together with its pins, boxes and hits.** All of them change when a new picture is shown, and not before. Tests, `tree` and `render` wait for it.
- In this order: each part gets the value of its motion, then the camera its place, from its middle and its distance, then pins their points. A distance moves by its logarithm. When `follow` changes, only the way from one thing to the other is animated, so the camera doesn't run after them. Its turn is made from its two angles, so looking straight down is no special case.
- A picture covers the scene inside of its border, also under `pad`.
- On the processor, `LOW` with about 300,000 pixels while something moves, then `MEDIUM`, with at most half of the threads. What never ends gets 10 pictures a second. 960 by 600 px take 71 to 166 ms with four threads (README). In tests always `MEDIUM`. As built: every change is painted `LOW` first, and `MEDIUM` once nothing was asked for in 120 ms. So nobody has to know whether something moves. A picture that was begun `LOW` is always finished, or something that changes in every frame would never be seen.
- On a card, all scenes of a device share one canvas, which grows in steps of 256 px. Today there is one for each size, for 120 frames: 8 GB while somebody resizes a scene of 1920 by 1080 px (computed). A picture is freed a second after it went out of sight, and equal environments are kept once.
- A mesh is kept once for each shape. Boxes without round edges, balls, cylinders and rods are one mesh with three scales, and small ones have fewer corners. 1,728 atoms of a crystal with a mesh for each length of a rod are 9,506 calls and 147 MB, and with one mesh 2 calls and 3.3 MB (tried).

## Hits and pins

- **Where a thing is pressed** by a key, a screen reader or a test: at the point nearest to its middle, of 16 by 16 in the box of its picture, where it is really hit. If there is none, at its `origin`. A press on a control in a `Pin` is for the things around it a hit at the place of the pin.
- **A pin is hidden** if something opaque is nearer to the camera by more than 1 % of the distance. For a closed shape one asks from the place toward the camera, so it doesn't hide what is inside of it. `inert` doesn't matter. Hidden pins stay in the tree for screen readers and tests.
- Pins are painted from far to near, those with `in_front` last. Each is a root of the layout with the content box as its limit, and is cut only with `clip`.
- `over` is what is met where the thing's `at` was seen, moved as far as the pointer. Places toward the horizon stop at ten times the distance.
- Nothing in space is mirrored where one writes from right to left: neither places nor hands nor the arrows in a scene.

## Changes of the language

The specification has the sentences for what is built: chapter 21 about things in space, and what the others need to say. Those for the rest are proposed as [a patch](../work/local/space-spec.patch).

| | Change | Chapter |
| --- | --- | --- |
| 1 | `ScenePart`: a second kind of view, with its own list of arguments. A component is what its outermost view is, and all branches must agree. This is known before any body is checked | 8, 9, appendix B |
| 2 | Events of the pointer on things bring one value of their own, a `Hit` or a `Drag3D` | 13 |
| 3 | Hit testing asks the pins of a scene, then the thing that a ray meets first, and then the scene | 13 |
| 4 | `asset("….glb")` is a `ModelData`, and names in `clip`, `poses`, `colors`, `materials` and `ModelPart` are compared with it | `language.md` |
| 5 | The function for `surface` is written there or has a name, and has the limits of `pixel` | 11 |
| 6 | What `animate`, `enter`, `exit` and `loop` do with things | 9 |
| 7 | A scene without a size is 320 by 240 px. `self.width`, `self.height` and `on resize` of a thing are errors | 11, 14 |
| 8 | Roles of a scene and of things, and where a test presses them | 19 |
| 9 | `style.literal` leaves out the `color` of a `Light`. Materials never had it (tried) | 10 |

There is no new syntax. Needed and decided already: `camera_change != none` and defaults in the cases of enums ([additions](additions.md) 19, L 7 and no. 70), both on the branch `language-3`; what in a `Pin` lets presses through is `hit: .children` (20, no. 146).

**Messages.** `space.outside` and `space.flat`: a thing among flat views, and the other way around, with `Pin(at: …) { … }` as the fix, also for a string. Two things as the root of a component get `Group { … }`. `space.mixed`: one branch shows a thing, another a flat view. `space.argument`: a flat argument on a thing, or a word of another library, with ours for it: `at` for `offset_x` and `position`, `turn` for `rotate` and `rotation`, the shape for `width` and `size`, `material` for `background` and `color`, `glow` for `emissive`, `bind camera` for `OrbitControls`. `space.px`: a length in px where a place is meant. It says that `d.place` is the place, and never offers to divide by `1px`. `space.surface`: the function is a value of the program, so nobody can translate it, or it sets what the card has to know before. `model.name`: "`chair.glb` has no material `Fabrik`. It has `Fabric` and `Oak`".

## Steps

After each one everything works. `mosaic_` is left out of the names of crates.

| | What | Crates | Then these work |
| --- | --- | --- | --- |
| 1 | A thin way through everything: kinds of views, the module, `Scene3D` with a camera that stands still, `Group` and `Mesh`, painted on the processor | `std`, `abi`, `ir`, `check`, `space` (new), `scene`, `interp` | A chart without words, in tests |
| 2 | What the renderer lacks for 3 and 4. It can be built beside the first | `3d` | Its own tests |
| 3 | The rest of the library with all messages, lights and motion, painted beside the program | `std`, `check`, `lsp`, `layout`, `space`, `scene`, `paint`, `interp`, `preview`, `tools`, `prove` | The page |
| 4 | Hits, pins, hands, focus, screen readers, tests | `std`, `space`, `scene`, `interp`, `tools`, `play` | The chart and the game |
| 5 | Models, clips, poses and parts | `std`, `3d`, `check`, `space`, `scene`, `interp` | The product and the preview |
| 6 | The card (built another way, see [the report](../work/local/scenes.md)). It can be built beside the fifth | `gpu`, `paint`, `space`, `scene` | All of these in a window at full speed |
| 7 | Lines (built, see [the report](../work/local/scene-lines.md)), then land, then `surface` | `std`, `3d`, `space`, `shader`, `check`, `interp` | The map |
| 8 | Native programs (built, see [the report](../work/local/scenes.md)), pages (built, see [the report](../work/local/page-scenes.md)) and terminals | `rt`, `js`, `stage`, `tui` | What the generators need |

**`mosaic_c` needs** the values above as structs, a hit and a drag for `mos_event`, a call at the start of programs with a scene, and for each `surface` a pointer to the function, its two texts and its numbers, as for `pixel`. Native programs have no `pixel` yet, so until then a `surface` is an error of the build there. **`mosaic_js` has** the renderer as WebAssembly, the crate `mosaic_stage`, which a page loads when its first scene comes into sight. There is one WebGL context for all scenes. Each thing is an element, and those with a name have a box around their picture. Pins are moved with `transform`.

**To be tried:** how strong each lamp is, "Turn" with real screen readers, how many triangles a file may have, and how many balls turn smoothly on the web.
