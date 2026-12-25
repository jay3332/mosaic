//! A shader for a rectangle in every form, and what it should paint.

use std::rc::Rc;

use mosaic_interp::Value;
use mosaic_shader::{Backdrop, Frame, Number, OnStop, Pixel, Source, Stop};

use super::effect::effects;
use super::{compile, find, interpreter};

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 120;

pub struct Picture {
    pub name: &'static str,
    pub pixel: Pixel,
    /// What is behind an effect.
    pub behind: Option<Texture>,
    pub draws: Vec<Draw>,
}

/// Pixels with four bytes, premultiplied, from the left top.
pub struct Texture {
    pub width: usize,
    pub height: usize,
    pub bytes: Vec<u8>,
}

pub struct Draw {
    pub numbers: Vec<[f32; 4]>,
    /// Red, green, blue and alpha of every pixel, premultiplied, from the left top. Nothing is painted where it is 0.
    pub expected: Vec<[f32; 4]>,
    /// The number for a `panic`, if pixels stand for squares and have such numbers.
    stops: Option<u32>,
}

pub fn pictures() -> Vec<Picture> {
    let mut all = vec![parameters()];
    all.extend(["Waves.pixel", "same", "larger"].map(effect));
    all
}

fn parameters() -> Picture {
    let program = Rc::new(compile(include_str!("../pixel.mos")));
    let pixel =
        Pixel::new(&program, find(&program, "Aurora.pixel"), OnStop::Magenta).expect("it is one");
    let clear = Pixel::new(&program, find(&program, "Aurora.pixel"), OnStop::Clear);
    assert_ne!(clear.expect("it is one").metal, pixel.metal);
    let paint = find(&program, "paint");
    let mut runtime = interpreter(&program);
    let (low, high) = (0x2040_c0ff, 0xf0a0_3080);
    let (origin, scale, size) = ([20.0, 10.0], 1.5, [80.0, 64.0]);
    let area = [30.0, 15.0, 130.0, 100.0];
    let to_view = |left, top| {
        let place = |at: f32, i: usize| (at - origin[i]) / scale;
        [
            1.0 / scale,
            0.0,
            0.0,
            1.0 / scale,
            place(left, 0),
            place(top, 1),
        ]
    };
    let painted = Frame {
        pixels: area,
        to_view: to_view(0.0, 0.0),
        size,
        step: 1.0,
        last: [1e9; 2],
        behind: None,
    };
    let (width, height) = (area[2] - area[0], area[3] - area[1]);
    let looking = Frame {
        pixels: [0.0, 0.0, (width / 8.0).ceil(), (height / 8.0).ceil()],
        to_view: to_view(area[0], area[1]),
        step: 8.0,
        last: [width - 0.5, height - 0.5],
        ..painted
    };
    let number = (0..1000).find(|n| {
        pixel
            .stop(*n)
            .is_some_and(|s| s.reason == Stop::Panic && s.message.is_some())
    });
    let draws = [
        (0, 7, 0xffff_ffff, painted),
        (1, -7, 0x8000_0005, painted),
        (1, 40, 0xa5a5_0f0f, painted),
        (2, 5, 0xffff_fff7, painted),
        (2, 5, 0xffff_fff7, looking),
    ];
    let draws = draws.map(|(look, steps, mask, frame)| {
        let is_looking = frame.step > 1.0;
        let time = 1234.0;
        let values: Vec<_> = pixel
            .inputs
            .iter()
            .map(|input| match input.source {
                Source::Token(_) => Number::Color(high),
                Source::Cell(comp, cell) => match program.comps[comp].cells[cell].name.as_str() {
                    "time" => Number::Float(time),
                    "low" => Number::Color(low),
                    "steps" => Number::Int(steps),
                    "style" => Number::Case(look),
                    "mask" => Number::Int(mask),
                    other => panic!("nobody reads {other}"),
                },
            })
            .collect();
        assert_eq!(values.len(), 6);
        assert_eq!(pixel.values(&values[1..]), None);
        let values = pixel.values(&values).expect("they fit");
        // The color for the middle of a pixel, if there is one.
        let mut color = |x: f32, y: f32| {
            let pair =
                |x: f32, y: f32| Value::structure([Value::Float(x.into()), Value::Float(y.into())]);
            let m = frame.to_view;
            let at = |v: f32, k: f32, by: f32, most: f32| (v * k + by).clamp(0.0, most);
            let mut args = [
                pair(at(x, m[0], m[4], size[0]), at(y, m[3], m[5], size[1])),
                pair(size[0], size[1]),
                Value::Float(time.into()),
                Value::Color(low),
                Value::Int(steps),
                Value::case(look, []),
                Value::Int(mask),
                Value::Color(high),
            ];
            match runtime.call(paint, &mut args) {
                Ok(Value::Color(color)) => Some(color),
                Ok(_) => panic!("no color"),
                Err(_) => None,
            }
        };
        let mut expected = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let [left, top, right, bottom] = frame.pixels;
                if x < left || x >= right || y < top || y >= bottom {
                    expected.push([0.0; 4]);
                    continue;
                }
                let part = |color: u32, shift: u32| (color >> shift & 255) as f32 / 255.0;
                if is_looking {
                    let inside = (0..64).map(|i| {
                        let (i, j) = ((i % 8) as f32, (i / 8) as f32);
                        ((x - 0.5) * 8.0 + i + 0.5, (y - 0.5) * 8.0 + j + 0.5)
                    });
                    let mut inside =
                        inside.filter(|(x, y)| *x <= frame.last[0] && *y <= frame.last[1]);
                    let stops = inside.any(|(x, y)| color(x, y).is_none());
                    let number = if stops { number.unwrap() } else { 0 };
                    expected.push([24, 16, 8, 0].map(|shift| part(number, shift)));
                    continue;
                }
                let color = color(x, y).unwrap_or(0xff00_ffff);
                let alpha = part(color, 0);
                expected.push([
                    part(color, 24) * alpha,
                    part(color, 16) * alpha,
                    part(color, 8) * alpha,
                    alpha,
                ]);
            }
        }
        Draw {
            numbers: pixel.numbers(&frame, &[], &values),
            expected,
            stops: number.filter(|_| is_looking),
        }
    });
    Picture {
        name: "parameters",
        pixel,
        behind: None,
        draws: draws.into(),
    }
}

