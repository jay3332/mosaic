//! Colors: mixing them, and what is left of them in a terminal with few.

use mosaic_abi::Blend;

/// How many colors a terminal has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Depth {
    /// None, or the user doesn't want any. What stands out is shown in reverse.
    None,
    /// 16, and nobody knows which: people choose them.
    Ansi,
    /// 256.
    Indexed,
    /// All.
    #[default]
    True,
}

/// The color of the terminal itself. Any other has `ff` at its end, once it is in a cell.
pub(crate) const OWN: u32 = 0;

/// A color in front of another. Both are `0xRRGGBBAA`, the one below is opaque, and `alpha` is 0 to 255.
pub(crate) fn mix(below: u32, above: u32, alpha: u32) -> u32 {
    if alpha >= 255 {
        return above | 0xff;
    }
    // Two channels at a time, with room for the result of the multiplication between them.
    let rest = 255 - alpha;
    let two = |a: u32, b: u32| {
        let sum = a * alpha + b * rest + 0x0080_0080;
        (sum + ((sum >> 8) & 0x00ff_00ff)) >> 8 & 0x00ff_00ff
    };
    let high = two(above >> 8 & 0x00ff_00ff, below >> 8 & 0x00ff_00ff);
    let low = two(above >> 16 & 0xff, below >> 16 & 0xff);
    high << 8 | low << 16 | 0xff
}

/// The opacity of a color, times another, as 0 to 255.
pub(crate) fn alpha(color: u32, opacity: f32) -> u32 {
    ((color & 0xff) as f32 * opacity.clamp(0.0, 1.0) + 0.5) as u32
}

fn channels(color: u32) -> [i32; 3] {
    [24, 16, 8].map(|shift| (color >> shift & 0xff) as i32)
}

/// How bright a color looks, 0 to 255.
pub(crate) fn brightness(color: u32) -> i32 {
    let [r, g, b] = channels(color);
    (r * 54 + g * 183 + b * 19) >> 8
}

/// Two colors that are combined, with the formulas of `mix-blend-mode` in CSS.
pub(crate) fn combine(how: Blend, below: u32, above: u32) -> u32 {
    let channel = |below: u32, above: u32| {
        let product = (below * above + 127) / 255;
        match how {
            Blend::Normal => above,
            Blend::Multiply => product,
            Blend::Screen => below + above - product,
            Blend::Overlay if below < 128 => 2 * below * above / 255,
            Blend::Overlay => 255 - 2 * (255 - below) * (255 - above) / 255,
            Blend::Darken => below.min(above),
            Blend::Lighten => below.max(above),
            Blend::Plus => (below + above).min(255),
            Blend::Difference => below.abs_diff(above),
        }
    };
    [24, 16, 8].into_iter().fold(0xff, |all, shift| {
        all | channel(below >> shift & 0xff, above >> shift & 0xff) << shift
    })
}

/// Whether light text belongs on a color.
pub(crate) fn is_dark(color: u32) -> bool {
    brightness(color) < 128
}

/// Whether a color is so different from that of the page that inverse letters stand for it where there are no colors.
pub(crate) fn stands_out(color: u32, page: u32) -> bool {
    (brightness(color) - brightness(page)).abs() > 56
}

/// Whether two colors can hardly be told apart.
pub(crate) fn is_near(a: u32, b: u32) -> bool {
    is_within(a, b, 20)
}

/// Whether something filled with a color hardly stands out from what is behind it.
pub(crate) fn is_quiet(fill: u32, behind: u32) -> bool {
    is_within(fill, behind, 40)
}

/// Whether a line around something is only a hairline, rather than one that has to be seen.
pub(crate) fn is_faint(line: u32, fill: u32) -> bool {
    is_within(line, fill, 70)
}

/// Whether a color has a hue that a surface doesn't have. That is how things are chosen or marked in most designs, often
/// with a color that is nearly as bright.
pub(crate) fn is_tinted(color: u32, surface: u32) -> bool {
    hue_apart(color, surface) >= 12
}

