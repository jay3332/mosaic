//! Blurred shapes, by adding up the parts of a gaussian that are inside.

use mosaic_paint::RRect;

use super::shapes::{row, rows};

/// The part of a normal distribution below `x`, to about 15 digits.
pub fn normal(x: f64) -> f64 {
    let a = x.abs();
    let density = (-0.5 * a * a).exp() / std::f64::consts::TAU.sqrt();
    let tail = if a < 3.0 {
        // The series a + a^3 / 3 + a^5 / (3 * 5) + ...
        let (mut sum, mut term, mut k) = (a, a, 1.0);
        while term > 1e-17 {
            k += 2.0;
            term *= a * a / k;
            sum += term;
        }
        0.5 - density * sum
    } else if a < 38.0 {
        // The continued fraction 1 / (a + 1 / (a + 2 / (a + 3 / ...
        let mut f = a;
        for k in (1..80).rev() {
            f = a + f64::from(k) / f;
        }
        density / f
    } else {
        0.0
    };
    if x < 0.0 { tail } else { 1.0 - tail }
}

/// The integral of `normal`.
fn integral(x: f64) -> f64 {
    x * normal(x) + (-0.5 * x * x).exp() / std::f64::consts::TAU.sqrt()
}

/// How much of the pixel from `x` to `x + 1` is above `edge`, after blurring. What is above is covered.
pub fn beyond(edge: f64, x: f64, sigma: f64) -> f64 {
    let (a, b) = ((x - edge) / sigma, (x + 1.0 - edge) / sigma);
    // On the far side, small differences of large numbers are avoided.
    if a > 0.0 {
        1.0 - sigma * (integral(-a) - integral(-b))
    } else {
        sigma * (integral(b) - integral(a))
    }
}

/// The coverage of a blurred rounded rectangle, for the pixels from the origin to `width` and `height`.
pub fn blurred(shape: &RRect, sigma: f64, width: usize, height: usize) -> Vec<f64> {
    let mut out = vec![0.0; width * height];
    // Thin rows where there are corners.
    let mut cuts = rows(shape, 400);
    let mut more = Vec::new();
    for pair in cuts.windows(2) {
        let middle = (pair[0] + pair[1]) * 0.5;
        let is_even = row(shape, pair[0]) == row(shape, middle);
        let n = ((pair[1] - pair[0]) * 16.0).ceil();
        if !is_even && n > 1.0 {
            more.extend((1..n as i32).map(|i| pair[0] + (pair[1] - pair[0]) * f64::from(i) / n));
        }
    }
    cuts.extend(more);
    cuts.sort_by(f64::total_cmp);
    let mut line = vec![0.0; width];
    for pair in cuts.windows(2) {
        let (left, right) = row(shape, (pair[0] + pair[1]) * 0.5);
        if left >= right {
            continue;
        }
        for (x, v) in line.iter_mut().enumerate() {
            *v = beyond(left, x as f64, sigma) - beyond(right, x as f64, sigma);
        }
        for (y, to) in out.chunks_exact_mut(width).enumerate() {
            let k = beyond(pair[0], y as f64, sigma) - beyond(pair[1], y as f64, sigma);
            if k > 1e-9 {
                to.iter_mut().zip(&line).for_each(|(to, v)| *to += k * v);
            }
        }
    }
    out
}

/// Weighs the values around each one with a gaussian, in both directions. Beyond the edges there is nothing, or the values
/// are mirrored.
pub fn gaussian(values: &[f64], width: usize, sigma: f64, mirror: bool) -> Vec<f64> {
    let reach = (sigma * 6.0).ceil() as i32;
    let weight = |x: i32| (-0.5 * (f64::from(x) / sigma).powi(2)).exp();
    let sum: f64 = (-reach..=reach).map(weight).sum();
    let weights: Vec<f64> = (-reach..=reach).map(|x| weight(x) / sum).collect();
    // Blurs rows and turns the picture.
    let pass = |values: &[f64], width: usize| {
        let height = values.len() / width;
        let mut out = vec![0.0; values.len()];
        for (y, row) in values.chunks_exact(width).enumerate() {
            for x in 0..width {
                let mut sum = 0.0;
                for (d, w) in (-reach..=reach).zip(&weights) {
                    let at = x as i32 + d;
                    let n = width as i32;
                    let at = if mirror {
                        let at = at.rem_euclid(2 * n);
                        at.min(2 * n - 1 - at)
                    } else {
                        at
                    };
                    if (0..n).contains(&at) {
                        sum += w * row[at as usize];
                    }
                }
                out[x * height + y] = sum;
            }
        }
        out
    };
    let height = values.len() / width;
    pass(&pass(values, width), height)
}
