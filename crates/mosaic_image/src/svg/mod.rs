//! Draws a subset of SVG: shapes, paths, groups, transforms, solid colors, gradients, strokes with dashes, opacity, clip
//! paths, masks, `use`, nested viewports, and simple style sheets. Text, filters, patterns, markers, and pictures inside
//! are left out.

mod budget;
mod clip;
mod paint;
mod path;
mod raster;
mod source;
mod stroke;
mod style;
mod values;
mod xml;

use std::borrow::Cow;

use budget::Budget;
use paint::{Canvas, Source};
use path::{Lines, Outline};
use raster::{Area, Cells, Mask, Take};
use stroke::{Pen, dash, stroke};
use style::{Paint, Rule, Style, read_lengths, read_rules, without_comments};
use values::{Length, Point, Scanner, Transform};
use xml::{Document, MAX_DEPTH};

use crate::color::premultiply;
use crate::{Error, Format, Info, Options, Orientation, Pixels, check_size};

/// The size for a picture that does not say one.
const DEFAULT_SIZE: Point = [300.0, 150.0];

/// Reads UTF-8, or UTF-16 that says so with its first character. What is wrong is replaced.
fn text(bytes: &[u8]) -> Cow<'_, str> {
    let (wide, unit): (_, fn([u8; 2]) -> u16) = match bytes {
        [0xff, 0xfe, rest @ ..] => (rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => (rest, u16::from_be_bytes),
        _ => return String::from_utf8_lossy(bytes),
    };
    let units = wide.as_chunks().0.iter().copied().map(unit);
    let characters = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
    Cow::Owned(characters.collect())
}

pub(crate) fn probe(bytes: &[u8]) -> Option<Info> {
    let text = text(bytes);
    let document = Document::read(&text, true).ok()?;
    let [width, height] = pixels_of(size(&document)?);
    let orientation = Orientation::Normal;
    Some(Info {
        format: Format::Svg,
        width,
        height,
        has_alpha: true,
        frames: 1,
        orientation,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &Options) -> Result<Pixels, Error> {
    paint(bytes, options).map(|(pixels, _)| pixels)
}

pub(crate) fn left_out(bytes: &[u8]) -> Result<Vec<&'static str>, Error> {
    let options = Options {
        target: Some((48, 48)),
        ..Options::default()
    };
    paint(bytes, &options).map(|(_, left_out)| left_out)
}

/// The picture, and the names of elements that belong into it and aren't.
fn paint(bytes: &[u8], options: &Options) -> Result<(Pixels, Vec<&'static str>), Error> {
    let text = text(bytes);
    let document = Document::read(&text, false)?;
    let size = size(&document).ok_or(Error::Corrupt("the first element is not svg"))?;
    let [width, height] = options
        .target
        .map_or(pixels_of(size), |(w, h)| [w.max(1), h.max(1)]);
    check_size(width, height, options)?;

    let mut ids: Vec<(&str, usize)> = (0..document.elements.len())
        .filter_map(|i| Some((document.get(i, "id")?, i)))
        .collect();
    // The first one with a name counts.
    ids.sort();
    ids.dedup_by_key(|(id, _)| *id);
    let styles = without_comments(&document.styles);
    let rules = read_rules(&styles);
    let pixels = u64::from(width) * u64::from(height);
    let mut painter = Painter {
        document: &document,
        ids,
        rules: &rules,
        width: width as usize,
        height: height as usize,
        whole: Transform::scale(width as f32 / size[0], height as f32 / size[1]),
        budget: Budget::new(pixels, bytes.len(), options),
        spare: Vec::new(),
        cells: Vec::new(),
        left_out: Vec::new(),
    };
    let mut canvas = Canvas::new(width as usize, height as usize)?;
    let style = painter.style(0, &Style::default())?;
    let place = Place {
        transform: painter.whole,
        viewport: size,
        clip: None,
        depth: 0,
    };
    if style.background[3] > 0 {
        // Nothing else of the first element changes how this looks, not even its opacity.
        let mut color = style.background;
        premultiply(&mut color);
        canvas.pixels.fill(color);
    }
    painter.draw_styled(0, &style, place, &mut canvas)?;
    let pixels = Pixels {
        width,
        height,
        data: canvas.pixels.into_flattened(),
    };
    Ok((pixels, painter.left_out))
}

/// Width and height of the picture in its own units, or nothing if it is no SVG.
fn size(document: &Document<'_>) -> Option<Point> {
    if document.elements.first()?.name != "svg" {
        return None;
    }
    // Percentages have nothing to refer to.
    let side = |name| {
        document
            .get(0, name)
            .and_then(Length::read)
            .map(|v| v.of(0.0))
            .filter(|v| *v > 0.0)
    };
    let view = view_box(document, 0);
    Some(match (side("width"), side("height"), view) {
        (Some(width), Some(height), _) => [width, height],
        (Some(width), None, Some([_, _, w, h])) => [width, width * h / w],
        (None, Some(height), Some([_, _, w, h])) => [height * w / h, height],
        (None, None, Some([_, _, w, h])) => [w, h],
        (width, height, None) => [
            width.unwrap_or(DEFAULT_SIZE[0]),
            height.unwrap_or(DEFAULT_SIZE[1]),
        ],
    })
}

fn pixels_of(size: Point) -> [u32; 2] {
    size.map(|v| v.round().max(1.0) as u32)
}

/// Left, top, width and height of the part to show.
fn view_box(document: &Document<'_>, element: usize) -> Option<[f32; 4]> {
    let mut numbers = Scanner::new(document.get(element, "viewBox")?);
    let view = [
        numbers.number()?,
        numbers.number()?,
        numbers.number()?,
        numbers.number()?,
    ];
    (view[2] > 0.0 && view[3] > 0.0).then_some(view)
}

/// How an element with its own coordinates fits into `size`, and how large its inside is.
fn view(document: &Document<'_>, element: usize, size: Point) -> (Transform, Point) {
    let Some([x, y, w, h]) = view_box(document, element) else {
        return (Transform::IDENTITY, size);
    };
    let (mut sx, mut sy) = (size[0] / w, size[1] / h);
    let aspect = document
        .get(element, "preserveAspectRatio")
        .unwrap_or("")
        .trim_ascii();
    let (mut dx, mut dy) = (0.0, 0.0);
    if !aspect.starts_with("none") {
        let scale = if aspect.ends_with("slice") {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        (sx, sy) = (scale, scale);
        let part = |name: &str| match name {
            "Min" => 0.0,
            "Max" => 1.0,
            _ => 0.5,
        };
        // Like `xMidYMax`.
        dx = (size[0] - w * scale) * part(aspect.get(1..4).unwrap_or(""));
        dy = (size[1] - h * scale) * part(aspect.get(5..8).unwrap_or(""));
    }
    (
        Transform::translate(dx, dy)
            .after(Transform::scale(sx, sy))
            .after(Transform::translate(-x, -y)),
        [w, h],
    )
}

/// Where something is drawn.
#[derive(Clone, Copy)]
struct Place<'c> {
    /// From the coordinates of the element to pixels.
    transform: Transform,
    /// What percentages refer to.
    viewport: Point,
    clip: Option<&'c Mask>,
    depth: usize,
}

impl Place<'_> {
    fn transformed(&self, transform: Transform) -> Self {
        Place {
            transform: self.transform.after(transform),
            depth: self.depth + 1,
            ..*self
        }
    }
}

