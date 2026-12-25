# `Scene3D` in the language
Status: working
Updated: 2026-12-25 09:42 UTC
Paths: `docs/design/space.md`; then `std/ui/space.mos` and the crates in its steps, as on the board

## Done
**The design is being corrected** after two reviews and the answers on the board. The design and the library, [`space-scene3d.mos`](space-scene3d.mos), are corrected. The sentences for the specification are a patch, [`space-spec.patch`](space-spec.patch), that builds. The rest of this report follows. Until then the report says what was handed in first.

The design, [`space.md`](../../design/space.md): one out of two that were written independently, with the six programs in it. Nothing of it is built. It is half as long as the shorter one.

Where the two differed, and what decided:

| Question | Taken | Why |
| --- | --- | --- |
| Turning | Three angles, not a type `Rotation` | The words of the camera, one type less, shorter in every program |
| A foot at the floor | `origin: .bottom`, not `stands: true` | One word for meshes, models and pins |
| Pictures | `picture:` of the mesh, neither a `Paint` in the material nor a struct of five pictures | With a picture in it, a material can't be the result of a shader: `gpu.unsupported` |
| A material that is a function | `surface:` beside `material:`, not inside of it | A value with a function in it isn't `Equatable`, so `Segments(options: …)` refuses it |
| Many equal things | A `for`, no `copies` | It is one draw call already |
| Dragging | `on drag(over, d)`, no rays and planes | The marker on the island follows the hills in one line |
| Hands of the camera | `Scene3D` in Mosaic around a built-in view, not in the runtime | Once for all targets |
| Distance | A cylinder around everything, not a ball | The picture gets 1.03 to 1.63 times as large in four typical scenes |
| Light | Every environment brings a lamp | None of the six programs needs a `Light` |
| Clips | `clip: "Walk"`, not a list of structs | The preview gets by with one `Select` |

