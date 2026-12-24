//! A shader for a rectangle in every form, and what it should paint.

use std::rc::Rc;

use mosaic_interp::Value;
use mosaic_shader::{Frame, Number, Pixel, Source};

use super::{compile, find, interpreter};

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 120;

pub struct Picture {
    pub pixel: Pixel,
    pub draws: Vec<Draw>,
}

pub struct Draw {
    pub numbers: Vec<[f32; 4]>,
    /// Red, green, blue and alpha of every pixel, premultiplied, from the left top. Nothing is painted where it is 0.
    pub expected: Vec<[f32; 4]>,
}

pub fn picture() -> Picture {
    let program = Rc::new(compile(include_str!("../pixel.mos")));
    let pixel = Pixel::new(&program, find(&program, "Aurora.pixel")).expect("it is one");
    let paint = find(&program, "paint");
    let mut runtime = interpreter(&program);
    let (low, high) = (0x2040_c0ff, 0xf0a0_3080);
    let (origin, scale, size) = ([20.0, 10.0], 1.5, [80.0, 64.0]);
    let frame = |opacity| Frame {
        pixels: [30.0, 15.0, 130.0, 100.0],
        origin,
        scale,
        opacity,
        size,
    };
    let draws = [
        (0, 7, 0xffff_ffff, 1.0),
        (1, -7, 0x8000_0005, 0.5),
        (1, 40, 0xa5a5_0f0f, 1.0),
        (2, 5, 0xffff_fffd, 0.75),
    ];
    let draws = draws.map(|(look, steps, mask, opacity)| {
        let frame = frame(opacity);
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
        assert_eq!(pixel.numbers(&frame, &values[1..]), None);
        let mut expected = Vec::new();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let [left, top, right, bottom] = frame.pixels;
                if x < left || x >= right || y < top || y >= bottom {
                    expected.push([0.0; 4]);
                    continue;
                }
                let pair = |x: f32, y: f32| {
                    Value::structure([Value::Float(x.into()), Value::Float(y.into())])
                };
                let mut args = [
                    pair((x - origin[0]) / scale, (y - origin[1]) / scale),
                    pair(size[0], size[1]),
                    Value::Float(time.into()),
                    Value::Color(low),
                    Value::Int(steps),
                    Value::case(look, []),
                    Value::Int(mask),
                    Value::Color(high),
                ];
                let color = match runtime.call(paint, &mut args) {
                    Ok(Value::Color(color)) => color,
                    Ok(_) => panic!("no color"),
                    Err(_) => 0xff00_ffff,
                };
                let part = |shift: u32| (color >> shift & 255) as f32 / 255.0;
                let alpha = part(0) * opacity;
                expected.push([part(24) * alpha, part(16) * alpha, part(8) * alpha, alpha]);
            }
        }
        Draw {
            numbers: pixel.numbers(&frame, &values).expect("they fit"),
            expected,
        }
    });
    Picture {
        pixel,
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
        assert!(painted > 8000);
        assert!(other <= 4, "{name}: {other} of {painted} pixels are wrong");
    }
}
