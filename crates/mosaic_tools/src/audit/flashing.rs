//! What flashes, as 2.3.1 has it: more than three times in a second, on a part of the screen that isn't small.
//!
//! A flash is a pair of opposite changes in how bright a place is, or in how red a red one is. The window is painted small, picture by picture,
//! so that lines and letters don't count, and each pixel of it is a place.

use mosaic_base::Span;
use mosaic_scene::{NodeId, Point, Scene};

use super::running::{Seen, place};
use super::views::inside;
use crate::stage::Stage;

/// Pixels of a picture for each px.
const SCALE: f32 = 0.125;

/// Between two pictures, in ms, and how many there are. A second is enough for what flashes too often.
const STEP: f64 = 16.0;
const PICTURES: usize = 90;

/// Three flashes are allowed in this many pictures, and each has two changes.
const SECOND: usize = 62;
const CHANGES: usize = 8;

/// A tenth of what a person sees at once, with more than a quarter of it flashing, in px: what WCAG says about a usual display.
const SIGHT: (f32, f32) = (341.0, 256.0);
const PART: f32 = 0.25;

/// Changes that are at most so many pictures apart are seen as one.
const TOGETHER: usize = 2;

/// Lets a window go on, and says what flashes in it. Nobody can go back to where it was. False if it takes too long to say.
pub(super) fn look(stage: &mut Stage, found: &mut Vec<Seen>) -> bool {
    let session = stage.session();
    session.scene().set_still(false);
    session.rescale(SCALE);
    if !session.goes_on_within(1000.0) {
        return true;
    }
    let mut screen: Option<Screen> = None;
    for at in 0..PICTURES {
        let session = stage.session();
        if session.advance(STEP).is_err() {
            return false;
        }
        let picture = session.picture();
        if !session.scene().unseen_pictures().is_empty() {
            return false;
        }
        let size = (picture.width() as usize, picture.height() as usize);
        let screen = screen.get_or_insert_with(|| Screen::new(size));
        if screen.size != size {
            return true;
        }
        let Some((x, y)) = screen.add(at, picture.pixels()) else {
            continue;
        };
        let center = Point::new(x as f32 / SCALE, y as f32 / SCALE);
        found.push(Seen::of(
            "2.3.1",
            "this flashes more than three times in a second",
            "Let it get bright and dark at most three times in a second, or show it on a much smaller area.",
            what_is_at(stage, center),
        ));
        return true;
    }
    true
}

/// Where the program makes the innermost view at a point.
fn what_is_at(stage: &mut Stage, point: Point) -> Option<Span> {
    let scene = stage.session().scene();
    let is_there = |scene: &Scene, node: NodeId| {
        scene.visible_part(node).is_some_and(|(at, size)| {
            (at.x..at.x + size.width).contains(&point.x)
                && (at.y..at.y + size.height).contains(&point.y)
        })
    };
    let all = inside(scene, scene.root(), &[]);
    let last = all.into_iter().rfind(|node| is_there(scene, *node));
    place(stage, last)
}

/// What is known about each pixel.
struct Screen {
    size: (usize, usize),
    /// How much light each value of a color channel is, from 0 to 1.
    light: [f32; 256],
    bright: Vec<Swing>,
    red: Vec<Swing>,
}

impl Screen {
    fn new(size: (usize, usize)) -> Self {
        let all = vec![Swing::default(); size.0 * size.1];
        Self {
            size,
            light: std::array::from_fn(|channel| {
                let c = channel as f32 / 255.0;
                match c <= 0.04045 {
                    true => c / 12.92,
                    false => ((c + 0.055) / 1.055).powf(2.4),
                }
            }),
            bright: all.clone(),
            red: all,
        }
    }

    /// Looks at the next picture, and says around which pixel it has flashed too often.
    fn add(&mut self, at: usize, pixels: &[u32]) -> Option<(usize, usize)> {
        for (n, pixel) in pixels.iter().enumerate() {
            let [r, g, b, _] = pixel.to_le_bytes().map(|c| self.light[usize::from(c)]);
            // Two bright ones are no flash. That is how WCAG defines it, and so is what is red enough, in parts of 320.
            self.bright[n].add(at, 0.2126 * r + 0.7152 * g + 0.0722 * b, 0.1, 0.8);
            let is_red = r > 0.0 && r / (r + g + b) >= 0.8;
            let red = if is_red { (r - g - b).max(0.0) } else { 0.0 };
            self.red[n].add(at, red, 20.0 / 320.0, f32::INFINITY);
        }
        [&self.bright, &self.red].into_iter().find_map(|all| {
            [true, false].into_iter().find_map(|up| {
                let flashes = |n: usize| all[n].flashes(at, up);
                largest(self.size, &flashes)
            })
        })
    }
}

