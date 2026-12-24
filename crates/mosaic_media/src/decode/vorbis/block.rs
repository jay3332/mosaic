//! From packets to samples.

use std::f64::consts::PI;
use std::sync::OnceLock;

use super::setup::{Floor, Mapping, Residue, Setup, bits_of};
use crate::decode::bits::Low;
use crate::decode::mdct::Transform;

/// Decodes one packet after the other.
pub(super) struct Blocks {
    setup: Setup,
    /// How many samples short and long blocks have.
    sizes: [usize; 2],
    transforms: [Transform; 2],
    /// How short and long blocks fade in.
    fades: [Vec<f32>; 2],
    channels: Vec<Channel>,
    /// Where each channel of the output comes from.
    order: &'static [u8],
    /// The size of the last block. Nothing at the beginning.
    last: Option<usize>,
    classes: Vec<u8>,
}

/// One channel.
#[derive(Default)]
struct Channel {
    /// The tones of this block, and then its samples.
    tones: Vec<f32>,
    /// The second half of the last block.
    before: Vec<f32>,
    /// The heights of the points of its floor, if it has one: with the flag whether they are used.
    points: Vec<(u16, bool)>,
    is_silent: bool,
}

impl Blocks {
    pub fn new(setup: Setup, channels: u8, sizes: [usize; 2]) -> Self {
        let fade = |size: usize| {
            let half = size / 2;
            let angle = |i: usize| (i as f64 + 0.5) / size as f64 * PI;
            (0..half)
                .map(|i| (PI / 2.0 * angle(i).sin().powi(2)).sin() as f32)
                .collect()
        };
        Self {
            setup,
            sizes,
            transforms: sizes.map(|size| Transform::new(size / 2)),
            fades: sizes.map(fade),
            channels: (0..channels).map(|_| Channel::default()).collect(),
            order: match channels {
                1 => &[0],
                2 => &[0, 1],
                3 => &[0, 2, 1],
                4 => &[0, 1, 2, 3],
                5 => &[0, 2, 1, 3, 4],
                6 => &[0, 2, 1, 5, 3, 4],
                7 => &[0, 2, 1, 6, 5, 3, 4],
                _ => &[0, 2, 1, 7, 5, 6, 3, 4],
            },
            last: None,
            classes: Vec::new(),
        }
    }

    /// Forgets the last block.
    pub fn reset(&mut self) {
        self.last = None;
    }

    /// How a packet begins: which mode it has. Nothing if it isn't sound.
    fn mode(&self, bits: &mut Low) -> Option<(bool, u8)> {
        if bits.bit() {
            return None;
        }
        let mode = bits.bits(bits_of(self.setup.modes.len() as u32 - 1));
        let mode = *self.setup.modes.get(mode as usize)?;
        (!bits.is_over()).then_some(mode)
    }

    /// How many samples the block of a packet has.
    pub fn size(&self, packet: &[u8]) -> Option<usize> {
        let (is_long, _) = self.mode(&mut Low::new(packet))?;
        Some(self.sizes[usize::from(is_long)])
    }

