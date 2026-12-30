//! What a `draw` paints on. The scene keeps the steps and repeats them whenever that part of the window is painted.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::TextAlign;
use mosaic_paint::{
    Affine, Cap, FillRule, Gradient, Join, Painter, Path, Point as PxPoint, RRect, Rect as PxRect,
    Stroke as PxStroke,
};
use mosaic_text::{FontDb, Paragraph};

use crate::dump::{NEARLY, cover};
use crate::fill::Filler;
use crate::glyphs::Glyphs;
use crate::look::text_style;
use crate::picture::{MIDDLE, Pictures};
use crate::pixels::Pixels;
use crate::place::{Place, both, union};
use crate::sprites::Sprites;
use crate::text::{Ink, TextPainter};
use crate::{Font, ImageRef, Paint, Point, Size, Sprite, Str, fill};

/// How a line is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Thickness in px.
    pub width: f32,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// Ends.
    pub cap: Cap,
    /// Corners.
    pub join: Join,
    /// Lengths of dashes and gaps; empty is a continuous line.
    pub dash: Vec<f32>,
    /// Where in the pattern the line starts.
    pub dash_offset: f32,
}

/// A rectangle in px, from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    /// Its top left corner.
    pub origin: Point,
    /// Its size.
    pub size: Size,
}

impl Rect {
    /// Makes one.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            origin: Point::new(x, y),
            size: Size::new(width, height),
        }
    }

    pub(crate) fn px(&self) -> PxRect {
        PxRect::new(
            self.origin.x,
            self.origin.y,
            self.size.width,
            self.size.height,
        )
    }
}

/// One step of a drawing. Lengths are in px.
#[derive(Debug, PartialEq)]
enum Step {
    FillRect(Rect, Paint, f32),
    StrokeRect(Rect, Stroke, f32),
    FillCircle(Point, f32, Paint),
    /// The outline of part of a circle: center, radius, start and sweep.
    Arc(Point, f32, f32, f32, Stroke),
    Line(Point, Point, Stroke),
    FillPath(Path, FillRule, Paint),
    StrokePath(Path, Stroke),
    Text(Box<Label>),
    Image(ImageRef, Rect),
    Sprites(Sprites),
    /// Everywhere in the drawing.
    Pixels(Pixels),
    Save,
    Restore,
    Transform(Affine),
    Clip(Rect, f32),
    ClipPath(Path, FillRule),
}

/// A line of text in a drawing.
#[derive(Debug)]
struct Label {
    text: Str,
    font: Rc<Font>,
    /// Where its first line starts, after alignment.
    at: Point,
    color: u32,
    paragraph: Paragraph,
}

impl PartialEq for Label {
    fn eq(&self, other: &Self) -> bool {
        // The paragraph follows from these.
        self.text == other.text
            && self.font == other.font
            && self.at == other.at
            && self.color == other.color
    }
}

/// What a `Canvas` node shows.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Drawing {
    steps: Vec<Step>,
    /// The size it was drawn for.
    pub size: Size,
    /// What it covers at most, in px from its origin.
    pub bounds: PxRect,
}

/// Paints for a `Canvas` node. Positions are in px from the top left corner of its content box. It can paint outside of
/// that, unless the node has `clip`. Later calls cover earlier ones.
pub struct Canvas<'a> {
    drawing: Drawing,
    /// In a cell because the program can measure texts with a [`Ruler`](crate::Ruler) while it draws.
    fonts: &'a RefCell<FontDb>,
    pictures: &'a mut Pictures,
    rtl: bool,
    now: Bounds,
    saved: Vec<Bounds>,
}

/// Where the next step is painted.
#[derive(Clone, Copy)]
struct Bounds {
    /// From its coordinates to those of the drawing.
    m: Affine,
    /// What the clips so far leave, in coordinates of the drawing.
    clip: PxRect,
}

/// How far a drawing goes at most.
const FAR: f32 = 1e6;

