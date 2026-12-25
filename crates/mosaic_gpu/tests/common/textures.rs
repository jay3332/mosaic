//! Textures of the program among other views. Tests and browsers use this.

use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Gpu, Load, Target};
use mosaic_paint::{Affine, Color, IRect, Image, Layer, Painter, Pixmap, RRect, Rect, Renderer};

use super::common::{Difference, compare};

/// Larger than what goes into an atlas.
const PICTURE: (u32, u32) = (200, 150);
const SIZE: (u32, u32) = (320, 240);

/// What is on the texture. All sides differ, and parts of it can be seen through.
fn picture(p: &mut dyn Painter) {
    p.fill_rect(Rect::new(0.0, 0.0, 200.0, 40.0), Color::rgb(200, 40, 40));
    p.fill_rect(
        Rect::new(0.0, 40.0, 60.0, 110.0),
        Color::rgba(40, 180, 60, 128),
    );
    let round = RRect::uniform(Rect::new(80.0, 60.0, 90.0, 70.0), 30.0);
    p.fill_rrect(&round, &Color::rgb(40, 60, 220).into());
}

/// How something is painted at a place, with an opacity.
type Put<'a, P> = &'a dyn Fn(&mut P, Rect, f32);

type Scene<P> = (&'static str, fn(&mut P, Put<P>));

fn scenes<P: Painter>() -> Vec<Scene<P>> {
    vec![
        ("texture", |p, put| {
            put(p, Rect::new(10.0, 20.0, 200.0, 150.0), 1.0);
            // What comes later is in front.
            p.fill_rect(Rect::new(100.0, 100.0, 180.0, 30.0), Color::BLACK);
        }),
        ("texture in part, faded, of another size", |p, put| {
            put(p, Rect::new(-50.0, -30.0, 200.0, 150.0), 0.5);
            put(p, Rect::new(120.25, 90.5, 230.0, 180.0), 0.8);
        }),
        ("texture in clips", |p, put| {
            p.save();
            p.clip_rrect(&RRect::uniform(Rect::new(30.0, 30.0, 150.0, 120.0), 25.0));
            put(p, Rect::new(10.0, 20.0, 200.0, 150.0), 1.0);
            p.restore();
            put(p, Rect::new(200.0, 60.0, 100.0, 75.0), 1.0);
        }),
        ("texture turned", |p, put| {
            p.save();
            p.transform(&Affine::translate(120.0, 10.0));
            p.transform(&Affine::rotate(0.4));
            put(p, Rect::new(0.0, 0.0, 200.0, 150.0), 1.0);
            p.restore();
        }),
        ("texture in a layer", |p, put| {
            let mut layer = Layer::new(Rect::new(0.0, 0.0, 320.0, 240.0));
            layer.opacity = 0.6;
            p.push_layer(&layer);
            put(p, Rect::new(10.0, 20.0, 200.0, 150.0), 1.0);
            put(p, Rect::new(90.0, 60.0, 200.0, 150.0), 1.0);
            p.pop_layer();
        }),
        ("texture behind a blur", |p, put| {
            put(p, Rect::new(10.0, 20.0, 200.0, 150.0), 1.0);
            let glass = RRect::uniform(Rect::new(60.0, 50.0, 120.0, 90.0), 12.0);
            p.backdrop_blur(&glass, 5.0);
        }),
        ("nothing of a texture", |p, put| {
            put(p, Rect::new(10.0, 20.0, 200.0, 150.0), 0.0);
            put(p, Rect::new(10.0, 20.0, 0.0, 150.0), 1.0);
            put(p, Rect::new(500.0, 20.0, 200.0, 150.0), 1.0);
            put(p, Rect::new(f32::NAN, 20.0, 200.0, 150.0), 1.0);
        }),
    ]
}

/// Compares a scene with pictures of the software renderer: with a texture that was written, and one that was painted on.
/// Nothing after the last one.
pub fn scene(gpu: &Gpu, i: usize) -> Option<(&'static str, [Difference; 2])> {
    let software = |width, height, draw: &dyn Fn(&mut mosaic_paint::Canvas)| {
        let mut out = Pixmap::new(width, height);
        let all = out.bounds();
        draw(&mut Renderer::new().paint(&mut out, all));
        out
    };
    let name = scenes::<mosaic_paint::Canvas>().get(i)?.0;
    let image = Image::new(software(PICTURE.0, PICTURE.1, &|p| picture(p)));
    let right = software(SIZE.0, SIZE.1, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 320.0, 240.0), Color::WHITE);
        scenes()[i].1(p, &|p, rect, opacity| p.image(&image, rect, opacity));
    });
    let all = IRect::new(0, 0, PICTURE.0 as i32, PICTURE.1 as i32);
    let differences = [false, true].map(|painted| {
        let texture = gpu.with_renderer(|r| {
            let info = TextureInfo::new(PICTURE.0, PICTURE.1, Format::Rgba8);
            let texture = r.device().texture(&info);
            if painted {
                picture(&mut r.paint(PICTURE.0, PICTURE.1, all));
                r.finish(Target::Texture(texture), &[all], Load::Clear([0.0; 4]));
            } else {
                let pixels = image.pixmap().bytes();
                r.device().write_texture(texture, 0, all, pixels);
            }
            texture
        });
        let texture = texture.unwrap();
        let other = gpu.picture(SIZE.0, SIZE.1, |p| {
            p.fill_rect(Rect::new(0.0, 0.0, 320.0, 240.0), Color::WHITE);
            scenes()[i].1(p, &|p, rect, opacity| p.texture(texture, rect, opacity));
        });
        let error = gpu.with_renderer(|r| {
            r.device().free_texture(texture);
            assert_eq!(r.device().size(texture), None);
            r.device().check()
        });
        assert_eq!(error.unwrap(), None);
        compare(&right, &other.unwrap())
    });
    Some((name, differences))
}

/// Whether a scene is as it should be.
pub fn is_good(d: &Difference) -> bool {
    d.mean <= 0.5 && d.flat <= 4
}