    /// Adds the samples that are complete with this packet.
    pub fn decode(&mut self, packet: &[u8], out: &mut Vec<f32>) {
        let mut bits = Low::new(packet);
        let Some((is_long, mapping)) = self.mode(&mut bits) else {
            return;
        };
        if is_long {
            // The sizes of the blocks before and after, which are known without it.
            bits.bits(2);
        }
        let which = usize::from(is_long);
        let size = self.sizes[which];
        let half = size / 2;
        let Setup {
            books,
            floors,
            residues,
            mappings,
            ..
        } = &self.setup;
        let mapping: &Mapping = &mappings[usize::from(mapping)];
        let way = |channel: usize| mapping.ways[usize::from(mapping.parts[channel])];

        for (index, channel) in self.channels.iter_mut().enumerate() {
            channel.tones.clear();
            channel.tones.resize(half, 0.0);
            let floor = &floors[usize::from(way(index).0)];
            channel.is_silent = floor
                .read_points(&mut bits, books, &mut channel.points)
                .is_none();
        }
        // Of two that belong together, both are written if one is.
        let silent: Vec<bool> = self
            .channels
            .iter()
            .map(|channel| channel.is_silent)
            .collect();
        let mut is_left_out = silent.clone();
        for (loud, other) in &mapping.pairs {
            let (loud, other) = (usize::from(*loud), usize::from(*other));
            if !is_left_out[loud] || !is_left_out[other] {
                (is_left_out[loud], is_left_out[other]) = (false, false);
            }
        }
        for (part, (_, residue)) in mapping.ways.iter().enumerate() {
            let mut list = Vec::with_capacity(self.channels.len());
            for (index, channel) in self.channels.iter_mut().enumerate() {
                if usize::from(mapping.parts[index]) == part {
                    list.push((&mut channel.tones[..], is_left_out[index]));
                }
            }
            residues[usize::from(*residue)].add(&mut bits, books, &mut list, &mut self.classes);
        }
        for (loud, other) in mapping.pairs.iter().rev() {
            if let Ok([loud, other]) = self
                .channels
                .get_disjoint_mut([usize::from(*loud), usize::from(*other)])
            {
                for (loud, other) in loud.tones.iter_mut().zip(&mut other.tones) {
                    (*loud, *other) = uncouple(*loud, *other);
                }
            }
        }

        let last = self.last.replace(size);
        let count = last.map_or(0, |last| (last + size) / 4);
        let channels = self.channels.len();
        let first = out.len();
        out.resize(first + count * channels, 0.0);
        for (index, channel) in self.channels.iter_mut().enumerate() {
            if channel.is_silent {
                channel.tones.fill(0.0);
            } else {
                floors[usize::from(way(index).0)].shape(&mut channel.points, &mut channel.tones);
                self.transforms[which].run(&mut channel.tones);
            }
            if let Some(last) = last {
                let shorter = usize::from(last.min(size) == self.sizes[1]);
                let fade = &self.fades[shorter];
                let place = self
                    .order
                    .iter()
                    .position(|from| usize::from(*from) == index);
                let out = out[first + place.unwrap_or(index)..]
                    .iter_mut()
                    .step_by(channels);
                join(&channel.before, &channel.tones, fade, out);
            }
            // The second half is what the first quarter and its mirror image have.
            channel.before.clear();
            channel
                .before
                .extend(channel.tones[..half / 2].iter().rev().map(|tone| -tone));
            channel
                .before
                .extend(channel.tones[..half / 2].iter().map(|tone| -tone));
        }
    }
}

/// Lets the second half of one block fade out while the first half of the next fades in: from the middle of one to the middle of the
/// other.
fn join<'a>(
    before: &[f32],
    tones: &[f32],
    fade: &[f32],
    mut out: impl Iterator<Item = &'a mut f32>,
) {
    let half = tones.len();
    let shared = before.len().min(half);
    let alone = (before.len() - shared) / 2;
    // In this order, because the other one would take a place too many.
    for (before, out) in before[..alone].iter().zip(out.by_ref()) {
        *out = *before;
    }
    // The first half of the block: the upper half of the tones, and then its mirror image.
    let after = |i: usize| {
        if i < half / 2 {
            tones[i + half / 2]
        } else {
            -tones[half - 1 - (i - half / 2)]
        }
    };
    let start = (half - shared) / 2;
    for (i, out) in out.by_ref().take(shared).enumerate() {
        *out = before[alone + i] * fade[shared - 1 - i] + after(start + i) * fade[i];
    }
    for (i, out) in out.enumerate() {
        *out = after(start + shared + i);
    }
}

/// Two channels from the louder one and the difference.
#[inline]
fn uncouple(loud: f32, other: f32) -> (f32, f32) {
    let new = if loud > 0.0 {
        loud - other.abs()
    } else {
        loud + other.abs()
    };
    if other > 0.0 {
        (loud, new)
    } else {
        (new, loud)
    }
}

