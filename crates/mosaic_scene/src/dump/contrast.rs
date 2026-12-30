//! Contrast between letters, icons and outlines and what is behind them, as painted.
//!
//! The window is painted three times: once without letters and icons, and twice with areas in place of them, first in
//! their colors and then in another one. Where the last two differ, letters can be seen, whatever is behind or in front
//! of them, and the first two say what their colors are there. That includes gradients, pictures, and opacity.

use mosaic_abi::{NodeKind, Overflow, Role, Tristate};
use mosaic_layout::Rect;
use mosaic_paint::{Color, IRect, Pixmap, Renderer};
use mosaic_text::{FontDb, GlyphFormat, GlyphRun, Paragraph};

use super::boxes::{is_behind_layer, is_shaded};
use super::problems::{Detail, Found, ProblemKind};
use super::sight::Sight;
use crate::node::Content;
use crate::paint::{Instead, Walk};
use crate::place::{Place, to_px};
use crate::text::Ink;
use crate::{NodeId, Scene};

/// What is painted for letters and icons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Letters {
    Nothing,
    /// An area of the same color where most of a letter is.
    Areas,
    /// The same in a color that can't be mistaken for it.
    Marks,
}

/// So much of the letters may have too little contrast.
const PART: f32 = 0.1;

/// Colors have only 256 steps.
const SLACK: f32 = 0.02;

/// Least contrast of small text, and of large text, icons and outlines.
const SMALL_TEXT: f32 = 4.5;
const LARGE_TEXT: f32 = 3.0;

/// About how many pixels of a text are looked at.
const ENOUGH: usize = 4000;

// Painting.

/// Where most of the letters of a run are: between the line they stand on and the height of an "x", in px from the
/// corner of the paragraph.
fn band(run: &GlyphRun<'_>) -> Rect {
    let (x, width) = run.ink;
    let height = run.size * 0.5;
    Rect::new(x, run.y - height, width.max(0.0), height)
}

/// Whether letters are pictures, like emoji, to which the color of the text does nothing.
fn has_own_colors(fonts: &FontDb, run: &GlyphRun<'_>) -> bool {
    let font = fonts.font(run.font);
    let mut glyphs = run.glyphs();
    glyphs.any(|glyph| font.format(glyph.id) != GlyphFormat::Outline)
}

impl Instead for Letters {
    fn words(
        &self,
        walk: &mut Walk<'_>,
        paragraph: &Paragraph,
        at: Place,
        limits: IRect,
        ink: &dyn Fn(usize) -> Ink,
    ) {
        let s = walk.geometry.scale;
        for line in 0..paragraph.lines().len() {
            for run in paragraph.runs(line) {
                if *self != Self::Nothing && !has_own_colors(walk.fonts, &run) {
                    let r = band(&run);
                    let area = at.edges(r.x * s, r.y * s, r.right() * s, r.bottom() * s);
                    self.area(walk, area.intersect(&limits), ink(run.span).color);
                }
            }
        }
    }

    fn icon(&self, walk: &mut Walk<'_>, square: IRect, color: u32) {
        // Most of it.
        let by = square.width() as i32 / 8;
        let area = IRect {
            left: square.left + by,
            top: square.top + by,
            right: square.right - by,
            bottom: square.bottom - by,
        };
        self.area(walk, area, color);
    }
}

impl Letters {
    fn area(self, walk: &mut Walk<'_>, area: IRect, color: u32) {
        let color = match self {
            Self::Marks if luminance(color) > 0.2 => color & 0xff,
            Self::Marks => color | 0xffff_ff00,
            Self::Areas => color,
            Self::Nothing => return,
        };
        if !area.is_empty() {
            let color = walk.filler.color(color);
            walk.painter.fill_rect(to_px(area), color);
        }
    }
}

/// A window with and without letters.
pub(super) struct Pictures {
    without: Pixmap,
    areas: Pixmap,
    marks: Pixmap,
    /// Device pixels per px.
    scale: f32,
}

impl Pictures {
    pub fn paint(scene: &mut Scene) -> Self {
        let window = scene.window.pixels();
        let mut renderer = Renderer::new();
        let mut paint = |letters: Letters| {
            let mut picture = Pixmap::new(window.width() as u32, window.height() as u32);
            let mut painter = renderer.paint(&mut picture, window);
            scene.paint_with(&mut painter, window, Some(&letters));
            drop(painter);
            picture
        };
        Self {
            without: paint(Letters::Nothing),
            areas: paint(Letters::Areas),
            marks: paint(Letters::Marks),
            scale: scene.window.scale,
        }
    }