/// The texels of the texture that belong to what is behind: the first and the last in both directions.
const TEXELS: [f32; 4] = [3.0, 2.0, 46.0, 39.0];

fn texture() -> Texture {
    let (width, height) = (50, 44);
    let mut bytes = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let [left, top, right, bottom] = TEXELS.map(|v| v as usize);
            if x < left || y < top || x > right || y > bottom {
                // Nobody should see these.
                bytes.extend([255, 0, 255, 255]);
                continue;
            }
            let alpha = match x {
                0..9 => 0,
                9..20 => 255,
                _ => (x * 31 + y * 17) % 256,
            };
            let part = |n: usize| ((x * n + y * 7) % (alpha + 1)) as u8;
            bytes.extend([part(5), part(11), part(23), alpha as u8]);
        }
    }
    Texture {
        width,
        height,
        bytes,
    }
}

impl Texture {
    /// The color for a position in the texture, mixed from the four nearest texels.
    fn at(&self, x: f32, y: f32) -> u32 {
        let near = |v: f32, i: usize| {
            let v = (v - 0.5).clamp(TEXELS[i], TEXELS[i + 2]);
            let v = (v * 256.0 + 0.5).floor() / 256.0;
            let after = (v.floor() + 1.0).min(TEXELS[i + 2]);
            (v.floor() as usize, after as usize, v - v.floor())
        };
        let ((left, right, across), (top, bottom, down)) = (near(x, 0), near(y, 1));
        let channel = |i: usize| {
            let texel = |x: usize, y: usize| f32::from(self.bytes[(y * self.width + x) * 4 + i]);
            let row = |y| texel(left, y) * (1.0 - across) + texel(right, y) * across;
            row(top) * (1.0 - down) + row(bottom) * down
        };
        let alpha = channel(3);
        if alpha.round() == 0.0 {
            return 0;
        }
        let bytes = [0, 1, 2].map(|i| (channel(i) / alpha * 255.0).round().min(255.0) as u8);
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], alpha.round() as u8])
    }
}

