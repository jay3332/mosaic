//! From the strength of tones to samples, for blocks of any power of two.

use std::f64::consts::PI;

/// Everything that is needed for blocks of one size.
pub(super) struct Transform {
    /// Turns by a small angle, before and after.
    turns: Vec<(f32, f32)>,
    /// The turns of the steps in between: those of the largest first.
    steps: Vec<(f32, f32)>,
    /// Where each number goes at first.
    order: Vec<u16>,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Transform {
    /// For a power of two of tones, from 16 to 32768.
    pub fn new(tones: usize) -> Self {
        debug_assert!(tones.is_power_of_two() && (16..=1 << 15).contains(&tones));
        let half = tones / 2;
        let turn = |angle: f64| (angle.cos() as f32, angle.sin() as f32);
        let mut steps = Vec::with_capacity(half);
        let mut size = half;
        while size > 1 {
            steps.extend((0..size / 2).map(|i| turn(-2.0 * PI * i as f64 / size as f64)));
            size /= 2;
        }
        let bits = half.trailing_zeros();
        Self {
            turns: (0..half)
                .map(|i| turn(-PI * (8 * i + 1) as f64 / (8 * tones) as f64))
                .collect(),
            steps,
            order: (0..half as u32)
                .map(|i| (i.reverse_bits() >> (32 - bits)) as u16)
                .collect(),
            re: vec![0.0; half],
            im: vec![0.0; half],
        }
    }

    /// Replaces each number `n` by the sum of all numbers `k` times the cosine of `(n + 1/2) * (k + 1/2) * π / tones`.
    pub fn run(&mut self, tones: &mut [f32]) {
        let count = tones.len();
        let half = count / 2;
        let (re, im) = (&mut self.re[..half], &mut self.im[..half]);
        for (i, ((cos, sin), to)) in self.turns.iter().zip(&self.order).enumerate() {
            let (a, b) = (tones[2 * i], tones[count - 1 - 2 * i]);
            re[usize::from(*to)] = a * cos - b * sin;
            im[usize::from(*to)] = a * sin + b * cos;
        }

        // Pairs of numbers, then pairs of pairs, and so on.
        let mut size = 1;
        while size < half {
            // The steps of this size are after those of all larger ones.
            let steps = &self.steps[half - 2 * size..][..size];
            for (re, im) in re
                .chunks_exact_mut(2 * size)
                .zip(im.chunks_exact_mut(2 * size))
            {
                let (re, re_after) = re.split_at_mut(size);
                let (im, im_after) = im.split_at_mut(size);
                let before = re.iter_mut().zip(im);
                let after = re_after.iter_mut().zip(im_after);
                for ((a, b), (cos, sin)) in before.zip(after).zip(steps) {
                    let (x, y) = (*b.0 * cos - *b.1 * sin, *b.0 * sin + *b.1 * cos);
                    (*b.0, *b.1) = (*a.0 - x, *a.1 - y);
                    (*a.0, *a.1) = (*a.0 + x, *a.1 + y);
                }
            }
            size *= 2;
        }

        for (i, (cos, sin)) in self.turns.iter().enumerate() {
            tones[2 * i] = re[i] * cos - im[i] * sin;
            tones[count - 1 - 2 * i] = -(re[i] * sin + im[i] * cos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_its_definition() {
        for bits in 4..=9 {
            let count = 1 << bits;
            let source: Vec<f32> = (0..count)
                .map(|i| ((i * 71 + 13) % 89) as f32 / 44.0 - 1.0)
                .collect();
            let mut samples = source.clone();
            Transform::new(count).run(&mut samples);
            for (n, sample) in samples.iter().enumerate() {
                let sum: f64 = source
                    .iter()
                    .enumerate()
                    .map(|(k, tone)| {
                        let angle = (n as f64 + 0.5) * (k as f64 + 0.5) * PI / count as f64;
                        f64::from(*tone) * angle.cos()
                    })
                    .sum();
                assert!(
                    (f64::from(*sample) - sum).abs() < 1e-4 * count as f64,
                    "{count} {n}: {sample} {sum}"
                );
            }
        }
    }
}
