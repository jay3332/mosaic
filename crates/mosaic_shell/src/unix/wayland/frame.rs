//! Title bar, edges and shadow for desktops that leave them to programs, which is GNOME.

use super::Globals;
use super::buffer::Buffers;
use super::ffi::{Arg, Connection, Proxy};
use super::protocol::*;
use super::window::attach;
use crate::app::{App, PixelFormat, Target};
use crate::geometry::{Damage, Metrics, Point, Rect, Size};
use crate::options::Edge;

/// Height of the title bar in logical pixels.
pub(super) const BAR: f32 = 36.0;
/// Width of the edges, where the shadow is and the window can be resized.
const EDGE: f32 = 12.0;
/// How far from a corner an edge resizes both ways.
const CORNER: f32 = 24.0;
/// Size of a button and the space each has.
const BUTTON: f32 = 24.0;
const BUTTON_SPACE: f32 = 34.0;
const RADIUS: f32 = 10.0;

/// What a place in the frame does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Title,
    Minimize,
    Maximize,
    Close,
    Edge(Edge),
}

/// One rectangle of the frame.
struct Piece {
    surface: Proxy,
    subsurface: Proxy,
    viewport: Option<Proxy>,
    buffers: Buffers,
    /// Relative to the window's content.
    area: Rect,
}

pub(super) struct Frame {
    /// The title bar, then the edges at the top, bottom, left and right.
    pieces: [Piece; 5],
    pub(super) hover: Option<Part>,
    pub(super) pressed: Option<Part>,
    dirty: bool,
}

/// What the frame depends on.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    pub(super) title: &'a str,
    pub(super) metrics: Metrics,
    pub(super) dark: bool,
    pub(super) active: bool,
    pub(super) maximized: bool,
    /// No edges.
    pub(super) fills: bool,
    pub(super) resizable: bool,
}

impl Frame {
    pub(super) fn new(c: &Connection, g: &Globals, subcompositor: Proxy, parent: Proxy) -> Self {
        let piece = || {
            let surface = c.create(
                g.compositor,
                wl_compositor::CREATE_SURFACE,
                &WL_SURFACE,
                &[Arg::New],
            );
            let args = [Arg::New, Arg::Object(surface), Arg::Object(parent)];
            Piece {
                surface,
                subsurface: c.create(
                    subcompositor,
                    wl_subcompositor::GET_SUBSURFACE,
                    &WL_SUBSURFACE,
                    &args,
                ),
                viewport: g.viewporter.map(|v| {
                    let args = [Arg::New, Arg::Object(surface)];
                    c.create(v, wp_viewporter::GET_VIEWPORT, &WP_VIEWPORT, &args)
                }),
                buffers: Buffers::new(true),
                area: Rect::default(),
            }
        };
        Self {
            pieces: std::array::from_fn(|_| piece()),
            hover: None,
            pressed: None,
            dirty: true,
        }
    }

    /// Draw it again before the next frame.
    pub(super) fn changed(&mut self) {
        self.dirty = true;
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.dirty && self.pieces.iter().all(|p| p.buffers.has_free())
    }

    pub(super) fn surfaces(&self) -> impl Iterator<Item = Proxy> {
        self.pieces.iter().map(|p| p.surface)
    }

    /// Which piece a surface is.
    pub(super) fn piece(&self, surface: Proxy) -> Option<usize> {
        self.pieces.iter().position(|p| p.surface == surface)
    }

    pub(super) fn released(&mut self, buffer: Proxy) -> bool {
        self.pieces.iter_mut().any(|p| p.buffers.released(buffer))
    }

    /// What is at a position in a piece.
    pub(super) fn part(&self, piece: usize, at: Point, resizable: bool) -> Part {
        let area = self.pieces[piece].area;
        if piece == 0 {
            return bar_part(at, area.width, resizable);
        }
        if !resizable {
            return Part::Title;
        }
        let window = Size::new(self.pieces[0].area.width, self.pieces[3].area.height);
        Part::Edge(edge(Point::new(at.x + area.x, at.y + area.y + BAR), window))
    }