impl Floor {
    /// Reads the heights of the points. Nothing if the channel is silent.
    fn read_points(
        &self,
        bits: &mut Low,
        books: &[super::book::Book],
        points: &mut Vec<(u16, bool)>,
    ) -> Option<()> {
        points.clear();
        if !bits.bit() {
            return None;
        }
        let range = self.range();
        let size = bits_of(u32::from(range) - 1);
        points.push((bits.bits(size) as u16, true));
        points.push((bits.bits(size) as u16, true));
        for group in &self.groups {
            let class = &self.classes[usize::from(*group)];
            let mut choice = if class.bits > 0 {
                books[usize::from(class.master)].entry(bits)?
            } else {
                0
            };
            for _ in 0..class.points {
                let book = class.books[choice & (class.books.len() - 1)];
                choice >>= class.bits;
                let height = match book {
                    Some(book) => books[usize::from(book)].entry(bits)?,
                    None => 0,
                };
                points.push((height.min(usize::from(u16::MAX)) as u16, false));
            }
        }
        (!bits.is_over()).then_some(())
    }

    /// How many heights there are.
    fn range(&self) -> u16 {
        [256, 128, 86, 64][usize::from(self.step) - 1]
    }

    /// Multiplies tones by the line through the points.
    fn shape(&self, points: &mut [(u16, bool)], tones: &mut [f32]) {
        let range = i32::from(self.range());
        for i in 2..points.len() {
            let (before, after) = self.neighbors[i];
            let (before, after) = (usize::from(before), usize::from(after));
            let place = |i: usize| i32::from(self.places[i]);
            let line = height(
                (place(before), i32::from(points[before].0)),
                (place(after), i32::from(points[after].0)),
                place(i),
            );
            // The number says how far it is from the line, in both directions as long as there is room.
            let number = i32::from(points[i].0);
            let (above, below) = (range - line, line);
            let room = above.min(below) * 2;
            let new = if number == 0 {
                line
            } else if number >= room {
                if above > below {
                    number - below + line
                } else {
                    line - number + above - 1
                }
            } else if number % 2 != 0 {
                line - (number + 1) / 2
            } else {
                line + number / 2
            };
            points[i] = (new.clamp(0, range - 1) as u16, number != 0);
            if number != 0 {
                points[before].1 = true;
                points[after].1 = true;
            }
        }

        let strengths = strengths();
        let step = i32::from(self.step);
        let strength = |height: i32| strengths[(height as usize).min(255)];
        let mut last = (0, i32::from(points[usize::from(self.order[0])].0) * step);
        for index in &self.order[1..] {
            let (height, is_used) = points[usize::from(*index)];
            if !is_used {
                continue;
            }
            let next = (
                i32::from(self.places[usize::from(*index)]),
                i32::from(height) * step,
            );
            draw(last, next, tones, &strength);
            last = next;
        }
        let end = (last.0.max(0) as usize).min(tones.len());
        for tone in &mut tones[end..] {
            *tone *= strength(last.1);
        }
    }
}

/// The height of a line between two points.
fn height(from: (i32, i32), to: (i32, i32), at: i32) -> i32 {
    let width = (to.0 - from.0).max(1);
    let rise = to.1 - from.1;
    let part = rise.abs() * (at - from.0) / width;
    if rise < 0 {
        from.1 - part
    } else {
        from.1 + part
    }
}

/// Multiplies the tones under a line by its height, in whole steps.
fn draw(from: (i32, i32), to: (i32, i32), tones: &mut [f32], strength: &impl Fn(i32) -> f32) {
    let width = to.0 - from.0;
    let rise = to.1 - from.1;
    let base = rise / width;
    let more = if rise < 0 { base - 1 } else { base + 1 };
    let rest = rise.abs() - (base * width).abs();
    let start = (from.0 as usize).min(tones.len());
    let end = (to.0 as usize).min(tones.len());
    let (mut height, mut error) = (from.1, 0);
    for tone in &mut tones[start..end] {
        *tone *= strength(height);
        error += rest;
        if error >= width {
            error -= width;
            height += more;
        } else {
            height += base;
        }
    }
}

