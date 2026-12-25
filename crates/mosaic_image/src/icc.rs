//! ICC color profiles, as far as they are a matrix and three curves: Display P3, Adobe RGB and most others for screens.

use crate::be16;
use crate::color::srgb;

/// Converts pixels from the color space of a file to sRGB.
pub(crate) struct Convert {
    /// Stored value to linear light, for red, green and blue.
    curves: [[f32; 256]; 3],
    /// Linear light in the space of the file to linear sRGB, by rows.
    matrix: [[f32; 3]; 3],
}

/// From the D50 white point that profiles use to linear sRGB.
const XYZ_TO_SRGB: [[f64; 3]; 3] = [
    [3.1338561, -1.6168667, -0.4906146],
    [-0.9787684, 1.9161415, 0.0334540],
    [0.0719453, -0.2289914, 1.4052427],
];

impl Convert {
    /// Reads a profile, for gray pixels or for colors. `None` when it is sRGB already, damaged, or of a kind that is not
    /// supported, all of which mean that pixels stay as they are.
    pub fn from_profile(data: &[u8], is_gray: bool) -> Option<Convert> {
        // Gray pictures can have a profile for colors, too.
        let only_curve = is_gray && data.get(16..24)? == b"GRAYXYZ ";
        if !only_curve && data.get(16..24)? != b"RGB XYZ " || data.get(36..40)? != b"acsp" {
            return None;
        }
        let count = u32_at(data, 128)?.min(200) as usize;
        let tag = |name: &[u8; 4]| {
            let entry = (0..count).find_map(|i| {
                data.get(132 + i * 12..144 + i * 12)
                    .filter(|e| e.starts_with(name))
            })?;
            let (at, len) = (u32_at(entry, 4)? as usize, u32_at(entry, 8)? as usize);
            data.get(at..at.checked_add(len)?)
        };
        let mut convert = Convert {
            curves: [[0.0; 256]; 3],
            matrix: [[0.0; 3]; 3],
        };
        if only_curve {
            let mut curve = [0.0; 256];
            read_curve(tag(b"kTRC")?, &mut curve)?;
            convert.curves = [curve; 3];
            convert.matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            return convert.changes_colors().then_some(convert);
        }
        for (channel, (color, curve)) in
            [(b"rXYZ", b"rTRC"), (b"gXYZ", b"gTRC"), (b"bXYZ", b"bTRC")]
                .into_iter()
                .enumerate()
        {
            let xyz = tag(color)?;
            let xyz = [fixed(xyz, 8)?, fixed(xyz, 12)?, fixed(xyz, 16)?];
            for (row, from) in convert.matrix.iter_mut().zip(XYZ_TO_SRGB) {
                row[channel] = (from[0] * xyz[0] + from[1] * xyz[1] + from[2] * xyz[2]) as f32;
            }
            read_curve(tag(curve)?, &mut convert.curves[channel])?;
        }
        convert.changes_colors().then_some(convert)
    }

    /// The space of recent phones and screens: primaries of Display P3 with the curve of sRGB.
    #[cfg(feature = "png")]
    pub fn display_p3() -> Convert {
        let curve = std::array::from_fn(|i| srgb().linear(i as u8));
        let matrix = [
            [1.2249402, -0.2249404, 0.0],
            [-0.0420569, 1.0420571, 0.0],
            [-0.0196376, -0.0786361, 1.0982735],
        ];
        Convert {
            curves: [curve; 3],
            matrix,
        }
    }

    /// Whether some typical color moves by more than rounding does.
    fn changes_colors(&self) -> bool {
        const LEVELS: [u8; 5] = [0, 30, 100, 180, 255];
        (0..125).any(|i| {
            let color = [LEVELS[i % 5], LEVELS[i / 5 % 5], LEVELS[i / 25], 255];
            let mut converted = color;
            self.apply(&mut converted);
            converted.iter().zip(color).any(|(a, b)| a.abs_diff(b) > 1)
        })
    }

    /// Converts straight, not premultiplied, RGBA pixels.
    pub fn apply(&self, row: &mut [u8]) {
        let srgb = srgb();
        let mut last = ([0; 3], [0; 3]);
        last.1 = self.convert(srgb, last.0);
        for [r, g, b, _] in row.as_chunks_mut::<4>().0 {
            let color = [*r, *g, *b];
            // Pictures are full of runs of the same color.
            if color != last.0 {
                last = (color, self.convert(srgb, color));
            }
            [*r, *g, *b] = last.1;
        }
    }

    #[inline]
    fn convert(&self, srgb: &crate::color::Srgb, color: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = [0, 1, 2].map(|i| self.curves[i][usize::from(color[i])]);
        let [x, y, z] = self.matrix;
        let columns = [0, 1, 2].map(|i| [x[i], y[i], z[i], 0.0]);
        let linear =
            [0, 1, 2, 3].map(|i| columns[0][i] * r + columns[1][i] * g + columns[2][i] * b);
        let [r, g, b, _] = srgb.stored(linear);
        [r, g, b]
    }
}

