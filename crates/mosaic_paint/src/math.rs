//! Functions the standard library takes from the platform, written with basic operations only.
//!
//! `f32::sin` and its like may differ in the last bit between platforms, and then so would pictures. Addition,
//! multiplication, division and square root are the same everywhere.

use std::f64::consts::{FRAC_PI_2, PI};

/// Sine and cosine of an angle in degrees. Exact for multiples of 90.
pub fn sin_cos(degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() {
        return (0.0, 1.0);
    }
    // Reduced in degrees, where whole turns are exact.
    let degrees = degrees % 360.0;
    let quarter = round(degrees / 90.0);
    let x = (degrees - quarter * 90.0) * (PI / 180.0);
    let x2 = x * x;
    // Taylor series; at 45 degrees the first omitted terms are below 1e-15.
    let (mut sin, mut cos) = (1.0, 1.0);
    let mut n = 15.0;
    while n > 1.0 {
        sin = 1.0 - sin * x2 / (n * (n - 1.0));
        cos = 1.0 - cos * x2 / ((n - 1.0) * (n - 2.0));
        n -= 2.0;
    }
    sin *= x;
    match (quarter as i32).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// Arc tangent of `y / x` in the right quadrant, in degrees, `-180.0..=180.0`.
pub fn atan2(y: f64, x: f64) -> f64 {
    let (ax, ay) = (x.abs(), y.abs());
    let (low, high) = if ax < ay { (ax, ay) } else { (ay, ax) };
    if high == 0.0 {
        return 0.0;
    }
    // atan(q) = 2 atan(q / (1 + sqrt(1 + q^2))), twice, leaves an argument below 0.2.
    let mut q = low / high;
    for _ in 0..2 {
        q /= 1.0 + (1.0 + q * q).sqrt();
    }
    let q2 = q * q;
    let mut sum = 0.0;
    let mut n = 21.0;
    while n > 0.0 {
        sum = 1.0 / n - sum * q2;
        n -= 2.0;
    }
    let mut angle = 4.0 * sum * q;
    if ax < ay {
        angle = FRAC_PI_2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    let angle = angle * (180.0 / PI);
    if y < 0.0 { -angle } else { angle }
}

/// `e^x` for `x <= 0`.
pub fn exp(x: f64) -> f64 {
    if x < -700.0 {
        return 0.0;
    }
    // e^x = (e^(x / 2^k))^(2^k)
    let mut halvings = 0;
    let mut x = x;
    while x < -0.0625 {
        x *= 0.5;
        halvings += 1;
    }
    let mut sum = 1.0;
    let mut n = 9.0;
    while n > 0.0 {
        sum = 1.0 + sum * x / n;
        n -= 1.0;
    }
    for _ in 0..halvings {
        sum *= sum;
    }
    sum
}

/// The part of a normal distribution below `x` standard deviations. Off by less than 1e-7.
pub fn normal(x: f64) -> f64 {
    let a = x.abs();
    if a > 6.0 {
        return if x < 0.0 { 0.0 } else { 1.0 };
    }
    // Abramowitz and Stegun, 26.2.17.
    let t = 1.0 / (1.0 + 0.231_641_9 * a);
    let mut p = 1.330_274_429;
    for c in [-1.821_255_978, 1.781_477_937, -0.356_563_782, 0.319_381_530] {
        p = p * t + c;
    }
    let tail = 0.398_942_280_401_432_7 * exp(-0.5 * a * a) * p * t;
    if x < 0.0 { tail } else { 1.0 - tail }
}

/// The integral of [`normal`] up to `x`.
pub fn normal_sum(x: f64) -> f64 {
    if x.abs() > 6.0 {
        return x.max(0.0);
    }
    x * normal(x) + 0.398_942_280_401_432_7 * exp(-0.5 * x * x)
}

/// Nearest whole number, halves upward.
pub fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles() {
        for i in -7200..7200 {
            let d = f64::from(i) * 0.25;
            let (s, c) = sin_cos(d);
            assert!((s - d.to_radians().sin()).abs() < 1e-12, "{d}");
            assert!((c - d.to_radians().cos()).abs() < 1e-12, "{d}");
            let back = atan2(s, c);
            let off = (back - d).rem_euclid(360.0);
            assert!(off.min(360.0 - off) < 1e-10, "{d} {back}");
        }
        assert_eq!(sin_cos(90.0), (1.0, -0.0));
        assert_eq!(sin_cos(-450.0), (-1.0, 0.0));
        assert_eq!(sin_cos(f64::NAN), (0.0, 1.0));
        assert_eq!(atan2(0.0, 0.0), 0.0);
        assert!((atan2(-1.0, -1.0) + 135.0).abs() < 1e-12);
    }

    #[test]
    fn exponential() {
        for i in 0..8000 {
            let x = -f64::from(i) * 0.1;
            assert!((exp(x) - x.exp()).abs() <= x.exp() * 1e-11 + 1e-300, "{x}");
        }
    }

    #[test]
    fn distribution() {
        assert!((normal(0.0) - 0.5).abs() < 1e-7);
        assert!((normal(1.0) - 0.841_344_746).abs() < 1e-7);
        assert!((normal(-1.0) - 0.158_655_254).abs() < 1e-7);
        assert!((normal(2.5) - 0.993_790_335).abs() < 1e-7);
        for i in -80..80 {
            let x = f64::from(i) * 0.1;
            assert!((normal(x) + normal(-x) - 1.0).abs() < 2e-7);
            assert!(normal(x) <= normal(x + 0.1));
            let slope = (normal_sum(x + 1e-3) - normal_sum(x - 1e-3)) / 2e-3;
            assert!((slope - normal(x)).abs() < 1e-3, "{x}");
        }
        assert_eq!((normal_sum(-9.0), normal_sum(9.0)), (0.0, 9.0));
        assert!((normal_sum(0.0) - 0.398_942_280).abs() < 1e-7);
    }
}
