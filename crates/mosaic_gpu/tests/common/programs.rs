//! Functions of `programs.mos` for pixels, and scenes with them. They need nothing that makes shaders, so that they work in browsers too.

use mosaic_paint::{
    Affine, Backdrop, Blend, Color, Computed, Image, Layer, Numbers, Painter, PixelShader, Pixmap,
    Point, RRect, Rect, Reference as Asked, Sampled,
};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 240;

/// A function in both forms.
pub struct Function {
    pub key: u64,
    pub glsl: [String; 2],
    pub metal: String,
    /// For Vulkan, or nothing.
    pub spirv: [Vec<u32>; 2],
    pub is_effect: bool,
    pub values: Vec<f32>,
    pub reference: Reference,
    pub pictures: Option<Pictures>,
}

/// The pictures of `Pictured`.
pub struct Pictures {
    heights: Numbers,
    colors: Image,
}

impl Pictures {
    /// Those for a shader, if it reads any.
    pub fn of(fragment: &str) -> Option<Self> {
        if !fragment.contains("mo_load(") {
            return None;
        }
        let heights = (0..11 * 7).map(|i| (i * i % 17) as f32 / 10.0 - 0.4);
        let colors = (0..9 * 5 * 4).map(|i| (i * 37 % 256) as u8);
        Some(Self {
            heights: Numbers::new(11, heights.collect())?,
            colors: Image::new(Pixmap::from_straight(9, 5, &colors.collect::<Vec<_>>())?),
        })
    }
}

pub type Reference = fn(Point, Rect, &Backdrop) -> Color;

impl Function {
    pub fn paint(&self, p: &mut dyn Painter, rect: Rect) {
        self.paint_faint(p, rect, 1.0);
    }

    pub fn paint_faint(&self, p: &mut dyn Painter, rect: Rect, opacity: f32) {
        let [vertex, fragment] = &self.glsl;
        let reference = |at: Point, behind: &Backdrop| (self.reference)(at, rect, behind);
        let mut computed = Computed::new(rect, Asked::Shared(&reference));
        computed.shader = Some(PixelShader {
            key: self.key,
            glsl: [vertex, fragment],
            metal: &self.metal,
            spirv: [&self.spirv[0], &self.spirv[1]],
            runner: &mosaic_gpu::SHADERS,
        });
        computed.values = &self.values;
        let pictures = self
            .pictures
            .as_ref()
            .map(|all| [Sampled::Numbers(&all.heights), Sampled::Colors(&all.colors)]);
        computed.pictures = pictures.as_ref().map_or(&[], |all| all);
        computed.is_effect = self.is_effect;
        computed.opacity = opacity;
        p.computed(&computed);
    }
}

pub const BLUE: u8 = 40;

fn places(at: Point, rect: Rect, _: &Backdrop) -> Color {
    let part = |v: f32, size: f32| (v / size * 255.0).round() as u8;
    Color::rgba(
        part(at.x, rect.width()),
        part(at.y, rect.height()),
        BLUE,
        200,
    )
}

fn stops(at: Point, rect: Rect, _: &Backdrop) -> Color {
    if at.x < rect.width() / 2.0 {
        Color::hex(0x2080_c0ff)
    } else {
        Color::hex(0xff00_ffff)
    }
}

fn mirror(at: Point, rect: Rect, behind: &Backdrop) -> Color {
    if at.x < 10.0 {
        return Color::CLEAR;
    }
    let color = behind.at(Point::new(at.x, rect.height() - at.y));
    Color::rgba(color.g, color.b, color.r, color.a)
}

fn larger(at: Point, _: Rect, behind: &Backdrop) -> Color {
    behind.at(Point::new(at.x / 3.0, at.y / 3.0))
}

