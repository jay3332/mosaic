//! What the painter promises, one promise per test, with both orders of the colors.

mod orders;

use mosaic_paint::{
    Affine, Blend, Border, Color, FillRule, GlyphMask, Gradient, IRect, Image, ImagePaint, Layer,
    LineStyle, Paint, Painter, Path, Pixmap, PlacedGlyph, Point, RRect, Rect, Renderer, Shadow,
    Stop, Stroke,
};

const SIZE: u32 = 40;
const RED: Color = Color::hex(0xff00_00ff);
const BLUE: Color = Color::hex(0x0000_ffff);
const HALF_BLACK: Color = Color::hex(0x0000_0080);
const EVERYTHING: Rect = Rect::new(-1000.0, -1000.0, 2000.0, 2000.0);

/// Paints on white.
fn paint(draw: impl Fn(&mut dyn Painter)) -> Pixmap {
    let mut pixmap = Pixmap::new(SIZE, SIZE);
    let area = pixmap.bounds();
    orders::paint(&mut Renderer::new(), &mut pixmap, area, |p| {
        p.fill_rect(Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32), Color::WHITE);
        draw(p);
    });
    pixmap
}

fn at(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    p.pixels()[(y * SIZE + x) as usize].to_le_bytes()
}

/// Checks every pixel.
fn check(p: &Pixmap, expected: impl Fn(u32, u32) -> [u8; 4]) {
    for y in 0..SIZE {
        for x in 0..SIZE {
            assert_eq!(at(p, x, y), expected(x, y), "{x} {y}");
        }
    }
}

const WHITE: [u8; 4] = [255; 4];

#[test]
fn whole_pixels_are_filled_exactly() {
    let p = paint(|p| p.fill_rect(Rect::new(3.0, 5.0, 7.0, 11.0), RED));
    check(&p, |x, y| {
        let inside = (3..10).contains(&x) && (5..16).contains(&y);
        if inside { [255, 0, 0, 255] } else { WHITE }
    });
}

#[test]
fn neighbors_on_whole_pixels_do_not_bleed() {
    // Translucent boxes show both gaps and overlaps. They are painted in every way there is.
    let stops = vec![Stop {
        at: 0.0,
        color: HALF_BLACK,
    }];
    let gradient = Gradient::linear(Rect::new(0.0, 0.0, 40.0, 40.0), 30.0, stops);
    let p = paint(|p| {
        for (i, x) in [0.0, 8.0, 16.0, 24.0, 32.0].into_iter().enumerate() {
            let cell = Rect::new(x, 0.0, 8.0, 40.0);
            let mut path = Path::new();
            path.rrect(&cell.into());
            match i {
                0 => p.fill_rect(cell, HALF_BLACK),
                1 => p.fill_rrect(&cell.into(), &(&gradient).into()),
                2 => p.fill_path(&path, FillRule::NonZero, &HALF_BLACK.into()),
                3 => {
                    p.save();
                    p.clip_rrect(&cell.into());
                    p.fill_rect(Rect::new(0.0, 0.0, 40.0, 40.0), HALF_BLACK);
                    p.restore();
                }
                _ => {
                    p.push_layer(&Layer::new(cell));
                    p.fill_rect(Rect::new(0.0, 0.0, 40.0, 40.0), HALF_BLACK);
                    p.pop_layer();
                }
            }
        }
    });
    check(&p, |_, _| [127, 127, 127, 255]);
}

#[test]
fn halves_of_a_pixel_add_up() {
    // One black box after another, each covering part of the same column.
    let p = paint(|p| p.fill_rect(Rect::new(10.25, 0.0, 5.0, 40.0), Color::BLACK));
    assert_eq!(at(&p, 10, 9)[0], 64);
    assert_eq!(at(&p, 14, 9), [0, 0, 0, 255]);
    assert_eq!(at(&p, 15, 9)[0], 191);
    assert_eq!(at(&p, 16, 9), WHITE);
}