struct Painter<'a> {
    document: &'a Document<'a>,
    /// Names of elements in order.
    ids: Vec<(&'a str, usize)>,
    rules: &'a [Rule<'a>],
    width: usize,
    height: usize,
    /// From units of the picture to pixels.
    whole: Transform,
    budget: Budget,
    /// Empty canvases that are not in use.
    spare: Vec<Canvas>,
    /// What the last shape needed, for the next one.
    cells: Vec<f32>,
    /// Elements that would be seen and aren't drawn, each name once.
    left_out: Vec<&'static str>,
}

impl<'a> Painter<'a> {
    /// The element that something like `#name` in an attribute refers to.
    fn find(&self, id: &str) -> Option<usize> {
        self.ids
            .binary_search_by_key(&id, |(id, _)| id)
            .ok()
            .map(|i| self.ids[i].1)
    }

    fn find_kind(&self, id: Option<&str>, name: &str) -> Option<usize> {
        self.find(id?).filter(|&element| self.name(element) == name)
    }

    fn name(&self, element: usize) -> &'a str {
        self.document.elements[element].name
    }

    fn reference(&self, element: usize) -> Option<usize> {
        self.find(
            self.document
                .get(element, "href")?
                .trim_ascii()
                .strip_prefix('#')?,
        )
    }

    fn style(&mut self, element: usize, parent: &Style<'a>) -> Result<Style<'a>, Error> {
        parent.of(self.document, self.rules, element, &mut self.budget)
    }

    /// The style of an element that isn't drawn where it is, such as a clip path. It takes over properties from what is
    /// around it in the file, not from what refers to it.
    fn own_style(&mut self, element: usize) -> Result<Style<'a>, Error> {
        let mut chain = vec![element];
        while let Some(&last) = chain.last()
            && last != 0
        {
            chain.push(self.document.elements[last].parent);
        }
        let root = Style::default();
        chain
            .into_iter()
            .rev()
            .try_fold(root, |parent, element| self.style(element, &parent))
    }

    fn leave_out(&mut self, name: &str) {
        let name = NOT_DRAWN.iter().find(|n| **n == name);
        if let Some(name) = name.filter(|n| !self.left_out.contains(n)) {
            self.left_out.push(name);
        }
    }

    /// An empty canvas, which goes to `spare` later.
    fn canvas(&mut self) -> Result<Canvas, Error> {
        if let Some(canvas) = self.spare.pop() {
            return Ok(canvas);
        }
        let pixels = (self.width * self.height) as u64;
        self.budget.take_memory(pixels)?;
        self.budget.spend(pixels / 4)?;
        Canvas::new(self.width, self.height)
    }

    /// Where something can still be seen.
    fn visible(&self, clip: Option<&Mask>) -> Area {
        clip.map_or(
            Area {
                left: 0,
                top: 0,
                right: self.width,
                bottom: self.height,
            },
            Area::of,
        )
    }

    /// The child of a `switch` to draw, among those whose name fits. Nobody says which languages the person reads, so it
    /// is the one for all others if there is one.
    fn chosen(&mut self, element: usize, fits: fn(&str) -> bool) -> Result<Option<usize>, Error> {
        let document = self.document;
        let mut other = None;
        for child in document.children(element) {
            let count = document.attributes(child).len() as u64;
            self.budget.spend(10 + 10 * count)?;
            if !fits(self.name(child)) || document.get(child, "requiredExtensions").is_some() {
                continue;
            }
            match document.get(child, "systemLanguage") {
                None => return Ok(Some(child)),
                Some("") => {}
                Some(_) => other = other.or(Some(child)),
            }
        }
        Ok(other)
    }

    fn draw_children(
        &mut self,
        element: usize,
        style: &Style<'a>,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        let document = self.document;
        document
            .children(element)
            .try_for_each(|child| self.draw(child, style, place, canvas))
    }

    fn draw(
        &mut self,
        element: usize,
        parent: &Style<'a>,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        self.budget.spend(10)?;
        let name = self.name(element);
        // An element can contain itself through `use`.
        if place.depth > MAX_DEPTH || !(is_drawn(name) || NOT_DRAWN.contains(&name)) {
            return Ok(());
        }
        let style = self.style(element, parent)?;
        if !style.is_displayed || style.opacity == 0.0 {
            return Ok(());
        }
        if !is_drawn(name) {
            if style.is_visible {
                self.leave_out(name);
            }
            return Ok(());
        }
        self.draw_styled(element, &style, place, canvas)
    }

    /// Draws an element with everything that applies to it as a whole.
    fn draw_styled(
        &mut self,
        element: usize,
        style: &Style<'a>,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        let is_group = !is_shape(self.name(element));
        let mut place = place.transformed(own_transform(element, style, place.viewport));
        let mut own_clip = Mask::default();
        if let Some(clip) = self.find_kind(style.clip, "clipPath") {
            own_clip = self.clip(clip, element, place)?;
            place.clip = Some(&own_clip);
        }
        if !self.visible(place.clip).is_empty() {
            let mask = self.find_kind(style.mask, "mask");
            let has_both =
                !matches!(style.fill, Paint::None) && !matches!(style.stroke, Paint::None);
            if mask.is_some() || style.opacity < 1.0 && (is_group || has_both) {
                let mut layer = self.canvas()?;
                self.draw_content(element, style, 1.0, place, &mut layer)?;
                let mask = mask
                    .map(|mask| self.mask(mask, element, place))
                    .transpose()?;
                canvas.put(
                    &mut layer,
                    (style.opacity * 255.0 + 0.5) as u8,
                    mask.as_ref(),
                    &mut self.budget,
                )?;
                if let Some(mask) = mask {
                    mask.free(&mut self.budget);
                }
                self.spare.push(layer);
            } else {
                self.draw_content(element, style, style.opacity, place, canvas)?;
            }
        }
        own_clip.free(&mut self.budget);
        Ok(())
    }

    fn draw_content(
        &mut self,
        element: usize,
        style: &Style<'a>,
        opacity: f32,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        match self.name(element) {
            "g" | "a" => self.draw_children(element, style, place, canvas),
            "switch" => {
                if let Some(child) = self.chosen(element, is_drawn)? {
                    return self.draw(child, style, place, canvas);
                }
                if let Some(child) = self.chosen(element, |name| NOT_DRAWN.contains(&name))? {
                    self.leave_out(self.name(child));
                }
                Ok(())
            }
            "svg" => self.draw_viewport(element, element, style, place, canvas),
            "use" => {
                let Some(target) = self.reference(element) else {
                    self.leave_out("use");
                    return Ok(());
                };
                let [x, y] = self.point(element, ["x", "y"], place.viewport);
                let place = place.transformed(Transform::translate(x, y));
                if matches!(self.name(target), "svg" | "symbol") {
                    let style = self.style(target, style)?;
                    self.draw_viewport(target, element, &style, place, canvas)
                } else {
                    self.draw(target, style, place, canvas)
                }
            }
            _ => {
                let mut width = style.stroke_width.of(diagonal(place.viewport));
                if style.keeps_width {
                    width *= self.whole.size() / place.transform.size();
                }
                let lines = self.outline(element, width, place)?;
                let length = self.length(element, "pathLength", 0.0);
                self.draw_shape(&lines, length, style, opacity, place, canvas)
            }
        }
    }

    /// Draws what is inside of an element with its own coordinates. `outer` has the size.
    fn draw_viewport(
        &mut self,
        element: usize,
        outer: usize,
        style: &Style<'a>,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        let Some((place, [w, h], inner)) = self.viewport(element, outer, place) else {
            return Ok(());
        };
        if style.is_overflow_visible || outer == 0 && style.transform.is_none() {
            return self.draw_children(element, style, inner, canvas);
        }
        let clip = self.clip_rect([0.0, 0.0, w, h], place)?;
        if Area::of(&clip).is_empty() {
            return Ok(());
        }
        let clip_place = Place {
            clip: Some(&clip),
            ..inner
        };
        self.draw_children(element, style, clip_place, canvas)?;
        clip.free(&mut self.budget);
        Ok(())
    }

    /// Where an element with its own coordinates starts, how large it is, and the place inside of it.
    fn viewport<'c>(
        &self,
        element: usize,
        outer: usize,
        place: Place<'c>,
    ) -> Option<(Place<'c>, Point, Place<'c>)> {
        // The size of the whole picture is already known.
        let is_whole = outer == 0;
        let side = |name, whole: f32| {
            if is_whole {
                return whole;
            }
            let value = self
                .document
                .get(outer, name)
                .or_else(|| self.document.get(element, name));
            value.and_then(Length::read).map_or(whole, |v| v.of(whole))
        };
        let size = [
            side("width", place.viewport[0]),
            side("height", place.viewport[1]),
        ];
        if !(size[0] > 0.0 && size[1] > 0.0) {
            return None;
        }
        let [x, y] = if self.name(element) == "svg" && !is_whole {
            self.point(element, ["x", "y"], place.viewport)
        } else {
            [0.0; 2]
        };
        let place = place.transformed(Transform::translate(x, y));
        let (view, viewport) = view(self.document, element, size);
        let inner = Place {
            viewport,
            ..place.transformed(view)
        };
        Some((place, size, inner))
    }

    fn length(&self, element: usize, name: &str, whole: f32) -> Option<f32> {
        self.document
            .get(element, name)
            .and_then(Length::read)
            .map(|v| v.of(whole))
    }

    fn point(&self, element: usize, names: [&str; 2], viewport: Point) -> Point {
        [0, 1].map(|i| self.length(element, names[i], viewport[i]).unwrap_or(0.0))
    }

    /// The lines of a shape in its own coordinates, for a pen with the given width.
    fn outline(&mut self, element: usize, width: f32, place: Place<'_>) -> Result<Lines, Error> {
        let mut outline = Outline::new(place.transform.size(), width, self.budget.lines);
        let view = place.viewport;
        let length = |name| self.length(element, name, diagonal(view));
        match self.name(element) {
            "path" => {
                let data = self.document.get(element, "d").unwrap_or("");
                self.budget.spend(4 * data.len() as u64)?;
                outline.data(data);
            }
            "rect" => {
                let (w, h) = (
                    self.length(element, "width", view[0]),
                    self.length(element, "height", view[1]),
                );
                // Negative radii are wrong, and count as if they weren't there.
                let radius = |name, whole| self.length(element, name, whole).filter(|v| *v >= 0.0);
                let (rx, ry) = (radius("rx", view[0]), radius("ry", view[1]));
                let radii = [rx.or(ry).unwrap_or(0.0), ry.or(rx).unwrap_or(0.0)];
                if let (Some(w), Some(h)) = (w, h)
                    && w > 0.0
                    && h > 0.0
                {
                    outline.rect(self.point(element, ["x", "y"], view), [w, h], radii);
                }
            }
            "circle" | "ellipse" => {
                let radii = match self.name(element) {
                    "circle" => [length("r").unwrap_or(0.0); 2],
                    _ => self.point(element, ["rx", "ry"], view),
                };
                if radii[0] > 0.0 && radii[1] > 0.0 {
                    outline.ellipse(self.point(element, ["cx", "cy"], view), radii);
                }
            }
            "line" => {
                outline.move_to(self.point(element, ["x1", "y1"], view));
                outline.line_to(self.point(element, ["x2", "y2"], view));
            }
            name => {
                let points = self.document.get(element, "points").unwrap_or("");
                self.budget.spend(4 * points.len() as u64)?;
                let mut numbers = Scanner::new(points);
                let mut is_first = true;
                while let (Some(x), Some(y)) = (numbers.number(), numbers.number()) {
                    if std::mem::take(&mut is_first) {
                        outline.move_to([x, y]);
                    } else {
                        outline.line_to([x, y]);
                    }
                }
                if name == "polygon" && !is_first {
                    outline.close();
                }
            }
        }
        let lines = outline.finish();
        self.budget.check_lines(&lines)?;
        self.budget.spend(10 * lines.points.len() as u64)?;
        Ok(lines)
    }

    /// `length` is how long the lines are in the units of dashes, if that isn't their own length.
    fn draw_shape(
        &mut self,
        lines: &Lines,
        length: Option<f32>,
        style: &Style<'a>,
        opacity: f32,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        if !style.is_visible || lines.points.is_empty() {
            return Ok(());
        }
        let bounds = lines.bounds(&Transform::IDENTITY);
        let fill_opacity = style.fill_opacity * opacity;
        if let Some(source) = self.source(style.fill, fill_opacity, style, bounds, place)? {
            self.draw_lines(lines, style.fill_even_odd, &source, place, canvas)?;
        }
        let whole = diagonal(place.viewport);
        let width = style.stroke_width.of(whole);
        let stroke_opacity = style.stroke_opacity * opacity;
        if width > 0.0
            && let Some(source) = self.source(style.stroke, stroke_opacity, style, bounds, place)?
        {
            let changed;
            let (mut lines, mut place) = (lines, place);
            if style.keeps_width
                && let Some(back) = self.whole.inverse()
            {
                self.budget.spend(4 * lines.points.len() as u64)?;
                changed = lines.transformed(&back.after(place.transform));
                lines = &changed;
                place.transform = self.whole;
            }
            self.draw_stroke(lines, length, style, &source, place, canvas)?;
        }
        Ok(())
    }

    fn draw_stroke(
        &mut self,
        lines: &Lines,
        length: Option<f32>,
        style: &Style<'a>,
        source: &Source,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        let whole = diagonal(place.viewport);
        self.budget.spend(10 * style.dashes.len() as u64)?;
        let mut pattern: Vec<f32> = read_lengths(style.dashes).map(|v| v.of(whole)).collect();
        let mut offset = style.dash_offset.of(whole);
        if let Some(length) = length.filter(|v| *v >= 0.0 && !pattern.is_empty()) {
            self.budget.spend(5 * lines.points.len() as u64)?;
            // With a length of 0, the first dash has no end.
            let scale = lines.length() / length;
            pattern.iter_mut().for_each(|v| *v *= scale);
            offset *= scale;
        }
        let dashed = dash(lines, &pattern, offset);
        let lines = dashed.as_ref().unwrap_or(lines);
        self.budget.spend(10 * lines.size() as u64)?;
        let pen = Pen {
            width: style.stroke_width.of(whole),
            join: style.join,
            cap: style.cap,
            miter: style.miter,
        };
        // Most strokes have few pieces, and are drawn like other shapes. The others don't fit into memory at once.
        let mut cells = None;
        let mut area = self.visible(place.clip);
        let reach = pen.reach();
        let [left, top, right, bottom] = lines.bounds(&Transform::IDENTITY);
        let around = rectangle([left - reach, top - reach, right + reach, bottom + reach]);
        let around = around.bounds(&place.transform);
        if around.iter().all(|v| v.is_finite()) {
            area = area.around(around);
        }
        if area.is_empty() {
            return Ok(());
        }
        let tolerance = 0.1 / place.transform.size();
        let rest = stroke(
            lines,
            &pen,
            tolerance,
            &mut self.budget,
            &mut |pieces, budget| {
                let cells = match &mut cells {
                    Some(cells) => cells,
                    None => cells.insert(Cells::new(area, usize::MAX, Vec::new(), budget)?),
                };
                cells.add(pieces, &place.transform, budget)
            },
        )?;
        let Some(mut cells) = cells else {
            return self.draw_lines(&rest, false, source, place, canvas);
        };
        canvas.use_area(&area);
        cells.fill(
            &rest,
            &place.transform,
            false,
            &mut self.budget,
            &mut |x, y, covered| canvas.paint(x, y, covered, place.clip, source),
        )?;
        cells.free(&mut self.budget);
        Ok(())
    }

    fn draw_lines(
        &mut self,
        lines: &Lines,
        even_odd: bool,
        source: &Source,
        place: Place<'_>,
        canvas: &mut Canvas,
    ) -> Result<(), Error> {
        let area = self
            .visible(place.clip)
            .around(lines.bounds(&place.transform));
        if !area.is_empty() {
            canvas.use_area(&area);
        }
        self.fill(lines, even_odd, area, place, &mut |x, y, covered| {
            canvas.paint(x, y, covered, place.clip, source)
        })
    }

    /// Which pixels the inside of lines covers, as far as they can be seen.
    fn cover(&mut self, lines: &Lines, even_odd: bool, place: Place<'_>) -> Result<Mask, Error> {
        let area = self
            .visible(place.clip)
            .around(lines.bounds(&place.transform));
        let mut mask = Mask::new(area, &mut self.budget)?;
        self.fill(lines, even_odd, area, place, &mut |x, y, covered| {
            mask.row_mut(x, y)[..covered.len()].copy_from_slice(covered);
            covered.len() as u64 / 8
        })?;
        Ok(mask)
    }

    /// Finds how much of the pixels in an area is inside of lines. See `Cells::finish`.
    fn fill(
        &mut self,
        lines: &Lines,
        even_odd: bool,
        area: Area,
        place: Place<'_>,
        take: Take<'_>,
    ) -> Result<(), Error> {
        if area.is_empty() {
            return Ok(());
        }
        let cells = std::mem::take(&mut self.cells);
        let mut cells = Cells::new(area, lines.points.len(), cells, &mut self.budget)?;
        cells.fill(lines, &place.transform, even_odd, &mut self.budget, take)?;
        self.cells = cells.free(&mut self.budget);
        Ok(())
    }

    /// The bounds of an element in its own coordinates, for clips and masks that are relative to them.
    fn bounds(&mut self, element: usize, place: Place<'_>) -> Result<[f32; 4], Error> {
        let mut all = Lines::default().bounds(&Transform::IDENTITY);
        let own = Place {
            transform: Transform::IDENTITY,
            ..place
        };
        self.add_bounds(element, own, place.transform.size(), &mut all)?;
        Ok(all)
    }

    /// Adds the bounds of all shapes that `draw_content` would draw. `size` is how large the result is in pixels.
    fn add_bounds(
        &mut self,
        element: usize,
        place: Place<'_>,
        size: f32,
        all: &mut [f32; 4],
    ) -> Result<(), Error> {
        self.budget.spend(200)?;
        if place.depth > MAX_DEPTH {
            return Ok(());
        }
        // An element whose children are drawn, and where.
        let inside = match self.name(element) {
            "g" | "a" => Some((element, place)),
            "switch" => {
                if let Some(child) = self.chosen(element, is_drawn)? {
                    self.add_child_bounds(child, place, size, all)?;
                }
                None
            }
            "svg" => self
                .viewport(element, element, place)
                .map(|v| (element, v.2)),
            "use" => {
                let Some(target) = self.reference(element) else {
                    return Ok(());
                };
                let [x, y] = self.point(element, ["x", "y"], place.viewport);
                let place = place.transformed(Transform::translate(x, y));
                if matches!(self.name(target), "svg" | "symbol") {
                    self.viewport(target, element, place).map(|v| (target, v.2))
                } else {
                    self.add_child_bounds(target, place, size, all)?;
                    None
                }
            }
            _ => {
                let transform = Transform::scale(size, size).after(place.transform);
                let lines = self.outline(element, 0.0, Place { transform, ..place })?;
                let [left, top, right, bottom] = lines.bounds(&place.transform);
                *all = [
                    all[0].min(left),
                    all[1].min(top),
                    all[2].max(right),
                    all[3].max(bottom),
                ];
                None
            }
        };
        if let Some((parent, place)) = inside {
            for child in self.document.children(parent) {
                self.add_child_bounds(child, place, size, all)?;
            }
        }
        Ok(())
    }

    fn add_child_bounds(
        &mut self,
        element: usize,
        place: Place<'_>,
        size: f32,
        all: &mut [f32; 4],
    ) -> Result<(), Error> {
        self.budget.spend(10)?;
        if !is_drawn(self.name(element)) {
            return Ok(());
        }
        let style = self.style(element, &Style::default())?;
        if !style.is_displayed {
            return Ok(());
        }
        let transform = own_transform(element, &style, place.viewport);
        self.add_bounds(element, place.transformed(transform), size, all)
    }
}

