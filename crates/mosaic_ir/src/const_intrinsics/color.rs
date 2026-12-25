//! Colors.
//!
//! Colors are sRGB with 8 bits per channel, as `0xRRGGBBAA`. Perceptual operations go through OKLab (Björn Ottosson, 2020). This is
//! reference code: a port to another language gives the same bits when it does the same `+ - * /` and square roots on
//! binary64 in the same order, without contracting them, and with `%` as C's `fmod`. Sines, cosines and arc tangents are those of
//! [`crate::math`], which has the same property.

// Constants are written with the digits of their source.
#![allow(clippy::excessive_precision)]

use crate::math;

/// A color in OKLab: lightness 0 to 1, and two axes, green–red and blue–yellow.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lab {
    l: f64,
    a: f64,
    b: f64,
}

/// `oklch(lightness, chroma, hue, alpha)`: `lightness` 0 to 1, `chroma` 0 to about 0.37, `hue` in degrees, `alpha` 0 to 1.
///
/// Lightness and alpha outside 0 to 1 are moved to the nearest end, a negative chroma is 0 and the hue wraps around. Anything that isn't
/// a number counts as 0. When the screen can't show the color, chroma is lowered until it can: 24 halvings of the
/// range between 0 and the chroma asked for.
pub fn oklch(lightness: f64, chroma: f64, hue: f64, alpha: f64) -> u32 {
    // More than any color needs; keeps the cubes below finite.
    let c = if chroma > 0.0 {
        if chroma < 1.0 { chroma } else { 1.0 }
    } else {
        0.0
    };
    let hue = if hue.abs() < f64::INFINITY { hue } else { 0.0 };
    let (sin, cos) = math::turn_of_hue(hue);
    let lab = Lab {
        l: unit(lightness),
        a: c * cos,
        b: c * sin,
    };
    pack(to_rgb(lab), alpha)
}

/// `color.mix(other, amount)`: a straight line through OKLab with colors weighted by their opacity, so a transparent color doesn't tint
/// the result. `amount` outside 0 to 1 is moved to the nearest end; 0 gives `from` and 1 gives `to`, bit for bit.
pub fn mix(from: u32, to: u32, amount: f64) -> u32 {
    let t = unit(amount);
    if t == 0.0 {
        return from;
    }
    if t == 1.0 {
        return to;
    }
    let a1 = f64::from(from & 255) / 255.0 * (1.0 - t);
    let a2 = f64::from(to & 255) / 255.0 * t;
    let alpha = a1 + a2;
    if alpha == 0.0 {
        return 0;
    }
    let (x, y) = (lab(from), lab(to));
    let blend = |x: f64, y: f64| (x * a1 + y * a2) / alpha;
    let mixed = Lab {
        l: blend(x.l, y.l),
        a: blend(x.a, y.a),
        b: blend(x.b, y.b),
    };
    pack(to_rgb(mixed), alpha)
}

/// `color.covered(top)`: `top` painted over `bottom` in sRGB, as screens do it. Two transparent colors give `0x00000000`.
pub fn covered(bottom: u32, top: u32) -> u32 {
    let a1 = f64::from(top & 255) / 255.0;
    let a2 = f64::from(bottom & 255) / 255.0 * (1.0 - a1);
    let alpha = a1 + a2;
    if alpha == 0.0 {
        return 0;
    }
    let channel = |shift: u32| {
        let x = f64::from(top >> shift & 255) * a1 + f64::from(bottom >> shift & 255) * a2;
        ((x / alpha + 0.5).floor() as u32) << shift
    };
    channel(24) | channel(16) | channel(8) | (alpha * 255.0 + 0.5).floor() as u32
}

/// `color.lightness`: 0 to 1.
pub fn lightness(color: u32) -> f64 {
    unit(lab(color).l)
}

/// `color.chroma`: exactly 0 for grays.
pub fn chroma(color: u32) -> f64 {
    if is_gray(color) {
        return 0.0;
    }
    let lab = lab(color);
    (lab.a * lab.a + lab.b * lab.b).sqrt()
}

