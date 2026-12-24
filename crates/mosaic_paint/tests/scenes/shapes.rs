//! Paths, lines, images and glyphs.

use mosaic_paint::{
    Affine, Cap, FillRule, GlyphRasterizer, ImagePaint, Join, Path, PlacedGlyph, RRect, Stroke,
};

use super::{Scene, at, hex, icon, image, linear, rect, round, svg};

const STAR: &str = "M12 1 L18.5 21 L1.5 8.6 L22.5 8.6 L5.5 21 Z";
const HEART: &str =
    "M12 21C12 21 3 14.5 3 8.5A4.5 4.5 0 0 1 12 6.5A4.5 4.5 0 0 1 21 8.5C21 14.5 12 21 12 21Z";
const GEAR: &str = "M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8zM10 2h4l.6 2.6 2.4 1 2.3-1.4 2.8 2.8-1.4 2.3 1 2.4L24 12v4l-2.6.6-1 2.4 1.4 2.3-2.8 2.8z";
/// Two letters in font units of 1000 per em, with y upward, as fonts have them.
const LETTER_A: &str = "M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z";
const LETTER_G: &str = "M560 380V-20C560-150 460-220 310-220C200-220 120-180 80-120L160-60C190-105 235-130 305-130C395-130 450-90 450-10V70C415 20 360-10 290-10C150-10 50 95 50 245C50 395 150 500 290 500C360 500 415 470 450 415V490H560ZM305 85C390 85 455 150 455 245C455 340 390 405 305 405C220 405 160 340 160 245C160 150 220 85 305 85Z";

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            name: "fills",
            html: r##"{svg}
                <path transform="translate(5 5) scale(2)" d="M12 1 L18.5 21 L1.5 8.6 L22.5 8.6 L5.5 21 Z" fill="#7c3aed"/>
                <path transform="translate(55 5) scale(2)" d="M12 1 L18.5 21 L1.5 8.6 L22.5 8.6 L5.5 21 Z" fill="#7c3aed" fill-rule="evenodd"/>
                <path transform="translate(105 5) scale(2)" d="M12 21C12 21 3 14.5 3 8.5A4.5 4.5 0 0 1 12 6.5A4.5 4.5 0 0 1 21 8.5C21 14.5 12 21 12 21Z" fill="#e11d48"/>
                <path transform="translate(5 60) scale(2)" d="M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8zM10 2h4l.6 2.6 2.4 1 2.3-1.4 2.8 2.8-1.4 2.3 1 2.4L24 12v4l-2.6.6-1 2.4 1.4 2.3-2.8 2.8z" fill="#334155" fill-rule="evenodd"/>
                <path transform="translate(65 60) scale(.6667)" d="M12 21C12 21 3 14.5 3 8.5A4.5 4.5 0 0 1 12 6.5A4.5 4.5 0 0 1 21 8.5C21 14.5 12 21 12 21Z" fill="#e11d48"/>
                <path d="M90 60Q150 60 150 110L140 110Q140 70 90 70Z" fill="#0d9488"/>
                <circle cx="110" cy="100" r="12.3" fill="#f59e0b80"/></svg>"##,
            paint: |p| {
                let purple = hex(0x7c3aedff).into();
                p.fill_path(&icon(STAR, 5.0, 5.0, 48.0), FillRule::NonZero, &purple);
                p.fill_path(&icon(STAR, 55.0, 5.0, 48.0), FillRule::EvenOdd, &purple);
                let red = hex(0xe11d48ff).into();
                p.fill_path(&icon(HEART, 105.0, 5.0, 48.0), FillRule::NonZero, &red);
                let gray = hex(0x334155ff).into();
                p.fill_path(&icon(GEAR, 5.0, 60.0, 48.0), FillRule::EvenOdd, &gray);
                p.fill_path(&icon(HEART, 65.0, 60.0, 16.0), FillRule::NonZero, &red);
                let curve = svg("M90 60Q150 60 150 110L140 110Q140 70 90 70Z");
                p.fill_path(&curve, FillRule::NonZero, &hex(0x0d9488ff).into());
                let mut circle = Path::new();
                circle.circle(at(110.0, 100.0), 12.3);
                p.fill_path(&circle, FillRule::NonZero, &hex(0xf59e0b80).into());
            },
        },
        Scene {
            name: "line_caps",
            html: r##"{svg}<g stroke="#1e293b" stroke-width="12" fill="none">
                <path d="M20 20H140"/><path d="M20 45H140" stroke-linecap="round"/>
                <path d="M20 70H140" stroke-linecap="square"/>
                <path d="M20 95L60 105" stroke-linecap="round" stroke-width="7"/>
                <path d="M80 95L120 105" stroke-linecap="square" stroke-width="7"/>
                <path d="M145 100h0" stroke-linecap="round"/></g></svg>"##,
            paint: |p| {
                let color = hex(0x1e293bff).into();
                let mut line = |path, width, cap| {
                    let stroke = Stroke {
                        cap,
                        ..Stroke::new(width)
                    };
                    p.stroke_path(&svg(path), &stroke, &color);
                };
                line("M20 20H140", 12.0, Cap::Butt);
                line("M20 45H140", 12.0, Cap::Round);
                line("M20 70H140", 12.0, Cap::Square);
                line("M20 95L60 105", 7.0, Cap::Round);
                line("M80 95L120 105", 7.0, Cap::Square);
                line("M145 100h0", 12.0, Cap::Round);
            },
        },
        Scene {
            name: "line_joins",
            html: r##"{svg}<g stroke="#1e293bb0" stroke-width="9" fill="none">
                <path d="M12 45L30 15L48 45"/><path d="M62 45L80 15L98 45" stroke-linejoin="round"/>
                <path d="M112 45L130 15L148 45" stroke-linejoin="bevel"/>
                <path d="M12 105L25 65L38 105"/><path d="M62 105L68 65L74 105"/>
                <path d="M95 70H120V105H95Z"/><path d="M135 70H150V105H135Z" stroke-linejoin="round"/></g></svg>"##,
            paint: |p| {
                let color = hex(0x1e293bb0).into();
                let mut line = |path, join| {
                    let stroke = Stroke {
                        join,
                        ..Stroke::new(9.0)
                    };
                    p.stroke_path(&svg(path), &stroke, &color);
                };
                line("M12 45L30 15L48 45", Join::Miter);
                line("M62 45L80 15L98 45", Join::Round);
                line("M112 45L130 15L148 45", Join::Bevel);
                line("M12 105L25 65L38 105", Join::Miter);
                line("M62 105L68 65L74 105", Join::Miter);
                line("M95 70H120V105H95Z", Join::Miter);
                line("M135 70H150V105H135Z", Join::Round);
            },
        },
        Scene {
            name: "curved_lines",
            html: r##"{svg}<g stroke="#be185d" fill="none">
                <path d="M10 30C50 -20 60 80 100 30S140 10 150 40" stroke-width="1"/>
                <path d="M10 45C50 -5 60 95 100 45S140 25 150 55" stroke-width=".5"/>
                <path d="M10 60C50 10 60 110 100 60S140 40 150 70" stroke-width="1.5"/>
                <path d="M10 90C50 40 60 140 100 90S140 70 150 100" stroke-width="8"/>
                <circle cx="130" cy="15" r="9" stroke-width="2"/>
                <path d="M20 112C60 60 0 60 40 112" stroke-width="5" stroke="#0369a1"/></g></svg>"##,
            paint: |p| {
                let color = hex(0xbe185dff).into();
                let mut line = |path, width| p.stroke_path(&svg(path), &Stroke::new(width), &color);
                line("M10 30C50 -20 60 80 100 30S140 10 150 40", 1.0);
                line("M10 45C50 -5 60 95 100 45S140 25 150 55", 0.5);
                line("M10 60C50 10 60 110 100 60S140 40 150 70", 1.5);
                line("M10 90C50 40 60 140 100 90S140 70 150 100", 8.0);
                let mut circle = Path::new();
                circle.circle(at(130.0, 15.0), 9.0);
                p.stroke_path(&circle, &Stroke::new(2.0), &color);
                let path = svg("M20 112C60 60 0 60 40 112");
                p.stroke_path(&path, &Stroke::new(5.0), &hex(0x0369a1ff).into());
            },
        },
        Scene {
            name: "dashed_lines",
            html: r##"{svg}<g stroke="#0f766e" fill="none" stroke-width="4">
                <path d="M10 15H150" stroke-dasharray="12 6"/>
                <path d="M10 30H150" stroke-dasharray="0 9" stroke-linecap="round"/>
                <path d="M10 45H150" stroke-dasharray="14 9 2" stroke-dashoffset="5" stroke-linecap="round"/>
                <path d="M12 60H70V110H12Z" stroke-dasharray="17 8" stroke-dashoffset="-10"/>
                <circle cx="115" cy="85" r="24" stroke-dasharray="9.2 5" stroke-width="6"/></g></svg>"##,
            paint: |p| {
                let color = hex(0x0f766eff).into();
                let stroke = |dash, dash_offset, cap| Stroke {
                    dash,
                    dash_offset,
                    cap,
                    ..Stroke::new(4.0)
                };
                let mut line = |path, stroke| p.stroke_path(&svg(path), &stroke, &color);
                line("M10 15H150", stroke(&[12.0, 6.0], 0.0, Cap::Butt));
                line("M10 30H150", stroke(&[0.0, 9.0], 0.0, Cap::Round));
                line("M10 45H150", stroke(&[14.0, 9.0, 2.0], 5.0, Cap::Round));
                line("M12 60H70V110H12Z", stroke(&[17.0, 8.0], -10.0, Cap::Butt));
                let mut circle = stroke(&[9.2, 5.0], 0.0, Cap::Butt);
                circle.width = 6.0;
                line("M139 85A24 24 0 0 1 91 85A24 24 0 0 1 139 85Z", circle);
            },
        },
        Scene {
            name: "gradient_line",
            html: r##"{svg}<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="10" y1="60" x2="150" y2="60">
                <stop offset="0" stop-color="#f43f5e"/><stop offset="1" stop-color="#8b5cf6"/></linearGradient></defs>
                <path d="M15 95L45 40L75 70L105 25L145 85" stroke="url(#g)" stroke-width="8" stroke-linejoin="round" stroke-linecap="round" fill="none"/>
                <path d="M10 118L40 105L80 112L150 100V118Z" fill="url(#g)" opacity=".5"/></svg>"##,
            paint: |p| {
                let colors = [(0.0, 0xf43f5eff), (1.0, 0x8b5cf6ff)];
                let gradient = linear(rect(10.0, 0.0, 140.0, 120.0), 90.0, &colors);
                let stroke = Stroke {
                    cap: Cap::Round,
                    join: Join::Round,
                    ..Stroke::new(8.0)
                };
                let path = svg("M15 95L45 40L75 70L105 25L145 85");
                p.stroke_path(&path, &stroke, &(&gradient).into());
                let colors = [(0.0, 0xf43f5e80), (1.0, 0x8b5cf680)];
                let gradient = linear(rect(10.0, 0.0, 140.0, 120.0), 90.0, &colors);
                let path = svg("M10 118L40 105L80 112L150 100V118Z");
                p.fill_path(&path, FillRule::NonZero, &(&gradient).into());
            },
        },
        Scene {
            name: "image_same_size",
            html: r#"<img src="{photo}" style="left:8px;top:10px">
                <img src="{photo}" style="left:85px;top:10px;border-radius:16px">
                <img src="{photo}" style="left:8px;top:65px;opacity:.4">
                <img src="{photo}" style="left:85px;top:65px;border-radius:50%;opacity:.8">"#,
            paint: |p| {
                let image = image();
                p.image(&image, rect(8.0, 10.0, 64.0, 48.0), 1.0);
                p.image(&image, rect(8.0, 65.0, 64.0, 48.0), 0.4);
                let mut cut = |x, y, radius, opacity| {
                    let shape = round(x, y, 64.0, 48.0, radius);
                    let paint = ImagePaint {
                        image: &image,
                        rect: shape.rect,
                        opacity,
                    };
                    p.fill_rrect(&shape, &paint.into());
                };
                cut(85.0, 10.0, 16.0, 1.0);
                p.save();
                let oval = RRect::with_radii(rect(85.0, 65.0, 64.0, 48.0), [at(32.0, 24.0); 4]);
                p.clip_rrect(&oval);
                p.image(&image, oval.rect, 0.8);
                p.restore();
            },
        },
        Scene {
            name: "image_larger",
            html: r#"<img src="{photo}" style="left:0;top:0;width:160px;height:120px">"#,
            paint: |p| p.image(&image(), rect(0.0, 0.0, 160.0, 120.0), 1.0),
        },
        Scene {
            name: "image_smaller",
            html: r#"<img src="{photo}" style="left:5px;top:5px;width:48px;height:36px">
                <img src="{photo}" style="left:60px;top:5px;width:32px;height:24px">
                <img src="{photo}" style="left:100px;top:5px;width:20px;height:15px">
                <img src="{photo}" style="left:130px;top:5px;width:8px;height:6px">
                <img src="{photo}" style="left:5px;top:50px;width:130px;height:20px">
                <img src="{photo}" style="left:145px;top:30px;width:10px;height:85px">"#,
            paint: |p| {
                let image = image();
                p.image(&image, rect(5.0, 5.0, 48.0, 36.0), 1.0);
                p.image(&image, rect(60.0, 5.0, 32.0, 24.0), 1.0);
                p.image(&image, rect(100.0, 5.0, 20.0, 15.0), 1.0);
                p.image(&image, rect(130.0, 5.0, 8.0, 6.0), 1.0);
                p.image(&image, rect(5.0, 50.0, 130.0, 20.0), 1.0);
                p.image(&image, rect(145.0, 30.0, 10.0, 85.0), 1.0);
            },
        },
        Scene {
            name: "glyphs",
            html: r##"{svg}
                <g transform="translate(10 60) scale(.06 -.06)" fill="#0f172a"><path d="M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z"/></g>
                <g transform="translate(60 60) scale(.06 -.06)" fill="#0f172a80"><path d="M560 380V-20C560-150 460-220 310-220C200-220 120-180 80-120L160-60C190-105 235-130 305-130C395-130 450-90 450-10V70C415 20 360-10 290-10C150-10 50 95 50 245C50 395 150 500 290 500C360 500 415 470 450 415V490H560ZM305 85C390 85 455 150 455 245C455 340 390 405 305 405C220 405 160 340 160 245C160 150 220 85 305 85Z"/></g>
                <g fill="#0f172a">
                <g transform="translate(10 95) scale(.014 -.014)"><path d="M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z"/></g>
                <g transform="translate(20 95) scale(.014 -.014)"><path d="M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z"/></g>
                <g transform="translate(30 95) scale(.014 -.014)"><path d="M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z"/></g>
                <g transform="translate(150 95) scale(.06 -.06)"><path d="M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z"/></g></g></svg>"##,
            paint: |p| {
                let mut rasterizer = GlyphRasterizer::new();
                let mut mask = |path, size: f32| {
                    let m = Affine::scale(size / 1000.0, -size / 1000.0);
                    rasterizer.mask(&svg(path), &m, FillRule::NonZero)
                };
                let large = mask(LETTER_A, 60.0);
                let place = |mask, x, y| PlacedGlyph { mask, x, y };
                let color = hex(0x0f172aff).into();
                p.glyphs(&[place(&large, 10, 60)], &color);
                let g = mask(LETTER_G, 60.0);
                p.glyphs(&[place(&g, 60, 60)], &hex(0x0f172a80).into());
                let small = mask(LETTER_A, 14.0);
                let run = [10, 20, 30].map(|x| place(&small, x, 95));
                p.glyphs(&run, &color);
                // Partly outside.
                p.glyphs(&[place(&large, 150, 95)], &color);
            },
        },
        Scene {
            name: "gradient_glyphs",
            html: r##"{svg}<defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="10" y1="0" x2="150" y2="0">
                <stop offset="0" stop-color="#2563eb"/><stop offset="1" stop-color="#db2777"/></linearGradient>
                <clipPath id="c"><rect x="10" y="30" width="140" height="70" rx="30"/></clipPath></defs>
                <g clip-path="url(#c)"><rect width="160" height="120" fill="#fef3c7"/>
                <g fill="url(#g)"><path d="M12 90L38 20H50L76 90H63.5L57 71.5H30.5L24.2 90ZM33.8 61.5H53.7L44 32.5Z"/>
                <path d="M82 90L108 20H120L146 90H133.5L127 71.5H100.5L94.2 90ZM103.8 61.5H123.7L114 32.5Z"/></g></g></svg>"##,
            paint: |p| {
                let mut rasterizer = GlyphRasterizer::new();
                let m = Affine::scale(0.1, -0.1);
                let mask = rasterizer.mask(&svg(LETTER_A), &m, FillRule::NonZero);
                p.clip_rrect(&round(10.0, 30.0, 140.0, 70.0, 30.0));
                p.fill_rect(rect(0.0, 0.0, 160.0, 120.0), hex(0xfef3c7ff));
                let colors = [(0.0, 0x2563ebff), (1.0, 0xdb2777ff)];
                let gradient = linear(rect(10.0, 0.0, 140.0, 120.0), 90.0, &colors);
                let run = [10, 80].map(|x| PlacedGlyph {
                    mask: &mask,
                    x,
                    y: 90,
                });
                p.glyphs(&run, &(&gradient).into());
            },
        },
    ]
}