/// How strong a height is: each is 140 / 256 decibels more than the one before.
fn strengths() -> &'static [f32; 256] {
    static STRENGTHS: OnceLock<[f32; 256]> = OnceLock::new();
    STRENGTHS.get_or_init(|| {
        std::array::from_fn(|i| 10f64.powf((i as f64 - 255.0) * 140.0 / 256.0 / 20.0) as f32)
    })
}

impl Residue {
    /// Adds tones to the channels that aren't left out.
    fn add(
        &self,
        bits: &mut Low,
        books: &[super::book::Book],
        channels: &mut [(&mut [f32], bool)],
        classes: &mut Vec<u8>,
    ) {
        let Some(size) = channels.first().map(|(tones, _)| tones.len()) else {
            return;
        };
        let is_together = self.kind == 2;
        if channels.iter().all(|(_, is_left_out)| *is_left_out) {
            return;
        }
        let size = if is_together {
            size * channels.len()
        } else {
            size
        };
        let (start, end) = (self.start.min(size), self.end.min(size));
        let parts = (end - start) / self.part;
        let rows = if is_together { 1 } else { channels.len() };
        let class_book = &books[usize::from(self.book)];
        classes.clear();
        // One entry has the classes of several parts, also of some after the last.
        let width = parts + class_book.dimensions;
        classes.resize(rows * width, 0);

        #[expect(
            clippy::needless_range_loop,
            reason = "a row can stand for all channels"
        )]
        for round in 0..8 {
            let mut part = 0;
            while part < parts {
                if round == 0 {
                    for row in 0..rows {
                        if !is_together && channels[row].1 {
                            continue;
                        }
                        let Some(mut number) = class_book.entry(bits) else {
                            return;
                        };
                        let start = row * width + part;
                        for class in classes[start..][..class_book.dimensions].iter_mut().rev() {
                            *class = (number % self.count) as u8;
                            number /= self.count;
                        }
                    }
                }
                let until = (part + class_book.dimensions).min(parts);
                for part in part..until {
                    for row in 0..rows {
                        if !is_together && channels[row].1 {
                            continue;
                        }
                        let class = classes[row * width + part];
                        let Some(book) = self.books[usize::from(class)][round] else {
                            continue;
                        };
                        let book = &books[usize::from(book)];
                        let at = start + part * self.part;
                        let is_right = match self.kind {
                            0 => {
                                self.add_spread(bits, book, &mut channels[row].0[at..][..self.part])
                            }
                            1 => add_in_order(bits, book, &mut channels[row].0[at..][..self.part]),
                            _ => self.add_together(bits, book, channels, at),
                        };
                        if is_right.is_none() {
                            return;
                        }
                    }
                }
                part = until;
            }
        }
    }

    fn add_spread(
        &self,
        bits: &mut Low,
        book: &super::book::Book,
        tones: &mut [f32],
    ) -> Option<()> {
        let step = tones.len() / book.dimensions;
        for at in 0..step {
            for (tone, number) in tones[at..]
                .iter_mut()
                .step_by(step)
                .zip(book.numbers(bits)?)
            {
                *tone += number;
            }
        }
        Some(())
    }

    /// Numbers for one channel after the other.
    fn add_together(
        &self,
        bits: &mut Low,
        book: &super::book::Book,
        channels: &mut [(&mut [f32], bool)],
        start: usize,
    ) -> Option<()> {
        let count = channels.len();
        let (mut at, mut channel) = (start / count, start % count);
        for _ in 0..self.part / book.dimensions {
            for number in book.numbers(bits)? {
                channels[channel].0[at] += number;
                channel += 1;
                if channel == count {
                    (at, channel) = (at + 1, 0);
                }
            }
        }
        Some(())
    }
}

fn add_in_order(bits: &mut Low, book: &super::book::Book, tones: &mut [f32]) -> Option<()> {
    for tones in tones.chunks_exact_mut(book.dimensions) {
        for (tone, number) in tones.iter_mut().zip(book.numbers(bits)?) {
            *tone += number;
        }
    }
    Some(())
}