    /// The pointer is over another part, or none. True if that looks different.
    pub(super) fn set_hover(&mut self, part: Option<Part>) -> bool {
        let button = |p: Option<Part>| p.filter(|p| !matches!(p, Part::Title | Part::Edge(_)));
        let changed = button(self.hover) != button(part);
        self.hover = part;
        self.dirty |= changed;
        changed
    }

    /// Draws all pieces. They appear with the window's next commit.
    pub(super) fn draw(&mut self, c: &Connection, shm: Proxy, app: &mut dyn App, look: Look<'_>) {
        self.dirty = false;
        let Size { width, height } = look.metrics.size;
        let full = height + BAR;
        let areas = [
            Rect::new(0.0, -BAR, width, BAR),
            Rect::new(-EDGE, -BAR - EDGE, width + 2.0 * EDGE, EDGE),
            Rect::new(-EDGE, height, width + 2.0 * EDGE, EDGE),
            Rect::new(-EDGE, -BAR, EDGE, full),
            Rect::new(width, -BAR, EDGE, full),
        ];
        let (hover, pressed) = (self.hover, self.pressed);
        for (i, piece) in self.pieces.iter_mut().enumerate() {
            let hidden = i > 0 && look.fills;
            let moved = piece.area != areas[i];
            piece.area = areas[i];
            if hidden {
                c.call(
                    piece.surface,
                    wl_surface::ATTACH,
                    &[Arg::Null, Arg::Int(0), Arg::Int(0)],
                );
                c.call(piece.surface, wl_surface::COMMIT, &[]);
                continue;
            }
            if i > 0 && !moved && piece.buffers.has_picture() {
                // Shadows only depend on the size.
                continue;
            }
            let scale = look.metrics.scale;
            let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
            let (w, h) = (pixels(areas[i].width), pixels(areas[i].height));
            let Some(drawing) = piece.buffers.acquire(c, shm, w, h) else {
                self.dirty = true;
                continue;
            };
            let len = drawing.stride as usize * h as usize;
            // SAFETY: the memory has room for these pixels, and the server isn't reading it.
            let out = unsafe { std::slice::from_raw_parts_mut(drawing.memory.pixels(len), len) };
            let mut picture = Picture {
                pixels: out,
                width: w,
                height: h,
                stride: drawing.stride,
                scale,
            };
            if i == 0 {
                draw_bar(&mut picture, app, look, hover, pressed);
            } else {
                draw_shadow(&mut picture, areas[i], Size::new(width, height));
            }
            let place = [Arg::Int(areas[i].x as i32), Arg::Int(areas[i].y as i32)];
            c.call(piece.subsurface, wl_subsurface::SET_POSITION, &place);
            if let Some(viewport) = piece.viewport {
                let size = [
                    Arg::Int(areas[i].width as i32),
                    Arg::Int(areas[i].height as i32),
                ];
                c.call(viewport, wp_viewport::SET_DESTINATION, &size);
            } else if c.version(piece.surface) >= 3 {
                c.call(
                    piece.surface,
                    wl_surface::SET_BUFFER_SCALE,
                    &[Arg::Int(scale as i32)],
                );
            }
            let all = Damage::ALL.clipped(w, h);
            if let Some(buffer) = piece.buffers.present(c, drawing.slot, all) {
                attach(c, piece.surface, buffer, &all, w, h);
            }
            c.call(piece.surface, wl_surface::COMMIT, &[]);
        }
    }

    pub(super) fn destroy(self, c: &Connection) {
        for piece in self.pieces {
            if let Some(viewport) = piece.viewport {
                c.end(viewport, wp_viewport::DESTROY);
            }
            c.end(piece.subsurface, wl_subsurface::DESTROY);
            c.end(piece.surface, wl_surface::DESTROY);
            piece.buffers.destroy(c);
        }
    }
}

