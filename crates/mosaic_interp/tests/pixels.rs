//! Drawings with `pixel`, painted by the processor.

use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_interp::{Look, Options};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_scene::Size;

fn start(source: &str, component: Option<&str>) -> Session {
    start_with(source, component, Options::default())
}

fn start_with(source: &str, component: Option<&str>, options: Options) -> Session {
    let project = Project::single("main.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let mono = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = Rc::new(mono_with(checked.program, &mono).expect("a program that ends"));
    let setup = Setup {
        component: component.map(str::to_owned),
        size: Size::new(300.0, 400.0),
        ..Setup::default()
    };
    let platform = Box::new(Memory::default());
    let session = Session::start(program, platform, setup, options);
    let session = session.expect("the setup is right");
    assert_eq!(session.stopped(), None);
    session
}

fn act(session: &mut Session, actions: &str) {
    for action in Action::parse_all(actions).expect("these are actions") {
        session.act(&action).expect("the view is there");
    }
}

/// The second drawing shows what is behind it, 4px further to the right.
#[test]
fn a_shader_is_painted_without_a_graphics_card() {
    let source = "
draw Halves(left: Color, right: Color) {
  func pixel(at: Point, size: Size) -> Color = if at.x < size.width / 2 { left } else { right }
}
draw Moved(by: px) {
  func pixel(at: Point, size: Size, behind: Layer) -> Color = behind.at(Point(at.x + by, at.y))
}
component App {
  state right = #0000ff
  Column(align: .start) {
    Box {
      Halves(left: #ff0000, right: right, width: 40.5px, height: 20px)
      Moved(by: 4px, width: 40px, height: 20px)
    }
    Button(on click { right = #00ff00 }) { \"Change\" }
  }
}
import std.drawing.{Point, Size}
import std.ui.{Button}";
    let mut session = start(source, Some("App"));
    let colors = |session: &mut Session, places: [u32; 4]| {
        let picture = session.picture();
        let scale = picture.width() / 300;
        places.map(|x| picture.get((x * scale) as i32, (10 * scale) as i32))
    };
    // As `0xAABBGGRR`.
    let (red, blue, green) = (0xff00_00ff, 0xffff_0000, 0xff00_ff00);
    assert_eq!(
        colors(&mut session, [1, 15, 17, 39]),
        [red, red, blue, blue]
    );
    act(&mut session, "click \"Change\"");
    assert_eq!(
        colors(&mut session, [1, 15, 17, 39]),
        [red, red, green, green]
    );
}

/// Whatever a function for pixels reads, it has the values that the drawing has.
#[test]
fn a_shader_reads_what_is_around_it() {
    let source = "
theme Light: Base { color { accent = #ff0000 } }
theme Other: Light { color { accent = #00ff00 } }
app Main { theme = Light; dark_theme = Other; window Main() { App() } }
const start = 0.25
draw Parts(count: int, twice: int = count * 2, on: Color = color.accent) {
  func step(at: px, side: px) -> float = at / side
  func pixel(at: Point, size: Size) -> Color {
    let part = step(at.x, size.width)
    if part < start { return on }
    if part < float(count) / float(twice) { return color.accent }
    return if size.width == 40px && twice == 4 { on.mix(#0000ff, 100%) } else { #000000 }
  }
}
component App {
  Column(align: .start) {
    Parts(count: 2, on: #ffffff, width: 40px, height: 20px)
    Parts(count: 2, width: 40px, height: 20px)
  }
}
import std.drawing.{Point, Size}
import std.ui.{Base}";
    let mut session = start(source, None);
    let (white, red, green, blue) = (0xffff_ffff, 0xff00_00ff, 0xff00_ff00, 0xffff_0000);
    for (dark, accent) in [(false, red), (true, green), (false, red)] {
        session.set_look(Look {
            dark,
            ..Look::default()
        });
        let picture = session.picture();
        let row = |y: i32| [5, 15, 30].map(|x| picture.get(x, y));
        assert_eq!(row(10), [white, accent, blue]);
        assert_eq!(row(30), [accent, accent, blue]);
    }
}

/// It doesn't stop the program, and is told once with its place.
#[test]
fn a_pixel_that_stops_is_magenta() {
    let source = "
draw Broken(parts: int) {
  func pixel(at: Point, size: Size) -> Color {
    if at.y > 15px { panic(\"too low\") }
    return if 10 / (parts - (at.x / 10px).truncate()) > 0 { #ffffff } else { #000000 }
  }
}
component App {
  state parts = 1
  Column(align: .start) {
    Broken(parts: parts, width: 40px, height: 20px)
    Button(on click { parts = 3 }) { \"Change\" }
  }
}
import std.drawing.{Point, Size}
import std.ui.{Button}";
    let mut session = start(source, Some("App"));
    let magenta = |session: &mut Session| {
        let picture = session.picture();
        let scale = picture.width() / 300;
        let at = |x: u32, y: u32| picture.get((x * scale) as i32, (y * scale) as i32);
        [at(5, 5), at(15, 5), at(35, 5), at(5, 18)].map(|p| p == 0xffff_00ff)
    };
    assert_eq!(magenta(&mut session), [false, true, false, true]);
    assert_eq!(magenta(&mut session), [false, true, false, true]);
    let warnings = session.runtime().warnings().to_vec();
    let messages: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
    let begin = "`pixel` stops here for some pixels, which are magenta: ";
    assert_eq!(
        messages,
        [
            format!("{begin}int.divide_by_zero"),
            format!("{begin}program.panic, \"too low\"")
        ]
    );
    let text = |at: usize| {
        let span = warnings[at].span;
        &source[span.start as usize..span.end as usize]
    };
    assert_eq!(text(1), "panic(\"too low\")");
    assert!(text(0).starts_with("10 / (parts"), "{}", text(0));
    act(&mut session, "click \"Change\"");
    assert!(session.stopped().is_none());
    assert_eq!(magenta(&mut session), [false, false, true, true]);
    assert_eq!(session.runtime().warnings().len(), 2);
}

/// These run as Rust for pixels, and as Mosaic everywhere else.
#[test]
fn pixels_have_the_same_mathematics() {
    let functions = [
        "a.sin()",
        "a.cos()",
        "a.tan()",
        "(a * 1deg).sin()",
        "(a * 1deg).cos()",
        "a.exp()",
        "a.ln()",
        "a.log2()",
        "a.log10()",
        "a.cbrt()",
        "a.pow(exponent: b)",
        "a.hypot(b)",
        // A program's own functions, which are no others because of their names.
        "a.pow(more: b)",
        "a.sin(times: b)",
        "float.exp(from: a)",
    ];
    // The last digits decide about the color.
    let rows: Vec<_> = functions
        .iter()
        .map(|f| format!("{f} * 1e9 % 1.0"))
        .collect();
    let source = format!(
        "
extend float {{
  func pow(more: float) -> float = self + more
  func sin(times: float) -> float = self * times
  static func exp(from: float) -> float = from + 0.3
}}
func shade(at: Point) -> Color {{
  let a = at.x / 7px - 1.3
  let b = at.y / 13px
  let rows = [{}]
  let value = rows[(at.y / 10px).floor()]
  return if value.is_nan() {{ #ff0000 }} else {{ Color.from_channels((value.abs() * 255.0).floor(), 0, 0, 255) }}
}}
draw Pixels() {{ func pixel(at: Point, size: Size) -> Color = shade(at) }}
draw Paints() {{
  func paint(canvas: Canvas, size: Size) {{
    for x in 0..<40 {{
      for y in 0..<150 {{
        let at = Point(1px * (float(x) + 0.5), 1px * (float(y) + 0.5))
        canvas.fill_rect(Rect(1px * x, 1px * y, 1px, 1px), shade(at))
      }}
    }}
  }}
}}
component App {{
  Row(align: .start) {{
    Pixels(width: 40px, height: 150px)
    Paints(width: 40px, height: 150px)
  }}
}}
import std.drawing.{{Canvas, Point, Rect, Size}}",
        rows.join(", ")
    );
    let mut session = start(&source, Some("App"));
    let picture = session.picture();
    let mut colors = std::collections::HashSet::new();
    for y in 0..150 {
        for x in 0..40 {
            let color = picture.get(x, y);
            assert_eq!(
                color,
                picture.get(x + 40, y),
                "{} at {x}",
                functions[y as usize / 10]
            );
            colors.insert(color);
        }
    }
    assert!(colors.len() > 200, "{}", colors.len());
}

/// A hole is a second outline, and a clip stays until `restore`.
#[test]
fn paths_with_holes() {
    let source = "
func square(from: px, to: px) -> Path {
  var path = Path()
  path.move_to(Point(from, from))
  path.line_to(Point(to, from))
  path.line_to(Point(to, to))
  path.line_to(Point(from, to))
  path.close()
  return path
}
draw Frames(rule: FillRule) {
  func paint(canvas: Canvas, size: Size) {
    var ring = square(2px, 18px)
    ring.commands = ring.commands.concat(square(6px, 14px).commands)
    canvas.fill_path(ring, #ff0000, fill_rule: rule)
    canvas.save()
    canvas.translate(Point(20px, 0px))
    canvas.clip(ring, fill_rule: rule)
    canvas.clip(Rect(0px, 0px, 20px, 10px))
    canvas.fill_rect(Rect(0px, 0px, 20px, 20px), #00ff00)
    canvas.restore()
    canvas.fill_rect(Rect(0px, 20px, 40px, 4px), #0000ff)
  }
}
component App {
  Row(align: .start) {
    Frames(rule: .even_odd, width: 40px, height: 24px)
    Frames(rule: .nonzero, width: 40px, height: 24px)
  }
}
import std.drawing.{Canvas, FillRule, Path, Point, Rect, Size}";
    let mut session = start(source, Some("App"));
    let picture = session.picture();
    // As `0xAABBGGRR`.
    let (red, blue, green) = (0xff00_00ff, 0xffff_0000, 0xff00_ff00);
    let empty = picture.get(0, 0);
    for (left, middle) in [(0, None), (40, Some(()))] {
        let inside = |color: u32| middle.map_or(empty, |()| color);
        for (x, y, color) in [
            (4, 4, red),
            (10, 8, inside(red)),
            (24, 4, green),
            (30, 8, inside(green)),
            (24, 12, empty),
            (24, 22, blue),
        ] {
            assert_eq!(picture.get(left + x, y), color, "{left} {x} {y}");
        }
    }
}

/// Pictures in structs and lists, in cells and beyond the edges, and one that isn't there yet.
#[test]
fn pixels_read_pictures() {
    let source = "
struct Map { heights: image, size: int }
draw Cells(map: Map, all: (image, image), far: float) {
  func pixel(at: Point, size: Size) -> Color {
    let x = at.x / size.width
    if at.y < 10px { return map.heights.at(x, 0.5, smooth: false) }
    if at.y < 20px { return if map.heights.value(x + far, 0.5) > 2.4 { #00ff00 } else { #0000ff } }
    let other = [all.0, all.1][if x < 0.5 { 0 } else { 1 }]
    return other.at(x, 0.5, smooth: false).mix(#ffffff, 0%)
  }
}
component App {
  state shift = 0.0
  computed numbers = image.values([0.2, 1, 3, -7], width: 4)
  Column(align: .start) {
    Cells(
      map: Map(numbers, size: 4),
      all: (image.pixels([255, 0, 0, 255], width: 1), image.url(\"https://example.com/a.png\")),
      far: shift,
      width: 40px,
      height: 30px,
    )
    Image(numbers, label: \"Numbers\", width: 40px, height: 10px)
    Button(on click { shift = 9.0 }) { \"Shift\" }
  }
}
import std.drawing.{Point, Size}
import std.ui.{Button}";
    let mut session = start(source, None);
    let shown = session.picture();
    let gray = |v: u32| 0xff00_0000 | (v * 0x0001_0101);
    for (x, value) in [(5, 51), (15, 255), (25, 255), (35, 0)] {
        assert_eq!(shown.get(x, 5), gray(value), "{x}");
    }
    let (green, blue, red) = (0xff00_ff00, 0xffff_0000, 0xff00_00ff);
    assert_eq!([5, 15, 28, 35].map(|x| shown.get(x, 15)), [blue; 4]);
    assert_eq!(shown.get(25, 15), green);
    assert_eq!(shown.get(5, 25), red);
    // Clear, so that the window is seen.
    assert_eq!(shown.get(35, 25), shown.get(200, 200));
    assert_eq!(shown.get(35, 35), gray(0));
    act(&mut session, "click \"Shift\"");
    assert_eq!(session.picture().get(25, 15), blue);
}

/// Whoever only measures a window doesn't wait for it.
#[test]
fn a_drawing_may_take_only_so_many_steps() {
    let source = "
draw Hills {
  func pixel(at: Point, size: Size) -> Color {
    var high = 0
    for i in 0..<50 { high += i }
    return if high > 0 { #ff0000 } else { #0000ff }
  }
}
app Main { window Main() { Hills(width: 40px, height: 20px) } }
import std.drawing.{Point, Size}";
    let unseen = |most: Option<u64>| {
        let options = Options {
            pixel_limit: most,
            ..Options::default()
        };
        let mut session = start_with(source, None, options);
        let is_red = session.picture().get(10, 10) == 0xff00_00ff;
        let count = session.scene().unseen_pictures().len();
        assert_eq!(is_red, count == 0);
        count
    };
    // There are 800 pixels, and each takes some 50 steps.
    assert_eq!(unseen(None), 0);
    assert_eq!(unseen(Some(1_000_000)), 0);
    assert_eq!(unseen(Some(10_000)), 1);
}