impl<'a> Canvas<'a> {
    pub(crate) fn new(
        size: Size,
        fonts: &'a RefCell<FontDb>,
        pictures: &'a mut Pictures,
        rtl: bool,
    ) -> Self {
        Self {
            drawing: Drawing {
                size,
                ..Drawing::default()
            },
            fonts,
            pictures,
            rtl,
            now: Bounds {
                m: Affine::IDENTITY,
                clip: PxRect::new(-FAR, -FAR, 2.0 * FAR, 2.0 * FAR),
            },
            saved: Vec::new(),
        }
    }

    pub(crate) fn finish(self) -> Drawing {
        self.drawing
    }

    /// Calls a function with every picture that has been painted so far. A host that counts who shows them asks this at the end of
    /// [`Host::draw`](crate::Host::draw).
    pub fn each_image(&self, f: &mut dyn FnMut(ImageRef)) {
        self.drawing.each_image(f);
    }

    /// Notes that the next step covers this at most.
    fn covers(&mut self, area: PxRect) {
        let area = both(&self.now.m.bounds(&area), &self.now.clip);
        if !area.is_empty() {
            let all = &mut self.drawing.bounds;
            *all = if all.is_empty() {
                area
            } else {
                union(all, &area)
            };
        }
    }

    fn covers_line(&mut self, area: PxRect, stroke: &Stroke) {
        // Pointed corners reach out to four times half of the thickness.
        let by = stroke.width.max(0.0) * 2.0 + 1.0;
        self.covers(area.inset(-by, -by, -by, -by));
    }

    /// Fills a rectangle, with rounded corners if `radius` isn't 0.
    pub fn fill_rect(&mut self, rect: Rect, paint: &Paint, radius: f32) {
        self.want(paint);
        self.covers(rect.px());
        self.step(Step::FillRect(rect, paint.clone(), radius));
    }

    /// Draws a line around a rectangle. The line's middle is on the edge.
    pub fn stroke_rect(&mut self, rect: Rect, stroke: Stroke, radius: f32) {
        self.covers_line(rect.px(), &stroke);
        self.step(Step::StrokeRect(rect, stroke, radius));
    }

    /// Fills a circle.
    pub fn fill_circle(&mut self, center: Point, radius: f32, paint: &Paint) {
        self.want(paint);
        self.covers(around(center, radius));
        self.step(Step::FillCircle(center, radius, paint.clone()));
    }

    /// Draws a line around a circle. The line's middle is on the edge.
    pub fn stroke_circle(&mut self, center: Point, radius: f32, stroke: Stroke) {
        self.arc(center, radius, 0.0, 360.0, stroke);
    }

    /// Draws a straight line.
    pub fn line(&mut self, from: Point, to: Point, stroke: Stroke) {
        let area = PxRect {
            left: from.x.min(to.x),
            top: from.y.min(to.y),
            right: from.x.max(to.x),
            bottom: from.y.max(to.y),
        };
        self.covers_line(area, &stroke);
        self.step(Step::Line(from, to, stroke));
    }

    /// Draws a part of a circle. 0° points right, and angles grow clockwise.
    pub fn arc(&mut self, center: Point, radius: f32, start: f32, sweep: f32, stroke: Stroke) {
        self.covers_line(around(center, radius), &stroke);
        self.step(Step::Arc(center, radius, start, sweep, stroke));
    }

    /// Fills a path.
    pub fn fill_path(&mut self, path: Path, paint: &Paint, rule: FillRule) {
        self.want(paint);
        self.covers(path.bounds());
        self.step(Step::FillPath(path, rule, paint.clone()));
    }

    /// Draws a line along a path.
    pub fn stroke_path(&mut self, path: Path, stroke: Stroke) {
        self.covers_line(path.bounds(), &stroke);
        self.step(Step::StrokePath(path, stroke));
    }