fn pictured(at: Point, rect: Rect, seen: &Backdrop) -> Color {
    let (heights, colors) = (seen.picture(0), seen.picture(1));
    let x = at.x / rect.width() * 1.17 - 0.11;
    let y = at.y / rect.height() * 1.17 - 0.11;
    let smooth = at.x < rect.width() / 2.0;
    if at.y < 20.0 {
        return heights.at(x, y * 3.0, smooth);
    }
    colors.at(x + heights.value(x, y, smooth) * 0.1, y, smooth)
}

/// Names in the source, and the functions in Rust.
pub const FUNCTIONS: [(&str, Reference); 5] = [
    ("Places.pixel", places),
    ("stops", stops),
    ("mirror", mirror),
    ("larger", larger),
    ("Pictured.pixel", pictured),
];

/// The functions with the texts in `programs.glsl`, in the same order.
pub fn functions() -> Vec<Function> {
    let mut parts = include_str!("../programs.glsl").split("//! ").skip(1);
    let mut all = Vec::new();
    for (i, (_, reference)) in FUNCTIONS.iter().enumerate() {
        let mut part = || {
            let part = parts.next().unwrap_or_default();
            part.split_once('\n').unwrap_or_default()
        };
        let (head, vertex) = part();
        let (_, fragment) = part();
        all.push(Function {
            key: i as u64 + 1,
            glsl: [vertex.into(), fragment.into()],
            metal: String::new(),
            spirv: Default::default(),
            is_effect: fragment.contains("t0"),
            // After the name.
            values: head
                .split(' ')
                .skip(1)
                .filter_map(|v| v.parse().ok())
                .collect(),
            reference: *reference,
            pictures: Pictures::of(fragment),
        });
    }
    all
}

/// What `functions` reads.
pub fn text(functions: &[Function]) -> String {
    let mut out = String::from("// Made by `programs.rs` from `programs.mos`, for browsers.\n");
    for ((name, _), function) in FUNCTIONS.iter().zip(functions) {
        let [vertex, fragment] = &function.glsl;
        let values: Vec<_> = function.values.iter().map(|v| format!(" {v}")).collect();
        out += &format!(
            "//! {name}{}\n{vertex}//! pixels\n{fragment}",
            values.concat()
        );
    }
    out
}

pub fn background(p: &mut dyn Painter) {
    p.fill_rect(
        Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Color::WHITE,
    );
    for i in 0..20 {
        let i = i as f32;
        let color = Color::rgb(
            (i * 12.0) as u8,
            200 - (i * 9.0) as u8,
            (i * 71.0 % 255.0) as u8,
        );
        p.fill_rect(Rect::new(i * 16.0, i * 5.0, 9.0, 150.0), color);
        let dot = RRect::circle(Point::new(i * 17.0, 235.0 - i * 9.0), 8.0);
        p.fill_rrect(&dot, &Color { a: 180, ..color }.into());
    }
}

type Draw<'a> = Box<dyn Fn(&mut dyn Painter) + 'a>;

