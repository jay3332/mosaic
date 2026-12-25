//! Another speed without another pitch.
//!
//! The sound is cut into pieces of about 60 ms, which are put together again closer to each other, or further apart. Each
//! piece begins where it goes on best from the one before: there the waves lie on each other. (WSOLA, waveform similarity
//! overlap-add, of Verhelst and Hansen.)

use std::collections::VecDeque;

use super::Frame;

/// Changes the speed of a stream.
pub(super) struct Stretcher {
    speed: f64,
    /// How long a piece is without the part in which it turns into the next.
    piece: usize,
    /// How long that part is.
    overlap: usize,
    /// How far around its place the best beginning is looked for.
    around: usize,
    /// Frames that may be needed.
    frames: VecDeque<Frame>,
    /// How many are gone before them.
    gone: u64,
    /// How the last piece went on after its end.
    tail: Vec<Frame>,
    /// How many pieces there were.
    pieces: u64,
    taken: u64,
    given: u64,
}

impl Stretcher {
    /// Nothing, if there is nothing to do.
    pub fn new(rate: u32, speed: f64) -> Option<Self> {
        if (speed - 1.0).abs() < 1e-3 {
            return None;
        }
        let of = |milliseconds: f64| (f64::from(rate) * milliseconds / 1000.0) as usize;
        Some(Self {
            speed,
            // Short pieces keep fast speech clear, long ones keep slow music from trembling.
            piece: of((75.0 - 20.0 * speed).clamp(35.0, 65.0)),
            overlap: of(10.0).max(1),
            around: of(9.0),
            frames: VecDeque::new(),
            gone: 0,
            tail: Vec::new(),
            pieces: 0,
            taken: 0,
            given: 0,
        })
    }

    pub fn push(&mut self, frames: &[Frame], out: &mut Vec<Frame>) {
        self.taken += frames.len() as u64;
        self.frames.extend(frames);
        self.stretch(out);
    }

    fn stretch(&mut self, out: &mut Vec<Frame>) {
        loop {
            // Where the piece would begin if waves didn't matter.
            let place = (self.pieces as f64 * self.piece as f64 * self.speed) as u64;
            let first = place.saturating_sub(self.around as u64).max(self.gone);
            // With slow speeds pieces are needed again, so only what no piece can reach goes away.
            let useless = (first - self.gone).min(self.frames.len() as u64) as usize;
            self.frames.drain(..useless);
            self.gone += useless as u64;
            let length = self.piece + self.overlap;
            let room = (place - first.min(place)) as usize + self.around;
            // With high speeds, a piece stands for more than it has: it comes when all of that is here.
            let stands_for =
                (place - first.min(place)) as usize + (self.piece as f64 * self.speed) as usize;
            if self.gone < first || self.frames.len() < stands_for.max(room + length) {
                return;
            }
            let frames = &*self.frames.make_contiguous();
            let start = if self.tail.is_empty() {
                0
            } else {
                best(&self.tail, &frames[..room + self.overlap])
            };
            let piece = &frames[start..start + length];
            if self.tail.is_empty() {
                out.extend(&piece[..self.piece]);
            } else {
                for (at, (old, new)) in self.tail.iter().zip(piece).enumerate() {
                    let part = (at as f32 + 0.5) / self.overlap as f32;
                    out.push([0, 1].map(|side| old[side] + (new[side] - old[side]) * part));
                }
                out.extend(&piece[self.overlap..self.piece]);
            }
            self.tail.clear();
            self.tail.extend(&piece[self.piece..]);
            self.pieces += 1;
            self.given += self.piece as u64;
        }
    }

    /// What is still to come after the last frame.
    pub fn finish(&mut self, out: &mut Vec<Frame>) {
        let wanted = (self.taken as f64 / self.speed).ceil() as u64;
        let before = out.len();
        let missing = usize::try_from(wanted.saturating_sub(self.given)).unwrap_or(0);
        while out.len() - before < missing {
            self.frames.extend(vec![[0.0; 2]; self.piece]);
            self.stretch(out);
        }
        out.truncate(before + missing);
    }
}

/// Where in `frames` the sound is most like `tail`.
fn best(tail: &[Frame], frames: &[Frame]) -> usize {
    // Both sides together are enough to see the waves.
    let mono = |frames: &[Frame]| -> Vec<f32> {
        frames.iter().map(|[left, right]| left + right).collect()
    };
    let (tail, frames) = (mono(tail), mono(frames));
    let places = frames.len() - tail.len() + 1;
    let likeness = |place: usize, step: usize| {
        let (mut product, mut power) = (0.0, 1e-9);
        for (a, b) in tail.iter().zip(&frames[place..]).step_by(step) {
            product += a * b;
            power += b * b;
        }
        product / f32::sqrt(power)
    };
    let most = |places: &mut dyn Iterator<Item = usize>, step| {
        places
            .map(|place| (place, likeness(place, step)))
            .fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a })
            .0
    };
    // First roughly, then exactly around the best place.
    let rough = most(&mut (0..places).step_by(4), 4);
    most(&mut (rough.saturating_sub(4)..(rough + 5).min(places)), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stretch(speed: f64, frames: &[Frame]) -> Vec<Frame> {
        let mut stretcher = Stretcher::new(48000, speed).expect("the speed differs");
        let mut out = Vec::new();
        for part in frames.chunks(1000) {
            stretcher.push(part, &mut out);
        }
        stretcher.finish(&mut out);
        out
    }

    #[test]
    fn tones_keep_their_pitch_and_get_another_length() {
        for speed in [0.25, 0.5, 0.8, 1.25, 1.5, 2.0, 3.0, 4.0] {
            let at = |i: usize| (i as f32 * std::f32::consts::TAU * 220.0 / 48000.0).sin() * 0.5;
            let tone: Vec<Frame> = (0..48000).map(|i| [at(i); 2]).collect();
            let out = stretch(speed, &tone);
            assert_eq!(out.len(), (48000.0 / speed).ceil() as usize);
            let middle = &out[..out.len() - 4000];
            let crossings = middle
                .windows(2)
                .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
                .count();
            let pitch = crossings as f64 / (middle.len() as f64 / 48000.0);
            assert!(
                (pitch - 220.0).abs() < 1.0 + 48000.0 / middle.len() as f64,
                "at {speed}: {pitch} Hz"
            );
            // No place where it breaks: the tone itself never changes by more than this from sample to sample.
            let jump = middle
                .windows(2)
                .map(|pair| (pair[1][0] - pair[0][0]).abs())
                .fold(0.0, f32::max);
            assert!(jump < 0.02, "at {speed}: a jump of {jump}");
            let loudness =
                (middle.iter().map(|f| f[0] * f[0]).sum::<f32>() / middle.len() as f32).sqrt();
            assert!((loudness - 0.3535).abs() < 0.02, "at {speed}: {loudness}");
        }
    }

    #[test]
    fn everything_stays_in_its_place() {
        // A click every 100 ms: after stretching, they are where they belong, as far as pieces may move.
        for speed in [0.5, 1.3, 2.0] {
            let mut frames = vec![[0.0; 2]; 96000];
            for i in 1..19 {
                frames[i * 4800] = [1.0; 2];
            }
            let out = stretch(speed, &frames);
            let near = |i: usize| {
                let place = (i as f64 * 4800.0 / speed) as usize;
                out[place - 1500..place + 1500]
                    .iter()
                    .any(|frame| frame[0] > 0.3)
            };
            let heard = (1..19).filter(|i| near(*i)).count();
            assert!(heard >= 16, "at {speed}: {heard} of 18 clicks");
        }
    }
}