/// `color.hue`: 0 up to but not including 360; 0 for grays.
pub fn hue(color: u32) -> f64 {
    if is_gray(color) {
        return 0.0;
    }
    let lab = lab(color);
    let degrees = math::atan2(lab.b, lab.a) * 57.29577951308232;
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

/// `color.contrast`: the WCAG 2 contrast ratio, 1 to 21, whichever is lighter. Ignores alpha.
pub fn contrast(a: u32, b: u32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    if x > y {
        (x + 0.05) / (y + 0.05)
    } else {
        (y + 0.05) / (x + 0.05)
    }
}

/// `Color.from_channels`: each channel is moved to the nearest end when outside 0 to 255.
pub fn color_from_channels(red: i32, green: i32, blue: i32, alpha: i32) -> u32 {
    let byte = |c: i32| c.clamp(0, 255) as u32;
    byte(red) << 24 | byte(green) << 16 | byte(blue) << 8 | byte(alpha)
}

/// `color.hex`: `#rrggbb`, or `#rrggbbaa` when not opaque, in lower case.
pub fn color_hex(color: u32) -> String {
    if color & 255 == 255 {
        format!("#{:06x}", color >> 8)
    } else {
        format!("#{color:08x}")
    }
}

/// `Color.parse`: `#rgb`, `#rrggbb` or `#rrggbbaa` in either case. `None` (`none`) for other text.
pub fn parse_color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => {
            let twice = |shift: u32| (n >> shift & 15) * 17;
            Some(twice(8) << 24 | twice(4) << 16 | twice(0) << 8 | 255)
        }
        6 => Some(n << 8 | 255),
        8 => Some(n),
        _ => None,
    }
}

fn unit(x: f64) -> f64 {
    // Written so that NaN gives 0.
    if x > 0.0 {
        if x < 1.0 { x } else { 1.0 }
    } else {
        0.0
    }
}

const fn is_gray(color: u32) -> bool {
    let (r, g, b) = (color >> 24, color >> 16 & 255, color >> 8 & 255);
    r == g && g == b
}

/// Opaque-channel sRGB of a color in OKLab, with chroma lowered until it is in range.
fn to_rgb(lab: Lab) -> [f64; 3] {
    let full = linear_rgb(lab);
    if in_range(full) {
        return full;
    }
    let mut low = 0.0;
    let mut high = 1.0;
    let scaled = |k: f64| {
        linear_rgb(Lab {
            l: lab.l,
            a: lab.a * k,
            b: lab.b * k,
        })
    };
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if in_range(scaled(middle)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    scaled(low)
}

/// OKLab to linear light, unclamped.
fn linear_rgb(c: Lab) -> [f64; 3] {
    let l = c.l + 0.3963377774 * c.a + 0.2158037573 * c.b;
    let m = c.l - 0.1055613458 * c.a - 0.0638541728 * c.b;
    let s = c.l - 0.0894841775 * c.a - 1.2914855480 * c.b;
    let l = l * l * l;
    let m = m * m * m;
    let s = s * s * s;
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
}

/// Close enough to 0 to 1 that rounding to 8 bits hides the difference.
fn in_range(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|c| *c >= -0.0001 && *c <= 1.0001)
}

/// Linear light and an alpha from 0 to 1 to 8 bits per channel.
fn pack(rgb: [f64; 3], alpha: f64) -> u32 {
    let byte = |x: f64| (x * 255.0 + 0.5).floor() as u32;
    byte(encode(rgb[0])) << 24
        | byte(encode(rgb[1])) << 16
        | byte(encode(rgb[2])) << 8
        | byte(unit(alpha))
}

/// The sRGB transfer function. The power 1/2.4 is written as cbrt(x · x^¼).
fn encode(linear: f64) -> f64 {
    let x = unit(linear);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * cube_root(x * x.sqrt().sqrt()) - 0.055
    }
}