#[test]
fn outer_shadows_leave_out_the_box() {
    let shape = RRect::uniform(Rect::new(10.0, 10.0, 20.0, 20.0), 4.0);
    let shadow = Shadow {
        offset: Point::new(0.0, 3.0),
        blur: 9.0,
        spread: 1.0,
        color: Color::BLACK,
        inset: false,
        covered: false,
    };
    let p = paint(|p| p.shadow(&shape, &shadow));
    // The middle of the box and of its sides.
    for (x, y) in [(20, 20), (10, 20), (29, 20), (20, 10), (20, 29)] {
        assert_eq!(at(&p, x, y), WHITE);
    }
    // More below than above.
    assert!(at(&p, 20, 30)[0] < at(&p, 20, 9)[0]);
    assert!(at(&p, 20, 9)[0] < 255);
    // Symmetric, and getting weaker with the distance.
    for y in 0..SIZE {
        for x in 0..SIZE / 2 {
            assert_eq!(at(&p, x, y), at(&p, SIZE - 1 - x, y));
        }
    }
    assert!((31..SIZE).all(|x| at(&p, x, 20)[0] >= at(&p, x - 1, 20)[0]));

    let p = paint(|p| {
        let inset = Shadow {
            inset: true,
            offset: Point::ZERO,
            ..shadow
        };
        p.shadow(&shape, &inset);
    });
    assert_eq!(at(&p, 9, 20), WHITE);
    assert_eq!(at(&p, 30, 20), WHITE);
    assert!(at(&p, 10, 20)[0] < at(&p, 14, 20)[0]);
}

#[test]
fn covered_shadows_look_the_same_under_an_opaque_box() {
    for radius in [0.0, 5.0, 10.0] {
        for (x, blur) in [(0.0, 6.0), (0.3, 14.0), (0.5, 0.0)] {
            let shape = RRect::uniform(Rect::new(8.0 + x, 8.0, 22.0, 20.0 + x), radius);
            let pictures = [false, true].map(|covered| {
                paint(|p| {
                    let shadow = Shadow {
                        offset: Point::new(1.0, 4.0),
                        blur,
                        spread: 0.0,
                        color: HALF_BLACK,
                        inset: false,
                        covered,
                    };
                    p.shadow(&shape, &shadow);
                    p.fill_rrect(&shape, &BLUE.into());
                })
            });
            // On the edge the shadow shines through the part of a pixel that is outside of the box, which is what
            // `covered` is for. Elsewhere nothing differs.
            let inner = shape.rect.inset(1.0, 1.0, 1.0, 1.0);
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let outside = fx < shape.rect.left - 0.5
                        || fx > shape.rect.right + 0.5
                        || fy < shape.rect.top - 0.5
                        || fy > shape.rect.bottom + 0.5;
                    let deep = radius == 0.0
                        && fx > inner.left
                        && fx < inner.right
                        && fy > inner.top
                        && fy < inner.bottom;
                    let [a, b] = [0, 1].map(|i| at(&pictures[i], x, y));
                    if outside || deep {
                        assert_eq!(a, b, "{radius} {blur} {x} {y}");
                    } else {
                        assert!(b[0] <= a[0].saturating_add(1), "{radius} {blur} {x} {y}");
                    }
                }
            }
        }
    }
}

#[test]
fn equal_borders_and_fills_cover_the_same_pixels() {
    // A border as wide as the box is the same as filling it.
    for radius in [0.0, 3.0, 8.0] {
        let shape = RRect::uniform(Rect::new(6.0, 7.0, 20.0, 16.0), radius);
        let border = Border {
            widths: [8.0; 4],
            style: LineStyle::Solid,
        };
        let a = paint(|p| p.border(&shape, &border, &HALF_BLACK.into()));
        let b = paint(|p| p.fill_rrect(&shape, &HALF_BLACK.into()));
        assert!(a.pixels() == b.pixels(), "{radius}");
    }
}

#[test]
fn images_of_the_right_size_are_copied() {
    let bytes: Vec<u8> = (0..12 * 9_u32)
        .flat_map(|i| [i as u8, (i * 7) as u8, (i * 31) as u8, 255])
        .collect();
    let image = Image::new(Pixmap::from_straight(12, 9, &bytes).unwrap());
    let rect = Rect::new(4.0, 6.0, 12.0, 9.0);
    let p = paint(|p| p.image(&image, rect, 1.0));
    check(&p, |x, y| {
        if (4..16).contains(&x) && (6..15).contains(&y) {
            let i = ((y - 6) * 12 + x - 4) as usize * 4;
            bytes[i..i + 4].try_into().unwrap()
        } else {
            WHITE
        }
    });
    // An even color stays even at any size.
    let gray = Image::new(Pixmap::from_straight(3, 5, &[90, 90, 90, 255].repeat(15)).unwrap());
    for size in [1.0, 2.0, 7.0, 40.0] {
        let paint_it = ImagePaint::new(&gray, Rect::new(0.0, 0.0, size, size), 1.0);
        let p = paint(|p| p.fill_rrect(&paint_it.rect.into(), &paint_it.into()));
        let end = size as u32;
        check(&p, |x, y| {
            if x < end && y < end {
                [90, 90, 90, 255]
            } else {
                WHITE
            }
        });
    }
}