    /// Paints a line of text with its baseline at `at`: starting there, ending there, or with its middle there.
    pub fn text(&mut self, text: &Str, at: Point, font: &Rc<Font>, color: u32, align: TextAlign) {
        let fonts = &mut *self.fonts.borrow_mut();
        let mut paragraph = Paragraph::plain(text, text_style(font, fonts));
        let width = paragraph.natural_width(fonts);
        paragraph.layout(fonts, width);
        let ends_there = match align {
            TextAlign::Start | TextAlign::Justify => self.rtl,
            TextAlign::End => !self.rtl,
            TextAlign::Center => false,
        };
        let x = match align {
            TextAlign::Center => at.x - width / 2.0,
            _ if ends_there => at.x - width,
            _ => at.x,
        };
        let at = Point::new(x, at.y - paragraph.first_baseline());
        // Glyphs can reach out of their line.
        let (size, by) = (paragraph.size(), font.size.max(0.0));
        self.covers(PxRect::new(at.x, at.y, size.width, size.height).inset(-by, -by, -by, -by));
        self.step(Step::Text(Box::new(Label {
            text: text.clone(),
            font: font.clone(),
            at,
            color,
            paragraph,
        })));
    }

    /// Width of a line of text in px.
    pub fn measure(&mut self, text: &str, font: &Font) -> f32 {
        let fonts = &mut *self.fonts.borrow_mut();
        Paragraph::plain(text, text_style(font, fonts)).natural_width(fonts)
    }

    /// Paints a picture that covers a rectangle.
    pub fn image(&mut self, image: ImageRef, rect: Rect) {
        self.pictures.want(image);
        self.covers(rect.px());
        self.step(Step::Image(image, rect));
    }

    /// Paints parts of one picture, in this order. What isn't turned on the screen covers whole pixels, so that nothing shows between
    /// neighbors. Without `smooth`, pixels of the picture keep their edges where they are enlarged.
    pub fn sprites(&mut self, sheet: ImageRef, list: Vec<Sprite>, smooth: bool) {
        if list.is_empty() {
            return;
        }
        self.pictures.want(sheet);
        list.iter().for_each(|sprite| self.covers(sprite.bounds()));
        self.step(Step::Sprites(Sprites {
            sheet,
            list,
            smooth,
        }));
    }

    /// Paints all of the drawing with a function.
    pub fn pixels(&mut self, pixels: Pixels) {
        let Size { width, height } = self.drawing.size;
        for image in pixels.pictures.iter() {
            self.pictures.want(*image);
        }
        self.covers(PxRect::new(0.0, 0.0, width, height));
        self.step(Step::Pixels(pixels));
    }

    /// Remembers position, turn, size and clip until `restore`.
    pub fn save(&mut self) {
        self.saved.push(self.now);
        self.step(Step::Save);
    }

    /// Goes back to the last `save`.
    pub fn restore(&mut self) {
        if let Some(before) = self.saved.pop() {
            self.now = before;
            self.step(Step::Restore);
        }
    }

    /// Moves everything that follows.
    pub fn translate(&mut self, by: Point) {
        self.transform(Affine::translate(by.x, by.y));
    }

    /// Turns everything that follows around the origin, clockwise, in degrees.
    pub fn rotate(&mut self, by: f32) {
        self.transform(Affine::rotate(by));
    }

    /// Changes the size of everything that follows.
    pub fn scale(&mut self, by: f32) {
        self.transform(Affine::scale(by, by));
    }

    fn transform(&mut self, m: Affine) {
        self.now.m = self.now.m.then_inner(&m);
        self.step(Step::Transform(m));
    }

    /// Cuts everything that follows at the edge of a rectangle.
    pub fn clip(&mut self, rect: Rect, radius: f32) {
        let area = self.now.m.bounds(&rect.px());
        self.now.clip = both(&self.now.clip, &area);
        self.step(Step::Clip(rect, radius));
    }

    /// Cuts everything that follows at the edge of a path.
    pub fn clip_path(&mut self, path: Path, rule: FillRule) {
        let area = self.now.m.bounds(&path.bounds());
        self.now.clip = both(&self.now.clip, &area);
        self.step(Step::ClipPath(path, rule));
    }

    fn step(&mut self, step: Step) {
        self.drawing.steps.push(step);
    }

    fn want(&mut self, paint: &Paint) {
        match paint {
            Paint::Picture(image) => self.pictures.want(*image),
            Paint::Layers(all) => all.iter().for_each(|p| self.want(p)),
            _ => {}
        }
    }
}

