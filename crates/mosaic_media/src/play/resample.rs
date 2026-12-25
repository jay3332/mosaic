//! Another number of samples for each second, because a file and a device rarely have the same.

use std::collections::VecDeque;
use std::f64::consts::PI;

use super::Frame;

/// How many samples on each side have a part in a new one, if there are more after than before.
const REACH: usize = 24;
/// The most places between two samples that a filter is made for.
const PLACES: usize = 1024;
/// How far the samples that are lost in the filter lie below the others: about 90 dB.
const SHAPE: f64 = 9.0;

/// Changes the rate of a stream. The first frame that comes out is at the same time as the first that went in.
pub(super) struct Resampler {
    /// For `up` frames that come out, `down` go in.
    up: usize,
    down: usize,
    /// How many frames have a part in one that comes out.
    width: usize,
    /// For each place between two frames that one can come out at: how much of each frame is in it.
    parts: Vec<f32>,
    /// Frames that still have a part in the next one.
    frames: VecDeque<Frame>,
    /// The place of the next one after the frame in the middle, in parts of `up`.
    place: usize,
    /// How many went in and came out.
    taken: u64,
    given: u64,
}

impl Resampler {
    /// Nothing, if there is nothing to do.
    pub fn new(from: u32, to: u32) -> Option<Self> {
        let (up, down) = ratio(to as usize, from as usize);
        if up == down {
            return None;
        }
        // With fewer samples, high tones have to go, or they would come back as others.
        let scale = (up as f64 / down as f64).min(1.0);
        let reach = (REACH as f64 / scale).ceil() as usize;
        let width = 2 * reach;
        let cut = scale * 0.96;
        let mut parts = Vec::with_capacity(up * width);
        for place in 0..up {
            let start = parts.len();
            for at in 0..width {
                let distance = at as f64 - (reach - 1) as f64 - place as f64 / up as f64;
                parts.push((sinc(cut * distance) * window(distance / reach as f64)) as f32);
            }
            // So that a constant stays the same constant.
            let sum: f32 = parts[start..].iter().sum();
            parts[start..].iter_mut().for_each(|part| *part /= sum);
        }
        Some(Self {
            up,
            down,
            width,
            parts,
            frames: vec![[0.0; 2]; reach - 1].into(),
            place: 0,
            taken: 0,
            given: 0,
        })
    }

    pub fn push(&mut self, frames: &[Frame], out: &mut Vec<Frame>) {
        self.taken += frames.len() as u64;
        self.frames.extend(frames);
        let all = self.frames.make_contiguous();
        let mut start = 0;
        while let Some(near) = all.get(start..start + self.width) {
            let parts = &self.parts[self.place * self.width..][..self.width];
            let mut sums = [[0.0f32; 8]; 2];
            let ((near_eights, near_rest), (part_eights, part_rest)) =
                (near.as_chunks::<8>(), parts.as_chunks::<8>());
            for (near, parts) in near_eights.iter().zip(part_eights) {
                for at in 0..8 {
                    sums[0][at] += near[at][0] * parts[at];
                    sums[1][at] += near[at][1] * parts[at];
                }
            }
            for (near, part) in near_rest.iter().zip(part_rest) {
                sums[0][0] += near[0] * part;
                sums[1][0] += near[1] * part;
            }
            out.push(sums.map(|sums| sums.iter().sum()));
            self.given += 1;
            self.place += self.down;
            start += self.place / self.up;
            self.place %= self.up;
        }
        self.frames.drain(..start.min(self.frames.len()));
    }

    /// What is still to come after the last frame.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        let wanted = (self.taken * self.up as u64).div_ceil(self.down as u64);
        let before = out.len();
        let missing = usize::try_from(wanted.saturating_sub(self.given)).unwrap_or(0);
        self.push(&vec![[0.0; 2]; self.width + self.down / self.up + 1], out);
        out.truncate(before + missing);
    }
}

