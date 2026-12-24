//! Small pictures that together use everything the renderer can do, with HTML that should look the same in a browser.

mod boxes;
mod groups;
mod shapes;

use mosaic_paint::{
    Affine, Border, Color, Gradient, Image, LineStyle, Painter, Path, Pixmap, Point, RRect, Rect,
    Shadow, Stop,
};

/// Size of all scenes.
pub const WIDTH: u32 = 160;
pub const HEIGHT: u32 = 120;

/// One picture.
pub struct Scene {
    pub name: &'static str,
    /// Content of a page with a white background and without margins. `{photo}` stands for the address of the test
    /// image, and `{svg}` for an `svg` tag that covers the page.
    #[allow(dead_code, reason = "not every user of the scenes looks at the HTML")]
    pub html: &'static str,
    pub paint: fn(&mut dyn Painter),
}

/// All scenes.
pub fn all() -> Vec<Scene> {
    let mut scenes = boxes::scenes();
    scenes.extend(shapes::scenes());
    scenes.extend(groups::scenes());
    scenes
}

/// Paints a scene on white.
pub fn paint(scene: &Scene, p: &mut dyn Painter) {
    p.fill_rect(rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32), Color::WHITE);
    (scene.paint)(p);
}

/// The test image: 64 by 48 pixels with a soft gradient, a sharp grid, and transparent parts.
pub fn photo() -> Pixmap {
    let pixel = |i: u32| {
        let (x, y) = (i % 64, i / 64);
        let line = x % 16 == 0 || y % 16 == 0;
        let (dx, dy) = (x as i32 - 40, y as i32 - 20);
        let [r, g, b] = if line {
            [20, 30, 60]
        } else if dx * dx + dy * dy < 100 {
            [250, 200, 40]
        } else {
            [40 + 3 * x, 200 - 2 * x, 100 + 3 * y]
        };
        let a = if x < 8 && y > 32 { 0 } else { 255 };
        [r as u8, g as u8, b as u8, a]
    };
    let bytes: Vec<u8> = (0..64 * 48).flat_map(pixel).collect();
    Pixmap::from_straight(64, 48, &bytes).unwrap()
}

/// The test image, ready to paint.
fn image() -> Image {
    Image::new(photo())
}

const fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(x, y, width, height)
}

fn round(x: f32, y: f32, width: f32, height: f32, radius: f32) -> RRect {
    RRect::uniform(rect(x, y, width, height), radius)
}

const fn at(x: f32, y: f32) -> Point {
    Point::new(x, y)
}

/// A color as in CSS: `0xRRGGBBAA`.
const fn hex(color: u32) -> Color {
    Color::hex(color)
}

fn stops(stops: &[(f32, u32)]) -> Vec<Stop> {
    let stop = |&(at, color): &(f32, u32)| Stop {
        at,
        color: hex(color),
    };
    stops.iter().map(stop).collect()
}

fn linear(area: Rect, degrees: f32, colors: &[(f32, u32)]) -> Gradient {
    Gradient::linear(area, degrees, stops(colors))
}

const fn shadow(x: f32, y: f32, blur: f32, spread: f32, color: u32) -> Shadow {
    Shadow {
        offset: at(x, y),
        blur,
        spread,
        color: hex(color),
        inset: false,
        covered: false,
    }
}

/// The shadow of a box that will be opaque.
const fn under(x: f32, y: f32, blur: f32, spread: f32, color: u32) -> Shadow {
    Shadow {
        covered: true,
        ..shadow(x, y, blur, spread, color)
    }
}

const fn dashes(width: f32, style: LineStyle) -> Border {
    Border {
        widths: [width; 4],
        style,
    }
}

fn svg(path: &str) -> Path {
    Path::from_svg(path).unwrap()
}

/// A path for a grid of 24 units, moved and made larger or smaller.
fn icon(path: &str, x: f32, y: f32, size: f32) -> Path {
    let mut path = svg(path);
    let scale = size / 24.0;
    path.transform(&Affine::translate(x, y).then_inner(&Affine::scale(scale, scale)));
    path
}