/// How different the hues of two colors are, however bright they are.
pub(crate) fn hue_apart(a: u32, b: u32) -> i32 {
    let hue = |color: u32| {
        let all = channels(color);
        let mean = all.iter().sum::<i32>() / 3;
        all.map(|v| v - mean)
    };
    let (a, b) = (hue(a), hue(b));
    (0..3).fold(0, |most, n| most.max((a[n] - b[n]).abs()))
}

fn is_within(a: u32, b: u32, most: i32) -> bool {
    let (a, b) = (channels(a), channels(b));
    (0..3).all(|n| (a[n] - b[n]).abs() <= most)
}

/// How far apart two colors look.
fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    let mean = (a[0] + b[0]) / 2;
    let [r, g, b] = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (((512 + mean) * r * r) >> 8) + 4 * g * g + (((767 - mean) * b * b) >> 8)
}

/// The nearest of the 240 that are the same in every terminal.
pub(crate) fn indexed(color: u32) -> u8 {
    const STEPS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let c = channels(color);
    let step = |v: i32| match v {
        ..48 => 0,
        48..115 => 1,
        v => (v - 35) / 40,
    };
    let cube = c.map(step);
    let gray = ((c[0] + c[1] + c[2]) / 3 - 3).clamp(0, 233) / 10;
    let in_cube = distance(c, cube.map(|n| STEPS[n as usize]));
    let in_grays = distance(c, [8 + 10 * gray; 3]);
    if in_grays < in_cube {
        (232 + gray) as u8
    } else {
        (16 + 36 * cube[0] + 6 * cube[1] + cube[2]) as u8
    }
}

/// The one of the 16 that is meant: by its hue rather than its distance, as nobody knows how they look.
pub(crate) fn ansi(color: u32) -> u8 {
    let [r, g, b] = channels(color);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let bright = brightness(color);
    if most - least < 24.max(most / 4) {
        return match bright {
            ..38 => 0,
            38..128 => 8,
            // A field on white is a little brighter than this gray, but as white as the page it would be lost.
            128..230 => 7,
            _ => 15,
        };
    }
    // The channels in the upper half of the range between the darkest and the brightest of them.
    let middle = (most + least) / 2;
    let bit = |v: i32, bit: u8| if v > middle { bit } else { 0 };
    let hue = bit(r, 1) | bit(g, 2) | bit(b, 4);
    // Yellow is brown when dark, and blue is hard to read then.
    let light = most > 215 || bright > 140;
    if light { hue + 8 } else { hue }
}

/// A color for a part of a picture that becomes one of the 16. A pale one is nearer to gray than to the only ones with its hue,
/// which the stronger colors of the same picture need.
pub(crate) fn unless_pale(color: u32) -> u32 {
    let [r, g, b] = channels(color);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    if least < 140 || (most - least) * 10 >= most * 3 {
        return color;
    }
    let gray = brightness(color) as u32;
    gray << 24 | gray << 16 | gray << 8 | color & 0xff
}