/// Buttons from the right, with the position of their center.
fn buttons(width: f32, resizable: bool) -> impl Iterator<Item = (Part, f32)> {
    [
        Some(Part::Close),
        resizable.then_some(Part::Maximize),
        Some(Part::Minimize),
    ]
    .into_iter()
    .flatten()
    .enumerate()
    .map(move |(i, part)| (part, width - BUTTON_SPACE * (i as f32 + 0.5) - 2.0))
}

fn bar_part(at: Point, width: f32, resizable: bool) -> Part {
    buttons(width, resizable)
        .find(|(_, x)| (at.x - x).abs() <= BUTTON_SPACE / 2.0)
        .map_or(Part::Title, |(part, _)| part)
}

/// Which edge a place outside the window is at. The window's top left corner is at 0, 0.
fn edge(at: Point, window: Size) -> Edge {
    let left = at.x < CORNER;
    let right = at.x >= window.width - CORNER;
    let top = at.y < CORNER;
    let bottom = at.y >= window.height - CORNER;
    match (at.y < 0.0, at.y >= window.height, at.x < 0.0) {
        (true, _, _) if left => Edge::TopLeft,
        (true, _, _) if right => Edge::TopRight,
        (true, _, _) => Edge::Top,
        (_, true, _) if left => Edge::BottomLeft,
        (_, true, _) if right => Edge::BottomRight,
        (_, true, _) => Edge::Bottom,
        (_, _, true) if top => Edge::TopLeft,
        (_, _, true) if bottom => Edge::BottomLeft,
        (_, _, true) => Edge::Left,
        _ if top => Edge::TopRight,
        _ if bottom => Edge::BottomRight,
        _ => Edge::Right,
    }
}

struct Picture<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
    stride: u32,
    scale: f32,
}

impl Picture<'_> {
    /// Calls `f` with every pixel of an area and its center, both in logical pixels.
    fn each(&mut self, area: Rect, mut f: impl FnMut(&mut u32, Point)) {
        let clip = |v: f32, max: u32| (v * self.scale).clamp(0.0, max as f32) as u32;
        let (x0, x1) = (
            clip(area.x, self.width),
            clip(area.x + area.width, self.width),
        );
        let (y0, y1) = (
            clip(area.y, self.height),
            clip(area.y + area.height, self.height),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let center =
                    Point::new((x as f32 + 0.5) / self.scale, (y as f32 + 0.5) / self.scale);
                f(&mut self.pixels[(y * self.stride + x) as usize], center);
            }
        }
    }
}

/// Puts a gray with this much coverage over a premultiplied pixel.
fn blend(pixel: &mut u32, gray: u8, coverage: f32) {
    let coverage = coverage.clamp(0.0, 1.0);
    let mix =
        |old: u8, new: f32| (f32::from(old) * (1.0 - coverage) + new * coverage).round() as u8;
    let [b, g, r, a] = pixel.to_le_bytes();
    let gray = f32::from(gray);
    *pixel = u32::from_le_bytes([mix(b, gray), mix(g, gray), mix(r, gray), mix(a, 255.0)]);
}