/// Elements that other programs draw. `use` is one of them when what it refers to isn't in the file.
const NOT_DRAWN: [&str; 4] = ["text", "image", "foreignObject", "use"];

fn is_drawn(name: &str) -> bool {
    matches!(name, "g" | "a" | "switch" | "svg" | "use") || is_shape(name)
}

fn is_shape(name: &str) -> bool {
    matches!(
        name,
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
    )
}

/// The transform of an element, around its origin.
fn own_transform(element: usize, style: &Style<'_>, viewport: Point) -> Transform {
    let Some(text) = style.transform else {
        return Transform::IDENTITY;
    };
    // The picture as a whole turns around its middle, everything else around where its coordinates start.
    let default = if element == 0 { "center" } else { "0 0" };
    let mut origin = viewport.map(|v| v / 2.0);
    let words = style.origin.unwrap_or(default).split_ascii_whitespace();
    for (i, word) in words.take(2).enumerate() {
        match word {
            "left" => origin[0] = 0.0,
            "right" => origin[0] = viewport[0],
            "top" => origin[1] = 0.0,
            "bottom" => origin[1] = viewport[1],
            _ => {
                if let Some(length) = Length::read(word) {
                    origin[i] = length.of(viewport[i]);
                }
            }
        }
    }
    let [x, y] = origin;
    Transform::translate(x, y)
        .after(Transform::read(text))
        .after(Transform::translate(-x, -y))
}