/// An effect of `effect.mos`, in a view that is turned.
fn effect(name: &'static str) -> Picture {
    let program = Rc::new(effects());
    let pixel = Pixel::new(&program, find(&program, name), OnStop::Clear).expect("it is one");
    let [moved, tint] = ["moved", "tint"].map(|name| find(&program, name));
    let mut runtime = interpreter(&program);
    let (time, wave) = (0.75, 6.0);
    let values: Vec<_> = pixel
        .inputs
        .iter()
        .map(|input| match input.source {
            Source::Cell(comp, cell) => match program.comps[comp].cells[cell].name.as_str() {
                "time" => Number::Float(time),
                "height" => Number::Float(wave),
                other => panic!("nobody reads {other}"),
            },
            Source::Token(_) => panic!("nobody reads tokens"),
        })
        .collect();
    let values = pixel.values(&values).expect("they fit");
    let size = [60.0_f32, 50.0];
    let (sin, cos) = 0.3_f32.sin_cos();
    let frame = |scale: f32| Frame {
        pixels: [10.0, 5.0, 140.0, 115.0],
        to_view: [
            cos / scale,
            -sin / scale,
            sin / scale,
            cos / scale,
            -12.0,
            4.0,
        ],
        size,
        step: 1.0,
        last: [1e9; 2],
        behind: Some(Backdrop {
            to_texture: [0.7, 0.1, -0.1, 0.7, 6.5, 1.25],
            texels: TEXELS,
        }),
    };
    let texture = texture();
    let draws = [1.6, 0.9].map(|scale| {
        let frame = frame(scale);
        let map =
            |m: [f32; 6], x: f32, y: f32| (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]);
        let mut color = |x: f32, y: f32| {
            let (x, y) = map(frame.to_view, x, y);
            let (x, y) = (x.clamp(0.0, size[0]), y.clamp(0.0, size[1]));
            let behind = |x, y| {
                let (x, y) = map(frame.behind.unwrap().to_texture, x, y);
                texture.at(x, y)
            };
            let pair =
                |x: f32, y: f32| Value::structure([Value::Float(x.into()), Value::Float(y.into())]);
            match name {
                "same" => behind(x, y),
                "larger" => behind(x / 2.0, y / 2.0),
                _ => {
                    let float = |v: f64| Value::Float(v);
                    let mut args = [pair(x, y), float(time.into()), float(wave.into())];
                    let place = runtime.call(moved, &mut args).expect("it doesn't stop");
                    let Value::Struct(place) = place else {
                        panic!("no point");
                    };
                    let place = [0, 1].map(|i| match place.as_slice()[i] {
                        Value::Float(v) => v as f32,
                        _ => panic!("no number"),
                    });
                    let color = Value::Color(behind(place[0], place[1]));
                    match runtime.call(tint, &mut [pair(x, y), pair(size[0], size[1]), color]) {
                        Ok(Value::Color(color)) => color,
                        _ => panic!("no color"),
                    }
                }
            }
        };
        let mut expected = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let [left, top, right, bottom] = frame.pixels;
                if x < left || x >= right || y < top || y >= bottom {
                    expected.push([0.0; 4]);
                    continue;
                }
                let [r, g, b, a] = color(x, y).to_be_bytes().map(|v| f32::from(v) / 255.0);
                expected.push([r * a, g * a, b * a, a]);
            }
        }
        Draw {
            numbers: pixel.numbers(&frame, &[], &values),
            expected,
            stops: None,
        }
    });
    Picture {
        name,
        pixel,
        behind: Some(texture),
        draws: draws.into(),
    }
}

impl Draw {
    /// Compares pixels of a target with 8 bits per channel. The sine is the graphics card's, so a pixel at an edge between two steps can be
    /// on the other side: at most a few.
    pub fn compare(&self, name: &str, found: &[u8]) {
        assert_eq!(found.len(), WIDTH * HEIGHT * 4);
        let (mut other, mut painted) = (0, 0);
        for (expected, found) in self.expected.iter().zip(found.chunks(4)) {
            painted += usize::from(expected[3] > 0.0);
            let near = |(e, f): (&f32, &u8)| (e * 255.0 - f32::from(*f)).abs() < 1.6;
            other += usize::from(!expected.iter().zip(found).all(near));
        }
        if let Some(number) = self.stops {
            let is_it = |p: &&[u8]| u32::from_be_bytes([p[0], p[1], p[2], p[3]]) == number;
            let count = found.chunks(4).filter(is_it).count();
            assert!(
                count > 10 && count.abs_diff(painted) <= 4,
                "{name}: {count} of {painted} stops"
            );
            return;
        }
        assert!(painted > 8000);
        assert!(other <= 4, "{name}: {other} of {painted} pixels are wrong");
    }
}