/// Reads a `curv` or `para` tag into a table.
fn read_curve(tag: &[u8], table: &mut [f32; 256]) -> Option<()> {
    let set = |table: &mut [f32; 256], f: &dyn Fn(f64) -> f64| {
        for (i, v) in table.iter_mut().enumerate() {
            let y = f(i as f64 / 255.0);
            *v = if y.is_finite() {
                y.clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
        }
    };
    match tag.get(..4)? {
        b"curv" => match u32_at(tag, 8)? as usize {
            0 => set(table, &|x| x),
            1 => {
                let gamma = f64::from(be16(tag, 12)?) / 256.0;
                set(table, &|x| x.powf(gamma));
            }
            count => {
                let points = tag.get(12..count.checked_mul(2)?.checked_add(12)?)?;
                let point = |i: usize| f64::from(be16(points, i * 2).unwrap_or(0)) / 65535.0;
                set(table, &|x| {
                    let place = x * (count - 1) as f64;
                    let i = (place as usize).min(count - 2);
                    let t = place - i as f64;
                    point(i) * (1.0 - t) + point(i + 1) * t
                });
            }
        },
        b"para" => {
            let kind = be16(tag, 8)?;
            let mut p = [0.0; 7];
            let used = *[1, 3, 4, 5, 7].get(usize::from(kind))?;
            for (i, p) in p[..used].iter_mut().enumerate() {
                *p = fixed(tag, 12 + i * 4)?;
            }
            let [g, a, b, c, d, e, f] = p;
            set(table, &|x| match kind {
                0 => x.powf(g),
                1 if x >= -b / a => (a * x + b).powf(g),
                2 if x >= -b / a => (a * x + b).powf(g) + c,
                1 => 0.0,
                2 => c,
                3 if x >= d => (a * x + b).powf(g),
                4 if x >= d => (a * x + b).powf(g) + e,
                _ => c * x + f,
            });
        }
        _ => return None,
    }
    Some(())
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

/// A signed number with 16 binary places.
fn fixed(data: &[u8], at: usize) -> Option<f64> {
    Some(f64::from(u32_at(data, at)? as i32) / 65536.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile with a matrix given by columns, and one gamma curve.
    fn profile(columns: [[f64; 3]; 3], curve: &[u8]) -> Vec<u8> {
        let mut head = vec![0; 128];
        head[16..24].copy_from_slice(b"RGB XYZ ");
        head[36..40].copy_from_slice(b"acsp");
        head.extend(6u32.to_be_bytes());
        let mut body = Vec::new();
        let start = 132 + 6 * 12;
        for (name, column) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(columns) {
            head.extend(name);
            head.extend(((start + body.len()) as u32).to_be_bytes());
            head.extend(20u32.to_be_bytes());
            body.extend(b"XYZ \0\0\0\0");
            for v in column {
                body.extend(((v * 65536.0).round() as i32).to_be_bytes());
            }
        }
        for name in [b"rTRC", b"gTRC", b"bTRC"] {
            head.extend(name);
            head.extend(((start + body.len()) as u32).to_be_bytes());
            head.extend((curve.len() as u32).to_be_bytes());
        }
        body.extend(curve);
        head.extend(body);
        head
    }

    const SRGB: [[f64; 3]; 3] = [
        [0.4360747, 0.2225045, 0.0139322],
        [0.3850649, 0.7168786, 0.0971045],
        [0.1430804, 0.0606169, 0.7141733],
    ];
    const P3: [[f64; 3]; 3] = [
        [0.51512, 0.24120, -0.00105],
        [0.29198, 0.69225, 0.04189],
        [0.15710, 0.06657, 0.78407],
    ];

    fn srgb_curve() -> Vec<u8> {
        let mut v = b"para\0\0\0\0\0\x03\0\0".to_vec();
        for p in [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045] {
            v.extend(((p * 65536.0f64).round() as i32).to_be_bytes());
        }
        v
    }

    #[test]
    fn srgb_needs_no_conversion() {
        assert!(Convert::from_profile(&profile(SRGB, &srgb_curve()), false).is_none());
    }

    #[test]
    fn gamma_and_tables_are_read() {
        let gamma = b"curv\0\0\0\0\0\0\0\x01\x02\x33".to_vec();
        let c = Convert::from_profile(&profile(SRGB, &gamma), false).unwrap();
        assert!(
            (f64::from(c.curves[1][128]) - (128.0f64 / 255.0).powf(563.0 / 256.0)).abs() < 1e-6
        );
        let table = b"curv\0\0\0\0\0\0\0\x03\0\0\x40\0\xff\xff".to_vec();
        let c = Convert::from_profile(&profile(SRGB, &table), false).unwrap();
        assert!((c.curves[0][255] - 1.0).abs() < 1e-6);
        assert!((c.curves[0][51] - 0.1).abs() < 1e-4);
    }

    #[cfg(feature = "png")]
    #[test]
    fn display_p3_matches_its_profile() {
        let from_file = Convert::from_profile(&profile(P3, &srgb_curve()), false).unwrap();
        for color in [
            [255, 0, 0, 9],
            [0, 255, 0, 9],
            [30, 60, 200, 9],
            [128, 128, 128, 9],
            [234, 51, 35, 9],
        ] {
            let (mut a, mut b) = (color, color);
            from_file.apply(&mut a);
            Convert::display_p3().apply(&mut b);
            assert!(
                a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1),
                "{color:?}: {a:?} {b:?}"
            );
            assert_eq!(a[3], 9);
        }
        // White and gray stay what they are.
        let mut gray = [128, 128, 128, 255];
        from_file.apply(&mut gray);
        assert_eq!(gray, [128, 128, 128, 255]);
        // The red of sRGB is this in Display P3.
        let mut red = [234, 51, 35, 255];
        from_file.apply(&mut red);
        assert!(red[0] >= 254 && red[1] <= 4 && red[2] <= 4, "{red:?}");
    }

    #[test]
    fn damaged_profiles_are_ignored() {
        let good = profile(P3, &srgb_curve());
        for cut in 0..good.len() {
            assert!(Convert::from_profile(&good[..cut], false).is_none());
        }
        for i in 0..good.len() {
            for v in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = v;
                if let Some(c) = Convert::from_profile(&bad, false) {
                    c.apply(&mut [1, 2, 3, 4, 200, 100, 50, 25]);
                }
            }
        }
    }
}