    /// The contrast of a focus ring to what is around a box, of which `clip` can be seen, both in pixels of the window.
    /// Nothing if there is no place where the ring could be seen: `is_covered` says where something else is in front of it.
    pub fn ring(
        &self,
        edges: &IRect,
        clip: &IRect,
        color: u32,
        is_covered: impl Fn(&IRect) -> bool,
    ) -> Option<f32> {
        let away = (crate::present::RING.1 + crate::present::RING.0 / 2.0) * self.scale;
        let away = away.round() as i32;
        let (x, y) = middle(edges);
        let places = [
            (x, edges.top.saturating_sub(away)),
            (x, edges.bottom.saturating_add(away - 1)),
            (edges.left.saturating_sub(away), y),
            (edges.right.saturating_add(away - 1), y),
        ];
        let mut all: Vec<f32> = places
            .into_iter()
            .filter(|&(x, y)| {
                let place = pixel(x, y);
                clip.contains(&place)
                    && self.without.bounds().contains(&place)
                    && !is_covered(&place)
            })
            .map(|(x, y)| {
                let behind = flat(self.without.get(x, y));
                contrast(over(color, behind), behind)
            })
            .collect();
        median(&mut all)
    }

    /// Notes contrasts of the letters in an area.
    fn collect(&self, area: &IRect, out: &mut Vec<Sample>) {
        let area = area.intersect(&self.without.bounds());
        if area.is_empty() {
            return;
        }
        let step = ((area.width() * area.height() / ENOUGH) as f32).sqrt() as usize + 1;
        // Most places in a text have the same two colors, and their contrast needs six powers.
        let mut last: Option<((u32, u32), Sample)> = None;
        for y in (area.top..area.bottom).step_by(step) {
            for x in (area.left..area.right).step_by(step) {
                let (front, mark) = (self.areas.get(x, y), self.marks.get(x, y));
                if front == mark || !differs(front, mark) {
                    // Something else is in front of it.
                    continue;
                }
                let pixels = (front, self.without.get(x, y));
                let sample = match last {
                    Some((same, sample)) if same == pixels => sample,
                    _ => Sample::of(flat(pixels.0), flat(pixels.1)),
                };
                last = Some((pixels, sample));
                out.push(sample);
            }
        }
    }
}

fn pixel(x: i32, y: i32) -> IRect {
    IRect {
        left: x,
        top: y,
        right: x.saturating_add(1),
        bottom: y.saturating_add(1),
    }
}

fn middle(r: &IRect) -> (i32, i32) {
    (r.left + r.width() as i32 / 2, r.top + r.height() as i32 / 2)
}

/// The middle one of some numbers by size.
fn median(all: &mut [f32]) -> Option<f32> {
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied()
}

// Colors.

/// One place where letters are seen in front of something. Colors are `0xRRGGBBFF`.
#[derive(Clone, Copy, Debug)]
struct Sample {
    contrast: f32,
    front: u32,
    behind: u32,
}

impl Sample {
    fn of(front: u32, behind: u32) -> Self {
        Self {
            contrast: contrast(front, behind),
            front,
            behind,
        }
    }
}

/// Whether two pixels are clearly not the same.
fn differs(a: u32, b: u32) -> bool {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    let by: u32 = a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(b))).sum();
    by > 12
}

/// The color of a pixel as `0xRRGGBBFF`, on white if it isn't opaque.
fn flat(pixel: u32) -> u32 {
    let color = Color::from_premultiplied(pixel);
    let color = u32::from_be_bytes([color.r, color.g, color.b, color.a]);
    over(color, 0xffff_ffff)
}

/// A color in front of an opaque one.
fn over(front: u32, behind: u32) -> u32 {
    let (front, behind) = (front.to_be_bytes(), behind.to_be_bytes());
    let alpha = u32::from(front[3]);
    let mix = |n: usize| {
        let both = u32::from(front[n]) * alpha + u32::from(behind[n]) * (255 - alpha);
        ((both + 127) / 255) as u8
    };
    u32::from_be_bytes([mix(0), mix(1), mix(2), 255])
}