#[test]
fn pictures_are_flipped_and_tinted_and_keep_their_pixels() {
    // Red, green, blue and white, in two rows.
    let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
    let bytes: Vec<u8> = colors
        .iter()
        .flat_map(|c| [c[0], c[1], c[2], 255])
        .collect();
    let image = Image::new(Pixmap::from_straight(2, 2, &bytes).unwrap());
    for n in 0..8 {
        let is = |bit: u32| n & bit != 0;
        let size: u32 = if is(1) { 2 } else { 10 };
        let area = Rect::new(4.0, 6.0, size as f32, size as f32);
        let paint_it = ImagePaint {
            tint: Color::rgb(255, 128, 255),
            flipped: [is(2), is(4)],
            hard: true,
            ..ImagePaint::new(&image, area, 1.0)
        };
        let p = paint(|p| p.fill_rrect(&area.into(), &paint_it.into()));
        check(&p, |x, y| {
            if !(4..4 + size).contains(&x) || !(6..6 + size).contains(&y) {
                return WHITE;
            }
            let right = (x >= 4 + size / 2) != is(2);
            let low = (y >= 6 + size / 2) != is(4);
            let [r, g, b] = colors[usize::from(low) * 2 + usize::from(right)];
            [r, if g == 255 { 128 } else { 0 }, b, 255]
        });
    }
    // The opacity of the tint counts too.
    let paint_it = ImagePaint {
        tint: Color::rgba(0, 0, 0, 128),
        ..ImagePaint::new(&image, Rect::new(0.0, 0.0, 40.0, 40.0), 1.0)
    };
    let p = paint(|p| p.fill_rrect(&paint_it.rect.into(), &paint_it.into()));
    check(&p, |_, _| [127, 127, 127, 255]);
}

#[test]
fn glyphs_are_cut_at_every_edge() {
    let alpha: Vec<u8> = (0..70).map(|i| i as u8 * 3 + 40).collect();
    // Seven by ten pixels, up and to the left of the position.
    let mask = GlyphMask::new(-2, -9, 7, 10, &alpha).unwrap();
    let places = [
        (0, 0),
        (38, 4),
        (20, 45),
        (20, 20),
        (41, 20),
        (-9, 9),
        (i32::MAX, i32::MIN),
    ];
    for (x, y) in places {
        let clip = IRect::new(1, 1, 37, 37);
        let run = [PlacedGlyph { mask: &mask, x, y }];
        let p = paint(|p| {
            p.clip_rrect(&Rect::from(clip).into());
            p.glyphs(&run, &Color::BLACK.into());
        });
        check(&p, |px, py| {
            let column = i64::from(px) - (i64::from(x) - 2);
            let row = i64::from(py) - (i64::from(y) - 9);
            let inside = clip.contains(&IRect::new(px as i32, py as i32, 1, 1));
            if inside && (0..7).contains(&column) && (0..10).contains(&row) {
                let v = 255 - alpha[(row * 7 + column) as usize];
                [v, v, v, 255]
            } else {
                WHITE
            }
        });
    }
}

#[test]
fn glyphs_do_not_move_with_the_transform_but_their_gradient_does() {
    let mask = GlyphMask::new(0, 0, 4, 4, &[255; 16]).unwrap();
    let stop = |at, color| Stop { at, color };
    let area = Rect::new(0.0, 0.0, 10.0, 10.0);
    let gradient = Gradient::linear(area, 90.0, vec![stop(0.5, RED), stop(0.5, BLUE)]);
    let run = [PlacedGlyph {
        mask: &mask,
        x: 18,
        y: 5,
    }];
    let p = paint(|p| {
        p.transform(&Affine::translate(15.0, 0.0));
        p.glyphs(&run, &(&gradient).into());
    });
    check(&p, |x, y| match (x, y) {
        (18..20, 5..9) => [255, 0, 0, 255],
        (20..22, 5..9) => [0, 0, 255, 255],
        _ => WHITE,
    });
}

