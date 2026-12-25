# `Scene3D`: things in space

How a program shows things in space, and what has to change for it. It takes the place of the sketch in [`gpu.md`](gpu.md#3-3d), chapter 3. **Everything here is designed, and nothing is built**, except for the renderer, [`mosaic_3d`](../../crates/mosaic_3d/README.md).

"Tried" means: the library of this text was written down as declarations with empty bodies, and today's `mosaic check` accepts the six programs with it, apart from the [changes](#changes-of-the-language) 1 and 4. No picture has been painted with it yet.

## Six programs

**A product to turn around.** A model with notes at places in it, a fabric that changes, and a camera that people move.

```mosaic
//! A chair to turn around, in three fabrics, with notes on its parts.

struct Fabric { name: string, dye: Color }
struct Part { name: string, at: float3, text: string }

const fabrics = [Fabric("Sand", #cdb592), Fabric("Moss", #66754b), Fabric("Night", #2b3348)]
const parts = [
  Part("Joints", float3(0.31, 0.58, -0.22), "Glued without a screw. They hold 160 kg."),
  Part("Seat", float3(0, 0.44, 0.12), "Wool on a spring core. The cover comes off for washing."),
  Part("Feet", float3(-0.29, 0.03, 0.27), "Felt under oak, for floors that scratch."),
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

**A chart in space.** A component whose outermost view is a `Mesh` stands in a scene like one. Limits of the camera are a line in the handler.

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

**A map with hills.** The land is a function, and so is its material. The marker follows the hills without any geometry in the program.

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

**A small game.** The scene is one large button, so a finger, Enter and a screen reader can all play it.

```mosaic
//! Slabs slide over a tower. A press lets one go, and what sticks out is cut off.

/// Seen from above. Each is 1 high.
struct Slab {
  x: float = 0
  z: float = 0
  width: float = 6
  depth: float = 6

  /// The part of it that lies on another one.
  func on(below: Slab) -> Slab? {
    let (left, right) = overlap(x, width, below.x, below.width)
    let (back, front) = overlap(z, depth, below.z, below.depth)
    if right <= left || front <= back { return none }
    return Slab((left + right) / 2, (back + front) / 2, right - left, front - back)
  }
}

func overlap(a: float, long: float, b: float, other: float) -> (float, float) =
  (max(a - long / 2, b - other / 2), min(a + long / 2, b + other / 2))

export component Tower {
  consume clock
  state tower = [Slab()]
  /// Since the last press.
  state time = 0s
  state playing = false
  computed top = tower.last ?? Slab()
  computed way = 9 * (360deg * (time / 3s)).cos()
  /// The one that moves, along X and along Z in turn.
  computed sliding = if tower.count % 2 == 1 { top.with(x: top.x + way) } else { top.with(z: top.z + way) }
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
        .box(slab.width, 1, slab.depth),
        at: float3(slab.x, level, slab.z),
        material: Material(oklch(0.72, 0.13, level * 9 % 360), roughness: 0.7),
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

**A scene behind a page.** Once `loop` of [`motion.md`](motion.md#2-loops) is built, the last argument is `loop: Loop(rotate: [0deg, 360deg], motion: linear(60s))`.

```mosaic
//! The first page of a product. Behind its words, shapes turn slowly, and they lean a little toward the pointer.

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
      inert: true,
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

**A preview of a file.** The camera needs no numbers, although a model can be 2 mm or 2 km large.

```mosaic
//! Shows what is in a glTF file: drop it here, turn it around, and play its clips.

app ModelPreview {
  title = "Model preview"
  window Main(width: 960px, height: 640px) { App() }
}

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

A `Scene3D` is a flat view that holds **things**. A `Pin` is a thing that holds flat views. Nothing else leads from one to the other. **A component is what its outermost view is**: `Bar` is a thing, and takes `at` without declaring it. A slot for things has the type `ScenePart`, as one for parts of a text has the type `TextPart` ([additions](additions.md) 19, no. 65). It is the same rule, and should be built once.

| View | Its own properties, the first one without its name |
| --- | --- |
| `Scene3D` | `label: Label`, `camera: Camera = Camera()`, `environment: Environment = .studio`, `wheel_zooms: bool = false`, `event camera_change?(camera: Camera)` |
| `Mesh` | `shape: Shape`, `material: Material = Material()`, `picture: image?` (multiplied with the color), `surface: ((Surface) -> Material)?`, `origin: Align?` |
| `Model` | `data: ModelData`, `colors: Map<string, Color> = [:]`, `clip: string?`, `clip_time: Duration?`, `surface`, `origin` |
| `Group` | Only things in it |
| `Light` | `kind: LightKind = .sun`, `look_at: float3 = .zero`, `color: Color = .white`, `shadows: bool = true` |
| `Pin` | `origin: Align = .center`, `in_front: bool = false` |
| Every thing | `at: float3 = .zero`, `turn tilt roll: deg = 0deg`, `scale: float = 1`, `opacity`, `cursor`, `animate`, `enter`, `exit`, `loop`, all of meaning and focus such as `label`, `role`, `inert` and `focus_group`, and [events](#events). `mosaic docs ScenePart` lists them |

- What is in a `Mesh`, `Model` or `Group` has its place in it, and moves, turns, grows and fades with it.
- **`origin`** is the point that lies at `at` and stays there when it turns or grows. `.bottom` stands on it. `none` is the middle, for land its ground, and for a model what the file says.
- A `Pin` keeps its own size and faces the viewer. Behind something it is neither seen nor pressed, unless `in_front` is set or it has the focus.
- A scene without a size counts as 320 by 240 px. Things are fitted into the content box, so `pad` is room for names. Without a `background` one sees through it.
- Many equal things are a `for`. The renderer paints them with one call: 1,024 boxes take 0.2 ms, 10,000 take 3.7 ms (README).

## Numbers

- Places are `float3`: X to the right, Y up, Z toward the viewer. **There is no unit**, because a chart counts months and a map kilometers. In files, 1 is a meter.
- `turn: 90deg` turns the front to the right side, `tilt: 90deg` raises it until it looks up, and `roll` goes clockwise as seen from the front. `roll` comes first and `turn` last. Another order is a `Group` in a `Group`. They are plain angles, so they can be bound and compared, and 0deg to 360deg is a whole round. A type for turns could do none of this, and would be one more thing to learn.
- `float3` gets `cross`, and `turn` and `tilt` of a direction: `turn: (goal - at).turn` looks at the goal.

## The camera

| `Camera` | |
| --- | --- |
| `turn: deg = 0deg` | Around what it looks at. 90deg is the right side |
| `tilt: deg = 15deg` | 90deg looks down from straight above |
| `zoom: float = 1` | 2 is half as far away |
| `look_at: float3? = none` | `none` is the middle of everything |
| `distance: float? = none` | At `zoom: 1`. `none` is as near as shows everything, also if `look_at` is set |
| `angle: deg = 40deg`, `parallel: bool = false` | What it sees along the shorter side. Or far things are as large as near ones |

`Camera.from(place, look_at: …)` makes one from two places. A thing with the `turn` and `tilt` of the camera faces it.

**It is a value and not a thing**, against the sketch: there is always exactly one, and it can be bound, compared and tested. The same holds for `environment`.

**As near as shows everything.** Around everything stands an upright cylinder with the radius `r` and the height `h`. With the half angles `α` across and `β` upright, and `c` and `s` each 1 or −1, the distance is the largest of `r·√(1/tan²α + cos²tilt) + h/2·|sin tilt|` and `|s·h/2·cos tilt − c·r·sin tilt| / tan β + c·r·cos tilt + s·h/2·sin tilt`. That is the smallest one that shows the cylinder (compared with a search in 1,000 cases), and it never changes while turning. Lights, pins, `.shadow` and motion on its way don't count.

**Hands.** With a handler for `camera_change`, which `bind` is, the scene asks for another camera and shows the one that it is given:

| | |
| --- | --- |
| Mouse, one finger | Turns and tilts. A finger that goes up or down scrolls the page if it can |
| Two fingers | Nearer, farther and around |
| Wheel | With Control or Command nearer and farther, and alone only with `wheel_zooms`, because pages have to scroll |
| Keys | A stop for Tab called "Turn", with the role `.slider`: arrows by 15deg, `+` and `-` |

`Scene3D` is written in Mosaic around a built-in view that isn't exported, as `TextField` is around `TextInput`. So hands are the same on every target. Its gesture claims a press one `pointer_move` after its threshold, so that things with `on drag`, controls in a `Pin` and the page come first. "Turn" is a view of its own, because a handler around a `focus_group` would take its arrow keys.

## Shapes, materials, light

**`Shape`**: `.box(width, height, depth, radius: 0)`, `.sphere(radius)`, `.cylinder(radius, height)`, `.cone(radius, height)`, `.capsule(radius, height)`; lying flat `.plane(width, depth)`, `.disc(radius)` and `.ring(radius, thickness)`; standing `.panel(width, height)`; `.heights(values: image, width, depth, height)` for a picture of `image.values`; `.triangles(points, corners)`. `Shape.land(width:, depth:, steps: 128, height:)` is a function in Mosaic that makes `.heights` from a function. Sizes belong to the shape and `scale` is one number, so round edges stay round.

| `Material` | |
| --- | --- |
| `color: Color = .white` | Where it isn't opaque, one sees through it |
| `roughness: float = 0.5` | 0 is a mirror and 1 is chalk. `50%` fits too |
| `metal: float = 0`, `coat: float = 0` | How much of it is metal, and a clear layer on top |
| `glow: Color = .black` | Light of its own |
| `cover: Cover = .auto` | `.glass` lets light take the color on its way through. `.shadow` shows only the shadows on it |
| `lit: bool = true`, `both_sides: bool = false` | `lit: false` is exactly its color, for data |

`.glass(color)` and `.shadow` are ready to use. **A material is only numbers.** So it can move, be compared, be a choice in `Segments`, and be the result of a function. A picture belongs to the `Mesh`: with one in `Material`, the shader is refused (tried).

**`surface`** says what the material is at each place. It gets a `Surface`: `at`, `scene_at`, `normal` and `uv` as in a [`Hit`](#events), `eye` toward the camera, `time` since the thing came, and `material`, which is what `material:`, `picture:` or the file say there. `surface: s => s.material.with(color: …)` changes only the color.

- It has the limits of `pixel`, and nothing else is new. With these structs, two such functions already translate when a `pixel` calls them (tried).
- `cover`, `lit`, `both_sides` and the shadow that it casts are those of `material:`, which the card has to know before.
- It isn't a field of `Material`, because values with a function in them can't be compared.
- Only a function that reads `time` is painted in every frame.

**Light.** `.studio`, `.sky(sun: float3)` and `.even(color)` light from all sides, and **each brings a lamp with soft shadows**, so no program above needs a `Light`. `Environment` has `strength: 1`, `lamp: 1` and `visible: false`, which shows it behind everything. `Light` adds `.sun`, `.point(reach:)` or `.spot(angle:, reach:)`. `reach` is the distance at which a white thing is white: a length that one can see. The renderer's strength is its square, and 3.14 for a sun.

## Models

`asset("chair.glb")` is a `ModelData`, as an icon is an `IconData`. It has `clips` (`name`, `length`), `materials` (names), `size: float3` and `triangles`. The checker reads the file, so a broken one, and a name in `clip` or `colors` that isn't in it, are errors of the build. `await ModelData.read(bytes)` is for files that people bring, and gives a `Result` whose error has a `message`. `colors` takes the place of the color of a material, and its pictures stay. A model that isn't loaded yet isn't there.

## Motion

| Part of [`Motions`](motion.md#1-a-motion-for-each-part) | Moves |
| --- | --- |
| `place` | `at`, angles, `scale`, `clip`, `clip_time`, and the camera with the `animate` of the scene |
| `size` | The numbers of a shape, and those that a `surface` reads |
| `color`, `opacity` | Numbers and colors of a material, `colors`, the color of a light; `opacity` |

- In `enter`, `exit` and `loop`, `rotate` is `turn`. Offsets in px and `shared` are errors.
- A `clip` runs again and again. Another one is faded in during `animate`. `clip_time` shows one moment, so this is a door: `Model(door, clip: "Open", clip_time: if open { 1.2s } else { 0s }, animate: raw linear(1.2s))`.
- What `camera_change` stores is shown at once, so the picture doesn't lag behind the finger.
- With less motion and in tests, everything is at its end at once, clips stand at their beginning, and `time` is 0s.

## Events

| `Hit` | |
| --- | --- |
| `at: float3`, `normal: float3` | In the thing that has the handler: something in it with this `at` is there |
| `scene_at: float3` | In the scene, as `window_position` is in the window |
| `uv: float2`, `part: string` | The place in a picture on it, and the part of a model |

- **Events of the pointer bring the `Hit` first, and then what flat views get**: `on click(hit, p)`. In `on drag(over, d)` it is what lies under the pointer besides the thing itself, or `none`.
- `hover`, `key`, `focus`, `blur`, `appear`, `disappear`, `increment` and `decrement` are as always. `wheel`, `resize`, `drop` and gestures are for the scene.
- The nearest thing has an event first, then what is around it, the scene, and the views around that. `inert` lets it through. A press that becomes a drag turns the scene and is no click.
- With Enter or a screen reader, the place is the middle of what can be seen of the thing.

## Everywhere

| | |
| --- | --- |
| **Screen readers** | A scene is an image with its `label`, and a group if something in it can be used or has a name. A thing with `on click` is a button and needs a `label`. One without either is skipped, but not what is in it. The order is that of the program, also for what the camera doesn't see. The box is the one around its picture |
| **Terminal** | The picture as for an `Image`, at most 10 a second, with each `Pin` in cells above it. Keys and mouse work |
| **Tests** | Nothing new. `find` finds things by role and label. `click`, `hover` and `drag` take the point nearest to the middle, of 16 by 16, where the thing is really hit. `matches_picture` paints on the processor with `MEDIUM`, which is the same everywhere |
| **Painting** | On a card into a texture before the frame. On the processor beside the program, because 960 by 600 px take 71 to 166 ms (README): `LOW` with half the pixels while something moves, then `MEDIUM`. Nothing is painted again without a change, or out of sight |
| **Size** | A program without a scene has nothing of it. With one: the scene 77 kB, the painter for the processor 189, the one for cards 61, models 218 (README, `opt-level = "s"`). Without a `Model` there is no reader for files, and with `optimize = .size` no painter for cards |

## Changes of the language

There is no new syntax.

| | Change | Chapter |
| --- | --- | --- |
| 1 | `ScenePart`: a second kind of view, with its own list of arguments. A component is what its outermost view is, and all branches must agree | 8 Properties and slots, 9 Built-in views, Universal arguments, B |
| 2 | Events of the pointer on things bring a `Hit` first | 13 Events |
| 3 | Between the children of a view and its box, hit testing asks the pins of a scene, and then the thing that a ray meets first | 13 Hit testing |
| 4 | `asset("….glb")` is a `ModelData`. The table in [additions](additions.md) 15 says `Bytes` | 5 Constant expressions |
| 5 | Names in `clip` and `colors` are compared with the file of an `asset` | 5 Constant expressions |
| 6 | The function for `surface` is written there or has a name, and has the limits of `pixel` | 11 Custom layouts and drawing |
| 7 | What `animate`, `enter`, `exit` and `loop` do with things | 9 Motion |
| 8 | A scene without a size is 320 by 240 px | 11 Intrinsic sizes |
| 9 | Roles of a scene and of things | 8 Semantics |
| 10 | `style.literal` leaves out the `color` of a `Light`. Materials never had the rule | 10 Literals |

Needed and decided already: `camera_change != none` (19, L 7) and defaults in the cases of enums (19, no. 70), for `.box`. Both are on the branch `language-3`. Everything else is library: 18 names in the prelude, which a program's own names hide.

| Message | When |
| --- | --- |
| `space.outside` | "A `Mesh` stands in a `Scene3D`" |
| `space.flat` | "A `Text` is flat. `Pin(at: …) { … }` shows it at a place", with the fix |
| `space.mixed` | One branch shows a thing, another a flat view |
| `space.argument` | A flat argument on a thing, with the word for it: `rotate` and `turn`, `offset_x` and `at`, `width` and the shape, `background` and `material` |
| `space.surface` | The function is a value of the program, so nobody can translate it |
| `model.name` | "`chair.glb` has no material `Fabrik`. It has `Fabric` and `Oak`" |

## What the renderer lacks

In the order in which the steps need it:

1. A public way from a place to a point and a depth in the picture, for pins, boxes and tests. `matrix` and `projection` are `pub(crate)`.
2. The box of one object, and the distance [above](#the-camera). `Camera::showing` depends on the direction.
3. Hits that pass over chosen objects (`inert`, what is dragged), with the place in the object.
4. The opacity of one object with all that is in it, without its inside showing through.
5. A material that shows only shadows.
6. A copy of the scene that another thread can paint, and a way to stop a picture.
7. Names of the materials of a model, and other colors for one without reading it again.
8. A limit for files: one of less than 1 kB took 25 seconds to paint.
9. A mesh from heights.
10. Functions as materials, in both painters. On the processor for a row of places at once.

## Steps

After each one everything works.

| | What | Crates | Then these work |
| --- | --- | --- | --- |
| 1 | The library, `ScenePart`, `asset`, messages | `std`, `mosaic_abi`, `mosaic_ir`, `mosaic_check`, `mosaic_lsp` | All six are checked, with completion and docs |
| 2 | 1 to 6 of the renderer | `mosaic_3d` | Its own tests |
| 3 | Things, camera, light and motion, painted by the processor | `mosaic_space` (new), `mosaic_scene`, `mosaic_paint`, `mosaic_interp` | The page |
| 4 | Hits, pins, hands, focus, screen readers, tests | `std`, `mosaic_scene`, `mosaic_interp` | The chart and the game |
| 5 | Models and clips | `mosaic_3d`, `mosaic_check`, `mosaic_space`, `mosaic_interp` | The product and the preview |
| 6 | The card | `mosaic_gpu`, `mosaic_scene` | All of these in a window at full speed |
| 7 | `surface` and land | `mosaic_shader`, `mosaic_check`, `mosaic_3d`, `mosaic_interp` | The map |
| 8 | Native programs and terminals | `mosaic_rt`, `mosaic_tui` | What the generators need |

`mosaic_space` stands between `mosaic_scene` and `mosaic_3d`, and the interpreter and `mosaic_rt` both use it. `mosaic_scene` knows only a trait, as `Computed` in `mosaic_paint` does for shaders. So whoever has no scene carries nothing.

**`mosaic_c` needs** the values above as structs, `mos_hit`, a call at the start of programs with a scene, and for each `surface` a pointer to the function, its two texts and its numbers, as for `pixel`. **`mosaic_js` needs** the renderer as WebAssembly, loaded when the first scene comes into sight (its size isn't measured), one WebGL context for all scenes, elements for pins that are moved with `transform`, and hidden ones for things with a name.

## Open

- **Not at first**, and possible without changing anything here: particles, lines and tubes, relief maps, whole materials for a model, panoramas, flat views on a surface, haze, physics.
- To be tried: how strong each lamp is, "Turn" with real screen readers, and how many triangles a file may have.