## How it was tested
With the declarations [below](#the-declarations):

- `mosaic check` (0.1.0, built before) and the checker of this branch (`fe2a6972`) find no mistakes in the six programs. Three things in them differ from the document, and are planned: they import the declarations, `Bar` and `Turning` declare `at` by themselves (change 1), and `asset("chair.glb")` is a function that stands in for it (change 4).
- `python3 spec/check_grammar.py` accepts the programs as they are in the document, and `mosaic fmt` changes nothing in them.
- The tests of the programs ran in the `mosaic_interp` of this branch, through a small program that calls `Runtime::run_test`, with stand-ins that lie side by side and without `matches_picture`. Five of six pass. The one of the chair stops where it compares a place before and after turning, because nothing turns yet: `test.expect`, "the left side is 24px, the right side is 24px".
- What no program uses was checked by itself: `Light`, `Environment.with`, `Camera.from`, `picture:`, `.triangles`, `clip_time`, `surface: wood` with the name of a function.
- Two functions `(Surface) -> Material` translate when the `pixel` of a `draw` calls them. With `picture: image? = none` in `Material`, the same program is refused.
- The distance of the camera was compared with a search over 7,200 points of the cylinder, in 1,000 random cases. The largest difference is 4 in 10 million. With `parallel` it never cut anything off in 2,000 cases.

Checking found what reading hadn't: `Color.mix` is a function of values, `Found` has no `drop` yet, the token group `look` hides a function of that name, and `int * float` needs a conversion. The programs of the older drafts had the first three.

Not tried: any picture, hands, pins behind things, a screen reader, a terminal, the size on the web. All numbers for time and size in the design are from the README of `mosaic_3d`.

## Questions
1. The camera and the environment are properties, against the sketch in `gpu.md`. Is that right? *Meanwhile: yes.*
2. `ScenePart` and `TextPart` are one rule: a component is what its outermost view is. `TextPart` belongs to `language-3`. Who builds the rule? *Meanwhile: `ScenePart` is built so that `TextPart` only adds a kind.*
3. 18 new names in the prelude. *Meanwhile: yes, as for `Chart` and `Table`. Those of a program hide them. Seven are names in examples already, such as `Shape` and `Camera`.*
4. `library-2` adds `asset.text(…)` and `asset.names(…)`. Is a model `asset("chair.glb")`, by its ending as in additions 15, or `asset.model("chair.glb")`? *Meanwhile: by its ending.*
5. "Turn" is a stop for Tab after each scene that people can turn. Somebody should try it with a real screen reader. *Meanwhile: as designed.*

## For others
- **`docs/design/gpu.md`**, chapter 3: the sketch has `Camera`, `Environment` and `Light` as children and `turn: .y(turn)`. It should become a link to `space.md`.
- **`docs/design/additions.md`** 15: in the table of endings, `glb` gives `ModelData` and not `Bytes`.
- **`language-3`**: step 1 needs defaults in the cases of enums, and step 4 `event != none`. Both are on that branch.
- **`moments-2`**: on a thing, `rotate` of a `Transition` or a `Loop` is its `turn`. `Motions` gets nothing new.
- **`library-2`**: the table `KINDS` in `crates/mosaic_check/src/assets.rs` gets a row for models.
- **`mosaic_c` and `mosaic_js`**: what they need is at the end of [Steps](../../design/space.md#steps).

## To go on
Step 1 of the design: the declarations below become `std/ui/space.mos`, without the parts that only stand in for something. `crates/mosaic_check/src/comps/signature.rs` takes every built-in component that isn't a kind of node for the list `View`, so `ScenePart` needs a place of its own there. `body/view/text.rs` shows how a `Span` is kept where it belongs.

### The declarations
```mosaic
//! What std/ui/space.mos would declare, for the checker alone. The bodies are stand-ins and show nothing in space.

/// Things in space, seen by a camera.
export component Scene3D {
  /// What it shows, for people who can't see it. `.decorative` if it says nothing.
  property label: Label
  /// From where it is seen. With `bind`, people can turn it and come closer.
  property camera: Camera = Camera()
  /// The light from all around, and what shiny things reflect.
  property environment: Environment = .studio
  /// The wheel comes closer too. Otherwise it scrolls the page, and only Control or Command with it comes closer.
  property wheel_zooms: bool = false
  property children: View
  event camera_change?(camera: Camera)
  Box(label: label) { children }
}

/// From where a scene is seen.
export struct Camera {
  /// Around what it looks at: 0deg is the front, 90deg the right side.
  turn: deg = 0deg
  /// 0deg is level with it, 90deg looks down from straight above.
  tilt: deg = 15deg
  /// 2 is half as far away.
  zoom: float = 1.0
  /// What is in the middle. `none` is the middle of everything.
  look_at: float3? = none
  /// How far away it is at `zoom: 1`. `none` is as near as shows everything.
  distance: float? = none
  /// How much it sees along the shorter side.
  angle: deg = 40deg
  /// Far things are as large as near ones, as in a plan.
  parallel: bool = false

  /// A camera that stands at a place.
  static func from(place: float3, look_at: float3 = .zero, angle: deg = 40deg) -> Camera {
    let way = place - look_at
    return Camera(turn: way.turn, tilt: way.tilt, look_at: look_at, distance: way.length, angle: angle)
  }
}

export extend float3 {
  /// At a right angle to both.
  func cross(other: float3) -> float3 =
    float3(y * other.z - z * other.y, z * other.x - x * other.z, x * other.y - y * other.x)
  /// The `turn` of something that looks in this direction.
  computed turn: deg = x.atan2(z)
  /// The `tilt` of something that looks in this direction.
  computed tilt: deg = y.atan2((x * x + z * z).sqrt())
}

/// The light from all around.
export struct Environment {
  kind: Surroundings
  strength: float = 1.0
  /// Its own lamp, which casts soft shadows. 0 turns it off.
  lamp: float = 1.0
  /// Whether it is seen behind everything. Otherwise the `background` of the view is.
  visible: bool = false

  /// A gray room with large lamps.
  const studio: Environment = Environment(.studio)
  /// A clear sky, with the sun in this direction.
  static func sky(sun: float3) -> Environment = Environment(.sky(sun))
  /// The same light from everywhere.
  static func even(color: Color) -> Environment = Environment(.even(color))
}
export enum Surroundings { case studio  case sky(sun: float3)  case even(color: Color) }

/// Things that move, turn and grow together.
export component Group {
  property children: View
  property at: float3 = .zero
  property turn: deg = 0deg
  property tilt: deg = 0deg
  property roll: deg = 0deg
  event click?(hit: Hit, p: Pointer)
  event drag?(over: Hit?, d: Drag)
  Box { children }
}

/// A shape made of a material.
export component Mesh {
  property shape: Shape
  property material: Material = Material()
  /// Laid over it once. The color of the material is multiplied with it.
  property picture: image? = none
  /// Says what the material is at each place.
  property surface: ((Surface) -> Material)? = none
  /// The point of it that is at `at`. `none` is the middle, and the ground for `.heights`.
  property origin: Align? = none
  property children: View? = none
  property at: float3 = .zero
  property turn: deg = 0deg
  property tilt: deg = 0deg
  property roll: deg = 0deg
  event click?(hit: Hit, p: Pointer)
  event drag?(over: Hit?, d: Drag)
  Box {
    if let children = children { children }
  }
}

export enum Shape {
  case rounded_box(width: float, height: float, depth: float, radius: float)
  /// Lies flat and looks up.
  case plane(width: float, depth: float)
  /// Stands and looks to the front.
  case panel(width: float, height: float)
  case sphere(radius: float)
  case cylinder(radius: float, height: float)
  case cone(radius: float, height: float)
  case capsule(radius: float, height: float)
  /// Lies flat.
  case ring(radius: float, thickness: float)
  /// Lies flat and looks up.
  case disc(radius: float)
  /// A picture of `image.values`, or a gray one: 1 is as high as `height`. Its first row is at the back.
  case heights(values: image, width: float, depth: float, height: float)
  /// `corners` has three numbers of `points` for each triangle, against the clock as seen from outside.
  case triangles(points: List<float3>, corners: List<int>)

  // A case with a default, once they exist.
  static func box(width: float, height: float, depth: float, radius: float = 0.0) -> Shape =
    .rounded_box(width, height, depth, radius)

  /// Land from a function that says how high it is at `x` and `z`. It is asked `steps` times each way.
  static func land(width: float, depth: float, steps: int = 128, height: (float, float) -> float) -> Shape {
    let at = (i: int, long: float) => long * (float(i) / float(steps - 1) - 0.5)
    let all = (0..<steps * steps).map(i => height(at(i % steps, width), at(i / steps, depth)).to_float32())
    return .heights(image.values(all, width: steps), width, depth, height: 1)
  }
}

/// How a surface looks. Only numbers, so that it can move, be compared, and be the result of a function.
export struct Material {
  color: Color = .white
  /// 0 is a mirror, and 1 is like chalk.
  roughness: float = 0.5
  metal: float = 0.0
  /// A clear layer on top.
  coat: float = 0.0
  /// Light of its own.
  glow: Color = .black
  cover: Cover = .auto
  /// `false` is exactly its color, whatever light there is: for data and labels.
  lit: bool = true
  both_sides: bool = false

  static func glass(color: Color = .white) -> Material = Material(color, roughness: 0.05, cover: .glass)
  /// Nothing but the shadows that fall on it.
  const shadow: Material = Material(cover: .shadow)
}

export enum Cover {
  /// As solid as its color says.
  case auto
  /// Light takes the color on its way through, and reflections stay.
  case glass
  /// Only the shadows that fall on it.
  case shadow
}

/// A model from a file.
export component Model {
  property data: ModelData
  /// Other colors for materials of the file, by their names. Their pictures stay.
  property colors: Map<string, Color> = [:]
  property surface: ((Surface) -> Material)? = none
  /// The movement that it makes, again and again.
  property clip: string? = none
  /// Shows only this moment of the clip.
  property clip_time: Duration? = none
  property origin: Align? = none
  property children: View? = none
  property at: float3 = .zero
  property turn: deg = 0deg
  property tilt: deg = 0deg
  property roll: deg = 0deg
  event click?(hit: Hit, p: Pointer)
  event drag?(over: Hit?, d: Drag)
  Box {
    if let children = children { children }
  }
}

/// What is in a glTF file: `asset("chair.glb")`.
export struct ModelData {
  clips: List<ModelClip> = []
  materials: List<string> = []
  /// Its width, height and depth.
  size: float3 = .zero
  triangles: int = 0

  async static func read(data: Bytes) -> Result<ModelData, ModelError> =
    if data.count < 20 { .error(.damaged("It is too short")) } else { .ok(ModelData()) }
}
export struct ModelClip { name: string, length: Duration }
export enum ModelError {
  case damaged(string)
  case unsupported(string)
  case too_large

  computed message: string = match self {
    case damaged(why) => why
    case unsupported(what) => what
    case too_large => "It has too many triangles"
  }
}
/// `asset("….glb")`, once the ending says the type.
export func model_asset(path: string) -> ModelData = ModelData(materials: [path])

/// A lamp besides that of the environment.
export component Light {
  property kind: LightKind = .sun
  property at: float3 = .zero
  property look_at: float3 = .zero
  /// A darker one shines less.
  property color: Color = .white
  property shadows: bool = true
  Box()
}
export enum LightKind {
  /// Equally strong everywhere.
  case sun
  /// To all sides. A white thing at the distance `reach` is white.
  case point(reach: float)
  case spot(angle: deg, reach: float)
}

/// Flat views at a place, in their own size and always toward the viewer.
export component Pin {
  property children: View
  property at: float3 = .zero
  /// The point of them that is at `at`. `.bottom` lets them stand on it.
  property origin: Align = .center
  /// Shown even if something is in front of the place.
  property in_front: bool = false
  Box { children }
}

/// Where a thing was hit.
export struct Hit {
  /// In the thing that has the handler.
  at: float3
  /// In the whole scene.
  scene_at: float3
  /// Where the surface looks to, in the thing.
  normal: float3
  /// The place in a picture on it, from 0 to 1 from the top left.
  uv: float2
  /// The part of a `Model`, as the file calls it.
  part: string = ""
}

/// A place on a surface, for a material that is a function. The words are those of [Hit].
export struct Surface {
  at: float3
  scene_at: float3
  normal: float3
  uv: float2
  /// Toward the camera, in the thing.
  eye: float3
  /// Since the thing came. 0s in tests and with less motion.
  time: Duration
  /// What `material`, `picture`, or the file say here.
  material: Material
}
```