/// The lines around a rectangle with these bounds.
fn rectangle([left, top, right, bottom]: [f32; 4]) -> Lines {
    let mut lines = Lines::default();
    lines.push([[left, top], [right, top], [right, bottom], [left, bottom]]);
    lines
}

/// What percentages of lengths that are neither horizontal nor vertical refer to.
fn diagonal([w, h]: Point) -> f32 {
    ((w * w + h * h) / 2.0).sqrt()
}

/// From a square with sides of 1 to a rectangle, unless that is empty.
fn box_transform([left, top, right, bottom]: [f32; 4]) -> Option<Transform> {
    let (w, h) = (right - left, bottom - top);
    (w > 0.0 && h > 0.0).then_some(Transform([w, 0.0, 0.0, h, left, top]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_out_has_a_name() {
        let names = |inside: &str| {
            let file = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'>{inside}<rect id='r' width='4' height='4'/></svg>"
            );
            left_out(file.as_bytes()).unwrap()
        };
        assert_eq!(names("<g><text>a</text></g><text>b</text>"), ["text"]);
        assert_eq!(
            names("<image href='a.png'/><foreignObject/>"),
            ["image", "foreignObject"]
        );
        assert_eq!(names("<use href='other.svg#a'/>"), ["use"]);
        assert_eq!(
            names("<switch><foreignObject/><text>a</text></switch>"),
            ["foreignObject"]
        );
        assert!(names("<title>a</title><metadata/><defs><text>a</text></defs>").is_empty());
        assert!(names("<use href='#r'/><g display='none'><text>a</text></g><text visibility='hidden'>a</text>").is_empty());
        assert!(names("<switch><g/><text>a</text></switch>").is_empty());
    }

    fn draw(text: &str) -> Result<Pixels, Error> {
        crate::decode(
            text.as_bytes(),
            Options {
                max_pixels: 1 << 16,
                ..Options::default()
            },
        )
    }

    fn pixel(pixels: &Pixels, x: usize, y: usize) -> [u8; 4] {
        pixels.data.as_chunks().0[y * pixels.width as usize + x]
    }

    #[test]
    fn the_size_follows_from_what_is_there() {
        let size = |attributes: &str| {
            let info =
                crate::probe(format!("<?xml version='1.0'?>\n<svg {attributes}/>").as_bytes())?;
            Some((info.width, info.height))
        };
        assert_eq!(
            size("width='40' height='30.4px' viewBox='0 0 1 1'"),
            Some((40, 30))
        );
        assert_eq!(size("width='1in' viewBox='0 0 20 10'"), Some((96, 48)));
        assert_eq!(
            size("height='100%' width='100%' viewBox='-5,-5 20,10'"),
            Some((20, 10))
        );
        assert_eq!(size("height='7' viewBox='0 0 0 0'"), Some((300, 7)));
        assert_eq!(size("height='-7'"), Some((300, 150)));
        assert_eq!(crate::probe(b"<html><svg/></html>"), None);
        assert_eq!(
            draw("<svg width='70000' height='70000'/>"),
            Err(Error::TooLarge)
        );
        assert_eq!(
            draw("<svg width='1e30' height='1e30'/>"),
            Err(Error::TooLarge)
        );
    }

    #[test]
    fn drawings_that_use_themselves_come_to_an_end() {
        // Each of these ends because of its depth.
        for content in [
            "<g id='a'><use href='#a'/></g>",
            "<g id='a'><use href='#b'/></g><g id='b'><use href='#a'/></g>",
            "<svg id='a'><use href='#a' width='9'/></svg>",
            "<clipPath id='a' clip-path='url(#a)'><rect clip-path='url(#a)' width='9' height='9'/></clipPath>\
             <rect clip-path='url(#a)' width='9' height='9'/>",
            "<clipPath id='a'><use id='b' href='#b'/></clipPath><rect clip-path='url(#a)' width='9' height='9'/>",
            "<mask id='a' mask='url(#a)'><rect mask='url(#a)' width='9' height='9'/></mask>\
             <rect mask='url(#a)' width='9' height='9'/>",
            "<linearGradient id='a' href='#b'/><linearGradient id='b' href='#a'/><rect fill='url(#a)' width='9' height='9'/>",
        ] {
            let result = draw(&format!(
                "<svg width='9' height='9'>{content}<rect x='8' width='1' height='1'/></svg>"
            ));
            match result {
                Ok(pixels) => assert_eq!(pixel(&pixels, 8, 0), [0, 0, 0, 255], "{content}"),
                Err(error) => assert!(
                    matches!(error, Error::TooLarge | Error::Unsupported(_)),
                    "{content}: {error}"
                ),
            }
        }
    }

    #[test]
    fn small_files_cannot_ask_for_endless_work() {
        // Each group draws the one before it ten times.
        let mut text = String::from(
            "<svg width='200' height='200'><rect id='g0' width='200' height='200' opacity='.5'/>",
        );
        for i in 1..20 {
            text += &format!(
                "<g id='g{i}' opacity='.9'>{}</g>",
                format!("<use href='#g{}'/>", i - 1).repeat(10)
            );
        }
        assert!(matches!(
            draw(&(text + "</svg>")),
            Err(Error::Unsupported(_))
        ));
        let many = "<path d='M0 0C900 0 0 900 200 200' stroke='red' stroke-width='50' stroke-dasharray='.01'/>".repeat(20_000);
        assert!(matches!(
            draw(&format!("<svg width='200' height='200'>{many}</svg>")),
            Err(Error::Unsupported(_))
        ));
        let deep = 100_000;
        let text = format!("<svg>{}{}</svg>", "<g>".repeat(deep), "</g>".repeat(deep));
        assert!(draw(&text).is_err());
        assert!(crate::probe(text.as_bytes()).is_some());
    }

    #[test]
    fn extreme_numbers_draw_nothing_or_everything() {
        for v in ["1e38", "-1e38", "1e-38", "1e999", "-0", "nan"] {
            for content in [
                format!(
                    "<rect x='{v}' y='{v}' width='{v}' height='{v}' rx='{v}' stroke='red' stroke-width='{v}'/>"
                ),
                format!(
                    "<circle cx='{v}' r='{v}' stroke='red' stroke-dasharray='{v} 1' stroke-dashoffset='{v}'/>"
                ),
                format!(
                    "<path d='M{v} 0A{v} 1 {v} 1 1 9 {v}C{v} {v} 1 1 0 {v}' stroke='red' stroke-width='{v}'/>"
                ),
                format!(
                    "<g transform='scale({v})rotate({v} {v} 0)'><path d='M1 1L9 9V{v}' stroke='red'/></g>"
                ),
                format!(
                    "<linearGradient id='a' gradientUnits='userSpaceOnUse' x1='{v}' x2='3' gradientTransform='skewX({v})'>\
                     <stop offset='{v}'/><stop offset='1' stop-color='red'/></linearGradient><rect fill='url(#a)' width='9' height='9'/>"
                ),
                format!(
                    "<radialGradient id='a' r='{v}' fx='{v}' spreadMethod='repeat'><stop offset='{v}'/><stop offset='1'/>\
                     </radialGradient><rect fill='url(#a)' width='9' height='9' opacity='{v}'/>"
                ),
                format!(
                    "<svg viewBox='{v} 0 1 {v}' width='{v}'><rect width='9' height='9'/></svg>"
                ),
            ] {
                let result = draw(&format!(
                    "<svg width='9' height='9'>{content}<rect x='8' width='1' height='1'/></svg>"
                ));
                assert_eq!(
                    result.map(|p| pixel(&p, 8, 0)),
                    Ok([0, 0, 0, 255]),
                    "{content}"
                );
            }
        }
    }
}