/// What painting a drawing needs.
pub(crate) struct Replay<'a> {
    pub painter: &'a mut dyn Painter,
    pub db: &'a FontDb,
    pub glyphs: &'a mut Glyphs,
    pub filler: Filler<'a>,
    /// Something around it is turned or scaled.
    pub turned: bool,
    /// Gets the text instead of the painter, in terminals.
    pub letters: Option<&'a mut Letters<'a>>,
}

/// Takes a paragraph, where it starts, and its color.
pub(crate) type Letters<'a> = dyn FnMut(&Paragraph, Place, u32) + 'a;

impl Replay<'_> {
    /// Paints a drawing with its origin at `at`. The painter's clip is that of the node.
    pub fn draw(&mut self, drawing: &Drawing, at: Place) {
        let scale = self.filler.scale;
        self.painter.save();
        // Everything is in px from here on.
        self.painter.transform(&Affine::translate(
            at.x as f32 + at.rest_x,
            at.y as f32 + at.rest_y,
        ));
        self.painter.transform(&Affine::scale(scale, scale));
        self.filler.scale = 1.0;
        // For each `save`, whether something was turned, and where the origin of text is without that.
        let mut saved = Vec::new();
        let mut upright = Upright {
            place: at,
            turned: self.turned,
        };
        for step in &drawing.steps {
            match step {
                Step::FillRect(rect, paint, radius) => {
                    let area = rect.px();
                    let shape = RRect::uniform(area, *radius);
                    self.filler.paint(self.painter, paint, &shape, &area);
                }
                Step::StrokeRect(rect, stroke, radius) => {
                    let mut path = Path::new();
                    path.rrect(&RRect::uniform(rect.px(), *radius));
                    self.stroke(&path, stroke);
                }
                Step::FillCircle(center, radius, paint) => {
                    let shape = RRect::circle(PxPoint::new(center.x, center.y), *radius);
                    self.filler.paint(self.painter, paint, &shape, &shape.rect);
                }
                Step::Arc(center, radius, start, sweep, stroke) => {
                    let center = PxPoint::new(center.x, center.y);
                    let mut path = Path::new();
                    if sweep.abs() >= 360.0 {
                        path.circle(center, *radius);
                    } else {
                        path.arc(center, *radius, *start, *sweep);
                    }
                    self.stroke(&path, stroke);
                }
                Step::Line(from, to, stroke) => {
                    let mut path = Path::new();
                    path.move_to(PxPoint::new(from.x, from.y));
                    path.line_to(PxPoint::new(to.x, to.y));
                    self.stroke(&path, stroke);
                }
                Step::FillPath(path, rule, paint) => self.fill_path(path, *rule, paint),
                Step::StrokePath(path, stroke) => self.stroke(path, stroke),
                Step::Text(label) => self.text(label, scale, &upright),
                Step::Image(image, rect) => {
                    if let Some(picture) = self.filler.pictures.get(*image) {
                        let area = rect.px();
                        let fit = mosaic_abi::Fit::Cover;
                        let shape = area.into();
                        self.filler
                            .picture(self.painter, picture, &shape, &area, fit, MIDDLE);
                    }
                }
                Step::Sprites(sprites) => {
                    if let Some(picture) = self.filler.pictures.get(sprites.sheet) {
                        sprites.paint(self.painter, picture, self.filler.opacity);
                    }
                }
                // It isn't known what is behind an effect in a terminal.
                Step::Pixels(pixels) if pixels.is_effect && self.letters.is_some() => {}
                Step::Pixels(pixels) => {
                    let Size { width, height } = drawing.size;
                    let area = PxRect::new(0.0, 0.0, width, height);
                    pixels.paint(
                        self.painter,
                        self.filler.pictures,
                        area,
                        self.filler.opacity,
                    );
                }
                Step::Save => {
                    self.painter.save();
                    saved.push(upright);
                }
                Step::Restore => {
                    // The rest belongs to whoever called.
                    if let Some(before) = saved.pop() {
                        self.painter.restore();
                        upright = before;
                    }
                }
                Step::Transform(m) => {
                    self.painter.transform(m);
                    upright.apply(m, scale);
                }
                Step::Clip(rect, radius) => {
                    self.painter.clip_rrect(&RRect::uniform(rect.px(), *radius));
                }
                Step::ClipPath(path, rule) => self.painter.clip_path(path, *rule),
            }
        }
        for _ in saved {
            self.painter.restore();
        }
        self.painter.restore();
        self.filler.scale = scale;
    }

    fn stroke(&mut self, path: &Path, stroke: &Stroke) {
        let color = self.filler.color(stroke.color);
        let stroke = PxStroke {
            cap: stroke.cap,
            join: stroke.join,
            dash: &stroke.dash,
            dash_offset: stroke.dash_offset,
            ..PxStroke::new(stroke.width)
        };
        self.painter.stroke_path(path, &stroke, &color.into());
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        match paint {
            Paint::Solid(color) => {
                let color = self.filler.color(*color);
                self.painter.fill_path(path, rule, &color.into());
            }
            Paint::Layers(all) => {
                for paint in all.iter().rev() {
                    self.fill_path(path, rule, paint);
                }
            }
            Paint::Picture(_) => {
                let area = path.bounds();
                self.painter.save();
                self.painter.clip_path(path, rule);
                self.filler.paint(self.painter, paint, &area.into(), &area);
                self.painter.restore();
            }
            _ => {
                let gradient: Option<Gradient> = self.filler.gradient(paint, &path.bounds());
                if let Some(gradient) = gradient {
                    self.painter.fill_path(path, rule, &(&gradient).into());
                }
            }
        }
    }

    fn text(&mut self, label: &Label, scale: f32, upright: &Upright) {
        // The painter's transform includes the scale already, which matters for shapes, but not for masks.
        let (place, scale) = if upright.turned {
            let at = Place::default().step(label.at.x * scale, label.at.y * scale);
            (at, scale)
        } else {
            (
                upright.place.step(label.at.x * scale, label.at.y * scale),
                scale,
            )
        };
        if let Some(letters) = &mut self.letters {
            if !upright.turned {
                letters(&label.paragraph, place, label.color);
            }
            return;
        }
        self.painter.save();
        if upright.turned {
            self.painter
                .transform(&Affine::scale(1.0 / scale, 1.0 / scale));
        } else if let Some(back) = self.painter.current_transform().invert() {
            self.painter.transform(&back);
        }
        let limits = mosaic_paint::IRect {
            left: -1_000_000,
            top: -1_000_000,
            right: 1_000_000,
            bottom: 1_000_000,
        };
        let mut text = TextPainter {
            painter: &mut *self.painter,
            db: self.db,
            glyphs: &mut *self.glyphs,
            scale,
            turned: upright.turned,
            opacity: self.filler.opacity,
        };
        let margin = label.font.size.max(0.0) * 2.0;
        text.paragraph(&label.paragraph, place, limits, margin, |_| Ink {
            color: label.color,
            underline: false,
            strikethrough: false,
        });
        self.painter.restore();
    }
}

