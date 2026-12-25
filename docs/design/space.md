# `Scene3D`: things in space

This replaces the sketch in [`gpu.md`](gpu.md#3-3d). **Everything here is designed, and nothing is built**, except for the renderer, [`mosaic_3d`](../../crates/mosaic_3d/README.md).

"Tried" means: with declarations of this library whose views show boxes, today's `mosaic check` accepts the six programs, apart from the [changes](#changes-of-the-language) 1 and 4. In the interpreter five of the six tests pass, without pictures. The other one stops where the chair has to turn.

## Six programs

In the first, `bind` lets people move the camera. In the second, the handler sets limits. In the third, the land and its material are functions, and the marker follows the hills without any geometry. The fourth is one large button, so a finger, Enter and a screen reader can all play it.

```mosaic
//! A chair to turn around, in three fabrics, with notes on its parts.

struct Fabric { name: string, dye: Color }
struct Part { name: string, at: float3, text: string }

const fabrics = [Fabric("Sand", #cdb592), Fabric("Moss", #66754b), Fabric("Night", #2b3348)]
const parts = [
  Part("Joints", float3(0.31, 0.58, -0.22), "Glued without a screw."),
  Part("Seat", float3(0, 0.44, 0.12), "The cover comes off for washing."),
  Part("Feet", float3(-0.29, 0.03, 0.27), "Felt, for floors that scratch."),
]

export component ChairPage {
  event order?(fabric: string)
  state fabric = fabrics[0]
  state shown: Part? = none
  state camera = Camera(turn: 35deg)

  func show(part: Part?) {
    shown = part
    camera = camera.with(look_at: part?.at, zoom: if part == none { 1.0 } else { 2.2 })
  }

  Page(title: "Lounge chair") {
    Scene3D(
      "A chair with a cover in ${fabric.name}",
      camera: bind camera,
      animate: motion.settle,
      height: 480px,
    ) {
      Model(asset("chair.glb"), colors: ["Fabric": fabric.dye], animate: motion.quick) {
        for part in parts key part.name {
          Pin(at: part.at) {
            IconButton(icon: .plus, label: part.name, active: part == shown, on click => show(part))
          }
        }
      }
      Mesh(.disc(1.4), material: .shadow)
    }
    if let part = shown {
      Callout(title: part.name, text: part.text) {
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
        on drag(over) => if let place = over { marked = place.scene_at },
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
    camera: Camera(turn: 45deg, tilt: 30deg, look_at: float3(0, tower.count, 0), distance: 26),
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

export component Landing {
  event start()
  state lean = 0.0

  Box(
    width: .fill,
    height: .fill,
    on pointer_move(p) => lean = p.position.x / max(p.view_size.width, 1px) - 0.5,
  ) {
    Scene3D(
      .decorative,
      camera: Camera(turn: if reduced_motion { 0deg } else { 10deg * lean }, distance: 9),
      animate: motion.page,
      opacity: 60%,
    ) {
      Turning(.ring(1.3, 0.38), at: float3(-3.6, 1.3, -1), tint: color.data_1)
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

export component App {
  state file: (string, Bytes)? = none

  if let (name, data) = file {
    Preview(name: name, data: data, on close => file = none)
  } else {
    DropZone(
      title: "Drop a model here",
      text: "A file that ends in .glb",
      on files(items) => if let .file(name, data) = items.first { file = (name, data) },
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
          Select(label: "Clip", options: model.clips.map(c => c.name), name: c => c, value: bind clip)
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

A `Scene3D` is a flat view that holds **things**, and a `Pin` is a thing that holds flat views. **A component is what its outermost view is**, so `Bar` takes `at` without declaring it. A slot for things has the type `ScenePart`, as one for parts of a text has the type `TextPart` ([additions](additions.md) 19, no. 65): one rule, to be built once.

| View | Its own properties, the first one without its name |
| --- | --- |
| `Scene3D` | `label: Label`, `camera: Camera = Camera()`, `environment: Environment = .studio`, `wheel_zooms: bool = false`, `event camera_change?(camera: Camera)` |
| `Mesh` | `shape: Shape`, `material: Material = Material()`, `picture: image?` (multiplied with the color), `surface: ((Surface) -> Material)?`, `origin: Align?` |
| `Model` | `data: ModelData`, `colors: Map<string, Color> = [:]`, `clip: string?`, `clip_time: Duration?`, `surface`, `origin` |
| `Light` | `kind: LightKind = .sun`, `look_at: float3 = .zero`, `color: Color = .white`, `shadows: bool = true` |
| `Pin` | `origin: Align = .center`, `in_front: bool = false` |
| `Group`, and every thing | `at: float3 = .zero`, `turn tilt roll: deg = 0deg`, `scale: float = 1`, `opacity`, `cursor`, `animate`, `enter`, `exit`, `loop`, all of meaning and focus such as `label`, `role`, `inert` and `focus_group`, and [events](#events). `Light` and `Pin` have no angles, `scale` or events |

- What is in a `Mesh`, `Model` or `Group` moves, turns, grows and fades with it.
- **`origin`** is the point that lies at `at` and stays there when it turns or grows. `.bottom` stands on it. `none` is the middle, for land its ground, and for a model what the file says. `.start` is always the left side, also where one writes from right to left.
- A `Pin` keeps its own size and faces the viewer. Behind something it is neither seen nor pressed, unless `in_front` is set or it has the focus.
- A scene without a size counts as 320 by 240 px. Things are fitted into the content box, so `pad` is room for names.
- Many equal things are a `for`. The renderer paints them with one call, and prepares 1,024 boxes in 0.2 ms and 10,000 in 4 (README).

## Places and angles

- A place is a `float3`: X to the right, Y up, Z toward the viewer. **There is no unit**, because a chart counts months and a map kilometers. In files, 1 is a meter.
- `turn: 90deg` turns the front to the right side, `tilt: 90deg` raises it until it looks up, and `roll` goes clockwise as seen from the front. `roll` comes first and `turn` last; another order is a `Group` in a `Group`. These are the angles of the camera too, and plain numbers, so 0deg to 360deg is a whole round.
- `float3` gets `cross`, and the `turn` and `tilt` of a direction: `turn: (goal - at).turn` looks at the goal.

## The camera

`Camera(turn: 0deg, tilt: 15deg, zoom: 1, look_at: none, distance: none, angle: 40deg, parallel: false)`

- `turn` and `tilt` say how far it has gone around what it looks at: 90deg is the right side, or straight above. `zoom: 2` is half as far away. `angle` is what it sees along the shorter side, and `parallel` shows everything in the scale of the middle. `Camera.from(place, look_at: …)` makes one from two places.
- **It is a value and not a thing**, against the sketch: there is exactly one, and it can be bound, compared and tested. So can `environment`.
- Without `look_at` it looks at the middle of everything. Without `distance` it is **as near as shows everything** at `zoom: 1`. For an upright cylinder around everything, with the radius `r` and the height `h`, the half angles `α` across and `β` upright, and `c` and `s` each 1 or −1, it is the largest of `r·√(1/tan²α + cos²tilt) + h/2·|sin tilt|` and `|s·h/2·cos tilt − c·r·sin tilt| / tan β + c·r·cos tilt + s·h/2·sin tilt`. That is the smallest one that shows it (compared in 1,000 cases), and turning doesn't change it. Lights, pins, `.shadow` and motion on its way don't count.

**Hands.** With a handler for `camera_change`, which `bind` is, the scene asks for another camera, and shows the one that it is given:

- **Mouse and one finger** turn and tilt. A finger that goes up or down scrolls the page if it can. **Two fingers** go nearer, farther and around.
- **The wheel** goes nearer and farther with Control or Command, and alone only with `wheel_zooms`, because pages have to scroll.
- **Keys:** a stop for Tab called "Turn", with the role `.slider`. Arrows turn by 15deg, `+` and `-` go nearer and farther. It is a view of its own, because a handler around a `focus_group` would take its arrow keys.

`Scene3D` is written in Mosaic around a built-in view that isn't exported, as `TextField` is around `TextInput`, so hands are the same on every target. Its gesture claims a press one `pointer_move` after its threshold, so things with `on drag`, controls in a `Pin` and the page come first.

## Shapes, materials, light, models

**`Shape`** has `.box(width, height, depth, radius: 0)`, `.sphere(radius)`, `.cylinder(radius, height)`, `.cone(radius, height)`, `.capsule(radius, height)`; lying flat `.plane(width, depth)`, `.disc(radius)` and `.ring(radius, thickness)`; standing `.panel(width, height)`; `.heights(values: image, width, depth, height)` for a picture of `image.values`; and `.triangles(points, corners)`. `Shape.land(width:, depth:, steps: 128, height:)` makes `.heights` from a function. Sizes belong to the shape, and `scale` is one number, so round edges stay round.

`Material(color: .white, roughness: 0.5, metal: 0, coat: 0, glow: .black, cover: .auto, lit: true, both_sides: false)`

- Where `color` isn't opaque, one sees through it. `roughness` goes from 0, a mirror, to 1, chalk; `50%` fits too. `coat` is a clear layer on top. With `lit: false` it has exactly its color, for data. `cover` is `.auto`, `.glass`, where light takes the color on its way through, or `.shadow`, which shows only the shadows on it. `.glass(color)` and `.shadow` are ready to use.
- **A material is only numbers.** So it can move, be compared, be a choice in `Segments`, and be the result of a function. A picture belongs to the `Mesh`: a shader can't have one in a `Material` (tried).

**`surface`** says what the material is at each place. It gets a `Surface`: `at`, `scene_at`, `normal` and `uv` as in a [`Hit`](#events), `eye` toward the camera, `time` since the thing came, and `material`, which is what `material:`, `picture:` or the file say there. `surface: s => s.material.with(color: …)` changes only the color.

- It has the limits of `pixel`. Two such functions translate today inside of one (tried).
- `cover`, `lit`, `both_sides` and the shadow that it casts are those of `material:`, which a card has to know before. It isn't a field of `Material`, because values with a function in them can't be compared.
- Only a function that reads `time` is painted in every frame.

**Light.** `.studio`, `.sky(sun: float3)` and `.even(color)` light from all sides, and **each brings a lamp with soft shadows**. An `Environment` has `strength: 1`, `lamp: 1`, and `visible: false`, or it is seen behind everything. A `Light` is a `.sun`, a `.point(reach:)` or a `.spot(angle:, reach:)`. `reach` is the distance at which a white thing is white. The renderer's strength is 3.14 for a sun, and 3.14 times the square of `reach`.

**Models.** `asset("chair.glb")` is a `ModelData`. It has `clips` (`name`, `length`), `materials` (names), `size: float3` and `triangles`. The checker reads the file, so a broken one, or a name in `clip` or `colors` that isn't in it, is an error of the build. `await ModelData.read(bytes)` is for files that people bring, and gives a `Result` whose error has a `message`. `colors` replaces the color of a material, and its pictures stay. A model that isn't loaded yet isn't there.

## Motion

- Of [`Motions`](motion.md#1-a-motion-for-each-part), `place` moves `at`, angles, `scale`, `clip` and `clip_time`, and for a scene its camera; `size` the numbers of a shape, and those that a `surface` reads; `color` those of a material, `colors` and the color of a light.
- In `enter`, `exit` and `loop`, `rotate` is `turn`. Offsets in px and `shared` are errors. Once `loop` is built, a shape of the fifth program has `loop: Loop(rotate: [0deg, 360deg], motion: linear(60s))`.
- A `clip` runs again and again, and another one is faded in during `animate`. `clip_time` shows one moment, so this is a door: `Model(door, clip: "Open", clip_time: if open { 1.2s } else { 0s }, animate: raw linear(1.2s))`.
- What `camera_change` stores is shown at once, without `animate`.
- With less motion and in tests, everything is at its end at once, clips stand at their beginning, and `time` is 0s.

## Events

- A `Hit` has `at` and `normal` in the thing that has the handler, `scene_at` in the scene, `uv` in a picture on it, and the `part` of a model.
- **Events of the pointer bring the `Hit` first, and then what flat views get**: `on click(hit, p)`. In `on drag(over, d)` it is what lies under the pointer besides the thing itself, or `none`.
- `hover`, `key`, `focus`, `blur`, `appear`, `disappear`, `increment` and `decrement` are as always. `wheel`, `resize`, `drop` and gestures are for the scene.
- The nearest thing has an event first, then what is around it, the scene, and the views around that. A press that becomes a drag turns the scene and is no click. With Enter or a screen reader, it is the middle of what can be seen.

## Everywhere

- **Screen readers.** A scene is an image with its `label`, and a group if something in it can be used or has a name. A thing with `on click` is a button and needs a `label`. One without either is skipped, but not what is in it. The order is that of the program, also for what the camera doesn't see. Its box is around its picture.
- **Terminals** show the picture as for an `Image`, at most 10 a second, with each `Pin` in cells above it.
- **Tests** need nothing new. `click`, `hover` and `drag` take the point nearest to the middle, of 16 by 16, where the thing is really hit. `matches_picture` paints on the processor with `MEDIUM`, which is the same everywhere.
- **Painting.** On a card into a texture before the frame. On the processor beside the program, because 960 by 600 px take 71 to 166 ms with four threads (README): `LOW` with half the pixels while something moves, then `MEDIUM`. Without a change, or out of sight, nothing is painted.
- **Size.** A program without a scene has nothing of it. The scene takes 77 kB, the painter for the processor 189, the one for cards 61, and models 218 (README, `opt-level = "s"`). Without a `Model` there are no models in it, and with `optimize = .size` no painter for cards.

## Changes of the language

| | Change | Chapter |
| --- | --- | --- |
| 1 | `ScenePart`: a second kind of view, with its own arguments. A component is what its outermost view is, and all branches must agree | 8 Properties and slots, 9 Built-in views, Universal arguments, appendix B |
| 2 | Events of the pointer on things bring a `Hit` first | 13 Events |
| 3 | Hit testing asks the pins of a scene, then the thing that a ray meets first, and then the box of the scene | 13 Hit testing |
| 4 | `asset("….glb")` is a `ModelData`, and names in `clip` and `colors` are compared with it. The table in [additions](additions.md) 15 says `Bytes` | `language.md`; `asset` isn't in the specification yet |
| 5 | The function for `surface` is written there or has a name, and has the limits of `pixel` | 11 Custom layouts and drawing |
| 6 | What `animate`, `enter`, `exit` and `loop` do with things | 9 Motion |
| 7 | A scene without a size is 320 by 240 px, and in space `.start` isn't mirrored | 11 Intrinsic sizes, Extents |
| 8 | Roles of a scene and of things | 19 The accessibility tree |
| 9 | `style.literal` leaves out the `color` of a `Light`. Materials never had it (tried) | 10 Literals |

There is no new syntax. Needed and decided already: `camera_change != none` (19, L 7), and defaults in the cases of enums (19, no. 70) for `.box`. Both are on the branch `language-3`. All else is library: 18 names in the prelude, which a program's own names hide.

**Messages.** `space.outside` and `space.flat`: a thing among flat views, and the other way around, with `Pin(at: …) { … }` as the fix. `space.mixed`: one branch shows a thing, another a flat view. `space.argument`: a flat argument on a thing, with the word for it, such as `turn` for `rotate`, `at` for `offset_x`, the shape for `width` and `material` for `background`. `space.surface`: the function is a value of the program, so nobody can translate it, or it sets `cover`, `lit` or `both_sides`. `model.name`: "`chair.glb` has no material `Fabrik`. It has `Fabric` and `Oak`".

## What the renderer lacks

In the order of the steps:

1. A public way from a place to a point and a depth in the picture, for pins, boxes and tests. `matrix` and `projection` are `pub(crate)`.
2. The box of one object, and the distance [above](#the-camera). `Camera::showing` depends on the direction.
3. Hits that pass over chosen objects (`inert`, what is dragged), with the place in the object.
4. The opacity of one object with all that is in it, without its inside showing through.
5. A material that shows only shadows.
6. A copy of the scene that another thread can paint, and a way to stop a picture.
7. Names of the materials of a model, and other colors for one without reading it again.
8. A limit for files: one of less than 1 kB took 25 seconds for 160 by 120 px (README).
9. A mesh from heights.
10. Functions as materials, in both painters. On the processor for a row of places at once.

## Steps

After each one everything works.

| | What | Crates, without `mosaic_` | Then these work |
| --- | --- | --- | --- |
| 1 | The library, `ScenePart`, `asset`, messages | `std`, `abi`, `ir`, `check`, `lsp`, `prove` | All six are checked, with completion and docs. Running one says that it can't be painted yet |
| 2 | 1 to 6 of the renderer | `3d` | Its own tests |
| 3 | Things, camera, light and motion, painted by the processor | `space` (new), `scene`, `paint`, `interp` | The page |
| 4 | Hits, pins, hands, focus, screen readers, tests | `std`, `scene`, `interp` | The chart and the game |
| 5 | Models and clips | `3d`, `check`, `space`, `interp` | The product and the preview |
| 6 | The card | `space`, `gpu`, `scene` | All of these in a window at full speed |
| 7 | `surface` and land | `shader`, `check`, `3d`, `interp` | The map |
| 8 | Native programs and terminals | `rt`, `tui` | What the generators need |

`mosaic_space` stands between `mosaic_scene` and `mosaic_3d`, and the interpreter and `mosaic_rt` both use it. `mosaic_scene` knows only a trait, as `Computed` in `mosaic_paint` does for shaders.

**`mosaic_c` needs** the values above as structs, `mos_hit`, a call at the start of programs with a scene, and for each `surface` a pointer to the function, its two texts and its numbers, as for `pixel`. **`mosaic_js` needs** the renderer as WebAssembly, loaded when the first scene comes into sight (size not measured), one WebGL context for all scenes, elements for pins, moved with `transform`, and hidden ones for things with a name.

**Not at first:** particles, lines and tubes, relief maps, whole materials for a model, panoramas, flat views on a surface, haze, physics. **To be tried:** how strong each lamp is, "Turn" with real screen readers, and how many triangles a file may have.