/// One of the 16 for letters in front of another, instead of one that can't be read there in many terminals: the other form
/// of the same color if that helps, or else black or white.
pub(crate) fn readable(letters: u8, behind: u8) -> u8 {
    match (behind, letters) {
        // Dark red, blue and magenta are too dark on black. Dark gray is what is meant to be quiet.
        (0, 0) => 8,
        (0, 1 | 4 | 5) => letters + 8,
        (0, _) => letters,
        // On white, all light ones are too light, and yellow always is. On light gray, only the darkest are good.
        (15, 9 | 10 | 12..=14) => letters - 8,
        (7, 9 | 12 | 13) => letters - 8,
        (15, 2 | 6) | (7 | 15, 0 | 1 | 4 | 5 | 8) => letters,
        (7 | 15, 7) => 8,
        (1 | 4 | 5 | 8, 7 | 10 | 11 | 14 | 15) => letters,
        (8, 8) => 7,
        (1 | 4 | 5 | 8 | 9 | 12 | 13, _) => 15,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing() {
        assert_eq!(mix(0x0000_00ff, 0xffff_ff80, 255), 0xffff_ffff);
        assert_eq!(mix(0x1234_56ff, 0xffff_ffff, 0), 0x1234_56ff);
        assert_eq!(mix(0x0000_00ff, 0xffff_ffff, 128), 0x8080_80ff);
        assert_eq!(mix(0xff00_00ff, 0x0000_ffff, 51), 0xcc00_33ff);
        for a in 0..=255 {
            assert_eq!(mix(0x4080_c0ff, 0x4080_c0ff, a), 0x4080_c0ff);
        }
    }

    #[test]
    fn combining() {
        let (below, above) = (0x4080_ffff, 0xff80_00ff);
        let cases = [
            (Blend::Normal, 0xff80_00ff),
            (Blend::Multiply, 0x4040_00ff),
            (Blend::Screen, 0xffc0_ffff),
            (Blend::Overlay, 0x8081_ffff),
            (Blend::Darken, 0x4080_00ff),
            (Blend::Lighten, 0xff80_ffff),
            (Blend::Plus, 0xffff_ffff),
            (Blend::Difference, 0xbf00_ffff),
        ];
        for (how, color) in cases {
            let found = combine(how, below, above);
            assert_eq!(found, color, "{how:?}: {found:08x}");
        }
    }

    #[test]
    fn finds_colors_that_are_there() {
        assert_eq!(indexed(0x0000_00ff), 16);
        assert_eq!(indexed(0xffff_ffff), 231);
        assert_eq!(indexed(0x5f87_afff), 67);
        assert_eq!(indexed(0x0808_08ff), 232);
        assert_eq!(indexed(0xeeee_eeff), 255);
        assert_eq!(indexed(0x1818_1bff), 234);
        // None is worse than any other one.
        let all = |n: u8| match n {
            232.. => [8 + 10 * (i32::from(n) - 232); 3],
            _ => [36, 6, 1].map(|by| [0, 95, 135, 175, 215, 255][(n as usize - 16) / by % 6]),
        };
        for n in 0..4096_u32 {
            let color =
                ((n & 0xf00) * 0x11_0000) | ((n & 0xf0) * 0x1_1000) | ((n & 0xf) * 0x1100) | 0xff;
            let c = channels(color);
            let best = (16..=255).map(|n| distance(c, all(n))).min().unwrap();
            let found = distance(c, all(indexed(color)));
            assert!(
                found <= best * 3 + 900,
                "{color:08x}: {found} instead of {best}"
            );
        }
    }

    #[test]
    fn tints() {
        for soft in [
            0xdbea_feff,
            0xfee2_e2ff,
            0xdcfc_e7ff,
            0xfef3_c7ff,
            0x172b_4dff,
        ] {
            for surface in [0xffff_ffff, 0x1212_12ff, 0xfdf6_e3ff, 0x0f17_2aff] {
                // Where it has the same hue, it must be told by how bright it is.
                let is_told = is_tinted(soft, surface) || stands_out(soft, surface);
                assert!(is_told, "{soft:08x} on {surface:08x}");
            }
        }
        // Another surface of the same design has the same hue.
        for (a, b) in [
            (0x1e29_3bff, 0x0f17_2aff),
            (0xeee8_d5ff, 0xfdf6_e3ff),
            (0x2727_2aff, 0x0909_0bff),
        ] {
            assert!(!is_tinted(a, b), "{a:08x} on {b:08x}");
        }
    }

    #[test]
    fn sixteen_have_names() {
        let names = [
            (0x0909_0bff, 0),
            (0xef44_44ff, 9),
            (0x7f1d_1dff, 1),
            (0x16a3_4aff, 2),
            (0x4ade_80ff, 10),
            (0xfacc_15ff, 11),
            (0x3b82_f6ff, 12),
            (0x1e3a_8aff, 4),
            (0x7171_7aff, 8),
            (0xa1a1_aaff, 7),
            (0xfafa_faff, 15),
        ];
        for (color, name) in names {
            assert_eq!(ansi(color), name, "{color:08x}");
        }
    }
}
