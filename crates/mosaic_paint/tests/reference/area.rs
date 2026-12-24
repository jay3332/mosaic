//! The exact area of a shape within each pixel.
//!
//! Rows are cut wherever a line starts, ends or crosses another one. Between two cuts the lines have an order, so it is
//! known what is inside, and all areas are those of trapezoids.

use mosaic_paint::FillRule;

use super::Outline;

/// Thin rows in a row of pixels through which many lines go.
const THIN: i32 = 128;

/// A line going down.
#[derive(Clone, Copy)]
struct Edge {
    y0: f64,
    y1: f64,
    x0: f64,
    slope: f64,
    /// 1, or -1 if it went up.
    direction: i32,
}

impl Edge {
    fn at(&self, y: f64) -> f64 {
        self.x0 + (y - self.y0) * self.slope
    }
}

/// What is known about the pixels of a picture, row by row.
pub struct Areas {
    /// The part of each pixel that is inside.
    pub inside: Vec<f64>,
    /// How often the outlines go around the points of each pixel, on average.
    pub around: Vec<f64>,
}

/// A row of pixels in which areas are added up.
struct Row {
    /// What is added to a pixel only, and what is added to it and all that follow.
    pixel: Vec<f64>,
    from: Vec<f64>,
}

impl Row {
    fn new(width: usize) -> Self {
        Self {
            pixel: vec![0.0; width],
            from: vec![0.0; width],
        }
    }

    /// Adds the part of each pixel that is to the right of a line, which goes from `a` to `b` in a height of `height`.
    fn add_right(&mut self, a: f64, b: f64, height: f64) {
        let (low, high) = (a.min(b), a.max(b));
        // The integral over `x` of the part of a pixel that is to the right of `x`, which is relative to the pixel.
        let sum = |x: f64| {
            if x < 0.0 {
                x
            } else if x < 1.0 {
                x - x * x * 0.5
            } else {
                0.5
            }
        };
        let width = self.pixel.len() as f64;
        // All pixels before the first are to the left of the line, and those after the last to its right.
        let first = low.floor().clamp(0.0, width);
        let after = (high.floor() + 1.0).clamp(first, width);
        let pixels = self.pixel.iter_mut().enumerate();
        for (i, pixel) in pixels.take(after as usize).skip(first as usize) {
            let (low, high) = (low - i as f64, high - i as f64);
            *pixel += height
                * if high - low < 1e-9 {
                    (1.0 - low).clamp(0.0, 1.0)
                } else {
                    (sum(high) - sum(low)) / (high - low)
                };
        }
        if let Some(from) = self.from.get_mut(after as usize) {
            *from += height;
        }
    }

    /// Empties this.
    fn finish(&mut self, to: &mut [f64]) {
        let mut sum = 0.0;
        for (to, (pixel, from)) in to.iter_mut().zip(self.pixel.iter().zip(&self.from)) {
            sum += from;
            *to = pixel + sum;
        }
        self.pixel.fill(0.0);
        self.from.fill(0.0);
    }
}

/// Computes the areas of the pixels from the origin to `width` and `height`.
pub fn areas(outlines: &[Outline], rule: FillRule, width: usize, height: usize) -> Areas {
    let mut edges = Vec::new();
    for outline in outlines {
        for (i, a) in outline.iter().enumerate() {
            let b = &outline[(i + 1) % outline.len()];
            let (a, b, direction) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
            if a[1] < b[1] && b[1] > 0.0 && a[1] < height as f64 {
                edges.push(Edge {
                    y0: a[1],
                    y1: b[1],
                    x0: a[0],
                    slope: (b[0] - a[0]) / (b[1] - a[1]),
                    direction,
                });
            }
        }
    }
    edges.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut out = Areas {
        inside: vec![0.0; width * height],
        around: vec![0.0; width * height],
    };
    let is_inside = |around: i32| match rule {
        FillRule::NonZero => around != 0,
        FillRule::EvenOdd => around % 2 != 0,
    };
    let (mut inside, mut around) = (Row::new(width), Row::new(width));
    let mut cuts = Vec::new();
    let mut active: Vec<(f64, Edge)> = Vec::new();
    for y in 0..height {
        let (top, bottom) = (y as f64, y as f64 + 1.0);
        let here: Vec<Edge> = edges
            .iter()
            .take_while(|e| e.y0 < bottom)
            .filter(|e| e.y1 > top)
            .copied()
            .collect();
        cuts.clear();
        cuts.extend([top, bottom]);
        // So many lines have too many crossings. Those within thin rows are ignored then.
        let is_crowded = here.len() > 24;
        if is_crowded {
            cuts.extend((1..THIN).map(|i| top + f64::from(i) / f64::from(THIN)));
        }
        for (i, a) in here.iter().enumerate() {
            if is_crowded {
                break;
            }
            cuts.extend([a.y0, a.y1]);
            for b in &here[i + 1..] {
                if b.y0 < a.y1 && b.slope != a.slope {
                    let y = (b.at(0.0) - a.at(0.0)) / (a.slope - b.slope);
                    if y > a.y0.max(b.y0) && y < a.y1.min(b.y1) {
                        cuts.push(y);
                    }
                }
            }
        }
        cuts.retain(|c| (top..=bottom).contains(c));
        cuts.sort_by(f64::total_cmp);
        for pair in cuts.windows(2) {
            let (y0, y1) = (pair[0], pair[1]);
            let height = y1 - y0;
            if height <= 0.0 {
                continue;
            }
            let middle = (y0 + y1) * 0.5;
            active.clear();
            active.extend(
                here.iter()
                    .filter(|e| e.y0 <= middle && e.y1 > middle)
                    .map(|e| (e.at(middle), *e)),
            );
            active.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut count = 0;
            for (_, e) in &active {
                let (a, b) = (e.at(y0), e.at(y1));
                let before = is_inside(count);
                count += e.direction;
                if before != is_inside(count) {
                    let height = if before { -height } else { height };
                    inside.add_right(a, b, height);
                }
                around.add_right(a, b, height * f64::from(e.direction));
            }
        }
        inside.finish(&mut out.inside[y * width..][..width]);
        around.finish(&mut out.around[y * width..][..width]);
    }
    out
}
