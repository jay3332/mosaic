# Scenes in space (design B)

**State: paused before it was finished.** The decisions, their reasons and the six programs are here. What is missing stands under [Not done yet](#24-not-done-yet). Everything here is designed, and nothing is built except the renderer, `mosaic_3d`.

```mosaic
component Chair {
  state camera = Camera(turn: 30deg, tilt: 15deg)

  Scene3D("A lounge chair", camera: bind camera, height: 360px) {
    Model(asset("chair.glb"))
  }
}
```

A model, lit, as large as there is room, that people can turn by dragging, with two fingers and with the arrow keys.

**What was tried.** Drafts of all six programs went through the grammar of the specification (`spec/check_grammar.py`): 6 of 6 accepted. After that I corrected details in them (names of the environment, `glass:`, tests, colors from the theme, who hears the presses in the game), and those versions were **not** run through the grammar again. The versions that passed are in `sb/drafts/`. No program was seen by the checker, because there was no built one. Types were compared by hand with `std/` and the specification. Numbers of the renderer are from its README and reports. Everything marked "~" is an estimate.

[1 Six programs](#1-six-programs) · [2 The rules](#2-the-rules-on-one-page) · [3 Views](#3-views) · [4 Numbers](#4-numbers) · [5 Shapes and materials](#5-shapes-and-materials) · [6 Materials that are a function](#6-materials-that-are-a-function) · [7 Models](#7-models) · [8 Light](#8-light) · [9 The camera, and hands](#9-the-camera-and-hands) · [10 Motion](#10-motion) · [11 Events](#11-events) · [12 Screen readers](#12-what-a-screen-reader-is-told) · [13 Terminals](#13-what-a-terminal-shows) · [14 Tests](#14-tests) · [15 Painting](#15-painting) · [16 Size](#16-what-small-programs-leave-out) · [17 Through Mosaic](#17-through-mosaic) · [18 JavaScript and C](#18-what-the-generators-need) · [19 Changes to the language](#19-changes-to-the-language) · [20 Messages](#20-messages) · [21 What the renderer lacks](#21-what-the-renderer-lacks) · [22 Not added at first](#22-not-added-at-first) · [23 What was checked](#23-what-was-checked-in-the-code) · [24 Not done yet](#24-not-done-yet)

## 1 Six programs

They were written first, as their authors would wish to write them. The rest of this document is what they need.

### A product to turn around

```mosaic
//! A chair that people can turn around, in three fabrics, with notes on its parts.

enum Fabric {
  case sand
  case moss
  case night

  computed title: string = match self { case sand => "Sand"  case moss => "Moss"  case night => "Night" }
  computed dye: Color = match self { case sand => #cdb592  case moss => #66754b  case night => #2b3348 }
}

/// A part that is worth a closer look.
enum Part {
  case joint
  case seat
  case feet

  computed title: string = match self { case joint => "Joints"  case seat => "Seat"  case feet => "Feet" }
  computed text: string = match self {
    case joint => "Glued without a screw. They hold 160 kg."
    case seat => "Wool on a spring core. The cover comes off for washing."
    case feet => "Felt under oak, for floors that scratch."
  }
  /// On the chair, in meters.
  computed at: float3 = match self {
    case joint => float3(0.31, 0.58, -0.22)
    case seat => float3(0, 0.44, 0.12)
    case feet => float3(-0.29, 0.03, 0.27)
  }
}

export component ChairPage {
  event order?(fabric: Fabric)
  state fabric = Fabric.sand
  state shown: Part? = none
  state camera = Camera(turn: 35deg, tilt: 12deg)

  /// Goes near to a part, or back to the whole chair.
  func look(part: Part?) {
    shown = part
    camera.to = part?.at
    camera.zoom = if part == none { 1.0 } else { 2.2 }
  }

  Page(title: "Lounge chair", subtitle: "Oak and wool") {
    Scene3D(
      "A lounge chair with a cover in the color ${fabric.title}",
      camera: bind camera,
      animate: motion.settle,
      height: 480px,
    ) {
      Model(asset("chair.glb"), colors: ["Fabric": fabric.dye], animate: motion.quick) {
        for part in Part.cases key part {
          Pin(at: part.at) {
            IconButton(icon: .plus, label: part.title, active: part == shown, on click => look(part))
          }
        }
      }
      Mesh(.disc(1.4), material: .shadow)
    }
    if let part = shown {
      Callout(title: part.title, text: part.text) {
        Button(use Quiet, on click => look(none)) { "Show the whole chair" }
      }
    }
    Row(gap: space.md) {
      Segments(label: "Cover", options: Fabric.cases, name: f => f.title, value: bind fabric)
      Spacer()
      Button(use Primary, on click => order(fabric)) { "Order" }
    }
  }
}

test "goes near to a part, and turns" {
  let view = render ChairPage() at (800px, 900px)
  view.find(.button, "Seat").click()
  expect view.text.contains("comes off for washing")
  let before = view.find(.button, "Joints").bounds.x
  view.find(.group, "A lounge chair with a cover in the color Sand").drag(by: Point(80px, 0px))
  expect view.find(.button, "Joints").bounds.x != before
  expect view.matches_picture("chair")
}
```

- **The camera is a value of the program**, and `bind` lets people change it, as with the text of a `TextInput`. So "near to the seat" is one assignment, and `animate` moves there.
- Without a distance, the camera is as near as shows everything. Nobody has to know how large the chair is.
- `Pin` holds flat views at a place in space. Buttons, their focus and their names stay what they are.
- `colors:` was `materials: ["Fabric": Material(…)]` at first. That threw away the weave that the file has for the fabric. A color in place of the file's keeps it.
- `.shadow` is a ground of which only the shadow can be seen. Without it, the chair floats, or a gray plate lies in the page.

### A chart in space

```mosaic
//! Rain in three cities, as bars that can be turned.

struct City {
  name: string
  /// In mm, for each month.
  rain: List<float>
}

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
        for (month, mm) in city.rain.enumerated() key month {
          Bar(at: float3(month, 0, 0), name: months[month], mm: mm, tint: tints[row])
        }
      }
    }
    for (month, name) in months.enumerated() {
      Pin(at: float3(month, 0, 5), origin: .top) { Text(name, font: font.caption, color: color.text_muted) }
    }
  }
}

/// One month. Its number shows while somebody points at it, or goes there with the arrow keys.
component Bar {
  property name: string
  property mm: float
  property tint: Color
  state marked = false
  computed height = mm / 25

  Mesh(
    .box(0.7, height, 0.7),
    origin: .bottom,
    material: Material(if marked { tint.lighter(0.1) } else { tint }),
    animate: motion.settle,
    role: .list_item,
    label: "$name: ${mm.round()} mm",
    focusable: true,
    on hover(inside) => marked = inside,
    on focus => marked = true,
    on blur => marked = false,
  ) {
    if marked {
      Pin(at: float3(0, height, 0), origin: .bottom, in_front: true) { Badge("$name: ${mm.round()} mm") }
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

- `Bar` is a component of one's own in space: its outermost view is a `Mesh`, so it can be used among things, and takes `at` like all of them.
- `origin: .bottom` lets a bar stand on its place. With the middle there, every program of this kind computes `height / 2`.
- Limits for the camera need no properties: the scene shows what it is given, and the handler decides what counts.
- `pad` is room for the names around the bars. The picture itself goes to the edges.
- Bars are a list for screen readers, by the arguments that flat views have.

### A map with hills

```mosaic
//! An island with hills. A slider lifts the sea, and a press on the land plants a flag.

struct Hill {
  x: float
  z: float
  height: float
  width: float
}

struct Town {
  name: string
  x: float
  z: float
}

const hills = [Hill(-1.1, 0.4, 0.9, 1.3), Hill(1.3, -0.7, 0.6, 1.6), Hill(0.5, 1.7, 0.35, 0.9), Hill(0.1, 0.1, 0.3, 2.6)]
const towns = [Town("Port Ellis", 1.9, 1.6), Town("Highmoor", -0.4, -0.3), Town("Sandwick", -2.4, 1.9)]

/// Side of the land in km, and of the grid that its heights are computed on.
const side = 8.0
const steps = 128

/// How high the land is at a place, in km above the lowest sea.
func land(x: float, z: float) -> float =
  hills.map(h => h.height * (-((x - h.x) * (x - h.x) + (z - h.z) * (z - h.z)) / (h.width * h.width)).exp()).sum()

/// The heights of the whole island, row by row from the back.
func heights() -> image {
  let place = (i: int) => side * (float(i) / float(steps - 1) - 0.5)
  let all = (0..<steps * steps).map(i => land(place(i % steps), place(i / steps)).to_float32())
  return image.values(all, width: steps)
}

/// Sand at the shore, rock where it is steep, snow above all, and grass everywhere else.
func ground(spot: Spot, sea: float) -> Material {
  let above = spot.at.y - sea
  let grass = #7f9a55.mix(#4f6f3f, amount: 1x * (above * 2).clamp(0.0, 1.0))
  let tint = if above < 0.03 { #d8c79a } else if spot.normal.y < 0.8 { #82796d } else if above > 0.75 { #f2f4f6 } else { grass }
  return Material(tint, roughness: 0.9)
}

export component Island {
  state camera = Camera(turn: 25deg, tilt: 35deg)
  state sea = 0.08
  state flag: float3? = none
  computed relief = heights()

  Column(width: .fill, height: .fill, gap: space.md, pad: space.md) {
    Scene3D(
      "An island with three towns",
      camera: bind camera,
      zooms: true,
      environment: .sky(sun: float3(3, 4, 2)),
      fill: true,
      radius: radius.lg,
    ) {
      Mesh(
        .hills(relief, width: side, depth: side, height: 1),
        material: .shader(spot => ground(spot, sea: sea)),
        label: "Land",
        on click(hit) => flag = hit.at,
      )
      Mesh(
        .plane(side, side),
        at: float3(0, sea, 0),
        material: Material(#2a7fa8.faded(60%), roughness: 0.05, glass: true),
        inert: true,
      )
      for town in towns key town.name {
        let height = land(town.x, town.z)
        let dry = height > sea
        Pin(at: float3(town.x, height, town.z), origin: .bottom) {
          Badge(if dry { town.name } else { "${town.name}, under water" }, icon: if dry { .house } else { .waves_horizontal })
        }
      }
      if let place = flag {
        Pin(at: place, origin: .bottom_start) {
          Row(gap: space.xs) {
            Icon(.flag, color: color.danger)
            Text("${(place.y * 1000).round()} m", font: font.label)
          }
        }
      }
    }
    Slider(label: "Sea level", value: bind sea, low: 0.0, high: 0.6, step: 0.01, name: v => "${(v * 1000).round()} m")
  }
}

test "the sea takes the low towns first" {
  let view = render Island() at (800px, 700px)
  expect !view.text.contains("under water")
  view.find(.slider, "Sea level").focus()
  view.press(.page_up)
  view.press(.page_up)
  expect view.text.contains("Sandwick, under water")
  expect !view.text.contains("Highmoor, under water")
  expect view.matches_picture("island")
}
```

- **Heights are a picture.** `image.values` exists and says so itself: "a picture with one number for each pixel: heights, temperatures". A gray PNG of a survey works in the same way. There is no new type for terrain.
- The look of the land is a function of the place, and reads the level of the sea. It is an ordinary function that can be tested.
- `hit.at` is a place in the thing that was pressed, so a flag that gets it stands there.
- `inert` lets presses through the sea, as it does for flat views.

### A small game

```mosaic
//! Slabs slide over a tower. A press lets one go, and what sticks out is cut off.

struct Slab {
  x: float = 0.0
  z: float = 0.0
  width: float = 3.0
  depth: float = 3.0

  /// The part of it that lies on another one, if there is any.
  func on(below: Slab) -> Slab? {
    let (left, right) = overlap(x, width, below.x, below.width)
    let (back, front) = overlap(z, depth, below.z, below.depth)
    if right <= left || front <= back { return none }
    return Slab((left + right) / 2, (back + front) / 2, right - left, front - back)
  }

  /// What sticks out beside the part that has landed.
  func beside(landed: Slab) -> Slab = if landed.width < width {
    let half = if x > landed.x { 0.5 } else { -0.5 }
    self.with(x: x + half * landed.width, width: width - landed.width)
  } else {
    let half = if z > landed.z { 0.5 } else { -0.5 }
    self.with(z: z + half * landed.depth, depth: depth - landed.depth)
  }
}

func overlap(a: float, long: float, b: float, other: float) -> (float, float) =
  (max(a - long / 2, b - other / 2), min(a + long / 2, b + other / 2))

const thick = 0.5

export component Tower {
  consume clock
  state tower = [Slab()]
  state rest: Slab? = none
  /// Since the last press.
  state time = 0s
  state playing = false
  computed height: int = tower.count - 1
  computed top: Slab = tower.last ?? Slab()
  computed way: float = 4.5 * (360deg * (time / 3s)).cos()
  /// The one that moves, along X and along Z in turn.
  computed sliding: Slab = if height % 2 == 0 { top.with(x: top.x + way) } else { top.with(z: top.z + way) }

  watch playing {
    while playing {
      let passed = await clock.frame()
      time += passed
    }
  }

  func press() {
    if !playing {
      tower = [Slab()]
      rest = none
      playing = true
    } else if let landed = sliding.on(top) {
      rest = sliding.beside(landed)
      tower.push(landed)
    } else {
      playing = false
    }
    time = 0s
  }

  Box(
    width: .fill,
    height: .fill,
    background: color.accent_soft,
    focusable: true,
    autofocus: true,
    on pointer_down => press(),
    on key(k) {
      if !k.is(.space) || k.repeated { return false }
      press()
      return true
    },
  ) {
    Scene3D(
      "A tower, $height high",
      camera: Camera(turn: 45deg, tilt: 30deg, to: float3(0, float(height) * thick, 0), distance: 13),
      animate: motion.settle,
    ) {
      for (level, slab) in tower.enumerated() key level { Piece(slab: slab, level: level) }
      if playing { Piece(slab: sliding, level: height + 1) }
      if let rest = rest {
        let t = time / 1s
        Piece(
          slab: rest,
          level: height,
          at: float3(rest.x, float(height) * thick - 5 * t * t, rest.z),
          rotate: .z(-70deg * t),
        )
      }
    }
    Column(align: .center, pad: space.xl, gap: space.sm) {
      Text("$height", font: font.display.numeric, role: .status, label: "$height high")
      if !playing { "Press, or Space" }
    }
  }
}

component Piece {
  property slab: Slab
  property level: int

  Mesh(
    .box(slab.width, thick, slab.depth),
    at: float3(slab.x, float(level) * thick, slab.z),
    origin: .bottom,
    material: Material(oklch(0.72, 0.13, float(level * 9 % 360)), roughness: 0.7),
  )
}

test "a press at the right moment lands, and a miss ends it" {
  let clock = TestClock()
  let view = render Tower() with { clock } at (400px, 700px)
  view.press(.space)
  clock.advance(750ms)
  view.press(.space)
  expect view.has(.status, "1 high")
  view.press(.space)
  expect view.text.contains("Press, or Space")
}
```

- The loop of the game is the loop that Mosaic has: `while` and `clock.frame()`. Nothing of the design is only for games.
- A camera that isn't bound can't be turned by anybody. It rises with `animate`.
- `Piece(at: …)` wins over the `at` that it sets itself, by the rule for arguments of the outermost view.
- `Material(oklch(…))`: every slab has its own color, and all of them are still one draw call.

### A scene in the background of a page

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
    Shapes(lean: if reduced_motion { 0.0 } else { lean })
    Column(align: .center, justify: .center, gap: space.lg, pad: space.xl) {
      Text("Every note in its place", font: font.display, text_align: .center)
      Text(
        "Quire sorts what you write while you write it.",
        font: font.lead,
        color: color.text_muted,
        text_align: .center,
      )
      Button(use Primary, use Large, on click => start()) { "Start writing" }
    }
  }
}

component Shapes {
  property lean: float

  Scene3D(
    .decorative,
    camera: Camera(turn: 10deg * lean, to: .zero, distance: 9),
    animate: motion.settle,
    inert: true,
    opacity: 40%,
  ) {
    Turning(shape: .ring(1.3, 0.38), tint: color.data_1, round: 50s, at: float3(-3.6, 1.3, -1))
    Turning(shape: .rounded(1.5, 1.5, 1.5, 0.25), tint: color.data_2, round: 70s, at: float3(3.8, -1.2, -2))
    Turning(shape: .capsule(0.5, 2.2), tint: color.data_4, round: 60s, at: float3(3.1, 2.1, -4))
    Mesh(
      .sphere(0.7),
      at: float3(-3.2, -1.9, 1),
      material: Material(color.data_6.faded(50%), roughness: 0.05, glass: true),
    )
    Light(.point(reach: 7), at: float3(-6, 4, 3), color: color.data_3)
  }
}

/// A shape that leans to the side and turns around itself.
component Turning {
  property shape: Shape
  property tint: Color
  /// The time for one round.
  property round: Duration

  Group(rotate: .z(25deg)) {
    Mesh(
      shape,
      material: Material(tint, roughness: 0.25, coat: 1),
      rotate: .x(65deg),
      enter: Transition(rotate: 360deg, motion: linear(round), repeats: .forever),
    )
  }
}

test "the words can be read, and the shapes say nothing" {
  let view = render Landing() at (1100px, 700px)
  expect !view.has(.image)
  view.find(.button, "Start writing").click()
  expect view.events.count == 1
  expect view.matches_picture("landing")
}
```

- Endless turning is what a `Spinner` has today. `loop: Loop(rotate: [0deg, 360deg], …)` of `motion.md` replaces it when that is built.
- Colors are those of the theme, so the page also works in the dark.
- The scene is clear where nothing is, and has `opacity` like every view.

### A preview of a file

```mosaic
//! Shows what is in a glTF file: drop it here, turn it around, and play its clips.

app ModelPreview {
  title = "Model preview"
  targets { linux, macos, windows, web }
  window Main(width: 960px, height: 640px) { App() }
}

export component App {
  state name = ""
  state data: Bytes = []
  async computed model = ModelData.read(data)

  func open(items: List<DropItem>) {
    for item in items {
      if let .file(file, bytes) = item {
        name = file
        data = bytes
      }
    }
  }

  Box(width: .fill, height: .fill, on drop(items) => open(items)) {
    if name == "" {
      DropZone(
        title: "Drop a model here",
        text: "A file that ends in .glb",
        align_self: .center,
        on files(items) => open(items),
      )
    } else {
      match model {
        case loading => Spinner(label: "Reading $name")
        case failed(e) => EmptyState(title: "$name can't be shown", text: e.message, icon: .file_x) {
          Button(on click => name = "") { "Take another file" }
        }
        case ready(model) => Shown(name: name, model: model, on close => name = "")
      }
    }
  }
}

component Shown {
  property name: string
  property model: ModelData
  event close()
  state camera = Camera(turn: 30deg, tilt: 15deg)
  state clip = ""
  computed clips = model.clips.map(c => c.name)

  Row(width: .fill, height: .fill, align: .stretch) {
    Scene3D(name, camera: bind camera, zooms: true, fill: true, background: color.surface_sunken) {
      Model(model, clip: clip, origin: .bottom)
      Mesh(.disc(model.size.length), material: .shadow)
    }
    Column(width: 260px, pad: space.lg, gap: space.lg, border_start: color.line) {
      Heading(name, level: 2, overflow: .ellipsis)
      Text("${model.triangles} triangles, ${model.materials.count} materials", color: color.text_muted)
      if !clips.is_empty {
        Select(
          label: "Clip",
          options: [""].concat(clips),
          name: c => if c == "" { "None" } else { c },
          value: bind clip,
        )
      }
      Button(icon: .rotate_ccw, on click => camera = Camera(turn: 30deg, tilt: 15deg)) { "Show it from the front" }
      Button(on click => close()) { "Take another file" }
    }
  }
}

service OneFile for files {
  async func choose(types: List<string> = [], many: bool = false) -> List<DropItem> =
    [.file(name: "poem.glb", data: [1, 2, 3])]
}

test "says why a file can't be shown" {
  let view = render App() with { files: OneFile() }
  view.find(.button, "Choose files").click()
  expect view.text.contains("poem.glb can't be shown")
}
```

- A model that people bring is loaded with what exists for loading: `async computed`, `match`, `.failed(e)`.
- What a file contains are members of its value.

## 2 The rules on one page

1. **There are flat views, and there are things in space.** A `Scene3D` is a flat view that holds things. A `Pin` is a thing that holds flat views. Nothing else leads from one to the other.
2. **`Thing` is to things what `View` is to views**: the type of a block of them (`property children: Thing`), and the name of the list of what all of them take.
3. **A component is what its outermost view is.** One that shows a `Mesh` is a thing, and takes `at` and `rotate` like every other. It has state, events, `if`, `for`, `match`, contexts and tests as always.
4. **A place is seen from what is around it.** What is in a `Group`, a `Model` or a `Mesh` moves, turns and grows with it.
5. **The scene shows the camera that it is given.** `camera: bind camera` lets people turn it. `on camera_change(c)` decides what of that counts.
6. **Without a distance, everything can be seen**, and turning doesn't change how far away it is.
7. **Every scene has light.** The environment brings a lamp of its own with soft shadows. `Light` is for more.
8. **A thing that can be used needs a name**, as everywhere, and a screen reader finds it in the order of the program, wherever the camera looks.

Rules 1 to 3 are the same mechanism that was decided for a `Text` ([additions](../design/additions.md), 65: "a component whose outermost view is a `Span` can stand in a `Text`", with the type `TextPart`). So there are three places for views: flat, in a text, in space. The checker needs it once.

**Rejected:** everything as `View`, where a `Mesh` in a `Row` silently shows nothing. A word of its own for components in space (`thing Bar { … }`): it says what the outermost view says already. A scene as one value (`Scene3D(things: [Mesh(…), …])`): then state, `enter`, focus and names of single things would have to be invented a second time.

## 3 Views

| View | What it is | Its own properties |
| --- | --- | --- |
| `Scene3D` (flat) | A view into space | `label: Label` (first, required), `camera: Camera = Camera()`, `environment: Environment = .studio`, `zooms: bool = false`, `children: Thing`, `event camera_change?(camera: Camera)` |
| `Mesh` | A shape made of a material | `shape: Shape` (first), `material: Material = Material()`, `origin: Align? = none`, `children: Thing` |
| `Model` | A model from a file | `data: ModelData` (first), `colors: Map<string, Paint> = [:]`, `clip: string = ""`, `clip_time: Duration? = none`, `origin: Align? = none`, `children: Thing` |
| `Group` | Things that move together | `children: Thing` |
| `Light` | A lamp besides that of the environment | `kind: LightKind = .sun` (first), `to: float3 = .zero`, `color: Color = .white`, `strength: float = 1.0`, `radius: float = 0.1`, `shadows: bool = true` |
| `Pin` | Flat views at a place, always toward the reader and in their own size | `children: View`, `origin: Align = .center`, `in_front: bool = false` |

**What every thing takes** (`intrinsic component Thing { … }`, beside `View`):

| Group | Arguments |
| --- | --- |
| Place | `at: float3 = .zero`, `rotate: Rotation = Rotation()`, `scale: float = 1.0` |
| Look | `opacity: Ratio = 100%`, `cursor: Cursor = .auto` |
| Motion | `animate`, `enter`, `exit`, as for flat views |
| Meaning, Focus | all of those of flat views: `label`, `role`, `hint`, `selected`, `disabled`, `hidden`, `inert`, `focusable`, `focus_group`, `id` and so on |
| Events | `click`, `double_click`, `long_press`, `context_menu`, `pointer_down`, `pointer_move`, `drag` with the [place that was hit](#11-events); `hover`, `key`, `focus`, `blur`, `appear`, `disappear`, `increment`, `decrement` as always |

`when`, `use` of templates and `for`, `if`, `match`, `let` and `provide` work as in flat blocks. Everything else, such as `width`, `pad`, `background` and `offset_x`, is an error that says what to use instead. `Light` and `Pin` take only `at`, `animate`, `enter`, `exit`, `opacity`, `hidden` and `id`.

- **`origin`** is the point of it that is at its place, and that `rotate` and `scale` keep still: `.bottom` stands on it. `none` is the shape's own, which is the middle, for `.hills` the middle at height 0, and for a model what the file says. `.start` is the left side, whatever the direction of writing. In the depth it is always the middle.
- **A scene without a height** is two thirds as high as it is wide, so nobody sees nothing.
- **`pad`** of a scene is free room for names. Everything is fitted into what is left, and the picture goes to the edges.
- **`Pin`**: its content is laid out as in a `Layer`, at most as wide as the scene, and cut at the edges of the scene. While something stands in front of its place it can't be seen or pressed, unless `in_front` is set. With the focus of the keyboard it is always shown. Nearer ones are in front of others.

There is no view for many equal things. A `for` with the same shape is one draw call already: the renderer prepares 1,024 things in 0.2 to 0.26 ms, and 10,000 in about 4 ms.

## 4 Numbers

- Places and directions are `float3`, which exists, with `+ - * /`, `dot`, `length`, `normalized` and `mix`. It gets `cross`. Whole numbers fit, so `float3(0, 1, 0)` and `float3(month, 0, row * 2)` are right.
- X goes to the right, Y up, and Z toward the viewer. A model shows its front in the direction of Z, as in glTF.
- A length is a plain number. **No unit**, because a chart counts months and a map kilometers. Where it matters, 1 is a meter: in models from files, and for how far light reaches. `px` would be wrong for all of them.
- Angles are `deg`, as everywhere.
- A turn in space is a `Rotation`, a struct in plain Mosaic:

  ```mosaic
  /// A turn in space, by an angle around an axis.
  export struct Rotation {
    axis: float3 = float3(0, 1, 0)
    angle: deg = 0deg

    /// Around the axis that goes to the right. The top comes to the front.
    static func x(angle: deg) -> Rotation = Rotation(float3(1, 0, 0), angle)
    /// Around the axis that goes up, like a turntable. The front goes to the right.
    static func y(angle: deg) -> Rotation = Rotation(float3(0, 1, 0), angle)
    /// Around the axis that points to the viewer. The top goes to the left.
    static func z(angle: deg) -> Rotation = Rotation(float3(0, 0, 1), angle)

    /// This turn, and after it another one.
    func then(next: Rotation) -> Rotation {
      let (a, u) = ((next.angle / 2).cos(), next.axis.normalized * (next.angle / 2).sin())
      let (b, v) = ((angle / 2).cos(), axis.normalized * (angle / 2).sin())
      let way = v * a + u * b + u.cross(v)
      return Rotation(way.normalized, way.length.atan2(a * b - u.dot(v)) * 2)
    }
  }
  ```

  Between two turns around the same axis, the angle moves like a number, so `.y(0deg)` to `.y(360deg)` is a whole round. Between others it is the shortest way. This is why it is an axis and an angle and not a quaternion.
- A number that isn't finite counts as 0.

## 5 Shapes and materials

`Shape` is an enum whose cases have named parts: `.box(width, height, depth)`, `.rounded(width, height, depth, radius)`, `.sphere(radius)`, `.cylinder(radius, height)`, `.cone(radius, height)`, `.capsule(radius, height)`, `.ring(radius, thickness)`, `.disc(radius)` and `.plane(width, depth)`, which lie flat and look up, `.panel(width, height)`, which stands and looks at the viewer, and `.hills(heights: image, width, depth, height)`.

- **Sizes are in the shape**, and `scale` is one number. So a round edge stays round, and a bar grows by its height. The runtime keeps one box, one ball and so on for all sizes and stretches it, which is one draw call and costs nothing to animate.
- **`.hills`**: a picture from `image.values`, or a gray one from a file, whose first row is at the back. 1 is as high as `height`. There is one corner for each pixel, at most 512 to a side.

```mosaic
/// What a surface is made of.
export struct Material {
  /// A color, a gradient or `.picture(…)`. Where it isn't opaque, one sees through it.
  color: Paint = .solid(#ffffff)
  /// 0 is a mirror, and 1 is like chalk.
  roughness: float = 0.5
  /// How much of it is metal, from 0 to 1.
  metal: float = 0.0
  /// A layer of varnish, from 0 to 1.
  coat: float = 0.0
  /// Light that it gives off by itself.
  glow: Color = #000000
  /// Where the color isn't opaque, light takes its color on the way through, and reflections stay.
  glass: bool = false
  /// With `false` it has its color whatever light there is, like a flat view.
  lit: bool = true
  /// It can be seen from behind too.
  both_sides: bool = false
}
```

- The first field is a `Paint`, so `Material(color.accent)` and `Material(.picture(asset("wood.jpg")))` need nothing new: `Color` becomes a `Paint` by itself today. A gradient is painted once into a small picture.
- `.shadow` is a constant: nothing but the shadows on it can be seen. It doesn't count for how far away the camera is.
- `material:` isn't among the properties for which `style.literal` warns. The color of a chair is no business of the theme.

## 6 Materials that are a function

```mosaic
Mesh(.hills(relief, width: 8, depth: 8, height: 1), material: .shader(spot => ground(spot, sea: sea)))
```

```mosaic
/// A place on a surface, for a material that is a function.
export struct Spot {
  /// In the thing.
  at: float3
  /// In the scene.
  place: float3
  /// Away from the surface, with the length 1.
  normal: float3
  /// The place in pictures on it, from 0 to 1 from the top left.
  uv: float2
  /// Toward the viewer, with the length 1.
  view: float3
  /// Since the thing came. 0s in tests and with less motion.
  time: Duration
}
```

- **`Material.shader(f)`**, where `f` is a lambda that is written there or the name of a function. That is the rule of `in_background`. The function is `(Spot) -> Material`, and light and shadows work on what it gives as on every material.
- **It is an ordinary function.** It has the limits of `pixel` (`gpu.unsupported`), can be tested, and runs without a card. It may read states, properties and tokens. What it reads counts as read by the argument, so the scene is painted again when that changes, and with `animate` these numbers move.
- **In a shader, a `Paint` is one color.** So `Material(tint, roughness: 0.9)` means the same there. A picture is read as in `pixel`: `wood.at(spot.uv.x, spot.uv.y)`.
- What holds for a whole thing (`glass`, `lit`, `both_sides`) is asked for once, for the place zero at the time 0s.
- A function that reads `spot.time` is painted in every frame in which somebody can see it.
- It is a value like every other `Material`. So it can also stand in a constant, in a `property`, or later among the materials of a model.

**Rejected:** a third form of `draw` with a function `surface`: it would be a view, and a material isn't one. A property `surface:` beside `material:` on each view: two answers to one question.

## 7 Models

```mosaic
export intrinsic type ModelData

export extend ModelData {
  /// Reads a glTF file with everything in it, such as one that ends in .glb.
  static async intrinsic func read(data: Bytes) -> Result<ModelData, ModelError>
  intrinsic computed clips: List<Clip>
  intrinsic computed materials: List<string>
  intrinsic computed parts: List<string>
  /// Its width, height and depth.
  intrinsic computed size: float3
  intrinsic computed triangles: int
}
/// A movement that a model brings.
export struct Clip { name: string, length: Duration }
export enum ModelError { case damaged(string)  case unsupported(string)  case too_large }   // with `message`
```

- **`asset("chair.glb")` gives a `ModelData`**, where one is expected and by the ending. This changes point 15 of the additions, where `glb` gives `Bytes`: those are `asset.bytes("chair.glb")`. `IconData` is the precedent for a view and its data.
- **The checker reads the file.** It knows its clips, materials, parts, size and triangles, so these members of an asset are there at once on every target, also on the web before the file is. A clip or a material that is written out and isn't in the file is an error with similar names.
- A `.gltf` with files beside it becomes one file while compiling. What people bring must have everything in it.
- **`colors:`** takes the place of the color that the file gives a material. Pictures in the file are multiplied with it, and its relief and roughness stay. With `.picture(…)` it takes the place of the picture. A program that needs another material altogether isn't among the six ([not at first](#22-not-added-at-first)).
- Until a model is there, nothing of it is shown.

## 8 Light

- **`environment`** is the light from all sides and what shiny things reflect. `.studio` is a gray room with large lamps, `.sky(sun: float3)` a clear sky with the sun in this direction, and `.even(Color)` the same light from everywhere. It is a struct with `strength`, `lamp` and `visible`, so `.studio.with(strength: 0.6)` works.
- **Each brings one lamp with soft shadows**, set so that a white box is white on its brightest side. `lamp: 0` turns it off. The renderer has no shadows from an environment, and the most simple scene shouldn't look like one without them.
- With `visible: true` it can be seen behind everything. Otherwise the scene is clear there, and has its `background`.
- **`Light`** shines from `at`. `.sun` shines toward `to` and is equally strong everywhere. `.point(reach:)` shines to all sides, and `.spot(angle:, reach:)` toward `to`. **`reach` is the distance at which it makes a white thing white**: a length in the scene, that one can see, instead of a number for strength that nobody can guess. `radius` is how large the lamp is, which makes its shadows soft.
- The first 32 lights count.

## 9 The camera, and hands

```mosaic
/// From where a scene is seen. `Camera()` shows everything from the front.
export struct Camera {
  /// How far it has gone around what it looks at: 90deg is the right side.
  turn: deg = 0deg
  /// How far up it has gone: 90deg looks down from above.
  tilt: deg = 0deg
  /// 2 is twice as near.
  zoom: float = 1.0
  /// What it looks at. `none` is the middle of everything.
  to: float3? = none
  /// How far away it is at a `zoom` of 1. `none` is so far that everything can be seen.
  distance: float? = none
  /// How much it sees at once, across the shorter side.
  angle: deg = 40deg
  /// Things far away look as large as near ones.
  parallel: bool = false
}
```

It is a property and not a view among the things, because a scene has exactly one, and because it can be bound. With `d` for the distance divided by `zoom`, it is at `to + d · (sin turn · cos tilt, sin tilt, cos turn · cos tilt)`. Angles and not a place, so that a movement between two cameras goes around the chair and not through it. `Camera.at(place, to:)` makes one from two places, in plain Mosaic.

**As near as shows everything.** Take the upright cylinder around everything at rest, with the radius `r` and the height `h`. The camera is as near as shows all of it in the content box. So turning never changes the distance, and tilting does so only gradually. For the half angles `α` across and `β` upright, and `c` and `s` each 1 or −1, it is the largest of

- `r · √(1/tan²α + cos² tilt) + h/2 · |sin tilt|`
- `|s · h/2 · cos tilt − c · r · sin tilt| / tan β + c · r · cos tilt + s · h/2 · sin tilt`

Lights, pins and `.shadow` don't count, and neither does motion on its way. When things come or go, the camera moves with the `animate` of the scene.

**Hands.** With a handler for `camera_change`, which `bind` is:

| | |
| --- | --- |
| Mouse | dragging turns and tilts |
| One finger | sideways turns. Up or down scrolls the page if it can, and otherwise tilts |
| Two fingers | nearer, farther and around |
| Wheel | nothing, so that the page scrolls. With `zooms: true` nearer and farther |
| Keys | a stop of its own for Tab, "Turn": the arrows by 15deg, `+` and `-` |

**All of this is written in Mosaic**, in `std/ui`, for every target at once: `Scene3D` is a component around a built-in view, `Space`, that isn't exported, as `TextField` is one around `TextInput`. It has:

- a gesture for the pointers. The rules of chapter 13 are enough: a `Scroll` claims a finger after 10px, so a finger that has gone up 16px and still belongs to nobody can be claimed for tilting. **It must not claim in the first `pointer_move` past the threshold, but in the one after it.** `pointer_move` is offered to every view before a drag or a `Scroll` claims the press, so a gesture that claims at once would take it from a thing with `on drag`, from a control in a `Pin` and from the page around. That is a phase of its own in the gesture;
- a second gesture for the wheel with two phases, `away` and `near`. Only `near` has a handler for `wheel`, and it is reached only with `zooms`, because a view that listens to the wheel keeps the page still;
- **a box behind the scene that has the focus, with the role `.slider` and the name "Turn"**. The keys can't be on the scene itself: `key` handlers around a focus come before the arrows of a `focus_group`, so in the chart they would turn the scene instead of going to the next bar;
- a state for "a hand holds it", during which `animate` is `.instant`, so that the picture doesn't lag behind the finger;
- `tilt` between -85deg and 85deg, and `zoom` between 0.25 and 8. A program that wants others says so in its handler.

It has to know whether somebody handles `camera_change`. That is `camera_change != none`, which is decided (additions, L 7) and not built. Until then a property `turns: bool` would do.

**Rejected:** `use Orbit(camera: bind camera)`, a gesture that programs attach. It was in the first draft of four of the six programs, together with `camera: camera` and `focusable: true`, and forgetting the last one is a mistake that nobody sees. Hands of one's own still work so: `Scene3D(camera: camera, use Mine(…))`.

## 10 Motion

- `animate` moves `at`, `rotate`, `scale`, `opacity`, the numbers of a shape and of a material, `colors`, and the numbers that a function reads. Another kind of shape, another picture and another function change at once. On a scene it moves the camera.
- **`enter` and `exit`** use `opacity`, `scale` and `rotate`, which turns a thing like a turntable: around the axis that goes up through its place, after its own `rotate`. The offsets are in px and mean nothing in space. `shared` is only for flat views.
- **`clip: "Walk"`** runs from its beginning, again and again. When `clip` changes, the old one fades into the new one during `animate`. `clip_time` shows one moment of it, and moves with `animate`. That is a door: `Model(door, clip: "Open", clip_time: if open { 1.2s } else { 0s }, animate: linear(1.2s))`. There is no event for the end, as for every motion: `length` says when.
- **With less motion** everything has its final value at once, clips stand at their beginning, and `Spot.time` is 0s. In tests it is the same.
- It fits what `motion.md` has decided: `place` in `Motions` is place, turn and size, `color` includes materials, and what a function reads belongs to `size`.

## 11 Events

```mosaic
/// The place on a thing that the pointer is on.
export struct Hit {
  /// In the thing that has the handler. Something in it with this `at` is there.
  at: float3
  /// In the scene.
  place: float3
  /// Away from the surface, in the scene, with the length 1.
  normal: float3
  /// The place in pictures on it, from 0 to 1 from the top left.
  uv: float2
  /// The part of a `Model`, as the file calls it.
  part: string = ""
}
```

- `on click(hit)` and the others get a `Hit`, and the `Pointer` of the scene after it: `on click(hit, p)`. Handlers may leave out what they don't need, as always. `Spot` and `Hit` use the same words for the same things.
- **`on drag(d, over)`**: `d` is the same `Drag` as in flat views, in px. `over: Hit?` is what is under the pointer besides the thing that is dragged. So moving something over a floor, a board or hills is `on drag(_, over) => if let spot = over { chair = spot.place }`, without any geometry.
- The way of an event: the nearest thing that the pointer meets, then what is around it, then the scene, then the flat views around that. Everything else of chapter 13 stays: a press on a bar that becomes a drag turns the scene, and is no click.
- As for flat views, what is in front is hit, whether it listens or not. `inert` lets everything through.
- Enter on a thing with `on click` gives the place in the middle of what can be seen of it.
- `wheel`, `resize`, `drop`, `pointer_up`, `pointer_cancel` and gestures are for the scene, not for things. `drag` tells when a press ends.

## 12 What a screen reader is told

| | |
| --- | --- |
| `Scene3D`, nothing in it can be used or has a name | a picture with its `label` |
| `Scene3D` otherwise | a group with its `label`, and the things in it |
| `.decorative` | nothing |
| A thing with `on click` | a button. It needs a `label`: `access.no_label` |
| A thing with a `label` | a picture, or what `role` says |
| A thing without either | nothing, but what is in it is told |
| `Pin` | its views, as everywhere |
| A camera that can be turned | after the scene, a slider "Turn" with the angle as its value |

- **The order is that of the program**, not that of the distance.
- **Things that the camera doesn't see are told too.** Whoever can't see would otherwise have to turn the scene to find out what is in it.
- The box of a thing is that around its picture, for the ring of the focus and for screen magnifiers.

## 13 What a terminal shows

The picture, painted by the processor, with the protocol that the terminal has, or two colors in each cell. `Pin`s are text in cells above it. Mouse and keys work. While something moves there are at most ten pictures a second. A terminal without true color counts as one with less motion already.

## 14 Tests

No new functions.

- `view.find(.button, "Land")` finds things like views. `click`, `hover` and `drag` go to a point where the thing is really hit: the middle, or else one of a grid of 16 by 16, as for a `Span` today. If something else is always in front, the test says what.
- `bounds` is the box around its picture.
- `matches_picture` uses the painter on the processor with `MEDIUM`, which gives the same picture on every system.
- `drag(by:)` on the scene turns it. Motion takes no time.

## 15 Painting

| Where | Painter | Quality |
| --- | --- | --- |
| A card | `GpuPainter`, into a texture of the window's device before the frame begins, then `Canvas::texture` among the other views | `MEDIUM` |
| No card | `Painter`, beside the program, so that the window goes on and shows the newest finished picture | `LOW` with half as many pixels to a side while something moves, and `MEDIUM` once it rests |
| Tests, `mosaic check` | `Painter`, in place | `MEDIUM`, and `LOW` for `check` |

- 960 by 600 pixels take 71 to 115 ms with `LOW` and 132 to 166 ms with `MEDIUM`, by the README of the renderer (four threads of a 2.1 GHz Xeon, not this machine). That is too long for the thread of the window.
- A scene is painted again only when something in it, its camera or its size has changed, and never while nobody can see it.
- Its picture is one of the things that are painted, so `opacity`, `clip`, `blur`, effects and scrolling need nothing new.

## 16 What small programs leave out

- **A program without a `Scene3D` has nothing of it.** All the code is reached only from functions that a program with a scene calls, as with `Computed` in `mosaic_paint`.
- With one, natively, in kB at `opt-level` 3 and `s`: the scene 99 and 77; `Painter` 257 and 189; `GpuPainter` beside it 67 and 61; glTF with PNG and JPEG 296 and 218, which other pictures share; WebP 82 and 50.
- `optimize = .size` and `renderer = .cpu` leave out the painter for cards. Without a `Model` there is no glTF, and without a WebP in one no WebP: the compiler sees both.
- Later the compiler can turn models into what the program needs, and leave the reader out where none come from outside.

## 17 Through Mosaic

| Part | What changes |
| --- | --- |
| `std/ui/space.mos` | The declarations above, `Scene3D` with its two gestures, `Rotation`. `std/core/vectors.mos`: `cross` |
| `mosaic_abi` | Appended: `NodeKind` `Space`, `Mesh`, `Model`, `Group`, `Light`, `Pin`. `ValueKind` `Numbers` (some `f32`, whose meaning the property knows: place, turn, camera, light), `Shape`, `Material`, `Model`, `Colors`. A `PropId` for each property above that flat views don't have |
| `mosaic_check` | `Thing` beside `View` as a type and as a list (`lang.every_view`, `every_of`). What a component is, from its outermost view, found when it is first asked for. A row in the table of endings in `assets.rs`, and a reader for the JSON in a `.glb`. `Material.shader` like `in_background`, checked like `pixel` |
| `mosaic_ir` | Things are nodes, and `Thing` is erased to `View`. A list of the functions for materials with what they read |
| `mosaic_shader` | `Surface` beside `Pixel`: a function from a `Spot` to the parts of a `Material` that differ from place to place. `Paint` is a color |
| `mosaic_interp` | Values to numbers and back (`convert.rs`, `events.rs`), models, functions of materials with the second runtime that computes pixels today (`pixels.rs`) |
| `mosaic_scene` | A module `space` behind a feature: `Content::Space` holds the `mosaic_3d::Scene` and which node is which object. Things are nodes without a box, as `Span`s are. Before each frame it passes on what has changed, fits the camera, places the pins without a new layout, and asks what covers them. Hits, boxes for the focus and for screen readers, `Numbers` in `motion/mix.rs` |
| `mosaic_paint` | One method in `Painter` for a picture that something else paints, known only by its size, a version and functions, so that nobody who has none carries it |
| `mosaic_gpu` | Calls these before a frame with its device, and paints the texture with `Canvas::texture`, which exists |
| `mosaic_rt` | A feature `space`. In C: `mos_space_use()` and `mos_models_use()`, called at the start by programs that need them; `mos_set_numbers`, `mos_set_shape`, `mos_set_material`, `mos_set_model`, `mos_set_colors`; `mos_hit` as data of events |
| `mosaic_tui` | Pictures as for an `Image` |
| `mosaic_prove` | A scene is a box without content, like a `draw`. A `spec` can't ask about things |

## 18 What the generators need

**`mosaic_js`:** the renderer as WebAssembly, `mosaic_3d` with `mosaic_gpu` on WebGL 2, loaded when the first scene comes near the screen. **Nobody has measured how large that is.** Natively, the scene with `GpuPainter` has 247 kB at `s`, without `mosaic_gpu`. One WebGL context for all scenes of a page, with a picture for each scene from it, because browsers limit their number (about sixteen, from memory and not looked up). `Pin`s are real elements above the canvas, placed with `transform`. Things that can be used are hidden buttons with a box, in the order of the program.

**`mosaic_c`:** the values above as structs, events with `mos_hit`, and for each function of a material a pointer to it, its GLSL and Metal text and the numbers that it reads, like for `pixel`.

## 19 Changes to the language

There is **no new syntax**. In the order of their weight:

1. **`Thing`**: a second kind of view with its own type and its own list of arguments, and the rule that a component is what its outermost view is. The same mechanism as the decided `TextPart`.
2. **`Material.shader(f)`** takes a function that is written there, and holds it to the rules of `pixel`. In shaders, a `Paint` is one color. `at` and `value` of a picture are allowed there too.
3. **`asset("….glb")`** gives a `ModelData` instead of `Bytes`.
4. Built-in events have other parameters for things: a `Hit` before the `Pointer`.
5. Hit testing gets one step between the children of a view and its box: the pins of a scene, then the thing that the pointer meets first.
6. Needed from what is decided: `event != none` (L 7).

Not needed, but it would read well: a row `Color` → `Material` in the table of conversions, for `Mesh(.sphere(1), material: color.accent)`.

## 20 Messages

| Code | When |
| --- | --- |
| `space.outside` | A thing stands among flat views. "`Mesh` is something in space. It belongs into a `Scene3D`" |
| `space.flat` | A flat view or a text stands among things. "`Text` is flat. A `Pin` holds flat views at a place in space", with the change that puts it into one |
| `space.mixed` | A component shows a flat view in one branch and a thing in another |
| `space.argument` | An argument that things don't have, with what to use: `offset_x` and `at`, `width` and the shape, `background` and `material`, `rotate: 30deg` and `.y(30deg)` |
| `model.unknown_clip`, `model.unknown_material` | The file has no such name, with similar ones |
| `asset.damaged` | The file can't be read, and why |

`access.no_label`, `asset.missing`, `asset.kind`, `gpu.unsupported` and `test.gone` exist and fit.

## 21 What the renderer lacks

In the order in which the six programs need it:

1. **A place in the picture for a place in the scene.** `Camera::projection` and `matrix` are private. Pins, boxes for the focus and for screen readers, and tests need it.
2. **Opacity of a single object with everything in it**, for `enter`, `exit` and `opacity`. `Scene` only knows visible or not.
3. **A material that shows only the shadows on it.**
4. **Names of materials, and another color for one** without copying the model. `nodes()` gives names of nodes, and no materials.
5. **Materials from a function** in both painters: a part of the shader where textures are read now, and on the processor a function for a whole row of places at once, because a call for each pixel is slow in the interpreter.
6. **The cylinder rule** for the camera. `Camera::showing` takes the corners of a box in one direction, so the distance would change while turning.
7. **Painting beside the program**: something like a copy of the scene that another thread can paint, and a way to stop a picture that nobody needs any more.
8. A mesh of hills from numbers that can change without being made anew.
9. Later: haze for maps, an outline for what is chosen, variants of materials, preparing an environment ahead (its first use takes 15 to 55 ms).

`Canvas::texture` is there already.

## 22 Not added at first

None of the six programs needs them, and all can be added without changing anything here.

- `Particles`, which the renderer has: a view with a shape, a material, a rate and a direction.
- Triangles of one's own as a shape, lines and tubes.
- Whole materials for a model by name, parts that move with a part of a model (a sword in a hand), and parts that are hidden. A model in a model does most of it.
- Panoramas from files as an environment, and lamps that are rectangles.
- Views on a surface, such as the screen of a phone.
- Collisions, physics, sound in space, and text with a depth.

## 23 What was checked in the code

Only read, nothing run except the grammar. The places were compared once more at `9e4da20f`.

| What | Where |
| --- | --- |
| `Canvas::texture(texture, rect, opacity)` exists, "for 3D views" | `crates/mosaic_gpu/src/canvas.rs:640` |
| The camera's angle is that of the shorter side; `showing` depends on the direction; `projection` and `matrix` are `pub(crate)` | `crates/mosaic_3d/src/view.rs:9`, `:54`, `:86`, `:117` |
| Qualities | `crates/mosaic_3d/src/view.rs:175` to `:187` |
| The sky comes "without the sun, which is a light of its own" | `crates/mosaic_3d/src/environment.rs:434` |
| A sun of strength 3.14 makes white white, points and spots at the distance 1 | `crates/mosaic_3d/src/light.rs:47` |
| Covers of a material: whole, cut, partly, glass, added; `plain` | `crates/mosaic_3d/src/material.rs:8`, `:51` |
| Hits have object, part, place, normal, uv; no opacity and no other parent for objects | `crates/mosaic_3d/src/scene.rs:132`, `:304` to `:341` |
| `bind` works in the arguments of `use G(…)` (`attached` calls `own_values` with the bounds) | `crates/mosaic_check/src/body/view/gesture.rs:91`, `:122` |
| Which event `bind` uses: `name_change`, or `change` with only this parameter | `crates/mosaic_check/src/body/view/bind.rs:42` |
| Built-in components are found by name; `View` is the list for all | `crates/mosaic_check/src/comps/signature.rs:188`, `:193` |
| Kinds of content of a node | `crates/mosaic_scene/src/node.rs:144` |
| Numbers on the way between two values | `crates/mosaic_scene/src/motion/mix.rs:16`, `:159` |
| Tests try a grid of points for a `Span` | `crates/mosaic_interp/src/testing/hands.rs:94` |
| How `pixel` becomes a shader, and its limits | `crates/mosaic_shader/src/pixel.rs:21`, `:112`; `spec/src/chapters/11-layout.typ:542` |
| Pictures can only be read in `pixel` and what it calls | `spec/src/chapters/11-layout.typ:542` |
| `image.values`: "heights, temperatures" | `std/core/style.mos:486` |
| Endless motion of a `Spinner` today | `std/ui/basics.mos:306` |
| `back != none` for an optional event is decided | `docs/design/additions.md:759` |
| `key` goes outward from the focus before the arrows of a focus group count | `spec/src/chapters/13-input.typ:164`, `:174` |
| A `Scroll` claims a finger after 10px, after `pointer_move` was offered | `spec/src/chapters/13-input.typ:77` to `:91` |
| A `watch` doesn't run at the start, only after a change | `spec/src/chapters/14-execution.typ:174` |
| Names of the prelude can be hidden without a message; none of the new names exists in `std/`, some do in `examples/` | `spec/src/chapters/07-declarations.typ:199` |

## 24 Not done yet

**Open questions**, with what I would answer:

1. Is `Thing` the right word? It is what the renderer says. *Yes.*
2. Do 18 new names belong into the prelude, or into a module of their own? *Prelude, as all other views. Those of a program win.*
3. Should every environment bring a lamp? *Yes. It has to be tried how strong each is.*
4. `colors:` alone, or `materials:` too? *`colors:` first.*
5. Lengths without a unit? *Yes.*
6. Is "Turn" as a slider behind the scene good with real screen readers? *Has to be tried.*
7. Should one finger move a map instead of turning it? The island is small enough to be turned. A large map would want `hands: .move`. *Not at first.*
8. A `Pin` that is hidden behind something: hidden at once, or fading? *Fading, ~150 ms.*
9. How many pictures and numbers a function of a material may read, beside what the shader of the scene needs. *32 numbers and 2 pictures. The renderer's author has to say.*
10. Do clips of a model stand still with less motion, also in a game? *Yes, as everything else.*

**What I would do next:**

1. Run the corrected programs through `spec/check_grammar.py` again. Then write `std/ui/space.mos` with empty bodies, and run all six through a built `mosaic check`. That finds mistakes in types that reading doesn't.
2. Write the component `Scene3D` with its two gestures in full. In this document it is only described. The same for `Camera.at`.
3. Read the renderer's README and `meshopt.md` once more for what files it can't read, for the text of `asset.damaged`.
4. Check the names in `mosaic.h` against the proposed functions, and write the structs.
5. Text for the specification: the types, `Scene3D` in layout, hits, the camera, and the rule for the outermost view together with that for `TextPart`.
6. Compare with the other design. I haven't seen it.

**The order of building** that I would propose: 1. `Thing` in the library and the checker, with its messages. 2. Points 1, 2, 3 and 6 of what the renderer lacks. 3. `mosaic_scene` and the interpreter on the processor: the chart, the game and the background work. 4. The card. 5. Models: the product and the preview. 6. Materials from functions: the map. 7. `mosaic_rt` and the terminal. 8. The generators.
