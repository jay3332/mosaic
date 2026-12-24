//! Numbers about how something looks, from its boxes and colors alone. They are the same each time.

use mosaic_abi::{NodeKind, PropId};
use mosaic_paint::Pixmap;
use mosaic_scene::{NodeId, Point, Scene, Size, Value};

/// What `judge` can go by. Each is from 0 to 1, and more is better.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Measures {
    /// How well the text that is hardest to read can be told from what is behind it. 1 is a contrast of 7 to 1 or more.
    pub contrast: f64,
    /// How few different edges there are: 1 if everything starts or ends on the same lines.
    pub alignment: f64,
    /// How many of the distances between neighbors are multiples of 4 px.
    pub rhythm: f64,
    /// How much stronger the strongest element is than the next one. 0 if two are equally strong.
    pub hierarchy: f64,
    /// How near the middle of everything painted is to the middle of the window.
    pub balance: f64,
    /// How much of the window is taken by content.
    pub density: f64,
}

/// An edge counts as the same within this many px.
const SAME: f32 = 0.75;

/// A text with this contrast is as good as it gets.
const PLENTY: f64 = 7.0;

/// Something that says or shows something by itself.
struct Part {
    at: Point,
    size: Size,
    is_text: bool,
}

impl Measures {
    /// The names of all of them, as `judge` has them.
    pub const NAMES: [&'static str; 6] = [
        "contrast",
        "alignment",
        "rhythm",
        "hierarchy",
        "balance",
        "density",
    ];

    /// One of them by its name.
    pub fn get(&self, name: &str) -> Option<f64> {
        Some(match name {
            "contrast" => self.contrast,
            "alignment" => self.alignment,
            "rhythm" => self.rhythm,
            "hierarchy" => self.hierarchy,
            "balance" => self.balance,
            "density" => self.density,
            _ => return None,
        })
    }

    /// Measures a window as of its last frame. `picture` is that of the window, with `scale` pixels for each px.
    pub fn of(scene: &Scene, picture: &Pixmap, scale: f32) -> Self {
        let mut parts = Vec::new();
        let mut gaps = Vec::new();
        collect(scene, scene.root(), &mut parts, &mut gaps);
        let light = Light::of(picture, scale);
        let window = scene.window_size();
        let area = f64::from(window.width) * f64::from(window.height);
        let covered: f64 = parts
            .iter()
            .map(|part| f64::from(part.size.width) * f64::from(part.size.height))
            .sum();
        Self {
            contrast: contrast(&parts, &light),
            alignment: alignment(&parts),
            rhythm: rhythm(&gaps),
            hierarchy: hierarchy(&parts, &light),
            balance: balance(&light, window),
            density: if area > 0.0 {
                (covered / area).min(1.0)
            } else {
                0.0
            },
        }
    }
}

/// Finds the parts in a view, and the distances between neighbors in every container.
fn collect(scene: &Scene, node: NodeId, parts: &mut Vec<Part>, gaps: &mut Vec<f32>) {
    if matches!(scene.prop(node, PropId::Hidden), Value::Bool(true)) {
        return;
    }
    let kind = scene.kind(node);
    let is_part = matches!(
        kind,
        Some(NodeKind::Text | NodeKind::Image | NodeKind::Icon | NodeKind::TextInput)
    );
    if is_part {
        if let Some((at, size)) = scene.visible_part(node)
            && size.width > 0.0
            && size.height > 0.0
        {
            parts.push(Part {
                at,
                size,
                is_text: kind == Some(NodeKind::Text),
            });
        }
        return;
    }
    let mut last: Option<(Point, Size)> = None;
    for child in scene.children(node) {
        if scene.kind(child) != Some(NodeKind::Layer)
            && let Some((at, size)) = scene.rect(child)
        {
            if let Some((before, extent)) = last {
                let across = at.x - (before.x + extent.width);
                let down = at.y - (before.y + extent.height);
                // Next to each other in one direction only. Things on top of each other have no distance.
                gaps.extend([across, down].into_iter().find(|gap| *gap > 0.0));
            }
            last = Some((at, size));
        }
        collect(scene, child, parts, gaps);
    }
}

/// How light each pixel of a picture is, and what is behind everything.
struct Light {
    width: usize,
    height: usize,
    scale: f32,
    pixels: Vec<f32>,
    behind: f32,
}

impl Light {
    fn of(picture: &Pixmap, scale: f32) -> Self {
        let table: Vec<f32> = (0..=255u8)
            .map(|level| {
                let level = f32::from(level) / 255.0;
                match level <= 0.040_45 {
                    true => level / 12.92,
                    false => ((level + 0.055) / 1.055).powf(2.4),
                }
            })
            .collect();
        let pixels: Vec<f32> = picture
            .pixels()
            .iter()
            .map(|pixel| {
                let [r, g, b, _] = pixel.to_le_bytes().map(|level| table[usize::from(level)]);
                0.2126 * r + 0.7152 * g + 0.0722 * b
            })
            .collect();
        let behind = usual(pixels.iter().copied());
        Self {
            width: picture.width() as usize,
            height: picture.height() as usize,
            scale,
            pixels,
            behind,
        }
    }

    /// The pixels of a part of the window.
    fn inside(&self, at: Point, size: Size) -> impl Iterator<Item = f32> + Clone + '_ {
        let pixel = |px: f32, most: usize| ((px * self.scale).round().max(0.0) as usize).min(most);
        let (left, right) = (
            pixel(at.x, self.width),
            pixel(at.x + size.width, self.width),
        );
        let (top, bottom) = (
            pixel(at.y, self.height),
            pixel(at.y + size.height, self.height),
        );
        (top..bottom).flat_map(move |y| {
            self.pixels[y * self.width..][left..right.max(left)]
                .iter()
                .copied()
        })
    }
}