#[test]
fn clips_and_transforms_come_back() {
    let p = paint(|p| {
        // Too many of these are ignored.
        p.restore();
        p.pop_layer();
        p.save();
        p.transform(&Affine::scale(2.0, 2.0));
        p.clip_rrect(&Rect::new(0.0, 0.0, 5.0, 5.0).into());
        assert_eq!(p.clip_bounds(), IRect::new(0, 0, 10, 10));
        p.push_layer(&Layer::new(EVERYTHING));
        p.transform(&Affine::translate(3.0, 3.0));
        p.save();
        // More than were saved inside of the layer.
        p.restore();
        p.restore();
        p.restore();
        assert_eq!(p.clip_bounds(), IRect::new(0, 0, 10, 10));
        p.fill_rect(EVERYTHING, RED);
        p.pop_layer();
        assert_eq!(p.current_transform(), Affine::scale(2.0, 2.0));
        p.restore();
        assert_eq!(p.current_transform(), Affine::IDENTITY);
        assert_eq!(p.clip_bounds(), IRect::new(0, 0, 40, 40));
        p.fill_rect(Rect::new(20.0, 0.0, 20.0, 40.0), BLUE);
        // Never closed.
        p.save();
        p.push_layer(&Layer::new(EVERYTHING));
        p.clip_rrect(&Rect::new(0.0, 30.0, 40.0, 10.0).into());
        p.push_layer(&Layer::new(EVERYTHING));
        p.fill_rect(EVERYTHING, Color::BLACK);
    });
    check(&p, |x, y| match (x, y) {
        (_, 30..) => [0, 0, 0, 255],
        (20.., _) => [0, 0, 255, 255],
        (..10, ..10) => [255, 0, 0, 255],
        _ => WHITE,
    });
}

#[test]
fn layers_fade_as_a_whole() {
    let layer = Layer {
        opacity: 0.5,
        ..Layer::new(EVERYTHING)
    };
    let p = paint(|p| {
        p.push_layer(&layer);
        p.fill_rect(Rect::new(0.0, 0.0, 30.0, 40.0), Color::BLACK);
        p.fill_rect(Rect::new(10.0, 0.0, 30.0, 40.0), Color::BLACK);
        p.pop_layer();
    });
    check(&p, |_, _| [127, 127, 127, 255]);
    let p = paint(|p| {
        p.push_layer(&Layer {
            opacity: 0.0,
            ..layer
        });
        p.fill_rect(Rect::new(0.0, 0.0, 30.0, 40.0), Color::BLACK);
        p.pop_layer();
    });
    check(&p, |_, _| WHITE);
}

#[test]
fn layers_blend() {
    let multiply = Layer {
        blend: Blend::Multiply,
        ..Layer::new(EVERYTHING)
    };
    let p = paint(|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 40.0, 40.0), Color::hex(0xff80_00ff));
        p.push_layer(&multiply);
        p.fill_rect(Rect::new(0.0, 0.0, 20.0, 40.0), Color::hex(0x80ff_ffff));
        p.pop_layer();
    });
    check(&p, |x, _| {
        if x < 20 {
            [128, 128, 0, 255]
        } else {
            [255, 128, 0, 255]
        }
    });
}

#[test]
fn only_what_was_painted_is_touched() {
    let mut pixmap = Pixmap::new(SIZE, SIZE);
    let mut renderer = Renderer::new();
    let area = IRect::new(5, 5, 30, 30);
    let mut canvas = renderer.paint(&mut pixmap, area);
    assert!(canvas.touched().is_empty());
    canvas.fill_rect(Rect::new(0.0, 0.0, 4.0, 4.0), RED);
    canvas.fill_rect(Rect::new(10.0, 10.0, 0.0, 9.0), RED);
    canvas.fill_rect(Rect::new(f32::NAN, 10.0, 5.0, 9.0), RED);
    canvas.fill_rect(Rect::new(10.0, 10.0, 5.0, 9.0), Color::CLEAR);
    assert!(canvas.touched().is_empty());
    canvas.fill_rect(Rect::new(10.0, 12.0, 3.0, 4.0), RED);
    assert_eq!(canvas.touched(), IRect::new(10, 12, 3, 4));
    canvas.fill_rect(Rect::new(33.0, 0.0, 30.0, 6.0), RED);
    assert_eq!(canvas.touched(), IRect::new(10, 5, 25, 11));
}

#[test]
fn a_blurred_backdrop_keeps_its_average() {
    let p = paint(|p| {
        // The edges of the shape are in the middle of a stripe, so that its mirror image continues the pattern.
        for i in 0..10 {
            p.fill_rect(
                Rect::new(i as f32 * 4.0 + 1.0, 0.0, 2.0, 40.0),
                Color::BLACK,
            );
        }
        let shape = Rect::new(10.0, 10.0, 20.0, 20.0);
        p.backdrop_blur(&shape.into(), 5.0);
    });
    for y in 0..SIZE {
        for x in 0..SIZE {
            let [v, _, _, a] = at(&p, x, y);
            assert_eq!(a, 255);
            if (10..30).contains(&x) && (10..30).contains(&y) {
                assert!(v.abs_diff(127) <= 2, "{x} {y}: {v}");
            } else {
                assert_eq!(v, if (1..3).contains(&(x % 4)) { 0 } else { 255 });
            }
        }
    }
}

