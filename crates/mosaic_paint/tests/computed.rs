//! Pictures that functions compute, and effects.

mod orders;

use mosaic_paint::{
    Affine, Backdrop, Color, Computed, IRect, Layer, Painter, ParallelRenderer, Pixmap, Point,
    RRect, Rect, Reference, Renderer,
};

const SIZE: u32 = 200;

fn paint(draw: &(dyn Fn(&mut dyn Painter) + Sync)) -> Pixmap {
    let mut pixmap = Pixmap::new(SIZE, SIZE);
    let area = pixmap.bounds();
    orders::paint(&mut Renderer::new(), &mut pixmap, area, |p| draw(p));
    pixmap
}

/// Something to look through, with a different color almost everywhere.
fn background(p: &mut dyn Painter) {
    for y in 0..20 {
        for x in 0..20 {
            let rect = Rect::new(x as f32 * 10.0, y as f32 * 10.0, 10.0, 10.0);
            let color = Color::rgb((x * 12) as u8, (y * 12) as u8, (x * y % 7 * 40) as u8);
            p.fill_rect(rect, color);
        }
    }
}

fn computed<'a>(
    rect: Rect,
    is_effect: bool,
    reference: &'a (dyn Fn(Point, &Backdrop) -> Color + Sync),
) -> Computed<'a> {
    let mut computed = Computed::new(rect, Reference::Shared(reference));
    computed.is_effect = is_effect;
    computed
}

/// Where a pixel is, as a color.
fn place(p: Point, _: &Backdrop) -> Color {
    Color::rgb(p.x as u8, p.y as u8, 7)
}

#[test]
fn functions_get_the_middle_of_pixels() {
    let pixmap = paint(&|p| {
        p.transform(&Affine::scale(2.0, 2.0));
        p.computed(&computed(
            Rect::new(10.0, 20.0, 50.0, 30.0),
            false,
            &|p, behind| {
                assert_eq!(behind.at(p), Color::CLEAR);
                assert_eq!((p.x * 4.0 % 2.0, p.y * 4.0 % 2.0), (1.0, 1.0));
                place(p, behind)
            },
        ));
    });
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let expected = if (20..120).contains(&x) && (40..100).contains(&y) {
                Color::rgb(((x - 20) / 2) as u8, ((y - 40) / 2) as u8, 7).premultiplied()
            } else {
                0
            };
            assert_eq!(pixmap.get(x, y), expected, "{x} {y}");
        }
    }
}

/// An effect that changes nothing can't be seen, wherever the pixels are.
#[test]
fn an_effect_sees_what_is_behind() {
    let expected = paint(&background);
    let transforms = [
        Affine::IDENTITY,
        Affine::scale(1.5, 1.5),
        Affine::rotate(90.0).around(Point::new(100.0, 100.0)),
        Affine::translate(-60.0, 90.0),
    ];
    for m in transforms {
        let found = paint(&|p| {
            background(p);
            p.transform(&m);
            let rect = Rect::new(20.0, 30.0, 90.0, 70.0);
            p.computed(&computed(rect, true, &|p, behind| behind.at(p)));
        });
        assert!(found.pixels() == expected.pixels(), "{m:?}");
    }
}

#[test]
fn an_effect_takes_the_place_of_what_is_behind() {
    let pixmap = paint(&|p| {
        background(p);
        p.save();
        p.clip_rrect(&Rect::new(0.0, 0.0, 200.0, 60.0).into());
        // A mirror, with a hole.
        p.computed(&computed(
            Rect::new(50.0, 20.0, 100.0, 80.0),
            true,
            &|p, behind| {
                if p.x < 10.0 {
                    return Color::CLEAR;
                }
                behind.at(Point::new(100.0 - p.x, p.y))
            },
        ));
        p.restore();
    });
    let before = paint(&background);
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let expected = match (x, y) {
                (50..60, 20..60) => 0,
                (60..150, 20..60) => before.get(199 - x, y),
                _ => before.get(x, y),
            };
            assert_eq!(pixmap.get(x, y), expected, "{x} {y}");
        }
    }
}

/// Positions between pixels mix them, and those outside get the outermost ones.
#[test]
fn a_backdrop_mixes_pixels() {
    paint(&|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 10.0, 200.0), Color::rgb(200, 0, 0));
        p.fill_rect(Rect::new(10.0, 0.0, 10.0, 200.0), Color::rgb(0, 100, 0));
        let rect = Rect::new(5.0, 0.0, 10.0, 10.0);
        p.computed(&computed(rect, true, &|_, behind| {
            let at = |x: f32| behind.at(Point::new(x, 5.0));
            assert_eq!(at(4.5), Color::rgb(200, 0, 0));
            assert_eq!(at(5.0), Color::rgb(100, 50, 0));
            assert_eq!(at(5.25), Color::rgb(50, 75, 0));
            assert_eq!(at(5.5), Color::rgb(0, 100, 0));
            assert_eq!(at(-1e30), Color::rgb(200, 0, 0));
            assert_eq!(at(f32::INFINITY), Color::rgb(0, 100, 0));
            at(f32::NAN)
        }));
    });
}

fn scene(p: &mut dyn Painter) {
    background(p);
    p.save();
    p.transform(&Affine::rotate(12.0).around(Point::new(100.0, 100.0)));
    p.clip_rrect(&RRect::uniform(Rect::new(30.0, 30.0, 140.0, 140.0), 40.0));
    p.computed(&computed(
        Rect::new(20.0, 40.0, 130.0, 100.0),
        false,
        &|p, behind| Color {
            a: 150,
            ..place(p, behind)
        },
    ));
    p.restore();
    p.push_layer(&Layer {
        opacity: 0.6,
        ..Layer::new(Rect::new(0.0, 0.0, 200.0, 200.0))
    });
    p.fill_rect(Rect::new(90.0, 20.0, 60.0, 160.0), Color::rgb(250, 250, 0));
    p.pop_layer();
}

