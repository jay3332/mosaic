//! Title bar, edges and shadow for desktops that leave them to programs, which is GNOME.

use super::Globals;
use super::buffer::Buffers;
use super::ffi::{Arg, Connection, Proxy};
use super::protocol::*;
use super::window::attach;
use crate::app::{App, PixelFormat, Target};
use crate::geometry::{Damage, Metrics, Point, Rect, Size};
use crate::options::Edge;
use crate::platform::settings::{TitleButton, TitleButtons};

/// Height of the title bar in logical pixels.
pub(super) const BAR: f32 = 36.0;
/// Width of the edges, where the shadow is and the window can be resized.
const EDGE: f32 = 12.0;
/// How far from a corner an edge resizes both ways.
const CORNER: f32 = 24.0;
/// Size of a button, the space each has, and that before the first one.
const BUTTON: f32 = 24.0;
const BUTTON_SPACE: f32 = 34.0;
const MARGIN: f32 = 2.0;
/// Between the title and what is next to it.
const TITLE_MARGIN: f32 = 12.0;
/// Three buttons, and some space to drag the window by.
pub(super) const LEAST_WIDTH: f32 = 3.0 * BUTTON_SPACE + 2.0 * MARGIN + 2.0 * TITLE_MARGIN;
const RADIUS: f32 = 10.0;

/// What a place in the frame does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Title,
    Button(TitleButton),
    Edge(Edge),
}

/// Edges of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sides {
    pub(super) left: bool,
    pub(super) right: bool,
    pub(super) top: bool,
    pub(super) bottom: bool,
}

impl Sides {
    pub(super) fn all(yes: bool) -> Self {
        Self {
            left: yes,
            right: yes,
            top: yes,
            bottom: yes,
        }
    }
}

/// One rectangle of the frame.
struct Piece {
    surface: Proxy,
    subsurface: Proxy,
    viewport: Option<Proxy>,
    buffers: Buffers,
    /// Relative to the window's content.
    area: Rect,
    /// What the picture that is shown depends on, for the edges.
    shown: Option<(Rect, f32, Shade)>,
}

pub(super) struct Frame {
    /// The title bar, then the edges at the top, bottom, left and right.
    pieces: [Piece; 5],
    /// Where the title bar's buttons were drawn: the middle of each.
    buttons: Vec<(TitleButton, f32)>,
    /// The edges that can be dragged.
    free: Sides,
    pub(super) hover: Option<Part>,
    pub(super) pressed: Option<Part>,
    dirty: bool,
}

/// What the frame depends on.
#[derive(Clone, Copy)]
pub(super) struct Look<'a> {
    pub(super) title: &'a str,
    pub(super) buttons: &'a TitleButtons,
    pub(super) metrics: Metrics,
    pub(super) dark: bool,
    pub(super) high_contrast: bool,
    pub(super) active: bool,
    pub(super) maximized: bool,
    /// The edges that don't touch another window or the end of the screen.
    pub(super) free: Sides,
}

impl Look<'_> {
    fn radius(&self) -> f32 {
        let free = self.free == Sides::all(true);
        if free { RADIUS } else { 0.0 }
    }

    fn shade(&self) -> Shade {
        Shade {
            size: Size::new(self.metrics.size.width, self.metrics.size.height + BAR),
            radius: self.radius(),
            dark: self.dark,
            high_contrast: self.high_contrast,
            active: self.active,
        }
    }
}