/// How bright a color is, from 0 to 1, as WCAG defines it.
fn luminance(color: u32) -> f32 {
    let [r, g, b, _] = color.to_be_bytes().map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// From 1 to 21, as WCAG defines it.
fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The color closest to `front` that has enough contrast to `behind`: a darker or a lighter one.
pub(super) fn enough(front: u32, behind: u32, needed: f32) -> Option<u32> {
    let (black, white) = (0x0000_00ff, 0xffff_ffff);
    let goal = |to: u32| {
        (0..=64).find_map(|step| {
            let color = over(to & 0xffff_ff00 | (step * 255 / 64), front);
            (contrast(color, behind) >= needed).then_some((step, color))
        })
    };
    let (dark, light) = (goal(black), goal(white));
    let best = match (dark, light) {
        (Some(dark), Some(light)) if light.0 < dark.0 => light,
        (dark, light) => dark.or(light)?,
    };
    Some(best.1)
}

// Judging.

/// The place where contrast is low, with only a few that are worse. Nothing if too little can be seen.
fn low(samples: &mut [Sample]) -> Option<Sample> {
    if samples.len() < 12 {
        return None;
    }
    samples.sort_by(|a, b| a.contrast.total_cmp(&b.contrast));
    samples.get((samples.len() as f32 * PART) as usize).copied()
}

fn note(n: usize, sample: Sample, needed: f32, detail: Detail) -> Found {
    let mut found = Found::new(ProblemKind::Contrast, n, sample.contrast, needed).detail(detail);
    found.colors = Some((sample.front, sample.behind));
    found
}

/// Finds texts, icons and outlines of controls that are hard to see. Those of disabled controls don't have to be easy
/// to see.
pub(super) fn faint(sight: &Sight<'_>, pictures: &Pictures, out: &mut Vec<Found>) {
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        if seen.is_off || seen.is_moving {
            continue;
        }
        match &sight.node(n).content {
            Content::Text(_) | Content::Input(_) => letters(sight, pictures, n, out),
            Content::Icon(_) if says_something(sight, n) => {
                if let Some(low) = icon(sight, pictures, n)
                    && low.contrast < LARGE_TEXT - SLACK
                {
                    out.push(note(n, low, LARGE_TEXT, Detail::Icon));
                }
            }
            _ => {}
        }
        if let Some(low) = outline(sight, pictures, n)
            && low.contrast < LARGE_TEXT - SLACK
            && !is_seen_by_icon(sight, pictures, n)
        {
            out.push(note(n, low, LARGE_TEXT, Detail::Outline));
        }
    }
}

/// The contrast of an icon. Nothing if too little of it can be seen.
fn icon(sight: &Sight<'_>, pictures: &Pictures, n: usize) -> Option<Sample> {
    let area = sight.visible_box(n, &sight.own_box(n));
    let mut samples = Vec::new();
    if !is_shaded(sight, n, &area) {
        pictures.collect(&area, &mut samples);
    }
    low(&mut samples)
}

/// Whether an icon shows where a checkbox or a radio button is, so that it needs no outline. While one is chosen, the icon can be the
/// mark for that, and then nobody would see the others.
fn is_seen_by_icon(sight: &Sight<'_>, pictures: &Pictures, n: usize) -> bool {
    let item = sight.tree.get(sight.scene.nodes.id(sight.all[n].ix));
    let is_free = item.is_some_and(|item| {
        matches!(item.role, Role::Checkbox | Role::Radio)
            && matches!(item.checked, Tristate::Unset | Tristate::Off)
    });
    let mut inside = n + 1..sight.all[n].end;
    is_free
        && inside.any(|at| {
            matches!(sight.node(at).content, Content::Icon(_))
                && icon(sight, pictures, at).is_some_and(|low| low.contrast >= LARGE_TEXT - SLACK)
        })
}