/// The inverse of [`encode`] for one byte. The power 2.4 is written as y² · (y²)^⅕.
fn decode(byte: u32) -> f64 {
    let x = f64::from(byte) / 255.0;
    if x <= 0.04045 {
        return x / 12.92;
    }
    let y = (x + 0.055) / 1.055;
    let square = y * y;
    // Newton's method from above; the smallest argument, 0.0082, settles in 10 rounds.
    let mut root = 1.0;
    for _ in 0..12 {
        let fourth = root * root * root * root;
        root = root - (root * fourth - square) / (5.0 * fourth);
    }
    square * root
}

/// Cube root of a number that isn't negative or huge.
fn cube_root(value: f64) -> f64 {
    if value == 0.0 {
        return 0.0;
    }
    let mut x = value;
    let mut scale = 1.0;
    while x < 0.125 {
        x *= 8.0;
        scale *= 0.5;
    }
    while x >= 1.0 {
        x *= 0.125;
        scale *= 2.0;
    }
    let mut t = 0.395 + x * (0.92 - x * 0.315);
    for _ in 0..3 {
        let cube = t * t * t;
        t = t * (cube + 2.0 * x) / (2.0 * cube + x);
    }
    t * scale
}

fn lab(color: u32) -> Lab {
    let r = decode(color >> 24);
    let g = decode(color >> 16 & 255);
    let b = decode(color >> 8 & 255);
    let l = cube_root(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    let m = cube_root(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    let s = cube_root(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    Lab {
        l: 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        a: 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        b: 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    }
}

/// WCAG relative luminance.
fn luminance(color: u32) -> f64 {
    0.2126 * decode(color >> 24)
        + 0.7152 * decode(color >> 16 & 255)
        + 0.0722 * decode(color >> 8 & 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() <= by
    }

    #[test]
    fn known_colors() {
        // From the CSS Color 4 examples and oklch.com.
        assert_eq!(oklch(0.627_955, 0.257_683, 29.2339, 1.0), 0xff00_00ff);
        assert_eq!(oklch(1.0, 0.0, 0.0, 1.0), 0xffff_ffff);
        assert_eq!(oklch(0.0, 0.3, 120.0, 0.5), 0x0000_0080);
        assert_eq!(oklch(0.452_014, 0.313_214, 264.052, 1.0), 0x0000_ffff);
        for (color, l, c, h) in [
            (0xff00_00ff, 0.627_955, 0.257_683, 29.2339),
            (0x00ff_00ff, 0.866_440, 0.294_827, 142.495),
            (0x0000_ffff, 0.452_014, 0.313_214, 264.052),
        ] {
            assert!(close(lightness(color), l, 1e-4), "{}", lightness(color));
            assert!(close(chroma(color), c, 1e-4), "{}", chroma(color));
            assert!(close(hue(color), h, 1e-2), "{}", hue(color));
        }
    }

    #[test]
    fn colors_survive_a_round_trip() {
        // A lattice including every corner, and every gray.
        let mut worst = 0;
        for r in (0..=255u32).step_by(5) {
            for g in (0..=255u32).step_by(5) {
                for b in (0..=255u32).step_by(5) {
                    let color = r << 24 | g << 16 | b << 8 | 0xff;
                    let back = oklch(lightness(color), chroma(color), hue(color), 1.0);
                    for shift in [24, 16, 8] {
                        worst = worst.max((color >> shift & 255).abs_diff(back >> shift & 255));
                    }
                }
            }
        }
        assert_eq!(worst, 0);
        for v in 0..=255u32 {
            let gray = (v * 0x0101_0100) | 0xff;
            assert_eq!(oklch(lightness(gray), 0.0, 0.0, 1.0), gray);
            assert_eq!(chroma(gray), 0.0);
        }
    }

    #[test]
    fn out_of_range_keeps_lightness_and_hue() {
        for hue_in in (0..360).step_by(7) {
            for l in [0.2, 0.5, 0.8, 0.95] {
                let color = oklch(l, 0.4, f64::from(hue_in), 1.0);
                assert!(close(lightness(color), l, 0.01), "{l} {hue_in} {color:08x}");
                let turn = (hue(color) - f64::from(hue_in) + 540.0) % 360.0 - 180.0;
                // Eight bits leave little precision for the hue of dark and light colors.
                assert!(turn.abs() < 4.0, "{l} {hue_in} {color:08x} {}", hue(color));
            }
        }
    }

    #[test]
    fn odd_inputs() {
        let nan = f64::NAN;
        assert_eq!(oklch(nan, nan, nan, nan), 0x0000_0000);
        assert_eq!(oklch(2.0, -1.0, 1e300, 7.0), 0xffff_ffff);
        assert_eq!(oklch(0.5, 0.1, -331.0, 1.0), oklch(0.5, 0.1, 29.0, 1.0));
        assert_eq!(
            oklch(0.5, f64::INFINITY, 20.0, 1.0),
            oklch(0.5, 1.0, 20.0, 1.0)
        );
        assert_eq!(
            oklch(0.5, 0.1, f64::INFINITY, 1.0),
            oklch(0.5, 0.1, 0.0, 1.0)
        );
    }

    #[test]
    fn mixing() {
        let (a, b) = (0x2bc0_deff, 0xff88_0080);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, -3.0), a);
        assert_eq!(mix(a, b, f64::NAN), a);
        assert_eq!(mix(a, a, 0.37), a);
        // Halfway between black and white is the gray with half the lightness of white.
        assert_eq!(
            mix(0x0000_00ff, 0xffff_ffff, 0.5),
            oklch(0.5, 0.0, 0.0, 1.0)
        );
        // Mixing with something transparent only fades.
        assert_eq!(mix(0xff00_00ff, 0x00ff_0000, 0.5), 0xff00_0080);
        assert_eq!(mix(0x1234_5600, 0x6543_2100, 0.5), 0);
    }

    #[test]
    fn covering() {
        assert_eq!(covered(0x1020_30ff, 0xffff_ff00), 0x1020_30ff);
        assert_eq!(covered(0x1020_30ff, 0x4050_60ff), 0x4050_60ff);
        assert_eq!(covered(0x0000_00ff, 0xffff_ff80), 0x8080_80ff);
        assert_eq!(covered(0x1234_5600, 0x6543_2100), 0);
        assert_eq!(covered(0, 0xff00_0080), 0xff00_0080);
    }

    #[test]
    fn contrasts() {
        assert!(close(contrast(0x0000_00ff, 0xffff_ffff), 21.0, 1e-9));
        assert_eq!(contrast(0x1234_56ff, 0x1234_5600), 1.0);
        // #767676 is the lightest gray that passes AA on white.
        assert!(contrast(0x7676_76ff, 0xffff_ffff) >= 4.5);
        assert!(contrast(0x7777_77ff, 0xffff_ffff) < 4.5);
    }

    #[test]
    fn text() {
        assert_eq!(color_hex(0x2bc0_deff), "#2bc0de");
        assert_eq!(color_hex(0x0000_0080), "#00000080");
        assert_eq!(parse_color("#fA0"), Some(0xffaa_00ff));
        assert_eq!(parse_color("#2BC0DE"), Some(0x2bc0_deff));
        assert_eq!(parse_color("#2bc0de80"), Some(0x2bc0_de80));
        for bad in ["", "#", "fff", "#ffff", "#+ff", "#gggggg", "#é"] {
            assert_eq!(parse_color(bad), None, "{bad:?}");
        }
        assert_eq!(color_from_channels(300, -4, 16, 255), 0xff00_10ff);
    }

    #[test]
    fn own_roots_match_the_library() {
        for byte in 0..=255 {
            let x = f64::from(byte) / 255.0;
            let want = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055f64).powf(2.4)
            };
            assert!(close(decode(byte), want, 1e-15), "{byte}");
            assert!(close(encode(want), x, 1e-15), "{byte}");
        }
        for i in 1..10_000 {
            let x = f64::from(i) / 1000.0;
            assert!(close(cube_root(x), x.cbrt(), 1e-15 * x.cbrt() + 1e-16));
        }
        assert!(cube_root(5e-324) > 0.0);
    }
}