/// The middle of a part of the screen that is as large as what a person sees at once, if so much of it is meant.
fn largest(
    (width, height): (usize, usize),
    is_meant: &dyn Fn(usize) -> bool,
) -> Option<(usize, usize)> {
    let cells = |px: f32| (px * SCALE) as usize;
    let needed = (SIGHT.0 * SIGHT.1 * PART * SCALE * SCALE) as usize + 1;
    // How many there are above and to the left of each place.
    let mut sums = vec![0usize; (width + 1) * (height + 1)];
    let at = |x: usize, y: usize| y * (width + 1) + x;
    for y in 0..height {
        for x in 0..width {
            let own = usize::from(is_meant(y * width + x));
            sums[at(x + 1, y + 1)] = own + sums[at(x, y + 1)] + sums[at(x + 1, y)] - sums[at(x, y)];
        }
    }
    if sums[at(width, height)] < needed {
        return None;
    }
    let (wide, high) = (cells(SIGHT.0).min(width), cells(SIGHT.1).min(height));
    for y in 0..=height - high {
        for x in 0..=width - wide {
            let inside = sums[at(x + wide, y + high)] + sums[at(x, y)]
                - sums[at(x + wide, y)]
                - sums[at(x, y + high)];
            if inside >= needed {
                return Some((x + wide / 2, y + high / 2));
            }
        }
    }
    None
}

/// The changes of a pixel, up and down in turn.
#[derive(Clone, Default)]
struct Swing {
    /// The lowest and the highest value since the last change.
    range: Option<(f32, f32)>,
    is_up: Option<bool>,
    /// In which pictures the last ones were, the newest at the end.
    changes: [Option<usize>; CHANGES],
}

impl Swing {
    /// The next value. A change is as large as `by`, and the lower side of it is below `most`.
    fn add(&mut self, at: usize, value: f32, by: f32, most: f32) {
        let (low, high) = self.range.unwrap_or((value, value));
        let goes_up = value - low >= by && low < most && self.is_up != Some(true);
        let goes_down = high - value >= by && value < most && self.is_up != Some(false);
        if goes_up || goes_down {
            self.is_up = Some(goes_up);
            self.range = Some((value, value));
            self.changes.rotate_left(1);
            self.changes[CHANGES - 1] = Some(at);
        } else {
            self.range = Some((low.min(value), high.max(value)));
        }
    }

    /// Whether it has just changed in this direction, for the fourth time and back in a second.
    fn flashes(&self, now: usize, up: bool) -> bool {
        let [Some(first), .., Some(last)] = self.changes else {
            return false;
        };
        self.is_up == Some(up) && now - last < TOGETHER && now - first < SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many times in a second, black and white in turn on an area of a window that is 800 px wide and high.
    fn flashes(times: f64, area: (f32, f32), colors: [u32; 2]) -> bool {
        let size = 100;
        let (width, height) = ((area.0 * SCALE) as usize, (area.1 * SCALE) as usize);
        let mut screen = Screen::new((size, size));
        (0..PICTURES).any(|at| {
            let half = (at as f64 * STEP / 1000.0 * times * 2.0) as usize;
            let mut pixels = vec![0xffff_ffff_u32; size * size];
            for y in 0..height {
                pixels[y * size..y * size + width].fill(colors[half % 2]);
            }
            screen.add(at, &pixels).is_some()
        })
    }

    #[test]
    fn four_times_in_a_second_is_too_often() {
        let (black, white) = (0xff00_0000, 0xffff_ffff);
        let large = (400.0, 300.0);
        for (times, colors, expected) in [
            (3.0, [black, white], false),
            (5.0, [black, white], true),
            (20.0, [black, white], true),
            // Hardly another one, and two bright ones.
            (5.0, [0xff40_4040, 0xff50_5050], false),
            (5.0, [0xfff0_f0f0, white], false),
            // Red and a blue that is as bright.
            (5.0, [0xff00_00ff, 0xffff_5000], true),
        ] {
            assert_eq!(
                flashes(times, large, colors),
                expected,
                "{times} {colors:x?}"
            );
        }
        assert!(!flashes(5.0, (100.0, 100.0), [black, white]));
    }
}