impl Frame {
    pub(super) fn new(
        c: &Connection,
        g: &Globals,
        subcompositor: Proxy,
        parent: Proxy,
        resizable: bool,
    ) -> Self {
        let piece = |i: usize| {
            let surface = c.create(
                g.compositor,
                wl_compositor::CREATE_SURFACE,
                &WL_SURFACE,
                &[Arg::New],
            );
            if i > 0 && !resizable {
                // Clicks on the shadow are for what is behind.
                let new = [Arg::New];
                let opcode = wl_compositor::CREATE_REGION;
                let nothing = c.create(g.compositor, opcode, &WL_REGION, &new);
                let args = [Arg::Object(nothing)];
                c.call(surface, wl_surface::SET_INPUT_REGION, &args);
                c.end(nothing, wl_region::DESTROY);
            }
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
                shown: None,
            }
        };
        Self {
            pieces: std::array::from_fn(piece),
            buttons: Vec::new(),
            free: Sides::all(true),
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

    /// What is at a position in a piece. None outside of the title bar, where a pointer gets that was pressed on it.
    pub(super) fn part(&self, piece: usize, at: Point) -> Option<Part> {
        let area = self.pieces[piece].area;
        if piece == 0 {
            return bar_part(at, area.width, &self.buttons);
        }
        let window = Size::new(self.pieces[0].area.width, self.pieces[3].area.height);
        let at = Point::new(at.x + area.x, at.y + area.y + BAR);
        Some(Part::Edge(edge(at, window, self.free)))
    }

    /// The pointer is over another part, or none. True if that looks different.
    pub(super) fn set_hover(&mut self, part: Option<Part>) -> bool {
        let button = |p: Option<Part>| p.filter(|p| matches!(p, Part::Button(_)));
        let changed = button(self.hover) != button(part);
        self.hover = part;
        self.dirty |= changed;
        changed
    }

    /// Nothing is pressed any more, and nothing happens.
    pub(super) fn let_go(&mut self) {
        self.dirty |= self.pressed.take().is_some();
        self.set_hover(None);
    }

    /// Draws all pieces. They appear with the window's next commit.
    pub(super) fn draw(&mut self, c: &Connection, shm: Proxy, app: &mut dyn App, look: Look<'_>) {
        self.dirty = false;
        let Size { width, height } = look.metrics.size;
        let full = height + BAR;
        let free = look.free;
        self.free = free;
        self.buttons = buttons(width, look.buttons).collect();
        let (before, after) = (
            if free.left { EDGE } else { 0.0 },
            if free.right { EDGE } else { 0.0 },
        );
        let areas = [
            (true, Rect::new(0.0, -BAR, width, BAR)),
            (
                free.top,
                Rect::new(-before, -BAR - EDGE, width + before + after, EDGE),
            ),
            (
                free.bottom,
                Rect::new(-before, height, width + before + after, EDGE),
            ),
            (free.left, Rect::new(-EDGE, -BAR, EDGE, full)),
            (free.right, Rect::new(width, -BAR, EDGE, full)),
        ];
        let (hover, pressed) = (self.hover, self.pressed);
        let scale = look.metrics.scale;
        for (i, piece) in self.pieces.iter_mut().enumerate() {
            let (visible, area) = areas[i];
            piece.area = area;
            if !visible {
                if piece.shown.take().is_some() {
                    c.call(
                        piece.surface,
                        wl_surface::ATTACH,
                        &[Arg::Null, Arg::Int(0), Arg::Int(0)],
                    );
                    c.call(piece.surface, wl_surface::COMMIT, &[]);
                }
                continue;
            }
            let shows = Some((area, scale, look.shade()));
            if i > 0 && piece.shown == shows {
                continue;
            }
            let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
            let (w, h) = (pixels(area.width), pixels(area.height));
            let Some(drawing) = piece.buffers.acquire(c, shm, w, h) else {
                self.dirty = true;
                continue;
            };
            piece.shown = shows;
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
                draw_bar(&mut picture, app, look, &self.buttons, hover, pressed);
            } else {
                draw_shadow(&mut picture, area, look.shade());
            }
            let place = [Arg::Int(area.x as i32), Arg::Int(area.y as i32)];
            c.call(piece.subsurface, wl_subsurface::SET_POSITION, &place);
            if let Some(viewport) = piece.viewport {
                let size = [Arg::Int(area.width as i32), Arg::Int(area.height as i32)];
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

/// The buttons with the position of their middle.
fn buttons(width: f32, which: &TitleButtons) -> impl Iterator<Item = (TitleButton, f32)> {
    let place = |i: usize| MARGIN + BUTTON_SPACE * (i as f32 + 0.5);
    let left = which.left.iter().enumerate();
    let right = which.right.iter().rev().enumerate();
    left.map(move |(i, b)| (*b, place(i)))
        .chain(right.map(move |(i, b)| (*b, width - place(i))))
}

fn bar_part(at: Point, width: f32, buttons: &[(TitleButton, f32)]) -> Option<Part> {
    if !(0.0..width).contains(&at.x) || !(0.0..BAR).contains(&at.y) {
        return None;
    }
    // The first and the last one reach to the end, where a pointer stops at the edge of the screen.
    let x = at.x.clamp(MARGIN, (width - MARGIN).max(MARGIN));
    let button = buttons
        .iter()
        .find(|(_, middle)| (x - middle).abs() <= BUTTON_SPACE / 2.0);
    Some(button.map_or(Part::Title, |(button, _)| Part::Button(*button)))
}

/// Which edge a place outside the window is at. The window's top left corner is at 0, 0. Corners need two edges that can be dragged.
fn edge(at: Point, window: Size, free: Sides) -> Edge {
    let left = free.left && at.x < CORNER;
    let right = free.right && at.x >= window.width - CORNER;
    let top = free.top && at.y < CORNER;
    let bottom = free.bottom && at.y >= window.height - CORNER;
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
        let clip = |v: f32, max: u32| (v * self.scale).round().clamp(0.0, max as f32) as u32;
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
    buttons: &[(TitleButton, f32)],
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
    let (line, ink) = match (look.high_contrast, look.dark) {
        (false, _) => (line, ink),
        (true, false) => (0x50, if look.active { 0x00 } else { 0x50 }),
        (true, true) => (0xb0, if look.active { 0xff } else { 0xb0 }),
    };
    let (radius, shade) = (look.radius(), look.shade());
    let sharp = p.scale;
    p.each(Rect::new(0.0, 0.0, width, BAR), |pixel, at| {
        // Round corners at the top, with the shadow behind them.
        let dx = (radius - at.x).max(at.x - (width - radius)).max(0.0);
        let dy = (radius - at.y).max(0.0);
        let inside = if dx > 0.0 && dy > 0.0 {
            (radius - (dx * dx + dy * dy).sqrt()) * sharp + 0.5
        } else {
            1.0
        };
        let gray = if at.y > BAR - 1.0 { line } else { back };
        *pixel = if inside < 1.0 {
            shade.at(at.x, at.y, sharp)
        } else {
            0
        };
        blend(pixel, gray, inside);
    });
    let end = |middle: f32| middle + BUTTON_SPACE / 2.0;
    let left = buttons
        .iter()
        .map(|b| end(b.1))
        .filter(|x| *x < width / 2.0);
    let right = buttons.iter().map(|b| end(b.1) - BUTTON_SPACE);
    let right = right.filter(|x| *x > width / 2.0);
    let from = left.fold(0.0, f32::max) + TITLE_MARGIN;
    let to = right.fold(width, f32::min) - TITLE_MARGIN;
    draw_title(p, app, look, from, to);
    for &(button, x) in buttons {
        let y = BAR / 2.0;
        let area = Rect::new(x - BUTTON / 2.0, y - BUTTON / 2.0, BUTTON, BUTTON);
        let this = Some(Part::Button(button));
        let strength = match (hover == this, pressed == this) {
            (true, true) => 0.22,
            (true, false) => 0.12,
            _ => 0.0,
        };
        p.each(area, |pixel, at| {
            let (dx, dy) = (at.x - x, at.y - y);
            let disc = (BUTTON / 2.0 - (dx * dx + dy * dy).sqrt()) * sharp + 0.5;
            blend(pixel, ink, disc.clamp(0.0, 1.0) * strength);
            blend(pixel, ink, symbol(button, look.maximized, dx, dy, sharp));
        });
    }
}

/// How much of a pixel the line of a button's symbol covers, by the distance from the center.
fn symbol(button: TitleButton, maximized: bool, dx: f32, dy: f32, sharp: f32) -> f32 {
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
    let distance = match button {
        TitleButton::Close => {
            segment(-SIZE, -SIZE, SIZE, SIZE).min(segment(-SIZE, SIZE, SIZE, -SIZE))
        }
        TitleButton::Minimize => segment(-SIZE, SIZE, SIZE, SIZE),
        TitleButton::Maximize if maximized => {
            let corner = segment(-1.5, -SIZE, SIZE, -SIZE).min(segment(SIZE, -SIZE, SIZE, 1.5));
            square(-1.5, 1.5, SIZE - 1.5).min(corner)
        }
        TitleButton::Maximize => square(0.0, 0.0, SIZE),
    };
    ((HALF_LINE - distance) * sharp + 0.5).clamp(0.0, 1.0)
}

/// Lets the program draw the title, and puts it on the bar between two places: in the middle of the window, or as near to that as it gets.
fn draw_title(p: &mut Picture<'_>, app: &mut dyn App, look: Look<'_>, from: f32, to: f32) {
    let (from, to) = ((from * p.scale) as u32, (to.max(0.0) * p.scale) as u32);
    let (w, h) = (to.min(p.width).saturating_sub(from), p.height);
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
    let Some((first, last)) = ink(&pixels, w as usize) else {
        return;
    };
    let width = last - first;
    let middle = (p.width as usize).saturating_sub(width) / 2;
    let left = middle.clamp(from as usize, to as usize - width);
    let strength = if look.active || look.high_contrast {
        256
    } else {
        144
    };
    for (y, row) in pixels.chunks_exact(w as usize).enumerate() {
        let start = y * p.stride as usize + left;
        let under = p.pixels[start..start + width].iter_mut();
        for (under, over) in under.zip(&row[first..last]) {
            let over = over.to_le_bytes().map(|v| u32::from(v) * strength / 256);
            let below = under.to_le_bytes();
            let mix =
                |i: usize| (over[i] + u32::from(below[i]) * (255 - over[3]) / 255).min(255) as u8;
            *under = u32::from_le_bytes(std::array::from_fn(mix));
        }
    }
}

/// The columns between which there is something.
fn ink(pixels: &[u32], width: usize) -> Option<(usize, usize)> {
    let is_empty = |x: &usize| pixels[*x..].iter().step_by(width).all(|p| *p == 0);
    let first = (0..width).find(|x| !is_empty(x))?;
    let last = (first..width).rfind(|x| !is_empty(x))?;
    Some((first, last + 1))
}

/// What the shadow depends on, besides the place.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shade {
    /// Of the window with its title bar.
    size: Size,
    /// Of the corners at the top.
    radius: f32,
    dark: bool,
    high_contrast: bool,
    active: bool,
}

impl Shade {
    /// The pixel at a place relative to the window's top left corner, premultiplied.
    fn at(&self, x: f32, y: f32, sharp: f32) -> u32 {
        let Size { width, height } = self.size;
        let round = if y < height / 2.0 { self.radius } else { 0.0 };
        let dx = (round - x).max(x - (width - round)).max(0.0);
        let dy = (round - y).max(y - (height - round)).max(0.0);
        let distance = ((dx * dx + dy * dy).sqrt() - round).max(0.0);
        let fade = (1.0 - distance / EDGE).max(0.0);
        let depth = if self.active { 0.28 } else { 0.16 };
        let mut pixel = ((depth * fade * fade * 255.0) as u32) << 24;
        // A thin line around the window. On something dark the shadow of a dark window can't be seen.
        let (gray, strength) = match (self.high_contrast, self.dark) {
            (false, false) => (0x00, 0.18),
            (false, true) => (0x80, 0.5),
            (true, false) => (0x00, 0.8),
            (true, true) => (0xff, 0.8),
        };
        let line = (1.0 - (distance - 0.5).abs() * sharp).clamp(0.0, 1.0);
        // Nearly all pixels are beside the line, and mixing colors is the slowest part.
        if line > 0.0 {
            blend(&mut pixel, gray, line * strength);
        }
        pixel
    }
}

fn draw_shadow(p: &mut Picture<'_>, area: Rect, shade: Shade) {
    let sharp = p.scale;
    p.each(Rect::new(0.0, 0.0, area.width, area.height), |pixel, at| {
        *pixel = shade.at(at.x + area.x, at.y + area.y + BAR, sharp);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_corners() {
        let window = Size::new(400.0, 300.0);
        let at = |x, y| edge(Point::new(x, y), window, Sides::all(true));
        assert_eq!(at(-5.0, -5.0), Edge::TopLeft);
        assert_eq!(at(200.0, -5.0), Edge::Top);
        assert_eq!(at(390.0, -1.0), Edge::TopRight);
        assert_eq!(at(-1.0, 150.0), Edge::Left);
        assert_eq!(at(-1.0, 290.0), Edge::BottomLeft);
        assert_eq!(at(401.0, 150.0), Edge::Right);
        assert_eq!(at(401.0, 10.0), Edge::TopRight);
        assert_eq!(at(200.0, 305.0), Edge::Bottom);
        assert_eq!(at(405.0, 305.0), Edge::BottomRight);
        // At the left half of the screen only the right edge can be dragged.
        let half = Sides {
            right: true,
            ..Sides::all(false)
        };
        assert_eq!(edge(Point::new(401.0, 10.0), window, half), Edge::Right);
        assert_eq!(edge(Point::new(401.0, 299.0), window, half), Edge::Right);
    }

    #[test]
    fn buttons_of_the_title_bar() {
        use TitleButton::*;
        let which = |left: &[TitleButton], right: &[TitleButton]| TitleButtons {
            left: left.to_vec(),
            right: right.to_vec(),
        };
        let part = |x, y, which: &TitleButtons| {
            let places: Vec<_> = buttons(400.0, which).collect();
            bar_part(Point::new(x, y), 400.0, &places)
        };
        let usual = which(&[], &[Minimize, Maximize, Close]);
        let at = |x| part(x, 10.0, &usual);
        assert_eq!(at(390.0), Some(Part::Button(Close)));
        // The last pixel of a maximized window.
        assert_eq!(at(399.9), Some(Part::Button(Close)));
        assert_eq!(at(350.0), Some(Part::Button(Maximize)));
        assert_eq!(at(315.0), Some(Part::Button(Minimize)));
        assert_eq!(at(100.0), Some(Part::Title));
        // Whoever changes their mind moves away before letting go.
        assert_eq!(part(390.0, 200.0, &usual), None);
        assert_eq!(part(390.0, -1.0, &usual), None);
        assert_eq!(at(401.0), None);
        let mac = which(&[Close, Minimize], &[]);
        assert_eq!(part(0.0, 0.0, &mac), Some(Part::Button(Close)));
        assert_eq!(part(50.0, 10.0, &mac), Some(Part::Button(Minimize)));
        assert_eq!(part(390.0, 10.0, &mac), Some(Part::Title));
        assert_eq!(part(390.0, 10.0, &which(&[], &[])), Some(Part::Title));
    }

    #[test]
    fn symbols_have_ink_only_on_their_lines() {
        let ink = |button, dx, dy| symbol(button, false, dx, dy, 1.0);
        assert_eq!(ink(TitleButton::Close, 0.0, 0.0), 1.0);
        assert_eq!(ink(TitleButton::Close, 0.0, 4.0), 0.0);
        assert_eq!(ink(TitleButton::Maximize, 0.0, 0.0), 0.0);
        assert_eq!(ink(TitleButton::Maximize, 4.5, 0.0), 1.0);
        assert_eq!(ink(TitleButton::Minimize, 0.0, 4.5), 1.0);
    }

    #[test]
    fn a_title_is_as_wide_as_its_ink() {
        let mut pixels = [0; 50];
        assert_eq!(ink(&pixels, 10), None);
        pixels[13] = 1;
        assert_eq!(ink(&pixels, 10), Some((3, 4)));
        pixels[49] = 1;
        assert_eq!(ink(&pixels, 10), Some((3, 10)));
    }

    #[test]
    fn a_fraction_of_a_pixel_stays_no_gap() {
        // 701.75 pixels, for which the content has 702.
        let (width, height) = (702, 63);
        let mut pixels = vec![0; 702 * 63];
        let mut picture = Picture {
            pixels: &mut pixels,
            width,
            height,
            stride: width,
            scale: 1.75,
        };
        picture.each(Rect::new(0.0, 0.0, 401.0, BAR), |pixel, _| *pixel += 1);
        assert!(pixels.iter().all(|p| *p == 1));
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
