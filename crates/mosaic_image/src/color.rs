//! sRGB to linear light and back, and premultiplying.

use std::sync::OnceLock;

/// Tables for the sRGB transfer function.
pub(crate) struct Srgb {
    to_linear: [f32; 256],
    /// Indexed by the square root of the linear value, which is close enough to the curve that 4096 steps are accurate to
    /// a twentieth of a level.
    from_sqrt: [u8; STEPS + 1],
}

const STEPS: usize = 4096;

/// The tables, made when first used.
pub(crate) fn srgb() -> &'static Srgb {
    static TABLES: OnceLock<Box<Srgb>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut t = Box::new(Srgb { to_linear: [0.0; 256], from_sqrt: [0; STEPS + 1] });
        for (i, v) in t.to_linear.iter_mut().enumerate() {
            *v = decode(i as f64 / 255.0) as f32;
        }
        for (i, v) in t.from_sqrt.iter_mut().enumerate() {
            let root = i as f64 / STEPS as f64;
            *v = (encode(root * root) * 255.0 + 0.5) as u8;
        }
        t
    })
}

impl Srgb {
    /// Linear light, 0 to 1, of a stored value.
    #[inline]
    pub fn linear(&self, value: u8) -> f32 {
        self.to_linear[usize::from(value)]
    }

    /// The nearest stored value. Values outside 0 to 1 are clamped.
    #[inline]
    pub fn stored(&self, linear: f32) -> u8 {
        let root = linear.clamp(0.0, 1.0).sqrt();
        self.from_sqrt[((root * STEPS as f32 + 0.5) as usize).min(STEPS)]
    }
}

fn decode(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn encode(v: f64) -> f64 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// `a * b / 255`, rounded to nearest.
#[inline]
pub(crate) fn mul255(a: u8, b: u8) -> u8 {
    let t = u32::from(a) * u32::from(b) + 128;
    ((t + (t >> 8)) >> 8) as u8
}

/// Multiplies color by alpha.
pub(crate) fn premultiply(row: &mut [u8]) {
    for p in row.as_chunks_mut::<4>().0 {
        // Without a branch on alpha, so that this becomes SIMD code.
        let [r, g, b, a] = *p;
        *p = [mul255(r, a), mul255(g, a), mul255(b, a), a];
    }
}

/// Divides color by alpha again.
#[inline]
pub(crate) fn unpremultiply(p: [u8; 4]) -> [u8; 4] {
    let a = u32::from(p[3]);
    if a == 255 || a == 0 {
        return p;
    }
    let div = |c: u8| ((u32::from(c) * 255 + a / 2) / a).min(255) as u8;
    [div(p[0]), div(p[1]), div(p[2]), p[3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_survive_linear_light() {
        for v in 0..=255 {
            assert_eq!(srgb().stored(srgb().linear(v)), v);
        }
    }

    #[test]
    fn stored_is_the_nearest_value() {
        for i in 0..=100_000 {
            let x = i as f32 / 100_000.0;
            let exact = encode(f64::from(x)) * 255.0;
            let got = f64::from(srgb().stored(x));
            assert!((got - exact).abs() < 0.55, "{x}: {got} for {exact}");
        }
        assert_eq!(srgb().stored(f32::NAN), 0);
        assert_eq!(srgb().stored(7.0), 255);
        assert_eq!(srgb().stored(-7.0), 0);
    }

    #[test]
    fn mul255_rounds_to_nearest() {
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                let exact = (f64::from(a) * f64::from(b) / 255.0).round() as u8;
                assert_eq!(mul255(a, b), exact, "{a} * {b}");
            }
        }
    }

    #[test]
    fn premultiplying_twice_changes_nothing() {
        for a in 0..=255u8 {
            for c in 0..=a {
                let mut p = unpremultiply([c, a, 0, a]);
                premultiply(&mut p);
                assert_eq!(p, [c, a, 0, a]);
            }
        }
    }
}