#[test]
fn a_blurred_backdrop_can_be_seen_through() {
    // Blurring one color changes nothing, also where a pixel is covered only in part.
    let glass = |blurs: bool| {
        let mut p = Pixmap::new(40, 40);
        let all = p.bounds();
        orders::paint(&mut Renderer::new(), &mut p, all, |p| {
            p.fill_rect(EVERYTHING, Color::rgba(200, 100, 0, 100));
            if blurs {
                p.clip_rrect(&RRect::uniform(Rect::new(3.5, 2.0, 32.0, 35.3), 9.0));
                let shape = RRect::uniform(Rect::new(5.0, 5.3, 28.5, 30.0), 12.0);
                p.backdrop_blur(&shape, 2.0);
            }
        });
        p
    };
    let (before, after) = (glass(false), glass(true));
    for (a, b) in before.bytes().iter().zip(after.bytes()) {
        assert!(a.abs_diff(*b) <= 1, "{a} {b}");
    }
}

#[test]
fn a_blurred_backdrop_is_the_same_in_a_part() {
    // Below the first row, the clip is narrower than its rectangle, and so is what is seen of the box.
    let draw = |p: &mut dyn Painter| {
        p.fill_rect(Rect::new(0.0, 0.0, 40.0, 40.0), Color::WHITE);
        p.fill_rect(Rect::new(30.0, 0.0, 6.0, 40.0), RED);
        p.clip_rrect(&RRect::uniform(Rect::new(0.0, 0.0, 38.0, 38.0), 19.0));
        let layer = Layer {
            bounds: EVERYTHING,
            opacity: 1.0,
            blend: Blend::Normal,
            blur: 0.0,
        };
        let bar = Rect::new(0.0, 30.0, 40.0, 8.0);
        p.backdrop_blur(&bar.into(), 3.0);
        p.push_layer(&layer);
        p.fill_rect(Rect::new(20.0, 30.0, 4.0, 8.0), BLUE);
        p.backdrop_blur(&bar.into(), 3.0);
        p.pop_layer();
    };
    let whole = paint(draw);
    let mut pixmap = whole.clone();
    let part = IRect::new(0, 30, 40, 8);
    orders::paint(&mut Renderer::new(), &mut pixmap, part, draw);
    check(&pixmap, |x, y| at(&whole, x, y));
}

#[test]
fn paints_without_colors_do_nothing() {
    let gradient = Gradient::linear(Rect::new(0.0, 0.0, 9.0, 9.0), 0.0, vec![]);
    let paints: [Paint; 2] = [(&gradient).into(), Color::CLEAR.into()];
    let p = paint(|p| {
        for paint in &paints {
            p.fill_rrect(&RRect::uniform(Rect::new(1.0, 1.0, 30.0, 30.0), 5.0), paint);
        }
    });
    check(&p, |_, _| WHITE);
}

/// Where two curves meet in a point, it points in the direction in which they end, and not in that of the last lines they are made of.
#[test]
fn curves_meet_in_the_right_point() {
    let at = |x, y| Point::new(x, y);
    let start = at(26.336433, 0.49223995);
    let curves = [
        [start, at(32.232044, 27.17218), at(6.438349, 38.333946)],
        [
            at(6.438349, 38.333946),
            at(32.984154, 1.458106),
            at(71.07315, -0.23978043),
        ],
    ];
    let pen = Stroke {
        miter_limit: 3.9375439,
        ..Stroke::new(1.2762944)
    };
    let picture = |lines: u32| {
        let mut path = Path::new();
        path.move_to(start);
        for [from, control, to] in curves {
            if lines == 0 {
                path.quad_to(control, to);
            }
            for i in 1..=lines {
                let t = i as f32 / lines as f32;
                let (a, b) = (from + (control - from) * t, control + (to - control) * t);
                path.line_to(a + (b - a) * t);
            }
        }
        paint(|p| p.stroke_path(&path, &pen, &Color::BLACK.into()))
    };
    let (is, wanted) = (picture(0), picture(1500));
    let pixels = is.pixels().iter().zip(wanted.pixels());
    let most = pixels.map(|(a, b)| (a & 0xff).abs_diff(b & 0xff)).max();
    assert!(most < Some(16), "{most:?}");
}
