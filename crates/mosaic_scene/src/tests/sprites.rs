//! Many parts of one picture with one call.

use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_paint::{Image, Pixmap};

use super::{Call, World, view};
use crate::{Canvas, ImageRef, Picture, Point, Rect, Size, Sprite};

const SHEET: ImageRef = ImageRef(1);
const SIDE: u32 = 4;

/// The color of a pixel of the sheet, which has eight tiles in two rows. Each pixel has its own.
fn color(x: u32, y: u32) -> u32 {
    0xff00_0000 | (x * 8) << 16 | (y * 30) << 8 | (40 + (x / SIDE + y / SIDE * 4) * 20)
}

fn sheet() -> Picture {
    let (width, height) = (4 * SIDE, 2 * SIDE);
    let pixels = (0..width * height).map(|at| color(at % width, at / width));
    let pixels = Pixmap::from_pixels(width, height, pixels.collect());
    Picture::new(Image::new(pixels.unwrap()))
}

fn part(number: u32) -> Option<Rect> {
    let side = SIDE as f32;
    let (x, y) = ((number % 4) as f32, (number / 4) as f32);
    Some(Rect::new(x * side, y * side, side, side))
}

/// A window with only a drawing, in which the sheet is there.
fn drawn(scale: f32, draw: impl Fn(&mut Canvas<'_>) + 'static) -> World {
    let mut world = World::new(100.0, 100.0);
    world.resize(100.0, 100.0, scale);
    world.scene.set_backdrop(0xffff_ffff);
    world.host.images.insert(SHEET.0, sheet());
    world.host.draw = Some(Box::new(move |_, canvas, _| draw(canvas)));
    world.add(view(NodeKind::Canvas).size(100.0, 100.0));
    world.check();
    world
}

#[test]
fn as_single_pictures_in_clips() {
    let place = |n: u32| Rect::new((n % 5) as f32 * 12.0, (n / 5) as f32 * 12.0, 12.0, 12.0);
    // All of the sheet, so that no neighbors can be mixed in.
    let one = drawn(1.0, move |canvas| {
        for n in 0..20 {
            canvas.image(
                SHEET,
                Rect::new(place(n).origin.x, place(n).origin.y, 12.0, 6.0),
            );
        }
    });
    let many = drawn(1.0, move |canvas| {
        let list = (0..20)
            .map(|n| Sprite::new(Rect::new(place(n).origin.x, place(n).origin.y, 12.0, 6.0)));
        canvas.sprites(SHEET, list.collect(), true);
    });
    assert_eq!(one.pixels, many.pixels);
    // Parts at their own size, with what is around them cut off.
    let one = drawn(1.0, move |canvas| {
        for n in 0..20 {
            let (to, from) = (place(n).origin, part(n % 8).unwrap().origin);
            canvas.save();
            canvas.clip(Rect::new(to.x, to.y, 4.0, 4.0), 0.0);
            canvas.image(SHEET, Rect::new(to.x - from.x, to.y - from.y, 16.0, 8.0));
            canvas.restore();
        }
    });
    let many = drawn(1.0, move |canvas| {
        let list = (0..20).map(|n| Sprite {
            part: part(n % 8),
            ..Sprite::new(Rect::new(place(n).origin.x, place(n).origin.y, 4.0, 4.0))
        });
        canvas.sprites(SHEET, list.collect(), true);
    });
    assert_eq!(one.pixels, many.pixels);
}

#[test]
fn no_lines_between_tiles() {
    for (scale, smooth) in [(1.0, false), (1.0, true), (1.5, false), (2.0, true)] {
        for zoom in [2.7, 0.9, 0.31] {
            for quarter in 0..4u8 {
                let world = drawn(scale, move |canvas| {
                    canvas.translate(Point::new(-3.3, -2.9));
                    canvas.scale(zoom);
                    let tiles = (0..100 * 100u32).map(|n| Sprite {
                        part: part(2),
                        rotate: f32::from(quarter) * 90.0,
                        // Where two overlap or leave a gap, the color is another one.
                        opacity: 0.5,
                        tint: 0x0000_00ff,
                        ..Sprite::new(Rect::new(
                            (n % 100) as f32 * 4.0,
                            (n / 100) as f32 * 4.0,
                            4.0,
                            4.0,
                        ))
                    });
                    canvas.sprites(SHEET, tiles.collect(), smooth);
                });
                let first = world.pixels.get(0, 0);
                assert!((0x7f..=0x80).contains(&(first & 255)), "{first:x}");
                assert!(world.pixels.pixels().iter().all(|p| *p == first));
            }
        }
    }
}

#[test]
fn places_that_are_no_numbers() {
    let world = drawn(1.0, |canvas| {
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let list = odd.into_iter().flat_map(|odd| {
            [
                Rect::new(odd, 0.0, 10.0, 10.0),
                Rect::new(0.0, odd, 10.0, 10.0),
                Rect::new(0.0, 60.0, odd, 10.0),
                Rect::new(60.0, 0.0, 10.0, odd),
            ]
        });
        canvas.sprites(SHEET, list.map(Sprite::new).collect(), false);
        // What can't be turned by an angle stays as it is.
        canvas.sprites(
            SHEET,
            vec![Sprite {
                part: part(5),
                rotate: f32::NAN,
                ..Sprite::new(Rect::new(20.0, 20.0, 8.0, 8.0))
            }],
            false,
        );
    });
    for (x, y) in (0..100 * 100).map(|at| (at % 100, at / 100)) {
        let is = world.pixels.get(x, y);
        let is_there = (20..28).contains(&x) && (20..28).contains(&y);
        assert_eq!(is != 0xffff_ffff, is_there, "{x} {y}");
    }
}

#[test]
fn mirrored_and_turned() {
    let world = drawn(1.0, |canvas| {
        let at = |n: u32, mirrored, rotate| Sprite {
            part: part(5),
            mirrored,
            rotate,
            ..Sprite::new(Rect::new(n as f32 * 10.0, 20.0, 8.0, 8.0))
        };
        let turns = (0..4).map(|n| at(n, false, n as f32 * 90.0));
        let mirrored = (4..8).map(|n| at(n, true, n as f32 * 90.0 - 720.0));
        canvas.sprites(SHEET, turns.chain(mirrored).collect(), false);
    });
    for n in 0..8 {
        for (x, y) in (0..64).map(|at| (at % 8, at / 8)) {
            // Back to where it was before the turn, and before it was mirrored.
            let (mut from_x, mut from_y) = (x, y);
            for _ in 0..n % 4 {
                (from_x, from_y) = (from_y, 7 - from_x);
            }
            if n >= 4 {
                from_x = 7 - from_x;
            }
            let is = world.pixels.get((n * 10 + x) as i32, (20 + y) as i32);
            assert_eq!(is, color(4 + from_x / 2, 4 + from_y / 2), "{n}: {x} {y}");
        }
    }
}

#[test]
fn order_tint_opacity_and_clip() {
    let world = drawn(1.0, |canvas| {
        let white = |x: f32, tint| Sprite {
            part: part(0),
            tint,
            ..Sprite::new(Rect::new(x, 0.0, 20.0, 20.0))
        };
        canvas.save();
        canvas.clip(Rect::new(0.0, 0.0, 100.0, 10.0), 0.0);
        let list = vec![
            white(0.0, 0x0000_00ff),
            Sprite {
                opacity: 0.0,
                ..white(0.0, 0xffff_ffff)
            },
            white(40.0, 0xffff_ffff),
            white(50.0, 0x0000_00ff),
            // Nothing of the sheet, and no room for it.
            Sprite {
                part: Some(Rect::new(16.0, 0.0, 4.0, 4.0)),
                ..white(0.0, 0xffff_ffff)
            },
            Sprite::new(Rect::new(0.0, 0.0, 0.0, 9.0)),
            Sprite::new(Rect::new(f32::NAN, 0.0, 9.0, 9.0)),
        ];
        canvas.sprites(SHEET, list, false);
        canvas.restore();
    });
    let at = |x, y| world.pixels.get(x, y);
    assert_eq!([at(5, 5), at(55, 5)], [0xff00_0000; 2]);
    assert_eq!(at(40, 0), color(0, 0));
    assert_eq!([at(5, 15), at(30, 5), at(45, 12)], [0xffff_ffff; 3]);
}

#[test]
fn turned_by_any_angle() {
    // Only one color, so that it is known where there is one.
    let world = drawn(2.0, |canvas| {
        let list = vec![Sprite {
            part: part(0),
            rotate: 45.0,
            tint: 0x0000_00ff,
            ..Sprite::new(Rect::new(40.0, 40.0, 20.0, 20.0))
        }];
        canvas.sprites(SHEET, list, true);
    });
    let at = |x, y| world.pixels.get(x, y);
    // Its corners reach out of its rectangle, and those of the rectangle are free.
    assert_eq!([at(100, 100), at(100, 74), at(126, 100)], [0xff00_0000; 3]);
    assert_eq!([at(82, 82), at(118, 118), at(100, 68)], [0xffff_ffff; 3]);
}

#[test]
fn a_sheet_that_comes_later_or_needs_more_pixels() {
    let mut world = World::new(100.0, 100.0);
    world.scene.set_backdrop(0xffff_ffff);
    world.host.draw = Some(Box::new(|_, canvas, _| {
        canvas.scale(2.0);
        let list = vec![Sprite {
            part: part(1),
            ..Sprite::new(Rect::new(0.0, 0.0, 12.0, 12.0))
        }];
        canvas.sprites(SHEET, list, false);
    }));
    world.add(view(NodeKind::Canvas).size(100.0, 100.0));
    world.check();
    assert_eq!(world.pixels.get(1, 1), 0xffff_ffff);
    let drawing = Picture {
        drawing: Some(Vec::new().into()),
        ..sheet()
    };
    world.host.take();
    world.scene.set_image(SHEET, Some(drawing.clone()));
    world.check();
    assert_eq!(world.pixels.get(1, 1), color(4, 0));
    let calls = world.host.take();
    let larger = |call: &Call| matches!(call, Call::Larger(SHEET, 96, 48));
    assert!(calls.iter().any(larger));
    // Another color shows that these are the pixels that are painted then.
    let mut pixels = Pixmap::new(96, 48);
    pixels.pixels_mut().fill(0xff12_3456);
    let with_larger = Picture {
        larger: Some(Rc::new(Image::new(pixels))),
        ..drawing
    };
    assert_eq!(with_larger.size, Size::new(16.0, 8.0));
    world.scene.set_image(SHEET, Some(with_larger));
    world.check();
    assert_eq!(world.pixels.get(1, 1), 0xff12_3456);
}