#[test]
fn threads_and_parts_give_the_same() {
    let with_effect = |p: &mut dyn Painter| {
        scene(p);
        p.transform(&Affine::rotate(-20.0).around(Point::new(100.0, 100.0)));
        p.computed(&computed(
            Rect::new(10.0, 15.0, 180.0, 170.0),
            true,
            &|p, behind| behind.at(Point::new(p.x + (p.y * 0.1).sin() * 9.0, p.y)),
        ));
    };
    for draw in [
        &scene as &(dyn Fn(&mut dyn Painter) + Sync),
        &with_effect as _,
    ] {
        let expected = paint(draw);
        for threads in [1, 2, 5] {
            let mut found = Pixmap::new(SIZE, SIZE);
            let area = found.bounds();
            ParallelRenderer::new(threads).paint(&mut found, area, draw);
            assert!(found.pixels() == expected.pixels(), "{threads}");
            let mut window = orders::Window::new(&Pixmap::new(SIZE, SIZE));
            ParallelRenderer::new(threads).paint(window.target(), area, draw);
            let found = window.pixmap();
            assert!(found.pixels() == expected.pixels(), "{threads}, blue first");
        }
    }
    // Without an effect, a part is the same as the whole.
    let expected = paint(&scene);
    let mut found = Pixmap::new(SIZE, SIZE);
    let mut renderer = Renderer::new();
    for area in [
        IRect::new(0, 0, 77, 200),
        IRect::new(77, 0, 123, 51),
        IRect::new(77, 51, 123, 149),
    ] {
        scene(&mut renderer.paint(&mut found, area));
    }
    assert!(found.pixels() == expected.pixels());
}

#[test]
fn odd_numbers_paint_something_or_nothing() {
    let odd = [0.0, -5.0, 1e-30, 1e20, f32::NAN, f32::INFINITY];
    paint(&|p| {
        for (x, size) in odd.iter().flat_map(|x| odd.map(|size| (*x, size))) {
            for is_effect in [true, false] {
                let color = |p, behind: &Backdrop| behind.at(p);
                p.computed(&computed(Rect::new(x, 5.0, size, 20.0), is_effect, &color));
                p.save();
                p.transform(&Affine::scale(size, x));
                p.computed(&computed(Rect::new(1.0, 1.0, 9.0, 9.0), is_effect, &color));
                p.restore();
            }
        }
    });
}

/// With an opacity, there is as much of it as in a layer. Of an effect a part of what is behind stays, which no layer can do.
#[test]
fn an_opacity_leaves_something_of_what_is_behind() {
    let rect = Rect::new(20.0, 30.0, 90.0, 70.0);
    let faint = |is_effect: bool, opacity: f32| {
        paint(&|p| {
            background(p);
            let color = |_: Point, _: &Backdrop| Color::rgba(200, 100, 0, 128);
            let mut faint = computed(rect, is_effect, &color);
            faint.opacity = opacity;
            p.computed(&faint);
        })
    };
    let before = paint(&background);
    let in_a_layer = paint(&|p| {
        background(p);
        p.push_layer(&Layer {
            opacity: 0.4,
            ..Layer::new(rect)
        });
        p.computed(&computed(rect, false, &|_, _| {
            Color::rgba(200, 100, 0, 128)
        }));
        p.pop_layer();
    });
    let color = Color::rgba(200, 100, 0, 128).premultiplied().to_le_bytes();
    let (plain, effect) = (faint(false, 0.4), faint(true, 0.4));
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let old = before.get(x, y).to_le_bytes().map(f32::from);
            let inside = (20..110).contains(&x) && (30..100).contains(&y);
            let part = if inside { 0.4 } else { 0.0 };
            for i in 0..4 {
                let channel = |p: &Pixmap| f32::from(p.get(x, y).to_le_bytes()[i]);
                assert!((channel(&plain) - channel(&in_a_layer)).abs() <= 1.0);
                let expected = old[i] * (1.0 - part) + f32::from(color[i]) * part;
                assert!((channel(&effect) - expected).abs() <= 1.0, "{x} {y}");
            }
        }
    }
    for is_effect in [false, true] {
        assert!(faint(is_effect, 0.0).pixels() == before.pixels());
        assert!(faint(is_effect, f32::NAN).pixels() == before.pixels());
    }
}

/// A function that only one thread can ask is asked for the same colors.
#[test]
fn one_thread_can_ask_alone() {
    let asked = std::cell::Cell::new(0);
    let own = |p: Point, behind: &Backdrop| {
        asked.set(asked.get() + 1);
        behind.at(Point::new(p.y, p.x))
    };
    let rect = Rect::new(20.0, 30.0, 90.0, 70.0);
    let mut found = Pixmap::new(SIZE, SIZE);
    let all = found.bounds();
    let mut renderer = Renderer::new();
    let mut p = renderer.paint(&mut found, all);
    background(&mut p);
    let mut alone = Computed::new(rect, Reference::Own(&own));
    alone.is_effect = true;
    p.computed(&alone);
    drop(p);
    let expected = paint(&|p| {
        background(p);
        p.computed(&computed(rect, true, &|p, behind| {
            behind.at(Point::new(p.y, p.x))
        }));
    });
    assert!(found.pixels() == expected.pixels());
    assert_eq!(asked.get(), 90 * 70);
}