fn draw_bar(
    p: &mut Picture<'_>,
    app: &mut dyn App,
    look: Look<'_>,
    hover: Option<Part>,
    pressed: Option<Part>,
) {
    let width = look.metrics.size.width;
    let (back, line, ink) = match (look.dark, look.active) {
        (false, true) => (0xeb, 0xcf, 0x2e),
        (false, false) => (0xf6, 0xe0, 0x90),
        (true, true) => (0x30, 0x1c, 0xf2),
        (true, false) => (0x26, 0x18, 0x80),
    };
    let radius = if look.fills { 0.0 } else { RADIUS };
    let sharp = p.scale;
    p.each(Rect::new(0.0, 0.0, width, BAR), |pixel, at| {
        // Round corners at the top.
        let dx = (radius - at.x).max(at.x - (width - radius)).max(0.0);
        let dy = (radius - at.y).max(0.0);
        let inside = (radius - (dx * dx + dy * dy).sqrt()) * sharp + 0.5;
        let gray = if at.y > BAR - 1.0 { line } else { back };
        *pixel = 0;
        blend(pixel, gray, if radius == 0.0 { 1.0 } else { inside });
    });
    draw_title(p, app, look, width - BUTTON_SPACE * 3.0 - 16.0);
    for (part, x) in buttons(width, look.resizable) {
        let y = BAR / 2.0;
        let area = Rect::new(x - BUTTON / 2.0, y - BUTTON / 2.0, BUTTON, BUTTON);
        let strength = match (hover == Some(part), pressed == Some(part)) {
            (true, true) => 0.22,
            (true, false) => 0.12,
            _ => 0.0,
        };
        p.each(area, |pixel, at| {
            let (dx, dy) = (at.x - x, at.y - y);
            let disc = (BUTTON / 2.0 - (dx * dx + dy * dy).sqrt()) * sharp + 0.5;
            blend(pixel, ink, disc.clamp(0.0, 1.0) * strength);
            blend(pixel, ink, symbol(part, look.maximized, dx, dy, sharp));
        });
    }
}

