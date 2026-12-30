# Scenes in space (design A)

`Scene3D` in the language: things in space that are views like all others. Designed, not built. One of two independent designs, to be merged into `docs/design/space.md`. The idea is chapter 3 of `docs/design/gpu.md`, the renderer is `crates/mosaic_3d`, and motion follows `docs/design/motion.md`, which isn't built either.

**State of this text.** The decisions are made and stand below with their reasons. The six programs are written completely, but **nothing was compiled or run**: there was no built compiler to try them with, and builds weren't allowed for this task. All numbers are from `crates/mosaic_3d/README.md`; none was measured for this design. What is missing is under [Not done yet](#not-done-yet).

[Six programs](#six-programs) · [The rules in one page](#the-rules-in-one-page) · [1 The scene and its camera](#1-the-scene-and-its-camera) · [2 Numbers in space](#2-numbers-in-space) · [3 Objects](#3-objects-are-a-second-kind-of-view) · [4 Shapes](#4-meshes-and-shapes) · [5 Materials](#5-materials) · [6 Models](#6-models-and-clips) · [7 Light](#7-light-and-surroundings) · [8 Particles](#8-particles) · [9 Pins](#9-pins-flat-views-at-a-place) · [10 Events](#10-events) · [11 Motion](#11-motion) · [12 Functions as materials](#12-materials-that-are-functions) · [13 Screen readers](#13-screen-readers-and-keys) · [14 Terminal](#14-terminal) · [15 Tests](#15-tests) · [16 Quality](#16-quality-and-when-it-paints) · [17 Size](#17-size) · [18 Through the compiler](#18-the-way-through-the-compiler) · [19 Messages](#19-messages) · [20 Order](#20-order-of-work) · [Changes to the language](#changes-to-the-language) · [What the renderer lacks](#what-the-renderer-lacks) · [What was ugly](#what-changed-because-a-program-was-ugly) · [Decisions to look at](#decisions-to-look-at) · [Left out](#what-is-left-out) · [Checked](#checked-in-the-code) · [Not done yet](#not-done-yet)

## Six programs

The smallest one. It has the size of a picture that nobody gave a size, light from a studio, and a camera that sees all of the chair:

```mosaic
Scene3D(label: "A chair") { Model(asset("chair.glb")) }
```

New words in the programs: `Scene3D`, `Camera`, `Environment`, `Mesh`, `Model`, `ModelFile`, `Clip`, `Light`, `Pin`, `Shape`, `Material`, `Copy`, `Surface`, and the arguments `at`, `turn`, `tilt`, `roll`, `stands`, `copies`, `colors`, `surface`. `loop` is from `motion.md`. Everything else exists.

### 1 A product to turn around

```mosaic
//! A chair to turn around: drag it, choose a fabric, and look at two details from close by.

struct Fabric {
  name: string
  color: Color
}

struct Note {
  title: string
  text: string
  at: float3
  /// From where it is seen best.
  camera: Camera
}

const chair = asset("chair.glb")
const from_front = Camera(turn: 30deg)
const fabrics = [
  Fabric("Moss", color: #5d6b4e),
  Fabric("Clay", color: #b5654a),
  Fabric("Night", color: #2f3e55),
]
const notes = [
  Note(
    "Legs",
    text: "Solid oak, oiled. They can be taken off to move house.",
    at: float3(0.22, 0.15, 0.2),
    camera: Camera(turn: 50deg, tilt: 5deg, zoom: 2.5, look_at: float3(0, 0.2, 0)),
  ),
  Note(
    "Backrest",
    text: "Bent from one piece. It gives a little when you lean back.",
    at: float3(0, 0.78, -0.2),
    camera: Camera(turn: 20deg, tilt: 20deg, zoom: 2.2, look_at: float3(0, 0.7, -0.1)),
  ),
]

export component App {
  state camera = from_front
  state fabric = fabrics[0]
  state open: Note? = none

  func show(note: Note?) {
    open = note
    camera = note?.camera ?? from_front
  }

  Page(title: "Fjell", subtitle: "A chair of oak and wool") {
    Scene3D(
      label: "The chair in ${fabric.name}",
      camera: bind camera,
      width: .fill,
      height: 420px,
      radius: radius.lg,
      background: color.surface_sunken,
      animate: motion.settle,
    ) {
      Model(chair, colors: ["Fabric": fabric.color], animate: motion.settle)
      Mesh(.plane(8, 8), material: .shadow)
      Light(at: float3(2, 4, 3))
      for note in notes key note.title {
        Pin(at: note.at) {
          IconButton(icon: .plus, label: note.title, active: open == note, on click => show(note))
        }
      }
    }
    Segments(label: "Fabric", options: fabrics, name: f => f.name, value: bind fabric, align_self: .start)
    if let note = open {
      Callout(title: note.title, text: note.text) {
        Button(use Quiet, on click => show(none)) { "Show all of it" }
      }
    }
  }
}

test "a detail comes closer, and the chair can be turned" {
  let view = render App() at (1000px, 900px)
  view.find(.button, "Legs").click()
  expect view.text.contains("Solid oak")
  expect view.matches_picture("legs")
  view.find(.button, "Show all of it").click()
  let before = view.find(.button, "Legs").bounds.x
  view.find(.group, "The chair in Moss").drag(Point(120px, 0px))
  expect view.find(.button, "Legs").bounds.x > before
}

test "the fabric is said and shown" {
  let view = render App() at (1000px, 900px)
  view.find(.radio, "Clay").click()
  expect view.has(.group, "The chair in Clay")
  expect view.matches_picture("clay")
}
```

`bind` is all it takes to let people turn it, with a finger, a mouse, the wheel or the arrow keys. A button changes the same state, and `animate` flies there. The name `Fabric` is that of a material in the file, and the build says so if there is none.

### 2 A chart in space

```mosaic
//! Rain in four towns over a year: a chart in space, to turn, to point at, and to read with the arrow keys.

struct Town {
  name: string
  /// In mm, one number for each month.
  rain: List<float>
}

const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
const towns = [
  Town("Nordvik", rain: [190, 152, 170, 114, 106, 132, 148, 190, 283, 271, 259, 235]),
  Town("Almeira", rain: [100, 85, 53, 68, 54, 16, 4, 6, 29, 100, 128, 127]),
  Town("Tarn", rain: [62, 54, 61, 58, 66, 71, 80, 77, 64, 70, 68, 66]),
  Town("Sandhaven", rain: [8, 6, 11, 4, 2, 0, 0, 1, 3, 9, 12, 10]),
]

/// Where a month of a town stands on the floor.
func place(row: int, month: int) -> float3 = float3(float(month) - 5.5, 0, 1.5 * float(row) - 2.25)
/// A meter is 100 mm. No rain is a thin plate.
func tall(rain: float) -> float = max(rain / 100.0, 0.02)

export component App {
  state camera = Camera(turn: 25deg, tilt: 30deg)
  state marked: (int, int)? = none
  computed inks = [color.data_1, color.data_2, color.data_3, color.data_4]

  func words(row: int, month: int) -> string =
    "${towns[row].name}, ${months[month]}: ${towns[row].rain[month].round()} mm"

  /// The first key marks the first bar.
  func go(rows: int, by: int) {
    let (row, month) = marked ?? (-rows, -by)
    marked = ((row + rows).clamp(0, towns.count - 1), (month + by).clamp(0, months.count - 1))
  }

  Page(title: "Rain in four towns", subtitle: "In mm per month") {
    Scene3D(
      label: "Rain per month in four towns",
      value_text: if let (row, month) = marked { words(row, month) } else { "" },
      hint: "Arrow keys go through the months and the towns",
      camera: bind camera,
      width: .fill,
      height: 460px,
      on hover(inside) => if !inside { marked = none },
      on blur => marked = none,
      on key(k) {
        if k.is(.left) {
          go(0, -1)
        } else if k.is(.right) {
          go(0, 1)
        } else if k.is(.up) {
          go(-1, 0)
        } else if k.is(.down) {
          go(1, 0)
        } else {
          return false
        }
        return true
      },
    ) {
      Light(at: float3(-4, 8, 6))
      Mesh(.plane(13, 7), material: Material(color.surface_sunken, roughness: 90%))
      for (row, town) in towns.enumerated() {
        for (month, rain) in town.rain.enumerated() {
          Mesh(
            .box(0.7, tall(rain), 0.7, radius: 0.01),
            at: place(row, month),
            stands: true,
            material: Material(if marked == (row, month) { color.text } else { inks[row] }, roughness: 40%),
            animate: motion.quick,
            on hover(inside) => if inside { marked = (row, month) },
          )
        }
        Pin(at: place(row, -1), on_top: true, hidden: true) {
          Text(town.name, font: font.caption, color: color.text_muted)
        }
      }
      for (month, name) in months.enumerated() {
        Pin(at: place(towns.count, month), on_top: true, hidden: true) {
          Text(name, font: font.caption, color: color.text_muted)
        }
      }
      if let (row, month) = marked {
        Pin(
          at: place(row, month) + float3.up * tall(towns[row].rain[month]),
          align: .bottom,
          on_top: true,
          hidden: true,
        ) {
          Box(pad: space.sm, radius: radius.md, background: color.surface_raised, shadow: shadow.md) {
            words(row, month)
          }
        }
      }
    }
  }
}

test "the arrow keys read the chart" {
  let view = render App() at (1000px, 800px)
  let chart = view.find(.image, "Rain per month in four towns")
  chart.focus()
  view.press(.right)
  expect chart.value == "Nordvik, Jan: 190 mm"
  view.press(.right)
  view.press(.down)
  expect chart.value == "Almeira, Feb: 85 mm"
  expect view.matches_picture("marked")
}

test "pointing at a bar says its value" {
  let view = render App() at (1000px, 800px)
  let chart = view.find(.image, "Rain per month in four towns")
  chart.hover()
  expect chart.value.contains("mm")
}
```

The idiom is that of `Chart` in `std/ui/charts.mos`: one picture with a `value_text`, everything inside `hidden`. Axis names are ordinary texts that stand at a place. The numbers are invented.

### 3 A map with hills

```mosaic
//! A map of a valley. Its land is a function, so a marker that is carried over it knows how high it stands.

struct Stop {
  name: string
  at: float2
  /// The side from which it is seen best.
  turn: deg
}

const lake = 0.35
const stops = [
  Stop("Old mill", at: float2(-2.4, 1.6), turn: 40deg),
  Stop("Ridge hut", at: float2(2.8, -1.9), turn: -60deg),
]

/// How high the land is. A meter in here is 100 m outside.
func height_at(x: float, z: float) -> float {
  let hills = 0.9 * (0.7 * x + 0.4 * z).sin() * (0.5 * z - 0.3 * x).cos()
  let small = 0.16 * (2.1 * x - 1.3 * z).sin() + 0.1 * (3.7 * z + 2.9 * x).sin()
  return 1.0 + hills + small
}

func on_land(at: float2) -> float3 = float3(at.x, height_at(at.x, at.y), at.y)

/// A number from 0 to 1 that is the same each time.
func chance(n: int) -> float = ((float(n) * 12.9898).sin() * 43758.5453).abs() % 1.0

const land: Shape = .land(width: 12, depth: 12, steps: 96, height: height_at)
const trees = (0..<700)
  .map(i => {
    let at = float2(12.0 * chance(i) - 6.0, 12.0 * chance(i + 1000) - 6.0)
    return Copy(on_land(at), scale: 0.6 + 0.5 * chance(i + 2000))
  })
  .filter(tree => tree.at.y > lake + 0.1 && tree.at.y < 1.5)

/// Sand at the water, rock where it is steep, and grass that is drier the higher it grows.
func ground(p: Surface) -> Material {
  let tint = if p.at.y < lake + 0.06 {
    #cdbb8a
  } else if p.normal.y < 0.75 {
    #8b8379
  } else {
    #6f934f.mix(#b3a869, 100% * (p.at.y / 2.2).clamp(0.0, 1.0))
  }
  return Material(tint, roughness: 95%)
}

/// Small waves that only the light sees.
func water(p: Surface) -> Material {
  let t = p.time / 1s
  let waves = (3.0 * p.at.x + 1.1 * t).sin() + (4.0 * p.at.z - 0.9 * t).sin()
  return Material(#2f6f8f, roughness: 10%, raised: 0.01 * waves)
}

export component App {
  state camera = Camera(turn: 20deg, tilt: 35deg)
  state marker = float2(0.4, 0.8)
  computed high = "${(100.0 * height_at(marker.x, marker.y)).round()} m"

  func carry(x: float, z: float) {
    marker = float2((marker.x + x).clamp(-6.0, 6.0), (marker.y + z).clamp(-6.0, 6.0))
  }

  Scene3D(
    label: "Map of the valley",
    camera: camera,
    environment: .sky(sun: float3(3, 2, 4)).with(shown: true),
    size: .fill,
    animate: ease_in_out(900ms),
    on camera_change(c) => camera = c.with(tilt: c.tilt.clamp(10deg, 80deg)),
  ) {
    Mesh(land, surface: ground)
    Mesh(.plane(12, 12), at: float3(0, lake, 0), surface: water)
    Mesh(.cone(0.07, 0.3), copies: trees, stands: true, material: Material(#3f5f3a, roughness: 90%))
    for stop in stops key stop.name {
      Pin(at: on_land(stop.at), align: .bottom) {
        Button(
          use Small,
          on click => camera = Camera(turn: stop.turn, tilt: 20deg, zoom: 3.5, look_at: on_land(stop.at)),
        ) { stop.name }
      }
    }
    Mesh(
      .ball(0.1),
      at: on_land(marker),
      stands: true,
      material: Material(color.accent),
      label: "Marker",
      value_text: high,
      hint: "Arrow keys carry it",
      focusable: true,
      cursor: .grab,
      on drag(d) => carry(d.step.x, d.step.z),
      on key(k) {
        if k.is(.left) {
          carry(-0.2, 0)
        } else if k.is(.right) {
          carry(0.2, 0)
        } else if k.is(.up) {
          carry(0, -0.2)
        } else if k.is(.down) {
          carry(0, 0.2)
        } else {
          return false
        }
        return true
      },
    )
    Pin(at: on_land(marker) + float3.up * 0.25, align: .bottom, on_top: true, hidden: true) {
      Text(high, font: font.label)
    }
  }
}

test "the marker is carried over the hills" {
  let view = render App() at (1000px, 700px)
  let marker = view.find(.group, "Marker")
  let before = marker.value
  marker.drag(Point(80px, 0px))
  expect marker.value != before
  expect view.matches_picture("carried")
}

test "a button flies to its place" {
  let view = render App() at (1000px, 700px)
  let mill = view.find(.button, "Old mill")
  mill.click()
  expect (mill.bounds.center.x - 500px).abs() < 20px
}
```

`height_at` is an ordinary function. It makes the land, places the trees and the huts, and says how high the marker stands. The land is worked out while compiling (9,409 calls; the limit for a constant is 10 million).

### 4 A small game

```mosaic
//! A marble in a box of walls. Lean the box with the pointer, a finger or the arrow keys, and bring the marble to the green field.

struct Wall {
  x: float
  z: float
  width: float
  depth: float
}

const ball = 0.2
const walls = [
  Wall(0, -3.1, width: 6.4, depth: 0.2),
  Wall(0, 3.1, width: 6.4, depth: 0.2),
  Wall(-3.1, 0, width: 0.2, depth: 6.4),
  Wall(3.1, 0, width: 0.2, depth: 6.4),
  Wall(-0.6, -1, width: 4.8, depth: 0.2),
  Wall(0.6, 1, width: 4.8, depth: 0.2),
]
const holes = [float2(0.4, -2.2), float2(-0.4, 0.2), float2(0.4, 1.9)]
const goal = float2(2.4, 2.4)
const wood = Material(#b98a5a, roughness: 60%, varnish: 30%)

struct Marble {
  at: float2 = float2(-2.4, -2.4)
  speed: float2 = .zero

  /// Rolls for a moment. `lean` is how far the box leans to the right and towards us.
  mutating func roll(seconds: float, lean: float2) {
    speed += lean * (6.0 * seconds)
    speed = speed * (1.0 - 0.5 * seconds)
    at += speed * seconds
    for wall in walls {
      let near = float2(
        at.x.clamp(wall.x - wall.width / 2.0, wall.x + wall.width / 2.0),
        at.y.clamp(wall.z - wall.depth / 2.0, wall.z + wall.depth / 2.0),
      )
      let away = at - near
      if away.length > 0.0 && away.length < ball {
        at = near + away.normalized * ball
        // It comes back with less than it had.
        speed = speed - away.normalized * (1.4 * min(speed.dot(away.normalized), 0.0))
      }
    }
  }
}

enum Phase {
  case ready
  case rolling
  case fallen
  case won

  computed text: string = match self {
    case ready => "Bring the marble to the green field"
    case rolling => "Mind the holes"
    case fallen => "It fell into a hole"
    case won => "There it is"
  }
}

export component App {
  consume clock
  state marble = Marble()
  /// To the right and towards us, from -1 to 1.
  state lean = float2.zero
  state phase: Phase = .ready

  func start() {
    marble = Marble()
    lean = .zero
    phase = .rolling
  }
  func lean_by(x: float, z: float) {
    lean = float2((lean.x + x).clamp(-1.0, 1.0), (lean.y + z).clamp(-1.0, 1.0))
  }

  watch phase {
    while phase is .rolling {
      let passed = await clock.frame()
      marble.roll(min(passed / 1s, 0.03), lean: lean)
      if holes.any(hole => (marble.at - hole).length < 0.22) { phase = .fallen }
      if (marble.at - goal).length < 0.3 { phase = .won }
    }
  }

  Column(size: .fill, align: .center, justify: .center, gap: space.lg, pad: space.lg) {
    Text(phase.text, font: font.title, live: .polite)
    Scene3D(
      label: "Box with a marble",
      value_text: "${(marble.at - goal).length.fixed(1)} from the green field",
      hint: "Arrow keys lean the box",
      camera: Camera(tilt: 60deg),
      width: .fill,
      max_width: 640px,
      aspect: 1.2,
      focusable: true,
      on pointer_move(p) => lean = float2(
        2.0 * (p.position.x / p.view_size.width) - 1.0,
        2.0 * (p.position.y / p.view_size.height) - 1.0,
      ),
      on key(k) {
        if k.is(.left) {
          lean_by(-0.25, 0)
        } else if k.is(.right) {
          lean_by(0.25, 0)
        } else if k.is(.up) {
          lean_by(0, -0.25)
        } else if k.is(.down) {
          lean_by(0, 0.25)
        } else {
          return false
        }
        return true
      },
    ) {
      Light(at: float3(-3, 8, 4))
      Group(roll: 10deg * lean.x, tilt: -10deg * lean.y, animate: motion.quick) {
        Mesh(.box(6.4, 0.2, 6.4), at: float3(0, -0.1, 0), material: wood)
        for wall in walls {
          Mesh(
            .box(wall.width, 0.5, wall.depth, radius: 0.03),
            at: float3(wall.x, 0, wall.z),
            stands: true,
            material: wood,
          )
        }
        for hole in holes {
          Mesh(.disc(0.3), at: float3(hole.x, 0.002, hole.y), material: Material(#1b1512, lit: false))
        }
        Mesh(.disc(0.4), at: float3(goal.x, 0.002, goal.y), material: Material(color.success))
        Mesh(
          .ball(ball),
          at: float3(marble.at.x, if phase is .fallen { -0.6 } else { ball }, marble.at.y),
          material: Material(#d8dde2, metal: 100%, roughness: 15%),
          animate: if phase is .fallen { motion.exit } else { .instant },
        )
      }
    }
    Button(use Primary, on click => start()) { if phase is .ready { "Start" } else { "Again" } }
  }
}

test "the marble rolls to where the box leans" {
  let clock = TestClock()
  let view = render App() with { clock } at (900px, 800px)
  view.find(.button, "Start").click()
  let box = view.find(.image, "Box with a marble")
  let before = box.value
  box.focus()
  view.press(.down)
  clock.advance(500ms)
  expect box.value != before
}

test "a hole ends the game" {
  let clock = TestClock()
  let view = render App() with { clock } at (900px, 800px)
  view.find(.button, "Start").click()
  view.find(.image, "Box with a marble").focus()
  view.press(.right)
  clock.advance(10s)
  expect view.text.contains("It fell")
}
```

A game is a state, a loop over `clock.frame()` and views, as in 2D. Each arrow key leans the box a little further, so it needs no news of keys that are let go.

### 5 Behind a page

```mosaic
//! A first page with something quiet that moves behind it.

struct Drop {
  at: float3
  radius: float
  time: Duration
}

const drops = [
  Drop(float3(-3.4, 0.9, -1), radius: 0.9, time: 5s),
  Drop(float3(3.1, 1.6, -2), radius: 1.2, time: 6.5s),
  Drop(float3(2.2, -1.7, 0.5), radius: 0.5, time: 4s),
  Drop(float3(-1.8, -2, 0), radius: 0.35, time: 3.5s),
  Drop(float3(-0.4, 2.3, -3), radius: 0.7, time: 5.5s),
]

component Drops {
  Scene3D(label: .decorative, camera: Camera(tilt: 0deg, angle: 30deg, distance: 11), size: .fill) {
    Light(.panel(6, 6), at: float3(-4, 5, 4))
    for drop in drops {
      Mesh(
        .ball(drop.radius),
        at: drop.at,
        material: Material(color.accent, roughness: 15%, varnish: 100%),
        loop: Loop(at: [.zero, float3(0, 0.35, 0), .zero], motion: ease_in_out(drop.time)),
      )
    }
  }
}

export component App {
  Box(size: .fill, background: color.surface) {
    Drops()
    Column(size: .fill, align: .center, justify: .center, gap: space.lg, pad: space.xl) {
      Heading("Water at your door", level: 1)
      Text("Twelve bottles, every other Monday.", font: font.lead, color: color.text_muted)
      Button(use Primary, use Large, href: "/start") { "Begin" }
    }
  }
}

test "nobody hears about the drops" {
  let view = render App()
  expect view.spoken ==
    ["Water at your door, heading level 1", "Twelve bottles, every other Monday.", "Begin, link"]
}
```

It has the colors of the theme, light and dark, and stands still with less motion, without a line for either.

### 6 A preview of a file

```mosaic
//! Shows what is in a 3D file: drop one, turn it, and play its clips.

component Viewer {
  property name: string
  property file: ModelFile
  event close()
  consume clock
  state camera = Camera(turn: 30deg)
  state clip = file.clips.first
  state at = 0s
  state playing = false
  computed length = clip?.length ?? 0s
  computed floor = 4.0 * max(file.size.x, file.size.z)

  mount { playing = clip != none && !reduced_motion }

  watch playing {
    while playing {
      let passed = await clock.frame()
      at = if at + passed < length { at + passed } else { 0s }
    }
  }

  Page(title: name, actions: Button(on click => close()) { "Another file" }) {
    Scene3D(
      label: name,
      camera: bind camera,
      width: .fill,
      height: 420px,
      radius: radius.lg,
      background: color.surface_sunken,
    ) {
      Model(
        file,
        stands: true,
        clips: if let c = clip { [Clip(c.name, progress: 1x * (at / c.length))] } else { [] },
      )
      Mesh(.plane(floor, floor), material: .shadow)
      Light(at: float3(1, 2, 1.5))
    }
    if let c = clip {
      Row(gap: space.md) {
        IconButton(
          icon: if playing { .pause } else { .play },
          label: if playing { "Pause" } else { "Play" },
          on click => playing = !playing,
        )
        Slider(label: "Time", hide_label: true, high: c.length, step: 0s, value: bind at, fill: true)
        Select(
          label: "Clip",
          hide_label: true,
          options: file.clips,
          name: one => one.name,
          value: clip,
          on change(one) {
            clip = one
            at = 0s
          },
        )
      }
    }
    Grid(columns: .fit(min: 160px), gap: space.lg) {
      Stat(
        label: "Size in m",
        value: "${file.size.x.fixed(2)} × ${file.size.y.fixed(2)} × ${file.size.z.fixed(2)}",
      )
      Stat(label: "Triangles", value: "${file.triangles}")
      Stat(label: "Materials", value: "${file.materials.count}")
    }
  }
}

export component App {
  state name = ""
  state file: ModelFile? = none
  state problem = ""

  async func open(item: DropItem?) {
    let .file(title, data) = item else { return }
    problem = ""
    match await ModelFile.read(data) {
      case ok(read) {
        name = title
        file = read
      }
      case error(e) => problem = e.message
    }
  }

  if let shown = file {
    Viewer(name: name, file: shown, on close => file = none)
  } else {
    Page(title: "What is in this model?") {
      DropZone(title: "Drop a .glb file here", on files(items) => await open(items.first))
      if problem != "" { Callout(title: "This file can't be shown", text: problem, tone: .danger) }
    }
  }
}

const cube = asset("tests/cube.glb")

test "says what is in a file" {
  let view = render Viewer(name: "cube.glb", file: cube) at (900px, 800px)
  expect view.text.contains("1.00 × 1.00 × 1.00")
  expect view.matches_picture("cube")
}

test "says what is wrong with a file" {
  expect await ModelFile.read(Bytes()) is .error(_)
}
```

The camera needs no numbers, although the file can be 2 mm or 2 km large. The program moves the clip itself, so the slider and the picture can't differ.

## The rules in one page

1. `Scene3D` is a flat view, like a picture. It has all flat arguments: size, corners, background, opacity, handlers.
2. Inside of it stand **objects**: `Group`, `Mesh`, `Model`, `Light`, `Particles`, `Pin`. They take part in `if`, `for`, `match`, state, templates, handlers, motion and accessibility like all views. A component whose outermost view is an object is an object.
3. The camera is a **value**, not an object. `camera: bind camera` lets people move it.
4. A place is a `float3` in meters: `x` to the right, `y` up, `z` towards us. Angles are `turn`, `tilt` and `roll`, for objects and for the camera alike.
5. A `Material` is only numbers, so it can move, be compared, and be the result of a function. Pictures belong to the mesh.
6. A view that is flat stands in a `Pin`.
7. What is seen is a function of the values of the program and of the time since a view came. Nothing depends on what was before.
8. The same scene looks the same on a card and on the processor, up to the quality. Tests compare the processor's picture exactly.

## 1 The scene and its camera

```mosaic
/// Things in space, seen by a camera.
export intrinsic component Scene3D {
  property children: ScenePart
  /// What it shows, for people who can't see it. `.decorative` if it says nothing.
  property label: Label
  /// From where it is seen. With `bind`, people can turn it, come closer, and move along.
  property camera: Camera = Camera()
  /// The light from all around, and what is reflected.
  property environment: Environment = .studio
  /// 2 is twice as bright.
  property exposure: float = 1.0
  property quality: SceneQuality = .automatic
  /// Somebody wants to move the camera. What isn't stored doesn't happen.
  event camera_change?(camera: Camera)
}

/// From where a scene is seen.
export struct Camera {
  /// Around what it looks at: 0deg is from the front, 90deg from the right side.
  turn: deg = 0deg
  /// 0deg is level with it, 90deg is from straight above.
  tilt: deg = 15deg
  /// 2 is half as far away.
  zoom: float = 1.0
  /// How far it is at `zoom: 1`. `none` is as far as everything needs, seen from any side.
  distance: float? = none
  /// What is in the middle. `none` is the middle of everything.
  look_at: float3? = none
  /// How much it sees along the shorter side.
  angle: deg = 40deg
  /// Far things are as large as near ones, as in a plan.
  parallel: bool = false

  /// A camera that stands at a place.
  static func from(at: float3, look_at: float3 = .zero, angle: deg = 40deg) -> Camera
}
```

1. **Size.** Without `width` and `height` it is 320 × 240 px, and it has no ratio to keep. A forgotten height shows something small and not nothing. All flat arguments work: the picture is painted into its content box, cut at `radius`, over `background`. Without `background` one sees through it.
2. **The camera is a property**, against the sketch in `gpu.md`, where it is an object. There is always exactly one, so nobody has to say what zero or two of them mean. It can be a state, be bound, compared and tested. The same for `environment`.
3. **What people change** is `turn`, `tilt`, `zoom` and `look_at`. Dragging over the shorter side is half a turn, and things go with the finger. Two fingers or Shift move along. The wheel, a pinch, and + and − come closer. Arrow keys turn by 15deg.
4. **Limits are code, not properties.** The handler stores what it wants, as with a `TextInput`: `on camera_change(c) => camera = c.with(tilt: c.tilt.clamp(5deg, 80deg))` stays above the ground, and `camera = camera.with(turn: c.turn)` turns only sideways. The runtime itself only keeps `tilt` between -90deg and 90deg, and `zoom` above 0.
5. **Framing.** With `distance: none` the camera is as far as the ball around everything needs. A ball, so nothing gets closer and farther while it is turned. `zoom` is relative to that, and so means the same for a ring and for a house. Lights, particles, pins, and meshes that only show shadows don't count. It is worked out from the values of the program, not from those on their way, so a loop doesn't make the camera breathe. A scene in which things are carried far away sets `distance`.
6. **Flying.** A change of `camera` moves with `animate` (its part is `place`), around what it looks at and not through it: the angles, the distance and `look_at` mix each for itself. What the program stores while `camera_change` runs is shown at once, or a finger would pull at a rubber band.
7. **Within a page that scrolls.** The wheel belongs to a `Scroll` around the scene that has something to scroll; then Control or Command with the wheel comes closer, as does a pinch on a trackpad. A finger that starts sideways has the scene, also for what follows; one that starts up or down scrolls. Without such a `Scroll`, the scene has it all.
8. Handlers come first. An `on key`, `on wheel` or `on drag` of the program on the `Scene3D`, or an object with `on drag`, takes what it uses, and the camera gets the rest.
9. Where one writes from right to left nothing is mirrored: `x` always goes to the right.

**Rejected.** `Orbit` as a view of its own around the scene, as in other libraries: a second name for one word, `bind`. Limits as four properties: they never fit, and the handler can say everything. A camera with a position and a direction only: every button then has to compute sines. `Camera.from(…)` is there for who has a position.

## 2 Numbers in space

`float3` exists with `+`, `-`, `*`, `/`, `dot`, `length`, `normalized` and `mix`. It gets:

| New | What |
| --- | --- |
| `float3.up`, `float3.one` | `(0, 1, 0)`, `(1, 1, 1)` |
| `a.cross(b)` | At a right angle to both |
| `v.turn`, `v.tilt` | The angles of a direction, so `turn: (goal - at).turn` looks at something |

1. A meter is 1. glTF says so, and the strength of lamps depends on it. A map or a molecule takes another scale and says it in a comment. **Rejected**: a unit `m`. It would be a new kind of number in the language, for one library, and every formula in a shader would have to take it off again.
2. **Three plain angles.** First `roll`, then `tilt`, then `turn`:
   - `turn: 90deg` turns the front to the right side;
   - `tilt: 90deg` raises the front until it looks up;
   - `roll` goes clockwise as seen from the front, like `rotate` of a flat view.

   An object with the `turn` and `tilt` of the camera faces the camera. In the renderer this is `Turn::y(turn) · Turn::x(-tilt) · Turn::z(-roll)`.
3. Angles mix as numbers: from 350deg to 10deg goes back, from 350deg to 370deg goes on. A turntable needs exactly this.
4. Any other order comes from a `Group` in a `Group`. **Rejected**: a type `Turn` as in the sketch (`turn: .y(turn)`): it can't be bound, compared or read, and most objects need one angle. Quaternions, yaw and pitch: nobody can guess the sign. If a program with physics asks for it, one more argument `pose` can come later.
5. `scale` is one number. How wide something is belongs to its shape, where corners stay round.

## 3 Objects are a second kind of view

```mosaic
/// Arguments every object accepts.
export intrinsic component Object {
  property at: float3 = .zero
  property turn: deg = 0deg
  property tilt: deg = 0deg
  property roll: deg = 0deg
  property scale: float = 1.0
  property opacity: Ratio = 100%
  property cursor: Cursor = .auto
  property animate: Motions = .instant
  property enter: Transition = Transition()
  property exit: Transition = Transition()
  property loop: Loop? = none
  // Meaning and focus, as for every view: role label hint value_text value_now value_min value_max level checked
  // selected expanded disabled live hidden inert href focusable autofocus tab_index focus_group focus_ring id
  event click(hit: Hit)
  event double_click(hit: Hit)
  event long_press(hit: Hit)
  event context_menu(hit: Hit)
  event pointer_down(hit: Hit)
  event pointer_move(hit: Hit)
  event pointer_up(hit: Hit)
  event pointer_cancel(hit: Hit)
  event hover(inside: bool)
  event drag(d: ObjectDrag)
  // key focus blur appear disappear increment decrement, as for every view
}

/// Objects together. They move, turn, grow and fade with it.
export intrinsic component Group {
  property children: ScenePart
}
```

1. **Where they stand.** Objects stand in a `Scene3D`, in a `Group`, or in a slot of the type `ScenePart`. Flat views stand everywhere else, and in a `Pin`. The checker knows which kind a call is from the outermost view of the component, as it does for `Span`. The branches of an `if` or `match` must agree.
2. `ScenePart` is for objects what `TextPart` (additions 19) is for parts of a text: the type of a slot, and of a function that returns objects. Both should be built as one thing.
3. `when hovered { set scale = 1.1  set material = Material(color.accent) }` works: for a call of `Mesh`, its own properties are those of the outermost view.
4. `opacity` of a `Group` or a `Model` fades it as one thing: one never sees its inside through its outside.
5. Flat arguments on an object are errors that name the right word: `rotate` says `turn`, `tilt` or `roll`; `offset_x` says `at`; `width` says the shape; `background` says `material`.
6. **No import.** All names are in the prelude, like `Chart`. Nine example programs have a `Place` of their own, four a `Shape`, two each a `Camera` and a `Light`; own names hide those of the prelude without a word, so nothing breaks. `Place` is avoided. An importable module couldn't be called `space`, because the token group `space` would hide it.

## 4 Meshes and shapes

```mosaic
/// A shape with a material.
export intrinsic component Mesh {
  property shape: Shape
  property material: Material = Material()
  property pictures: Pictures = Pictures()
  /// Says what the material is at each place. See chapter 12.
  property surface: ((Surface) -> Material)? = none
  /// Many of them, each at its own place: thousands cost little more than one.
  property copies: List<Copy>? = none
  /// `at` is where its foot stands, and not its middle.
  property stands: bool = false
}

export struct Copy {
  at: float3
  turn: deg = 0deg
  tilt: deg = 0deg
  roll: deg = 0deg
  scale: float = 1.0
  /// Multiplied with the color of the material.
  color: Color = .white
}

export enum Shape {
  case box(width: float, height: float, depth: float, radius: float = 0)
  /// Lies flat and looks up.
  case plane(width: float, depth: float)
  /// Stands and looks to the front.
  case panel(width: float, height: float)
  case ball(radius: float)
  case cylinder(radius: float, height: float)
  case cone(radius: float, height: float, top: float = 0)
  case capsule(radius: float, height: float)
  /// Lies flat.
  case ring(radius: float, thickness: float)
  /// Lies flat and looks up.
  case disc(radius: float)
  /// A round line through points.
  case tube(points: List<float3>, radius: float)
  /// Points in rows, like a cloth.
  case sheet(points: List<float3>, columns: int, colors: List<Color> = [])
  /// Heights above a rectangle, row by row, from the back to the front.
  case heights(width: float, depth: float, columns: int, heights: List<float>)
  case triangles(points: List<float3>, corners: List<int>, colors: List<Color> = [])

  /// Land. `height` is asked at `steps + 1` places each way when the shape is made.
  static func land(width: float, depth: float, steps: int = 64, height: (float, float) -> float) -> Shape
}
```

1. A shape is a value. The runtime keeps the mesh of each value that is in use, so a hundred equal boxes are one mesh and one draw call. Those that differ only in size (`box` without a radius, `plane`, `panel`, `ball`, `disc`) are one mesh that is scaled.
2. The numbers of a shape move with `animate` (their part is `size`), so a bar grows. A `radius` that is too large is made smaller.
3. Everything is around its middle, as in the renderer. `stands: true` puts the foot at `at`. It is the lowest point of the shape itself, before its angles.
4. The enum needs defaults in the values of a case (additions 19, no. 70), which are decided and not built. Until then `Shape` can be a struct with static functions. Programs look the same.
5. `copies` move only if their number stays. `hit.index` says which one was pressed. For things that people press or that have a name for screen readers, write a `for`: 1,024 boxes of their own take 0.2 ms a frame on a card, 10,000 take 3.7 ms.

**Rejected.** `Many` as a component beside `Mesh`: then everything about a mesh is there twice, and once more for models.

## 5 Materials

```mosaic
/// How a surface looks. Only numbers, so that it can move, be compared, and be computed for each place.
export struct Material {
  color: Color = .white
  roughness: Ratio = 50%
  metal: Ratio = 0%
  /// A clear layer on top.
  varnish: Ratio = 0%
  /// Light of its own.
  glow: Color = .clear
  glow_strength: float = 1.0
  /// How far the surface stands out here, in meters. Only light sees it, and only where it differs from place to place.
  raised: float = 0
  /// `false` is exactly its color, whatever light there is: for data and labels.
  lit: bool = true
  cover: Cover = .auto
  both_sides: bool = false
  casts_shadow: bool = true

  static func glass(color: Color = .white) -> Material
  /// Shows nothing but the shadows that fall on it, as on the page itself.
  const shadow: Material
}

export enum Cover {
  /// As solid as its color and its picture say.
  case auto
  /// There or not there, for leaves and fences.
  case cut(at: Ratio = 50%)
  case glass
  /// Adds its light to what is behind, as fire does.
  case add
  /// Only the shadows that fall on it.
  case shadow
}

/// Pictures on a surface.
export struct Pictures {
  color: image? = none
  /// Which way the surface bends, as in glTF (a normal map).
  relief: image? = none
  /// How rough (green) and how much of a metal (blue) it is, as in glTF.
  rough_metal: image? = none
  /// Where little light gets to (red).
  occlusion: image? = none
  glow: image? = none
  /// How often they stand side by side.
  repeat: float2 = float2(1, 1)
  turn: deg = 0deg
}
```

1. The color comes first, so `Material(color.accent)` is a whole material. Colors of the theme work and change with it. In a lit material, colors up to 0.8 come out as they are in light of strength 1 (the renderer's curve); with `lit: false` they come out exactly.
2. Numbers and colors mix with `animate`: their part is `color`. `cover`, `lit`, `both_sides` and `casts_shadow` change at once.
3. There is no conversion `Color → Material`. `material: color.accent` would be shorter, but it is the same number of ideas and one more rule.
4. The rule `style.literal` doesn't hold here: a wooden box is brown in every theme. `raw` isn't needed for colors of materials and lights.
5. `.shadow` is what a product on a page needs: it stands on the page itself, in light and dark.

**Rejected.** Pictures inside of the material: a function can't return a picture, and the values could no longer be compared cheaply.

## 6 Models and clips

```mosaic
/// A 3D file: glTF 2.0, as `.glb` or `.gltf`.
export intrinsic component Model {
  property source: ModelFile
  /// Those that play. Several mix by their shares.
  property clips: List<Clip> = []
  /// Other colors for materials of the file, by their names. Their pictures stay.
  property colors: Map<string, Color> = [:]
  /// Other materials for those of the file, by their names.
  property materials: Map<string, Material> = [:]
  property surface: ((Surface) -> Material)? = none
  property copies: List<Copy>? = none
  property stands: bool = false
}

export intrinsic struct ModelFile {
  static func url(address: string) -> ModelFile
  static async intrinsic func read(data: Bytes) -> Result<ModelFile, ModelError>
  computed size: float3
  computed triangles: int
  computed clips: List<ModelClip>       // name: string, length: Duration
  computed materials: List<string>
}

export struct Clip {
  name: string
  share: Ratio = 100%
  speed: float = 1.0
  repeats: Repeat = .forever
  paused: bool = false
  /// The place in the clip, from 0% to 100%, if the program moves it.
  progress: Ratio? = none
}
```

1. `asset("chair.glb")` is a `ModelFile`, as `asset("photo.jpg")` is an `image`. It is read while compiling: a broken file, or one that needs an extension that the renderer doesn't have, is an error of the build. The table in additions 15 gives `Bytes` for `glb`; this replaces that line.
2. **Names are checked.** For an `asset`, the names in `clips`, `colors` and `materials` must be in the file: `model.name` lists those that are.
3. The type is called `ModelFile`. A lower-case `model`, like `image`, would forbid every program to write `let model = …`.
4. `ModelFile.read` is for files of strangers. It reads on another thread, can be cancelled, and gives an error for what is broken, too large, or has more triangles than the limit (to be chosen, [below](#not-done-yet)).
5. A model that is still loading isn't there yet. When it comes, it comes with its `enter`, and the framing counts it from then.
6. A clip in the list plays from when it was added. When the list changes, clips fade into each other with `animate`. `progress` and `animate` together open a door: `Clip("Open", progress: if open { 100% } else { 0% })`.
7. `colors` is the usual case, a product in five colors. `materials` replaces the whole material and its pictures.

## 7 Light and surroundings

```mosaic
export intrinsic component Light {
  property kind: LightKind = .sun
  /// Where it shines to.
  property look_at: float3 = .zero
  property color: Color = .white
  /// 1 makes a white surface that faces it white: a sun anywhere, all others at a distance of 1 m.
  property strength: float = 1.0
  property shadows: bool = true
}

export enum LightKind {
  /// Shines from the direction of `at`, everywhere alike. A larger one makes softer shadows.
  case sun(size: deg = 2deg)
  case lamp(radius: float = 0.1)
  case spot(angle: deg = 40deg, radius: float = 0.1)
  case panel(width: float, height: float)
}

/// The light from all around, and what is reflected.
export struct Environment {
  strength: float = 1.0
  turn: deg = 0deg
  /// Whether it is seen behind everything. Otherwise the `background` of the view is.
  shown: bool = false
  blur: Ratio = 0%

  const studio: Environment
  const off: Environment
  /// A sky with a sun in this direction. The sun shines and casts shadows.
  static func sky(sun: float3) -> Environment
  static func even(color: Color) -> Environment
  /// From `asset("room.hdr")`, or any picture twice as wide as high.
  static func panorama(picture: image) -> Environment
}
```

1. `.studio` is the default, so a scene without any light looks good. It has no shadows; one `Light(at: …)` gives them.
2. `.sky(sun: …)` brings its sun along. Otherwise the same direction stands there twice, and one day differs.
3. The library multiplies `strength` by π for the renderer. Nobody should have to know why 3.14 is white.
4. `.off` and not `.none`: `none` is a word of the language.
5. At most 32 lights count, the strongest ones. More than that in a constant list is a warning.
6. A light in a `Group` moves with it.

## 8 Particles

`Particles(shape, material:, pictures:, rate:, life:, during:, again:, source:, direction:, spread:, speed:, pull:, slow:, spin:, sizes:, colors:, uneven:, seed:)`. `source` is a `Shape` (a point if it is missing), so there is no second list of shapes. `again: count` starts it anew when the number changes, as in a `Loop`. Everything follows from the time since the view came and the `seed`, so a test sees the same ones each time. None of the six programs needs it; it comes last.

## 9 Pins: flat views at a place

```mosaic
/// Ordinary views at a place in space, in their own size.
export intrinsic component Pin {
  property children: View
  /// Which point of them lies on the place. `.bottom` lets them stand above it.
  property align: Align = .center
  /// Also seen when something is in front of the place.
  property on_top: bool = false
}
```

1. The views are laid out once, as large as they want to be, and then only moved: no layout while the camera moves. They are cut at the edge of the scene. Farther ones are painted first.
2. Something in front of the place covers the pin: it is neither painted nor can it be pressed. One ray for each pin finds out, with 1% of the distance as tolerance, because a pin usually lies on a surface. It fades with `motion.quick`.
3. A covered pin is still there for screen readers and for Tab. While something in it has the focus, it is shown.
4. A place behind the camera hides the pin.

**Rejected.** A function from a place to a `Point` for the program: every label then runs code in each frame, and is one frame late. `when covered { … }`: `on_top` is what programs wanted.

## 10 Events

```mosaic
/// A place on an object that was pressed.
export struct Hit {
  /// As other views get it. Its `position` is in the `Scene3D`.
  pointer: Pointer
  /// In the scene.
  at: float3
  /// As the object sees it, before its own `at`, angles and `scale`: it stays on the object when that moves.
  local: float3
  /// The direction in which the surface looks there.
  normal: float3
  uv: float2
  /// Which of `copies`.
  index: int = 0
  /// The name of the part of a model.
  part: string = ""
}

export struct ObjectDrag {
  phase: DragPhase
  start: Hit
  /// Since the start: level, at the height where it was taken hold of.
  moved: float3
  /// Since the last report.
  step: float3
  /// The line from the camera through the pointer, for any other way to drag.
  ray: Ray
  /// As for flat views.
  flat: Drag
}

export struct Ray {
  from: float3
  direction: float3
  func at_height(y: float) -> float3?
  func on_plane(through: float3, facing: float3) -> float3?
}
```

1. The chain of a press is: the object that was hit, the groups around it, the `Scene3D`, and the views around that. Everything in chapter 13 of the specification about chains, claims and cancelling holds.
2. A click with a key or from assistive technology has the middle of the object as its place.
3. `at += d.step` keeps the thing under the finger. Above the horizon, or more than ten times as far as the start, it stays where it is. Whoever drags along a wall takes `d.ray.on_plane(…)`.
4. Of a drag, the innermost object with `on drag` has it. Otherwise the camera has it, if it is bound.
5. Hits leave out sides that can't be seen, what has no opacity, and what is `inert`. Particles let everything through.
6. A `gesture` with `use` on an object gets its `Pointer` with the position in the `Scene3D`.

## 11 Motion

| What | Part of `Motions` |
| --- | --- |
| `at`, `turn`, `tilt`, `roll`, `scale`, `camera` | `place` |
| Numbers of a `Shape`, of a light and of particles | `size` |
| Numbers and colors of a `Material`, `colors`, `color` of a light | `color` |
| `opacity` | `opacity` |

1. `enter` and `exit` take `opacity`, `scale`, `rotate` (it counts as `roll`) and `numbers`. Offsets in px are an error on an object. A bar that grows out of the floor is `enter: Transition(numbers: 0%)` with `stands: true`.
2. `Loop` gets `at: List<float3>`, `turn: List<deg>`, `tilt: List<deg>` and `roll: List<deg>`, which are added to the object's own. A turntable is `Loop(turn: [0deg, 360deg], motion: linear(20s))`.
3. **Less motion.** Only `opacity` changes gradually. Loops and clips that repeat stand at their first moment; a clip that plays once shows its end; `time` is 0s; particles show a settled moment. What the program moves itself, with `progress` or `clock.frame()`, moves.
4. **Until `motion.md` is built**: `animate: Motion`, `enter` and `exit` as they are today. `loop` for objects can be built with the objects, with the struct of `motion.md`, because nothing in space had `repeats` before.
5. Nothing is painted while nobody can see it.

## 12 Materials that are functions

```mosaic
/// A place on a surface.
export struct Surface {
  /// As the object sees it, in meters.
  at: float3
  /// In the scene.
  world: float3
  normal: float3
  uv: float2
  /// The direction to the camera.
  eye: float3
  /// Since the view came. 0s in tests and with less motion.
  time: Duration
  /// What `material` and `pictures`, or the file, say here.
  material: Material
}
```

1. No new syntax: `surface` takes a function that is written at the call or has a name. `surface: p => p.material.with(color: …)` changes only the color.
2. The rules are those of `pixel` in a `draw` (`gpu.unsupported`, `gpu.too_long`): numbers of at most 32 bits, no recursion, no `while`. Values from outside that it mentions become its inputs. It can read up to 4 pictures.
3. Reading `time` paints the scene in each frame, and nothing else does.
4. **`raised` in place of a normal.** The painter compares it with its neighbors and bends the light accordingly. A normal would have to be differentiated by hand, and be wrong after each change.
5. `cover`, `lit`, `both_sides` and `casts_shadow` are those of `material:`, because the card needs them before it starts. Written inside of the function they are the error `scene.fixed`.
6. Shadows go by `material:`. Functions don't move the surface itself.

**Rejected.** A new kind of declaration such as `shader`, as `draw` is one: a function from a place to a material is all it is.

## 13 Screen readers and keys

1. A `Scene3D` is an `.image` with its label, and a `.group` as soon as something inside of it is an item: a control, a `Pin` with a text, or an object with a `label`. `.decorative` leaves it out.
2. An object with `on click` is a `.button` and needs a label (`access.no_label`), because it has no text. One with a `label` is an item. All others are skipped.
3. The order is that of the program, not that on the screen, which changes when the camera moves.
4. Its box is the rectangle around it on the screen, for the ring of the focus and for assistive technology.
5. With a bound camera, the scene can have the focus. There is no built-in text for the arrow keys: a program that wants one writes `hint`.
6. Dragging must not be the only way (WCAG 2.5.7). The buttons in program 1 are this other way. The guide says so.
7. Controls in a `.decorative` scene are a warning, as they are planned for pictures.

## 14 Terminal

The painter for the processor paints a small picture, which goes the way of every `Image`: the real picture where the terminal can show one, halves of cells otherwise, and the label where there are no colors. `Pin`s are ordinary views in cells. While something moves, at most 10 pictures a second. Keys and the mouse work as everywhere.

## 15 Tests

Nothing new in `std/core/test.mos`.

1. `find` finds scenes, objects and what is in a `Pin` by role and label. An object without a label can't be found, as a `Box` can't.
2. `click`, `hover` and `drag` go to where the object can be seen: of 16 × 16 places in its rectangle, the nearest one to the middle. If there is none, it is `test.gone`.
3. `matches_picture` compares exactly. The scene is painted by the processor in `.medium`, which gives the same picture with any number of threads and on every system.
4. Motion takes no time, and loops and `time` stand, as in chapter 19. Clips and particles without `progress` go by the `TestClock`.

## 16 Quality, and when it paints

| `.automatic` | While it moves | At rest |
| --- | --- | --- |
| Graphics card of a computer | `.high` | `.high` |
| Phone | `.medium` | `.medium` |
| Processor | `.low`, half the size if that takes longer than 50 ms | `.medium` once |
| Test | `.medium` | `.medium` |

The processor needs 71 to 115 ms for 960 × 600 in `.low` with 4 threads and 132 to 166 ms in `.medium` (README). So it paints on a thread of its own, and shows the last picture until then. A scene in which nothing changed isn't painted again: `Scene::version` says so.

## 17 Size

- A program without `Scene3D` has nothing of it. The compiler knows this, and the linker removes what nobody mentions.
- Without `Model`, no reader for glTF: 218 kB less (`opt-level = "s"`).
- With `optimize = .size`, only the painter for the processor is in the program: 77 kB for the scene and 189 kB for the painter. The one for the card adds 61 kB and `mosaic_gpu`.
- Names in models are checked while compiling. Files of models are in the program as they are.
- On the web: one module of WebAssembly of its own, loaded when the first scene comes into sight. **Not measured.**

## 18 The way through the compiler

**`mosaic_abi`, appended only.** `NodeKind`: `Scene3D`, `SceneGroup`, `Mesh`, `Model`, `Light`, `Particles`, `Pin`. Numbers that move, as F32: at (3), turn, tilt, roll, strength, and the camera's turn, tilt, zoom, distance, angle and look_at (3), with NaN for `none`. `ValueKind` for shape, material, pictures, model, clips, environment, copies, particles, and the maps of colors and materials. `EventId` for `camera_change`, and `EventData` for a hit, a drag of an object and a camera.

**Checker.** `Object` is a target like `View` (`ViewTarget::Every`). The kind of a component is found from its outermost view with the code for `Span`; then `scene.children` and `scene.argument`. `asset` gets its type from the ending, and the names in a model are read once and kept. `shaders.rs` checks the function of `surface`, from the place where a `pixel` is checked today.

**IR.** Objects are `View::Node`. The function of `surface` becomes a function of the program whose first parameter is the `Surface` and whose others are what it mentions, as `Component.pixel` is one. The node holds its number and the expressions for the inputs.

**`mosaic_shader`.** `Surface::new(program, func, on_stop)` beside `Pixel::new`, with the same `inputs`, `pictures`, `glsl` and `metal`, and a runner for the processor.

**`mosaic_scene`.** Objects are nodes without a box, as `Span` is one. It may not depend on `mosaic_3d`, so it knows a trait, `Space`, that only programs with a scene register, as the shader's `runner` in `Computed` does it: take over a change, say what is at a point, where a place is on the screen, the rectangle of an object, and paint. Tracks, transitions, focus, chains, accessibility and `id` are the ones that exist.

**A small crate** between the two implements `Space` with `mosaic_3d`. The interpreter and `mosaic_rt` both use it, so the mapping exists once:

| Mosaic | `mosaic_3d` |
| --- | --- |
| `at`, angles, `scale` | `Place`, with `Turn::y(turn) · Turn::x(-tilt) · Turn::z(-roll)` |
| `Mesh`, with `copies` | `Thing::Mesh`, `Many` |
| `Camera` without and with `distance` | `Camera::showing`, `Camera::looking` |
| `Environment`, `exposure`, `SceneQuality` | `set_environment`, `View::exposure`, `Quality` |
| `strength` | 3.14 times as much |
| `hit`, framing | `Scene::hit_in`, `Scene::bounds` |

**Painters.** On the card, `GpuPainter` paints into a texture before the pass of the window begins, and the window shows it with `Canvas::texture`. On the processor, a `Pixmap` is made on another thread, and shown like an image. Corners, opacity and `blend` are those of an image.

**`mosaic_rt`.** Functions `mos_set_shape`, `_material`, `_pictures`, `_model`, `_clips`, `_environment`, `_copies`, `_colors`, `_materials`, `_particles`, `mos_model_read`, and one for the function of a surface with its inputs; `mos_hit`, which begins with a `mos_pointer`; `MOS_INTERFACE` one higher. One function registers the scene, and only programs with a `Scene3D` call it.

**What `mosaic_c` needs** (not to be changed now): the calls above; a C function and the texts of the shader for each `surface`, which it doesn't have for `pixel` either; and in `whole/library.rs` the scene and the feature `gpu` for programs that have one. Today `gpu` isn't in its list, so every native window is painted by the processor.

**What `mosaic_js` needs** (not to be changed now): a `<canvas>` for each scene, all painted by one WebGL context, because browsers allow only about 16; invisible elements for objects that are items; `Pin`s as elements that are moved with `translate`; events of the camera; loading the module when the first scene comes into sight.

## 19 Messages

| Code | When, and what it says |
| --- | --- |
| `scene.children` | A flat view in a scene: "A `Text` is flat. Put it in a `Pin(at: …)` to show it at a place." An object outside: "A `Mesh` stands in a `Scene3D`." Branches of both kinds: "One branch gives an object, the other a flat view." |
| `scene.argument` | A flat argument on an object, with the word that does it |
| `scene.fixed` | `cover`, `lit`, `both_sides` or `casts_shadow` in the function of a `surface`: "This can't differ from place to place. Give it to `material`." |
| `scene.surface` | The function of `surface` is a value of the program: "The card runs this function, so it has to be written here or have a name." |
| `model.name` | "`chair.glb` has no material `Fabrik`. It has `Fabric`, `Oak` and `Felt`." The same for clips |
| `asset.kind`, `asset.missing` | As planned in additions 15. `.obj`, `.fbx`, `.stl`: "Mosaic reads glTF. Blender and most others write `.glb`." |
| `scene.many` (warning) | More than 1,000 equal meshes without handlers in a constant `for`: "`copies` paints them at once." |
| `scene.lights` (warning) | More than 32 lights in a constant list |
| `access.no_label` | An object with `on click` and no label |

Words from elsewhere lead here: `position`, `rotation`, `quaternion`, `lookAt`, `OrbitControls`, `InstancedMesh`, `PerspectiveCamera`, `MeshStandardMaterial`, `normalMap`, `metalness`, `bump`, `emissive`, `raycaster`, `Html`.

## 20 Order of work

After each step everything works.

| Step | What | Crates | Which programs |
| --- | --- | --- | --- |
| 1 | The second kind of view, `ScenePart`, the types, messages | `std`, `mosaic_check`, `mosaic_ir`, `mosaic_abi` | All six are checked, apart from `asset` |
| 2 | Scene, shapes, materials, light, camera, in the interpreter and with the processor | `mosaic_scene`, the small crate, `mosaic_interp`, `mosaic_paint` | 5 (standing still), 2 without the pointer |
| 3 | Hits, handlers, pins, people who move the camera, accessibility | the same | 2, 4 |
| 4 | Models, clips, `asset`, `ModelFile.read` | the same, `mosaic_check` | 1, 6 |
| 5 | The card, in windows | `mosaic_gpu`, `mosaic_rt` | all natively, once `mosaic_c` follows |
| 6 | `surface` | `mosaic_shader`, `mosaic_3d`, `mosaic_check` | 3 |
| 7 | `loop` in space, particles, terminal | `mosaic_scene`, `mosaic_tui` | 5 |

Each step brings its programs as examples with their tests, its part of the specification, and the skill.

## Changes to the language

The grammar doesn't change. These are the changes that aren't only library:

1. **Two kinds of views**: which one a call is, where each may stand, and the type `ScenePart`. It is the rule for `Span` and `TextPart` once more, and should be one rule.
2. `asset("….glb")` and `asset("….gltf")` have the type `ModelFile`, and `asset("….hdr")` is an `image`.
3. The function given to `surface` is checked like `pixel`: a place in a call where a function has to be known while compiling.
4. The names in `clips`, `colors` and `materials` are checked against a constant file.
5. `float3`, `Shape`, `Material` and `Camera` join what `animate` can move.
6. `Loop` gets four fields.
7. `style.literal` doesn't hold for materials and lights.
8. Needed, and decided already: defaults in the values of enum cases (additions 19, no. 70).

Library only: the types and views above, and four additions to `float3`. **Worth thinking about, not needed:** three of the six programs, and `examples/glass.mos`, have the same ten lines for the arrow keys. `Key.arrow: (int, int)?` would make them two.

## What the renderer lacks

Needed for what is written here, the first ones first:

1. **Opacity for one object**, also for a whole model or group, painted so that its inside doesn't show through: distances first, then colors.
2. **The way from the scene to the picture**: a public function from a place to a point and a depth. `projection` is `pub(crate)`. `Pin`s, boxes for accessibility and tests need it.
3. **The bounds of one object**, and the ball around chosen ones for the framing.
4. **Hits** that skip `inert` objects, and give the place as the object sees it.
5. **A material that shows only shadows.**
6. **A way to stop painting**, or a limit on what a picture may cost, and a count of triangles before that. A file of less than 1 kB took 25 seconds for 160 × 120 pixels.
7. **Names of materials** of a model, and new colors for them without reading the file again.
8. **Meshes** from rows of points or heights, and round lines.
9. **Functions as materials**, in both painters. The places are `src/gpu/scene.frag` and `src/surface.rs`, where color, roughness, relief and glow are known and the lights aren't yet. In the way:
   - only 12 numbers are free: the device gives 16 vectors, and 13 are used. Inputs should go into the texture with numbers;
   - all 5 textures of a draw are used, so pictures for the function need more units in `mosaic_gpu` (OpenGL ES 3.0 has 16) or those that the material leaves free;
   - the place as the object sees it isn't handed to the pixel;
   - pipelines are kept for each `How`, which needs a number for the function;
   - `raised` needs the function three times for each pixel;
   - shadows with holes go by the material, which rule 6 in chapter 12 accepts.
10. **Moving an object into another group**, or to another place in the order. Today: remove and add.

Not there, and not asked for by the six programs: fog, glow around bright things, a line around what has the focus, variants of materials, Draco and KTX2.

## What changed because a program was ugly

| Program | It was | Now |
| --- | --- | --- |
| 1, 6 | `Camera` as an object and an `Orbit` view around the scene | A value that is bound |
| 1 | `distance` for each detail, found by trying | `zoom`, relative to seeing everything |
| 1 | The whole material written anew for another fabric, and its pictures lost | `colors: ["Fabric": …]` |
| 1, 5 | `turn: .y(turn)` | `turn: turn` |
| 2, 3, 6 | `+ height / 2` at every bar, tree and file | `stands: true` |
| 2, 3 | Names placed by projecting them in the program, a frame late | `Pin(on_top: …)` |
| 3 | `Many` with its own shape, material and handlers | `copies` |
| 3 | A plane, a ray and their crossing in each drag | `d.step` |
| 3 | The sun twice, in the sky and as a light | `.sky(sun: …)` shines |
| 3 | Waves with a normal that was differentiated by hand | `raised` |
| 3 | `min_tilt`, `max_tilt`, `min_zoom`, `max_zoom` | One line in the handler |
| 6 | `model` as a type hid the best name for a variable | `ModelFile` |

Still not pretty: the arrow keys (see [above](#changes-to-the-language)), and the twenty lines of collisions in program 4, which are the game itself.

## Decisions to look at

1. **The camera and the environment are properties**, against the sketch in `gpu.md`. *Recommended.*
2. **All names in the prelude**, about 20 new ones such as `Group`, `Light` and `Copy`. *Recommended*, because `Chart` and `Table` are there too. The other way is an import with a name that isn't `space`.
3. **Pictures belong to the mesh and not to the material.** It differs from every other library. *Recommended*: only then a material is numbers.
4. **`stands`, or everything on its foot by default?** *Recommended* as written: a ball or a group turns around its middle. But three of six programs need it.
5. **The wheel belongs to the page** if there is something to scroll. *Recommended.* Maps on the web have learned this the hard way.
6. **`ModelFile.read` is a function of a type** and not of a service, although it waits. It needs nothing from outside. *Recommended.*
7. **`raised` runs the function three times.** *Recommended*, only where the function sets it.

## What is left out

- Physics, sound in space, bones that a program moves, shapes that turn into others.
- Flat views painted on a surface in space, such as a page on a phone that turns. It can come as an object `Screen(width:, height:) { … }` without changing anything here.
- An orientation in one value, and a `roll` for the camera.
- Gliding on after a flick of the camera. It fits the rule for the speed of a finger in `motion.md`.
- Names that make room for each other, and a line around an object with the focus instead of a rectangle.
- A picture of the scene in the page that the server sends, painted while compiling. Good for the first moment on the web, but it has a size and a theme.
- Two scenes with the same objects seen by two cameras: write the objects as a component and use it twice.
- Glasses and phones that place things in the room.

## Checked in the code

Read at commit `0af67a0c`. "Checked" means read, not run.

| What the design relies on | Where |
| --- | --- |
| The arguments of every view, `Image`, `Layer` | `std/ui/views.mos:4`, `:393`, `:414` |
| `float3` with `dot`, `length`, `normalized`, `mix` | `std/core/vectors.mos:23` |
| `Pointer`, `Drag`, `Wheel`, `Key` | `std/core/input.mos:18`, `:40`, `:64`, `:105` |
| `Motion`, `Transition`, `Role` | `std/core/style.mos:148`, `:196`, `:328` |
| A `Slider` takes `float`, `int`, `px` and `Duration`, but no `Ratio` (so program 6 keeps a time) | `std/ui/fields.mos:695` |
| How `Chart` tells screen readers its values | `std/ui/charts.mos:331` |
| `deg.clamp`, `clock.frame()` | `std/core/math.mos:158`, `std/core/services.mos:22` |
| 10 million calls in a constant | `spec/src/chapters/05-expressions.typ:29` |
| A rule with `hovered` sets only properties of the outermost view | `spec/src/chapters/10-style.typ:165` |
| `asset`, `TextPart` | `docs/design/additions.md:576`, `:763` |
| Node kinds, value kinds, events, and where later properties are appended | `crates/mosaic_abi/src/lib.rs:40`, `:76`, `:386`, `:358` |
| `View` as a target for all | `crates/mosaic_check/src/comps/signature.rs:190` |
| Where a `Span` may stand | `crates/mosaic_check/src/body/view/text.rs:20` |
| A node without a box | `crates/mosaic_scene/src/paint.rs:233`, `src/input/hit.rs:156` and `:184`, `src/access/walk.rs:80` and `:114` |
| `pixel` in the IR and its translation | `crates/mosaic_ir/src/view.rs:21` and `:94`, `crates/mosaic_shader/src/pixel.rs:112` |
| Code that only programs that need it bring along | `crates/mosaic_paint/src/computed.rs:67`, `src/painter.rs:79` |
| Pictures in a terminal | `crates/mosaic_scene/src/cells/painter.rs:36` |
| `MOS_INTERFACE` is 6; the runtime of native programs is built without `gpu` | `crates/mosaic_c/runtime/include/mosaic.h:23`, `crates/mosaic_c/src/whole/library.rs:33` to `:57` |
| 16 vectors for a shader, of which `u[0]` to `u[12]` are used | `crates/mosaic_gpu/src/device.rs:295`, `crates/mosaic_3d/src/gpu/scene.frag:4` and `:57` |
| The texture with numbers, one pipeline for each `How` | `crates/mosaic_3d/src/gpu/mod.rs:28`, `:109` |
| Plain materials leave out the curve for bright colors | `crates/mosaic_3d/src/shade.rs:417` |
| `Many`, `Hit`, `version`, `bounds`, `hit`, `hit_in` | `crates/mosaic_3d/src/scene.rs:41`, `:132`, `:186`, `:432`, `:439`, `:460` |
| `Camera::looking`, `Camera::showing`, `Quality`, `exposure` | `crates/mosaic_3d/src/view.rs:33`, `:54`, `:163`, `:220` |
| Studio and sky | `crates/mosaic_3d/src/environment.rs:429`, `:435` |
| The way from the scene to the picture is `pub(crate)` | `crates/mosaic_3d/src/view.rs:117` |
| A texture in the picture of a window | `crates/mosaic_gpu/src/canvas.rs:640` |

Syntax of the programs that was found in examples: `if let (a, b) = …` (`examples/apps/calendar/src/week.mos:184`), fields without `self` in a `mutating func` (`examples/apps/sheet/src/formula.mos:133`), `watch x { while x { … await clock.frame() } }` (`examples/apps/player/src/deck.mos:43`), and functions of a color literal (`examples/glass.mos`).

## Not done yet

**Look up before the programs count as right.** These points of syntax were on the way to be checked:

1. `await` in the short form of a handler, `on files(items) => await open(items.first)` (program 6).
2. `Bytes()` for no bytes (program 6), and `.map(i => { … })` in a constant (program 3).
3. `+=` on a field of the type `float2` (program 4), and `%` for `float` (program 3).
4. Whether a component may begin with `if let … else …` as its one outermost view (program 6).
5. Whether a map with one computed value is accepted for `Map<string, Color>` (program 1).
6. `open == note`, where one side is optional (program 1).
7. The tests that press "somewhere on a bar" (program 2) and lean the box for ten seconds (program 4), and all pictures: they follow from arithmetic, not from a run.

**Then:**

1. Compare with the other design and merge both into `docs/design/space.md`.
2. Declare the types of this text in a copy of `std` and let the checker read the six programs. That finds more than reading does.
3. Measure: the module for the web; `Painter` at the size of a terminal; how many pictures a second a phone without a card gets; a `surface` that runs three times.
4. Choose a limit for triangles in `ModelFile.read`. A guess to start with: 2 million, and a time for each picture after which it is painted half as large.

**Open questions**

1. Is it right that the camera is a property (decision 1)? The board should say so before step 1.
2. What holds until `motion.md` is built? The proposal is in [chapter 11](#11-motion), 4.
3. Are `TextPart` and `ScenePart` built together, and by whom?
4. Should `colors` and `materials` reach a part of a model by its name too, or only materials?
5. Does a scene that people drag things in need a word that keeps the camera still (`distance` is the answer here)?
6. Does `Scene3D` belong in the DOM backend at all, or is a page with one `.exact` first? The design works with either; the first needs the most from `mosaic_js`.
7. What does the prover say about a scene? The proposal: a view of a known size, whose objects with `on click` count as controls that can be reached.