/// The value that most pixels have.
fn usual(pixels: impl Iterator<Item = f32>) -> f32 {
    let mut counts = std::collections::HashMap::new();
    for pixel in pixels {
        *counts.entry(pixel.to_bits()).or_insert(0u32) += 1;
    }
    // The order of a map isn't the same each time.
    let most = counts
        .into_iter()
        .max_by_key(|(bits, count)| (*count, *bits));
    most.map_or(0.0, |(bits, _)| f32::from_bits(bits))
}

/// The contrast between two lights, from 1 to 21.
fn ratio(a: f32, b: f32) -> f64 {
    f64::from((a.max(b) + 0.05) / (a.min(b) + 0.05))
}

fn contrast(parts: &[Part], light: &Light) -> f64 {
    let of = |part: &Part| {
        let pixels = light.inside(part.at, part.size);
        let behind = usual(pixels.clone());
        pixels.map(|pixel| ratio(pixel, behind)).fold(1.0, f64::max)
    };
    let worst = parts
        .iter()
        .filter(|part| part.is_text)
        .map(of)
        .fold(PLENTY, f64::min);
    (worst - 1.0) / (PLENTY - 1.0)
}

/// The number of different values, where near ones are the same.
fn different(mut values: Vec<f32>) -> usize {
    values.sort_by(f32::total_cmp);
    let mut count = 0;
    let mut last = f32::NEG_INFINITY;
    for value in values {
        if value - last > SAME {
            count += 1;
            last = value;
        }
    }
    count
}

fn alignment(parts: &[Part]) -> f64 {
    if parts.len() < 2 {
        return 1.0;
    }
    let edges = |edge: fn(&Part) -> f32| different(parts.iter().map(edge).collect());
    let across = edges(|p| p.at.x)
        .min(edges(|p| p.at.x + p.size.width / 2.0))
        .min(edges(|p| p.at.x + p.size.width));
    let down = edges(|p| p.at.y)
        .min(edges(|p| p.at.y + p.size.height / 2.0))
        .min(edges(|p| p.at.y + p.size.height));
    // In a column all share one line across, in a row one line down, and in a table each has a few.
    let most = (parts.len() * 2) as f64;
    let least = 2.0 * (parts.len() as f64).sqrt();
    let found = (across + down) as f64;
    ((most - found) / (most - least)).clamp(0.0, 1.0)
}

fn rhythm(gaps: &[f32]) -> f64 {
    let fits = gaps.iter().filter(|gap| {
        let off = **gap % 4.0;
        off.min(4.0 - off) < SAME / 2.0
    });
    match gaps.len() {
        0 => 1.0,
        all => fits.count() as f64 / all as f64,
    }
}

/// How much a part stands out: how much light it adds or takes away, all together.
fn strength(part: &Part, light: &Light) -> f64 {
    let pixels = light.inside(part.at, part.size);
    pixels.map(|pixel| ratio(pixel, light.behind) - 1.0).sum()
}

fn hierarchy(parts: &[Part], light: &Light) -> f64 {
    let mut all: Vec<f64> = parts.iter().map(|part| strength(part, light)).collect();
    all.sort_by(|a, b| b.total_cmp(a));
    match all[..] {
        [first, second, ..] if first > 0.0 => 1.0 - second / first,
        [_] => 1.0,
        _ => 0.0,
    }
}

fn balance(light: &Light, window: Size) -> f64 {
    let (mut all, mut across, mut down) = (0.0, 0.0, 0.0);
    for (y, row) in light.pixels.chunks_exact(light.width.max(1)).enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            let weight = ratio(*pixel, light.behind) - 1.0;
            all += weight;
            across += weight * (x as f64 + 0.5);
            down += weight * (y as f64 + 0.5);
        }
    }
    if all <= 0.0 || window.width <= 0.0 || window.height <= 0.0 {
        return 1.0;
    }
    let off = |sum: f64, side: usize| ((sum / all) / side as f64 - 0.5).abs() * 2.0;
    (1.0 - (off(across, light.width) + off(down, light.height)) / 2.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(x: f32, y: f32) -> Part {
        Part {
            at: Point::new(x, y),
            size: Size::new(10.0, 10.0),
            is_text: true,
        }
    }

    #[test]
    fn few_edges_are_better() {
        let column: Vec<_> = (0..9).map(|i| part(0.0, i as f32 * 20.0)).collect();
        let table: Vec<_> = (0..9)
            .map(|i| part((i % 3) as f32 * 20.0, (i / 3) as f32 * 20.0))
            .collect();
        let mess: Vec<_> = (0..9)
            .map(|i| part(i as f32 * 7.0, i as f32 * 13.0))
            .collect();
        let [column, table, mess] = [column, table, mess].map(|parts| alignment(&parts));
        assert!(column > mess && table > mess, "{column} {table} {mess}");
        assert_eq!((table, mess), (1.0, 0.0));
    }

    #[test]
    fn distances_follow_a_scale() {
        assert_eq!(rhythm(&[4.0, 8.0, 16.0, 7.0]), 0.75);
        assert_eq!(rhythm(&[]), 1.0);
    }

    #[test]
    fn black_on_white_is_plenty() {
        let mut pixels = vec![0xffff_ffff; 100];
        pixels[33] = 0xff00_0000;
        let picture = Pixmap::from_pixels(10, 10, pixels).unwrap();
        let light = Light::of(&picture, 1.0);
        assert_eq!(contrast(&[part(0.0, 0.0)], &light), 1.0);
        assert!((ratio(1.0, 0.0) - 21.0).abs() < 1e-3);
        assert_eq!(hierarchy(&[part(0.0, 0.0)], &light), 1.0);
    }
}