/// How much of a pixel the line of a button's symbol covers, by the distance from the center.
fn symbol(part: Part, maximized: bool, dx: f32, dy: f32, sharp: f32) -> f32 {
    const SIZE: f32 = 4.5;
    const HALF_LINE: f32 = 0.7;
    let segment = |ax: f32, ay: f32, bx: f32, by: f32| {
        let (vx, vy) = (bx - ax, by - ay);
        let t = (((dx - ax) * vx + (dy - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        ((dx - ax - t * vx).powi(2) + (dy - ay - t * vy).powi(2)).sqrt()
    };
    // Distance to the outline of a square.
    let square = |cx: f32, cy: f32, half: f32| {
        let (qx, qy) = ((dx - cx).abs() - half, (dy - cy).abs() - half);
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        (outside + qx.max(qy).min(0.0)).abs()
    };
    let distance = match part {
        Part::Close => segment(-SIZE, -SIZE, SIZE, SIZE).min(segment(-SIZE, SIZE, SIZE, -SIZE)),
        Part::Minimize => segment(-SIZE, SIZE, SIZE, SIZE),
        Part::Maximize if maximized => {
            let corner = segment(-1.5, -SIZE, SIZE, -SIZE).min(segment(SIZE, -SIZE, SIZE, 1.5));
            square(-1.5, 1.5, SIZE - 1.5).min(corner)
        }
        Part::Maximize => square(0.0, 0.0, SIZE),
        Part::Title | Part::Edge(_) => return 0.0,
    };
    ((HALF_LINE - distance) * sharp + 0.5).clamp(0.0, 1.0)
}

/// Lets the program draw the title, and puts it on the bar.
fn draw_title(p: &mut Picture<'_>, app: &mut dyn App, look: Look<'_>, width: f32) {
    let left = (12.0 * p.scale) as u32;
    let (w, h) = ((width.max(0.0) * p.scale) as u32, p.height);
    if w == 0 || look.title.is_empty() {
        return;
    }
    let mut pixels = vec![0; w as usize * h as usize];
    app.title(
        look.title,
        look.dark,
        Target {
            pixels: &mut pixels,
            width: w,
            height: h,
            stride: w,
            format: PixelFormat::Bgra,
            scale: p.scale,
            age: 0,
            stale: Damage::ALL,
            time: crate::platform::now(),
            previous: None,
        },
    );
    let strength = if look.active { 256 } else { 144 };
    for (y, row) in pixels.chunks_exact(w as usize).enumerate() {
        let start = y * p.stride as usize + left as usize;
        let end = (y * p.stride as usize + p.width as usize).max(start);
        for (under, over) in p.pixels[start..end].iter_mut().zip(row) {
            let over = over.to_le_bytes().map(|v| u32::from(v) * strength / 256);
            let below = under.to_le_bytes();
            let mix =
                |i: usize| (over[i] + u32::from(below[i]) * (255 - over[3]) / 255).min(255) as u8;
            *under = u32::from_le_bytes(std::array::from_fn(mix));
        }
    }
}

fn draw_shadow(p: &mut Picture<'_>, area: Rect, content: Size) {
    let sharp = p.scale;
    let (width, height) = (content.width, content.height + BAR);
    p.each(Rect::new(0.0, 0.0, area.width, area.height), |pixel, at| {
        let (x, y) = (at.x + area.x, at.y + area.y + BAR);
        // Distance from the window, whose upper corners are round.
        let round = if y < height / 2.0 { RADIUS } else { 0.0 };
        let dx = (round - x).max(x - (width - round)).max(0.0);
        let dy = (round - y).max(y - (height - round)).max(0.0);
        let distance = ((dx * dx + dy * dy).sqrt() - round).max(0.0);
        let fade = (1.0 - distance / EDGE).max(0.0);
        // A thin line around the window, and the shadow.
        let line = (1.0 - (distance - 0.5).abs() * sharp).clamp(0.0, 1.0) * 0.18;
        let alpha = (0.28 * fade * fade).max(line);
        *pixel = ((alpha * 255.0) as u32) << 24;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_corners() {
        let window = Size::new(400.0, 300.0);
        let at = |x, y| edge(Point::new(x, y), window);
        assert_eq!(at(-5.0, -5.0), Edge::TopLeft);
        assert_eq!(at(200.0, -5.0), Edge::Top);
        assert_eq!(at(390.0, -1.0), Edge::TopRight);
        assert_eq!(at(-1.0, 150.0), Edge::Left);
        assert_eq!(at(-1.0, 290.0), Edge::BottomLeft);
        assert_eq!(at(401.0, 150.0), Edge::Right);
        assert_eq!(at(401.0, 10.0), Edge::TopRight);
        assert_eq!(at(200.0, 305.0), Edge::Bottom);
        assert_eq!(at(405.0, 305.0), Edge::BottomRight);
    }

    #[test]
    fn buttons_of_the_title_bar() {
        let at = |x, resizable| bar_part(Point::new(x, 10.0), 400.0, resizable);
        assert_eq!(at(390.0, true), Part::Close);
        assert_eq!(at(350.0, true), Part::Maximize);
        assert_eq!(at(315.0, true), Part::Minimize);
        assert_eq!(at(350.0, false), Part::Minimize);
        assert_eq!(at(100.0, true), Part::Title);
    }

    #[test]
    fn symbols_have_ink_only_on_their_lines() {
        let ink = |part, dx, dy| symbol(part, false, dx, dy, 1.0);
        assert_eq!(ink(Part::Close, 0.0, 0.0), 1.0);
        assert_eq!(ink(Part::Close, 0.0, 4.0), 0.0);
        assert_eq!(ink(Part::Maximize, 0.0, 0.0), 0.0);
        assert_eq!(ink(Part::Maximize, 4.5, 0.0), 1.0);
        assert_eq!(ink(Part::Minimize, 0.0, 4.5), 1.0);
        assert_eq!(ink(Part::Title, 0.0, 0.0), 0.0);
    }

    #[test]
    fn blending_keeps_colors_premultiplied() {
        let mut pixel = 0;
        blend(&mut pixel, 200, 0.5);
        assert_eq!(pixel, 0x8064_6464);
        blend(&mut pixel, 0, 1.0);
        assert_eq!(pixel, 0xff00_0000);
    }
}