/// Finds out about a text or a text field. Every span has its own color.
fn letters(sight: &Sight<'_>, pictures: &Pictures, n: usize, out: &mut Vec<Found>) {
    let node = sight.node(n);
    let nodes = &sight.scene.nodes;
    let [top, _, _, left] = sight.geometry().insets(node);
    let (block, x, y) = match &node.content {
        Content::Text(text) => (&text.block, left, top),
        Content::Input(field) => {
            // The scene chooses a color that is meant to be weak.
            let is_own = field.placeholder_color & 0xff == 0;
            if field.text().is_empty() && is_own {
                return;
            }
            let r = node.rect();
            let [t, right, bottom, l] = sight.geometry().insets(node);
            let offset = field.offset(
                (r.width - l - right).max(0.0),
                (r.height - t - bottom).max(0.0),
            );
            (&field.block, left - offset.x, top - offset.y)
        }
        _ => return,
    };
    struct Group {
        span: usize,
        size: f32,
        samples: Vec<Sample>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let paragraph = block.paragraph.borrow();
    let is_field = node.kind == NodeKind::TextInput;
    // Beyond this, letters are those of something else.
    let is_cut = match &node.content {
        Content::Text(text) => text.overflow == Overflow::Clip,
        _ => true,
    };
    let own = sight.visible_box(n, &sight.own_box(n));
    for line in 0..paragraph.lines().len() {
        for run in paragraph.runs(line) {
            let r = band(&run);
            let r = Rect::new(r.x + x, r.y + y, r.width, r.height);
            let mut area = sight.visible_box(n, &r);
            if is_cut {
                area = area.intersect(&own);
            }
            if area.is_empty() || is_shaded(sight, n, &area) {
                continue;
            }
            let span = (run.span, run.size);
            let at = groups.iter().position(|g| (g.span, g.size) == span);
            let at = at.unwrap_or_else(|| {
                groups.push(Group {
                    span: run.span,
                    size: run.size,
                    samples: Vec::new(),
                });
                groups.len() - 1
            });
            pictures.collect(&area, &mut groups[at].samples);
        }
    }
    let spans = || {
        let children = node.children.for_layout().iter().copied();
        children.filter(|&ix| nodes[ix].kind == NodeKind::Span)
    };
    for group in &mut groups {
        let span = spans().nth(group.span).filter(|_| !is_field);
        let weight = span.map_or(node, |ix| &nodes[ix]).inherited.text.weight;
        let is_large = group.size >= 24.0 || (group.size >= 18.66 && weight >= 700);
        let needed = if is_large { LARGE_TEXT } else { SMALL_TEXT };
        if let Some(low) = low(&mut group.samples)
            && low.contrast < needed - SLACK
        {
            let mut found = note(n, low, needed, Detail::Letters);
            found.span = span;
            out.push(found);
        }
    }
}

fn role(sight: &Sight<'_>, n: usize) -> Role {
    let id: NodeId = sight.scene.nodes.id(sight.all[n].ix);
    sight.tree.get(id).map_or(Role::None, |item| item.role)
}

/// Whether an icon is more than decoration: it has a label, is all there is in a control, or shows its state.
fn says_something(sight: &Sight<'_>, n: usize) -> bool {
    if role(sight, n) == Role::Image {
        return true;
    }
    let mut around = std::iter::once(n).chain(sight.around(n));
    let Some(control) = around.find(|&at| sight.all[at].is_used()) else {
        return false;
    };
    !sight.all[control].has_words || has_state(role(sight, control))
}

fn has_state(role: Role) -> bool {
    matches!(role, Role::Checkbox | Role::Radio | Role::Switch)
}

/// The contrast of what shows where a control is, if it has such a thing: the box of a text field, or what there is to
/// see of a checkbox, radio button or switch.
fn outline(sight: &Sight<'_>, pictures: &Pictures, n: usize) -> Option<Sample> {
    let seen = &sight.all[n];
    if seen.is_tilted {
        return None;
    }
    if sight.node(n).kind == NodeKind::TextInput {
        let around = field_box(sight, n)?;
        return edge(sight, pictures, around);
    }
    if !seen.is_used() || !has_state(role(sight, n)) {
        return None;
    }
    // The mark in a switch says as much as its edge.
    let marks = (n..seen.end).filter(|&at| {
        let r = sight.own_box(at);
        sight.is_painted(at) && !sight.all[at].has_words && r.width <= 64.0 && r.height <= 40.0
    });
    marks
        .filter_map(|at| edge(sight, pictures, at))
        .max_by(|a, b| a.contrast.total_cmp(&b.contrast))
}

/// The view that people see as the box of a text field: itself, or one around it with a background or a border.
fn field_box(sight: &Sight<'_>, n: usize) -> Option<usize> {
    let highest = sight.own_box(n).height * 3.0 + 32.0;
    std::iter::once(n)
        .chain(sight.around(n))
        .take_while(|&at| {
            let fields = (at..sight.all[at].end)
                .filter(|&inside| sight.node(inside).kind == NodeKind::TextInput);
            sight.own_box(at).height <= highest && fields.count() == 1
        })
        .find(|&at| sight.is_painted(at))
}

/// How well the edge of a view can be seen: the best contrast between what is outside, its border and what is inside,
/// where that is in the middle of all places along it.
fn edge(sight: &Sight<'_>, pictures: &Pictures, n: usize) -> Option<Sample> {
    let node = sight.node(n);
    let geometry = sight.geometry();
    let r = sight.whole_box(n, &sight.own_box(n));
    let s = pictures.scale;
    let widths = geometry.borders(node);
    let has_border = sight.has_border(n);
    let away = (1.5 * s).round().max(1.0) as i32;
    let shape = geometry.shape(&node.look, node.is_rtl(), r);
    let round = shape.radii.iter().map(|radius| radius.x.max(radius.y));
    let round = i64::from(round.fold(0.0, f32::max) as i32) + 1;
    let mut samples: Vec<Sample> = Vec::new();
    for (side, &width) in widths.iter().enumerate() {
        if has_border && width == 0.0 {
            continue;
        }
        let across = side % 2 == 0;
        let (from, to) = if across {
            (r.left, r.right)
        } else {
            (r.top, r.bottom)
        };
        let (from, to) = (i64::from(from), i64::from(to));
        // Not where corners are round.
        let straight = to - from - 2 * round;
        let steps: &[i64] = if straight >= 8 { &[1, 3, 5, 7] } else { &[4] };
        for step in steps {
            let along = if straight >= 8 {
                from + round + straight * step / 8
            } else {
                (from + to) / 2
            } as i32;
            // From the edge outwards.
            let at = |out: i32| match side {
                0 => (along, r.top.saturating_sub(out)),
                1 => (r.right.saturating_sub(1).saturating_add(out), along),
                2 => (along, r.bottom.saturating_sub(1).saturating_add(out)),
                _ => (r.left.saturating_sub(out), along),
            };
            let places = [
                at(away),
                at(-(width as i32) / 2),
                at(-(width as i32) - away),
            ];
            let clip = &sight.all[n].found.clip;
            let can_be_seen = places.iter().all(|&(x, y)| {
                let place = pixel(x, y);
                clip.contains(&place) && !is_behind_layer(sight, n, &place)
            });
            if !can_be_seen {
                continue;
            }
            let [outside, border, inside] = places.map(|(x, y)| flat(pictures.without.get(x, y)));
            let pairs = [(border, outside), (inside, outside), (border, inside)];
            let best = pairs
                .map(|(front, behind)| Sample::of(front, behind))
                .into_iter()
                .max_by(|a, b| a.contrast.total_cmp(&b.contrast));
            samples.extend(best);
        }
    }
    samples.sort_by(|a, b| a.contrast.total_cmp(&b.contrast));
    samples.get(samples.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrasts_are_those_of_wcag() {
        assert!((contrast(0x0000_00ff, 0xffff_ffff) - 21.0).abs() < 0.001);
        assert!((contrast(0x7676_76ff, 0xffff_ffff) - 4.54).abs() < 0.01);
        assert!((contrast(0xffff_ffff, 0xff00_00ff) - 4.0).abs() < 0.01);
        assert_eq!(over(0x0000_0080, 0xffff_ffff), 0x7f7f_7fff);
    }

    #[test]
    fn suggestions_are_enough_and_close() {
        for (front, behind) in [
            (0x9999_99ff, 0xffff_ffff),
            (0x5555_55ff, 0x2222_22ff),
            (0x3b82_f6ff, 0x1e40_afff),
            (0x8080_80ff, 0x8080_80ff),
        ] {
            let better = enough(front, behind, 4.5).expect("black or white is always enough");
            let ratio = contrast(better, behind);
            assert!((4.5..5.2).contains(&ratio), "{better:08x} {ratio}");
        }
        assert_eq!(enough(0x0000_00ff, 0xffff_ffff, 4.5), Some(0x0000_00ff));
    }
}
