//! Numbers, lengths, colors, and transforms in attributes.

use std::cmp::Ordering;
use std::f32::consts::PI;

pub(super) type Point = [f32; 2];

/// An affine map: `[a, b, c, d, e, f]` stands for `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Transform(pub [f32; 6]);

impl Transform {
    pub const IDENTITY: Transform = Transform([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn translate(x: f32, y: f32) -> Transform {
        Transform([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub fn scale(x: f32, y: f32) -> Transform {
        Transform([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    pub fn apply(&self, [x, y]: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// First `inner`, then this.
    pub fn after(&self, inner: Transform) -> Transform {
        let [a, b, c, d, _, _] = self.0;
        let [ia, ib, ic, id, ie, iff] = inner.0;
        let [e, f] = self.apply([ie, iff]);
        Transform([
            a * ia + c * ib,
            b * ia + d * ib,
            a * ic + c * id,
            b * ic + d * id,
            e,
            f,
        ])
    }

    /// The map back, if there is one.
    pub fn inverse(&self) -> Option<Transform> {
        let [a, b, c, d, e, f] = self.0.map(f64::from);
        let det = a * d - b * c;
        let inverse = [d, -b, -c, a, c * f - d * e, b * e - a * f].map(|v| (v / det) as f32);
        inverse
            .iter()
            .all(|v| v.is_finite())
            .then_some(Transform(inverse))
    }

    /// By how much lengths grow at most, about.
    pub fn size(&self) -> f32 {
        let [a, b, c, d, _, _] = self.0;
        a.hypot(b).max(c.hypot(d))
    }

    /// Reads a list like `translate(1 2) rotate(45)`. Stops at what is wrong.
    pub fn read(text: &str) -> Transform {
        let mut result = Transform::IDENTITY;
        let mut rest = text;
        while let Some((name, after)) = rest.split_once('(') {
            let Some((arguments, after)) = after.split_once(')') else {
                break;
            };
            rest = after;
            let mut scanner = Scanner::new(arguments);
            let mut v = [0.0; 6];
            let mut count = 0;
            while let Some(number) = scanner.number() {
                // Angles are in degrees, all lengths in pixels.
                let factor = match scanner.skip_unit() {
                    b"turn" => 360.0,
                    b"rad" => 180.0 / PI,
                    b"grad" => 0.9,
                    _ => 1.0,
                };
                if let Some(v) = v.get_mut(count) {
                    *v = number * factor;
                }
                count += 1;
            }
            let name = name.trim_matches(|c: char| c.is_ascii_whitespace() || c == ',');
            let next = match (name, count) {
                ("matrix", 6) => Transform(v),
                ("translate" | "translateX", 1 | 2) => Transform::translate(v[0], v[1]),
                ("translateY", 1) => Transform::translate(0.0, v[0]),
                ("scale", 1) => Transform::scale(v[0], v[0]),
                ("scale", 2) => Transform::scale(v[0], v[1]),
                ("rotate", 1 | 3) => {
                    let (sin, cos) = v[0].to_radians().sin_cos();
                    let turn = Transform([cos, sin, -sin, cos, 0.0, 0.0]);
                    Transform::translate(v[1], v[2])
                        .after(turn)
                        .after(Transform::translate(-v[1], -v[2]))
                }
                ("skewX", 1) => Transform([1.0, 0.0, v[0].to_radians().tan(), 1.0, 0.0, 0.0]),
                ("skewY", 1) => Transform([1.0, v[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
                _ => break,
            };
            result = result.after(next);
        }
        result
    }
}

/// Goes through a list of numbers.
pub(super) struct Scanner<'a> {
    rest: &'a [u8],
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Scanner<'a> {
        Scanner {
            rest: text.as_bytes(),
        }
    }

    /// Skips white space and commas, and returns what follows.
    pub fn peek(&mut self) -> Option<u8> {
        while let [b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b',', rest @ ..] = self.rest {
            self.rest = rest;
        }
        self.rest.first().copied()
    }

    pub fn next(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.rest = &self.rest[1..];
        Some(c)
    }

    /// Whether a percent sign follows, which is skipped.
    fn percent(&mut self) -> bool {
        let found = self.rest.first() == Some(&b'%');
        self.rest = &self.rest[usize::from(found)..];
        found
    }

    /// Skips letters and percent signs.
    pub fn skip_unit(&mut self) -> &'a [u8] {
        let len = self
            .rest
            .iter()
            .take_while(|b| b.is_ascii_alphabetic() || **b == b'%')
            .count();
        let (unit, rest) = self.rest.split_at(len);
        self.rest = rest;
        unit
    }

    /// A single digit 0 or 1, which needs no separator behind it.
    pub fn flag(&mut self) -> Option<bool> {
        let c = self.peek()?;
        if !matches!(c, b'0' | b'1') {
            return None;
        }
        self.rest = &self.rest[1..];
        Some(c == b'1')
    }

    /// Reads a number, or nothing if there is none. Leaves out what does not fit `f32`.
    pub fn number(&mut self) -> Option<f32> {
        self.peek();
        let mut text = self.rest;
        let sign = match text {
            [b'-', rest @ ..] => {
                text = rest;
                -1.0
            }
            [b'+', rest @ ..] => {
                text = rest;
                1.0
            }
            _ => 1.0,
        };
        let mut digits = 0;
        let mut value = 0.0f64;
        // Powers of ten that the digits must be multiplied by.
        let mut power = 0i32;
        let mut is_fraction = false;
        while let [c, rest @ ..] = text {
            match c {
                b'0'..=b'9' => {
                    value = value * 10.0 + f64::from(c - b'0');
                    power -= i32::from(is_fraction);
                    digits += 1;
                }
                b'.' if !is_fraction => is_fraction = true,
                _ => break,
            }
            text = rest;
        }
        if digits == 0 {
            return None;
        }
        if let [b'e' | b'E', rest @ ..] = text {
            let (is_negative, rest) = match rest {
                [b'-', rest @ ..] => (true, rest),
                [b'+', rest @ ..] => (false, rest),
                _ => (false, rest),
            };
            // Otherwise the letter starts a unit like `em`.
            if rest.first().is_some_and(u8::is_ascii_digit) {
                let len = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                let exponent = rest[..len]
                    .iter()
                    .fold(0i32, |v, c| (v * 10 + i32::from(c - b'0')).min(9999));
                power += if is_negative { -exponent } else { exponent };
                text = &rest[len..];
            }
        }
        self.rest = text;
        let value = (sign * value * 10f64.powi(power)) as f32;
        value.is_finite().then_some(value)
    }
}

/// A length, maybe relative to the size of the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Length {
    value: f32,
    is_relative: bool,
}

impl Length {
    pub const fn new(value: f32) -> Length {
        Length {
            value,
            is_relative: false,
        }
    }

    pub fn read(text: &str) -> Option<Length> {
        let mut scanner = Scanner::new(text);
        let value = scanner.number()?;
        let factor = match scanner.skip_unit() {
            b"%" => {
                return Some(Length {
                    value: value / 100.0,
                    is_relative: true,
                });
            }
            b"in" => 96.0,
            b"cm" => 96.0 / 2.54,
            b"mm" => 96.0 / 25.4,
            b"pt" => 96.0 / 72.0,
            b"pc" => 16.0,
            // There is no text, so there is only the usual font size.
            b"em" | b"rem" => 16.0,
            b"ex" => 8.0,
            _ => 1.0,
        };
        Some(Length::new(value * factor))
    }

    /// The length in pixels, where `whole` is what percentages refer to.
    pub fn of(&self, whole: f32) -> f32 {
        if self.is_relative {
            self.value * whole
        } else {
            self.value
        }
    }
}

/// A number, or a percentage as a fraction, limited to 0 to 1.
pub(super) fn fraction(text: &str) -> Option<f32> {
    let mut scanner = Scanner::new(text);
    let value = scanner.number()?;
    Some(
        (if scanner.percent() {
            value / 100.0
        } else {
            value
        })
        .clamp(0.0, 1.0),
    )
}

/// Reads a color with red, green, blue, and alpha that is not premultiplied.
pub(super) fn color(text: &str) -> Option<[u8; 4]> {
    let text = text.trim_ascii();
    if let Some(digits) = text.strip_prefix('#') {
        let value = u32::from_str_radix(digits, 16).ok()?;
        let digit = |i: u32| (value >> (4 * i) & 15) as u8 * 17;
        return match digits.len() {
            3 => Some([digit(2), digit(1), digit(0), 255]),
            4 => Some([digit(3), digit(2), digit(1), digit(0)]),
            6 => Some((value << 8 | 255).to_be_bytes()),
            8 => Some(value.to_be_bytes()),
            _ => None,
        };
    }
    let byte = |v: f32| (v * 255.0 + 0.5) as u8;
    if let Some((name, arguments)) = text.split_once('(') {
        let mut scanner = Scanner::new(arguments);
        let mut v = [0.0, 0.0, 0.0, 1.0];
        let is_rgb = name.starts_with("rgb");
        for (i, v) in v.iter_mut().enumerate() {
            if scanner.peek() == Some(b'/') {
                scanner.next();
            }
            let Some(number) = scanner.number() else {
                if i == 3 { break } else { return None }
            };
            let unit = match (is_rgb, i) {
                _ if scanner.percent() => 100.0,
                (true, 0..3) => 255.0,
                (false, 0) => 360.0,
                (false, 1 | 2) => 100.0,
                _ => 1.0,
            };
            scanner.skip_unit();
            *v = number / unit;
        }
        if is_rgb {
            return Some(v.map(byte));
        }
        if !name.starts_with("hsl") {
            return None;
        }
        let [hue, saturation, lightness, alpha] = v;
        let amount = saturation.clamp(0.0, 1.0) * lightness.min(1.0 - lightness);
        let channel = |n: f32| {
            let k = (n + hue * 12.0).rem_euclid(12.0);
            byte(lightness - amount * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
        };
        return Some([channel(0.0), channel(8.0), channel(4.0), byte(alpha)]);
    }
    if text.eq_ignore_ascii_case("transparent") {
        return Some([0; 4]);
    }
    let names = NAMES.as_bytes();
    let (mut start, mut end) = (0, names.len());
    while start < end {
        // From the start of the color that is in the middle.
        let mut middle = (start + end) / 2;
        while middle > start && names[middle - 1] != b' ' {
            middle -= 1;
        }
        let name = names[middle..].iter().take_while(|c| **c != b':');
        let wanted = text.bytes().map(|c| c.to_ascii_lowercase());
        match name.copied().cmp(wanted) {
            Ordering::Less => {
                let len = names[middle..].iter().position(|c| *c == b' ')?;
                start = middle + len + 1;
            }
            Ordering::Greater => end = middle,
            Ordering::Equal => {
                let digits = middle + text.len() + 1;
                let value = u32::from_str_radix(NAMES.get(digits..digits + 6)?, 16).ok()?;
                return Some((value << 8 | 255).to_be_bytes());
            }
        }
    }
    None
}

/// All names of colors with their values, in order.
const NAMES: &str = "\
    aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc bisque:ffe4c4 \
    black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 \
    chartreuse:7fff00 chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff \
    darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 darkgrey:a9a9a9 \
    darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 \
    darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f darkslategrey:2f4f4f \
    darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 \
    dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc \
    ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f grey:808080 \
    honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa \
    lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff \
    lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 lightpink:ffb6c1 \
    lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa lightslategray:778899 lightslategrey:778899 \
    lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 \
    mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 \
    mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 midnightblue:191970 \
    mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead navy:000080 oldlace:fdf5e6 olive:808000 \
    olivedrab:6b8e23 orange:ffa500 orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 \
    paleturquoise:afeeee palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd \
    powderblue:b0e0e6 purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f royalblue:4169e1 \
    saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d silver:c0c0c0 \
    skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa springgreen:00ff7f steelblue:4682b4 \
    tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff \
    whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_need_no_separators() {
        let mut scanner = Scanner::new(" 1.5.25-3+4e2 1e-2em,-.5e+1 7.");
        let mut numbers = Vec::new();
        while let Some(v) = scanner.number() {
            numbers.push(v);
            scanner.skip_unit();
        }
        assert_eq!(numbers, [1.5, 0.25, -3.0, 400.0, 0.01, -5.0, 7.0]);
        for text in ["", "-", ".", "e5", "+-1", "1e999", "x"] {
            assert_eq!(Scanner::new(text).number(), None, "{text}");
        }
        assert_eq!(Scanner::new("1e-99999999999").number(), Some(0.0));
    }

    #[test]
    fn colors_have_many_forms() {
        for (text, value) in [
            ("#f00", 0xff0000ff),
            ("#1234", 0x11223344),
            ("#0a0b0C", 0x0a0b0cff),
            ("#01020304", 0x01020304),
            ("rgb(1, 2,3)", 0x010203ff),
            ("rgb(100% 0% 20% / 50%)", 0xff003380),
            ("rgba(300,-5,0,0.5)", 0xff000080),
            ("hsl(120, 100%, 25%)", 0x008000ff),
            ("hsl(-120deg 100% 50%)", 0x0000ffff),
            ("Tomato", 0xff6347ff),
            ("yellowgreen", 0x9acd32ff),
            ("transparent", 0),
        ] {
            assert_eq!(color(text).map(u32::from_be_bytes), Some(value), "{text}");
        }
        for text in [
            "", "#", "#12", "#ggg", "rgb(1,2)", "ff0000", "none", "#+123456",
        ] {
            assert_eq!(color(text), None, "{text}");
        }
        assert_eq!(NAMES.split(' ').count(), 148);
        for (name, digits) in NAMES.split(' ').filter_map(|v| v.split_once(':')) {
            assert_eq!(color(name), color(&format!("#{digits}")), "{name}");
        }
    }

    #[test]
    fn transforms_apply_from_right_to_left() {
        let t = Transform::read("translate(10) scale(2,3) , rotate(90 1 1)");
        let [x, y] = t.apply([1.0, 0.0]);
        assert!((x - 14.0).abs() < 1e-5 && (y - 3.0).abs() < 1e-5, "{x} {y}");
        for angle in ["90deg", ".25turn", "1.5707963rad", "100grad"] {
            let [x, y] = Transform::read(&format!("rotate({angle})")).apply([1.0, 0.0]);
            assert!(x.abs() < 1e-5 && (y - 1.0).abs() < 1e-5, "{angle}");
        }
        let back = t.inverse().unwrap().apply([x, y]);
        assert!((back[0] - 1.0).abs() < 1e-5 && back[1].abs() < 1e-5);
        assert_eq!(
            Transform::read("matrix(1 2 3 4 5 6)").0,
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
        );
        assert_eq!(Transform::read("matrix(1 2) scale(2)"), Transform::IDENTITY);
        assert!(Transform::scale(0.0, 1.0).inverse().is_none());
    }

    #[test]
    fn lengths_have_units() {
        assert_eq!(Length::read("1in").unwrap().of(5.0), 96.0);
        assert_eq!(Length::read("50%").unwrap().of(5.0), 2.5);
        assert_eq!(Length::read("7px").unwrap().of(5.0), 7.0);
        assert_eq!(Length::read("auto"), None);
    }
}