/// Pictures in which functions paint between other things.
pub fn scenes(functions: &[Function]) -> Vec<(&'static str, Draw<'_>)> {
    let [places, stops, mirror, larger, pictured] = functions else {
        return Vec::new();
    };
    let large = Rect::new(30.0, 20.0, 200.0, 150.0);
    let turned = Affine::rotate(17.0).around(Point::new(160.0, 120.0));
    let round = RRect::uniform(Rect::new(60.0, 40.0, 180.0, 130.0), 45.0);
    let half = |blend, opacity| Layer {
        opacity,
        blend,
        ..Layer::new(Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32))
    };
    let scenes: Vec<(&'static str, Draw)> = vec![
        ("plain", Box::new(move |p| places.paint(p, large))),
        ("magenta", Box::new(move |p| stops.paint(p, large))),
        (
            "scaled",
            Box::new(move |p| {
                p.transform(&Affine::scale(1.5, 1.25));
                places.paint(p, Rect::new(10.3, 20.7, 140.0, 90.0));
            }),
        ),
        (
            "turned",
            Box::new(move |p| {
                p.transform(&turned);
                places.paint(p, large);
            }),
        ),
        (
            "skewed",
            Box::new(move |p| {
                p.transform(&Affine {
                    c: 0.9,
                    ..Affine::IDENTITY
                });
                places.paint(p, Rect::new(-20.0, 30.0, 150.0, 140.0));
            }),
        ),
        (
            "clipped",
            Box::new(move |p| {
                p.clip_rrect(&round);
                places.paint(p, large);
            }),
        ),
        (
            "cut",
            Box::new(move |p| places.paint(p, Rect::new(-50.0, -70.0, 900.0, 200.0))),
        ),
        (
            "faded",
            Box::new(move |p| {
                p.push_layer(&half(Blend::Normal, 0.4));
                places.paint(p, large);
                stops.paint(p, Rect::new(100.0, 60.0, 200.0, 150.0));
                p.pop_layer();
            }),
        ),
        (
            "multiplied",
            Box::new(move |p| {
                p.push_layer(&half(Blend::Multiply, 1.0));
                places.paint(p, large);
                p.pop_layer();
            }),
        ),
        (
            "faint",
            Box::new(move |p| {
                p.clip_rrect(&round);
                places.paint_faint(p, large, 0.3);
                stops.paint_faint(p, Rect::new(100.0, 60.0, 200.0, 150.0), 0.7);
            }),
        ),
        ("pictures", Box::new(move |p| pictured.paint(p, large))),
        (
            "pictures_turned",
            Box::new(move |p| {
                p.transform(&turned);
                pictured.paint_faint(p, large, 0.8);
                pictured.paint(p, Rect::new(5.0, 180.0, 60.0, 40.0));
            }),
        ),
        ("mirror", Box::new(move |p| mirror.paint(p, large))),
        (
            "mirror_faint",
            Box::new(move |p| {
                p.transform(&turned);
                mirror.paint_faint(p, large, 0.6);
            }),
        ),
        (
            "mirror_turned",
            Box::new(move |p| {
                p.transform(&turned);
                mirror.paint(p, large);
            }),
        ),
        (
            "mirror_clipped",
            Box::new(move |p| {
                p.clip_rrect(&round);
                mirror.paint(p, large);
            }),
        ),
        (
            "mirror_cut",
            Box::new(move |p| {
                p.transform(&Affine::scale(1.3, 1.3));
                mirror.paint(p, Rect::new(-50.0, 40.0, 150.0, 400.0));
            }),
        ),
        ("larger", Box::new(move |p| larger.paint(p, large))),
        // Each sees the one before, also through a blur, and where nothing was painted.
        (
            "chain",
            Box::new(move |p| {
                places.paint(p, Rect::new(40.0, 30.0, 100.0, 100.0));
                mirror.paint(p, large);
                larger.paint(p, Rect::new(100.0, 50.0, 150.0, 150.0));
                p.backdrop_blur(
                    &RRect::uniform(Rect::new(20.0, 90.0, 250.0, 60.0), 9.0),
                    5.0,
                );
                mirror.paint(p, Rect::new(150.0, 5.0, 100.0, 200.0));
            }),
        ),
        (
            "in_a_layer",
            Box::new(move |p| {
                p.push_layer(&half(Blend::Normal, 0.7));
                places.paint(p, Rect::new(60.0, 50.0, 100.0, 100.0));
                mirror.paint(p, large);
                p.pop_layer();
            }),
        ),
    ];
    scenes
        .into_iter()
        .map(|(name, draw)| (name, in_between(draw)))
        .collect()
}

/// With other things before and after it.
fn in_between(draw: Draw<'_>) -> Draw<'_> {
    Box::new(move |p| {
        background(p);
        p.save();
        draw(p);
        p.restore();
        p.fill_rect(Rect::new(110.0, 100.0, 40.0, 8.0), Color::BLACK);
    })
}