/// Two small numbers with this ratio, or almost.
fn ratio(a: usize, b: usize) -> (usize, usize) {
    // The fractions that come closer and closer to a / b.
    let (mut a, mut b) = (a, b);
    let (mut last, mut now) = ((0, 1), (1, 0));
    while b != 0 {
        let whole = a / b;
        let next = (whole * now.0 + last.0, whole * now.1 + last.1);
        if next.0 > PLACES && now.0 != 0 && now.1 != 0 {
            break;
        }
        (last, now) = (now, next);
        (a, b) = (b, a % b);
    }
    now
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The window of Kaiser: 1 in the middle, almost nothing at -1 and 1.
fn window(x: f64) -> f64 {
    let bessel = |x: f64| {
        let (mut sum, mut term) = (1.0, 1.0);
        for i in 1..40 {
            term *= (x / 2.0 / f64::from(i)).powi(2);
            sum += term;
        }
        sum
    };
    bessel(SHAPE * (1.0 - x * x).max(0.0).sqrt()) / bessel(SHAPE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, pitch: f64, count: usize) -> Vec<Frame> {
        let at = |i: usize| (2.0 * PI * pitch * i as f64 / f64::from(rate)).sin();
        (0..count)
            .map(|i| [at(i) as f32, -at(i) as f32 / 2.0])
            .collect()
    }

    fn resample(from: u32, to: u32, frames: &[Frame]) -> Vec<Frame> {
        let mut resampler = Resampler::new(from, to).expect("rates differ");
        let mut out = Vec::new();
        for part in frames.chunks(777) {
            resampler.push(part, &mut out);
        }
        resampler.finish(&mut out);
        out
    }

    #[test]
    fn ratios_are_small_and_right() {
        assert_eq!(ratio(48000, 44100), (160, 147));
        assert_eq!(ratio(44100, 48000), (147, 160));
        assert_eq!(ratio(48000, 8000), (6, 1));
        assert_eq!(ratio(48000, 48000), (1, 1));
        assert_eq!(ratio(48000, 11025), (640, 147));
        for (to, from) in [
            (48000, 44056),
            (44100, 22254),
            (47999, 44101),
            (192_000, 1000),
            (8000, 767_999),
        ] {
            let (up, down) = ratio(to, from);
            assert!(up <= PLACES, "{up}");
            let error = up as f64 / down as f64 / (to as f64 / from as f64) - 1.0;
            assert!(error.abs() < 2e-5, "{to} / {from}: {up} / {down}, {error}");
        }
    }

    #[test]
    fn tones_stay_what_they_are() {
        for (from, to) in [
            (44100, 48000),
            (48000, 44100),
            (22050, 48000),
            (8000, 44100),
            (96000, 48000),
            (11025, 48000),
        ] {
            for pitch in [50.0, 1000.0, f64::from(from.min(to)) * 0.4] {
                let count = from as usize / 5;
                let out = resample(from, to, &tone(from, pitch, count));
                assert_eq!(
                    out.len(),
                    (count * to as usize).div_ceil(from as usize),
                    "{from} to {to}"
                );
                let expected = tone(to, pitch, out.len());
                // At both ends there is silence before and after, which is another sound than the tone.
                let middle = 300..out.len() - 300;
                for (frame, expected) in out[middle.clone()].iter().zip(&expected[middle]) {
                    for side in 0..2 {
                        let error = (frame[side] - expected[side]).abs();
                        assert!(error < 2e-4, "{from} to {to}, {pitch} Hz: off by {error}");
                    }
                }
            }
        }
    }

    #[test]
    fn tones_that_do_not_fit_are_gone() {
        let out = resample(96000, 44100, &tone(96000, 30000.0, 20000));
        assert!(
            out[300..out.len() - 300]
                .iter()
                .all(|frame| frame[0].abs() < 1e-4)
        );
    }

    #[test]
    fn a_constant_stays() {
        let out = resample(44100, 48000, &[[0.5, -1.0]; 5000]);
        assert!(
            out[100..5000]
                .iter()
                .all(|f| (f[0] - 0.5).abs() < 1e-6 && (f[1] + 1.0).abs() < 1e-6)
        );
    }
}