/// Where the origin of a drawing is, as long as it was only moved.
#[derive(Clone, Copy)]
struct Upright {
    place: Place,
    turned: bool,
}

impl Upright {
    fn apply(&mut self, m: &Affine, scale: f32) {
        let by = m.apply(PxPoint::ZERO);
        if *m == Affine::translate(by.x, by.y) {
            self.place = self.place.step(by.x * scale, by.y * scale);
        } else {
            self.turned = true;
        }
    }
}

fn around(center: Point, radius: f32) -> PxRect {
    let r = radius.max(0.0);
    PxRect::new(center.x - r, center.y - r, 2.0 * r, 2.0 * r)
}

fn is_at(area: &PxRect, at: PxPoint) -> bool {
    (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)
}

impl Drawing {
    /// Makes sure that the next drawing counts as another one, because letters look different now.
    pub fn outdate(&mut self) {
        self.size.width = f32::NAN;
    }

    /// Whether something in it is an effect.
    pub fn sees_behind(&self) -> bool {
        let is_effect = |step: &Step| matches!(step, Step::Pixels(pixels) if pixels.is_effect);
        self.steps.iter().any(is_effect)
    }

    /// Whether something in it isn't painted, because [nobody computes](crate::PixelFunction::Unseen) its colors.
    pub fn is_unseen(&self) -> bool {
        let mut steps = self.steps.iter();
        steps.any(|step| matches!(step, Step::Pixels(pixels) if pixels.is_unseen()))
    }

    /// Whether nothing behind it can be seen at a point, in px from its origin. Of a path and of what is cut off, all of the box around
    /// it counts.
    pub fn hides(&self, at: PxPoint) -> bool {
        let is_full = |paint: &Paint| cover(paint) >= NEARLY;
        let mut now = Affine::IDENTITY;
        let mut saved = Vec::new();
        self.steps.iter().any(|step| {
            let area = match step {
                Step::Save => {
                    saved.push(now);
                    return false;
                }
                Step::Restore => {
                    now = saved.pop().unwrap_or(now);
                    return false;
                }
                Step::Transform(m) => {
                    now = now.then_inner(m);
                    return false;
                }
                Step::FillRect(rect, paint, _) if is_full(paint) => rect.px(),
                Step::FillCircle(center, radius, paint) if is_full(paint) => {
                    around(*center, *radius)
                }
                Step::FillPath(path, _, paint) if is_full(paint) => path.bounds(),
                Step::Image(_, rect) => rect.px(),
                Step::Sprites(sprites) => {
                    let mut all = sprites
                        .list
                        .iter()
                        .map(|sprite| now.bounds(&sprite.bounds()));
                    return all.any(|area| is_at(&area, at));
                }
                Step::Pixels(_) => return true,
                _ => return false,
            };
            is_at(&now.bounds(&area), at)
        })
    }

    /// Whether a function paints it, and nothing else.
    pub fn is_only_pixels(&self) -> bool {
        matches!(self.steps[..], [Step::Pixels(_)])
    }

    /// Calls a function with every picture that it shows.
    pub fn each_image(&self, f: &mut dyn FnMut(ImageRef)) {
        for step in &self.steps {
            match step {
                Step::FillRect(_, paint, _)
                | Step::FillCircle(_, _, paint)
                | Step::FillPath(_, _, paint) => fill::each_image(paint, f),
                Step::Image(image, _) => f(*image),
                Step::Sprites(sprites) => f(sprites.sheet),
                Step::Pixels(pixels) => pixels.pictures.iter().for_each(|image| f(*image)),
                _ => {}
            }
        }
    }

    /// Calls a function with every picture that it paints somewhere, and the size it has there in px.
    pub fn each_place(&self, pictures: &Pictures, f: &mut dyn FnMut(ImageRef, Size)) {
        let mut now = Affine::IDENTITY;
        let mut saved = Vec::new();
        for step in &self.steps {
            let (paint, area) = match step {
                Step::Save => {
                    saved.push(now);
                    continue;
                }
                Step::Restore => {
                    now = saved.pop().unwrap_or(now);
                    continue;
                }
                Step::Transform(m) => {
                    now = now.then_inner(m);
                    continue;
                }
                Step::Image(image, rect) => (&Paint::Picture(*image), rect.px()),
                Step::Sprites(sprites) => {
                    let size = sprites.size_of_sheet(pictures.size(sprites.sheet));
                    let area = PxRect::new(0.0, 0.0, size.width, size.height);
                    (&Paint::Picture(sprites.sheet), area)
                }
                Step::FillRect(rect, paint, _) => (paint, rect.px()),
                Step::FillCircle(_, radius, paint) => {
                    (paint, PxRect::new(0.0, 0.0, radius * 2.0, radius * 2.0))
                }
                Step::FillPath(path, _, paint) => (paint, path.bounds()),
                _ => continue,
            };
            let by = now.max_scale();
            let size = Size::new(area.width() * by, area.height() * by);
            fill::each_image(paint, &mut |image| f(image, size));
        }
    }

    /// Whether it shows a picture.
    pub fn shows(&self, image: ImageRef) -> bool {
        self.steps.iter().any(|step| match step {
            Step::FillRect(_, paint, _)
            | Step::FillCircle(_, _, paint)
            | Step::FillPath(_, _, paint) => fill::paint_shows(paint, image),
            Step::Image(own, _) => *own == image,
            Step::Sprites(sprites) => sprites.sheet == image,
            Step::Pixels(pixels) => pixels.pictures.contains(&image),
            _ => false,
        })
    }
}
