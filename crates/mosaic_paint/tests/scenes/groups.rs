//! Clips, transforms, layers and blurs.

use mosaic_paint::{Affine, Blend, Border, FillRule, Gradient, Layer, LineStyle, Painter, RRect};

use super::{Scene, at, dashes, hex, image, linear, rect, round, shadow, stops, svg, under};

fn stripes(p: &mut dyn Painter) {
    let colors = [
        0xef4444ff, 0xf59e0bff, 0x10b981ff, 0x3b82f6ff, 0x111827ff, 0xffffffff,
    ];
    for (i, color) in (0..16).zip(colors.iter().cycle()) {
        p.fill_rect(rect(10.0 * i as f32, 0.0, 10.0, 120.0), hex(*color));
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            name: "clip_rounded",
            html: r#"
                <b style="left:10px;top:10px;width:90px;height:60px;border-radius:20px;overflow:hidden">
                  <b style="left:0;top:0;width:90px;height:30px;background:#0ea5e9"></b>
                  <b style="left:0;top:30px;width:90px;height:30px;background:linear-gradient(90deg,#f43f5e,#fde047)"></b></b>
                <b style="left:105px;top:30px;width:50px;height:80px;border-radius:50px 0;overflow:hidden">
                  <img src="{photo}" style="left:-20px;top:-10px;width:128px;height:96px"></b>
                <b style="left:10px;top:80px;width:90px;height:30px;overflow:hidden">
                  <b style="left:-10px;top:-20px;width:60px;height:60px;border-radius:30px;background:#7c3aed"></b>
                  <b style="left:50px;top:10px;width:60px;height:60px;border-radius:30px;background:#7c3aed80"></b></b>"#,
            paint: |p| {
                p.save();
                p.clip_rrect(&round(10.0, 10.0, 90.0, 60.0, 20.0));
                p.fill_rect(rect(10.0, 10.0, 90.0, 30.0), hex(0x0ea5e9ff));
                let r = rect(10.0, 40.0, 90.0, 30.0);
                let colors = [(0.0, 0xf43f5eff), (1.0, 0xfde047ff)];
                p.fill_rrect(&r.into(), &(&linear(r, 90.0, &colors)).into());
                p.restore();
                p.save();
                let leaf = RRect::with_radii(
                    rect(105.0, 30.0, 50.0, 80.0),
                    [at(50.0, 50.0), at(0.0, 0.0), at(50.0, 50.0), at(0.0, 0.0)],
                );
                p.clip_rrect(&leaf);
                p.image(&image(), rect(85.0, 20.0, 128.0, 96.0), 1.0);
                p.restore();
                p.save();
                p.clip_rrect(&round(10.0, 80.0, 90.0, 30.0, 0.0));
                p.fill_rrect(&round(0.0, 60.0, 60.0, 60.0, 30.0), &hex(0x7c3aedff).into());
                p.fill_rrect(
                    &round(60.0, 90.0, 60.0, 60.0, 30.0),
                    &hex(0x7c3aed80).into(),
                );
                p.restore();
            },
        },
        Scene {
            name: "clips_in_clips",
            html: r##"{svg}<defs><clipPath id="a"><circle cx="60" cy="60" r="50"/></clipPath>
                <clipPath id="b"><circle cx="100" cy="60" r="50"/></clipPath>
                <clipPath id="c"><path d="M80 5L105 50H155L115 78L130 118L80 92L30 118L45 78L5 50H55Z"/></clipPath></defs>
                <rect width="160" height="120" fill="#e2e8f0"/>
                <g clip-path="url(#a)"><rect width="160" height="120" fill="#fca5a5"/>
                <g clip-path="url(#b)"><rect width="160" height="120" fill="#ef4444"/>
                <g clip-path="url(#c)"><rect width="160" height="120" fill="#7f1d1d"/></g></g></g></svg>"##,
            paint: |p| {
                let all = rect(0.0, 0.0, 160.0, 120.0);
                p.fill_rect(all, hex(0xe2e8f0ff));
                p.save();
                p.clip_rrect(&round(10.0, 10.0, 100.0, 100.0, 50.0));
                p.fill_rect(all, hex(0xfca5a5ff));
                p.save();
                p.clip_rrect(&round(50.0, 10.0, 100.0, 100.0, 50.0));
                p.fill_rect(all, hex(0xef4444ff));
                let star = svg("M80 5L105 50H155L115 78L130 118L80 92L30 118L45 78L5 50H55Z");
                p.clip_path(&star, FillRule::NonZero);
                p.fill_rect(all, hex(0x7f1d1dff));
                p.restore();
                p.restore();
            },
        },
        Scene {
            name: "layer_opacity",
            html: r#"
                <b style="left:0;top:50px;width:160px;height:20px;background:#0f172a"></b>
                <b style="left:0;top:0;opacity:.5">
                  <b style="left:15px;top:15px;width:50px;height:50px;border-radius:25px;background:#ef4444"></b>
                  <b style="left:40px;top:40px;width:50px;height:50px;border-radius:25px;background:#3b82f6"></b></b>
                <b style="left:90px;top:20px;width:55px;height:80px;border-radius:12px;opacity:.6;overflow:hidden;background:#fde047">
                  <b style="left:0;top:0;opacity:.5"><b style="left:10px;top:20px;width:80px;height:40px;background:#111"></b></b></b>"#,
            paint: |p| {
                p.fill_rect(rect(0.0, 50.0, 160.0, 20.0), hex(0x0f172aff));
                p.push_layer(&Layer {
                    opacity: 0.5,
                    ..Layer::new(rect(0.0, 0.0, 160.0, 120.0))
                });
                p.fill_rrect(
                    &round(15.0, 15.0, 50.0, 50.0, 25.0),
                    &hex(0xef4444ff).into(),
                );
                p.fill_rrect(
                    &round(40.0, 40.0, 50.0, 50.0, 25.0),
                    &hex(0x3b82f6ff).into(),
                );
                p.pop_layer();
                let shape = round(90.0, 20.0, 55.0, 80.0, 12.0);
                p.push_layer(&Layer {
                    opacity: 0.6,
                    ..Layer::new(shape.rect)
                });
                p.clip_rrect(&shape);
                p.fill_rrect(&shape, &hex(0xfde047ff).into());
                p.push_layer(&Layer {
                    opacity: 0.5,
                    ..Layer::new(shape.rect)
                });
                p.fill_rect(rect(100.0, 40.0, 80.0, 40.0), hex(0x111111ff));
                p.pop_layer();
                p.pop_layer();
            },
        },
        Scene {
            name: "layer_blur",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:45px;filter:blur(2px)">
                  <b style="left:5px;top:5px;width:30px;height:30px;background:#ef4444"></b>
                  <b style="left:25px;top:15px;width:30px;height:30px;border-radius:15px;background:#3b82f6"></b></b>
                <b style="left:85px;top:10px;width:60px;height:45px;background:#7c3aed;filter:blur(5px)"></b>
                <b style="left:40px;top:70px;width:80px;height:30px;border-radius:15px;background:linear-gradient(90deg,#f43f5e,#fde047);filter:blur(12px)"></b>"#,
            paint: |p| {
                let mut blurred = |bounds, blur, draw: &dyn Fn(&mut dyn Painter)| {
                    p.push_layer(&Layer {
                        blur,
                        ..Layer::new(bounds)
                    });
                    draw(p);
                    p.pop_layer();
                };
                blurred(rect(10.0, 10.0, 60.0, 45.0), 2.0, &|p| {
                    p.fill_rect(rect(15.0, 15.0, 30.0, 30.0), hex(0xef4444ff));
                    p.fill_rrect(
                        &round(35.0, 25.0, 30.0, 30.0, 15.0),
                        &hex(0x3b82f6ff).into(),
                    );
                });
                blurred(rect(85.0, 10.0, 60.0, 45.0), 5.0, &|p| {
                    p.fill_rect(rect(85.0, 10.0, 60.0, 45.0), hex(0x7c3aedff));
                });
                let pill = round(40.0, 70.0, 80.0, 30.0, 15.0);
                blurred(pill.rect, 12.0, &|p| {
                    let colors = [(0.0, 0xf43f5eff), (1.0, 0xfde047ff)];
                    p.fill_rrect(&pill, &(&linear(pill.rect, 90.0, &colors)).into());
                });
            },
        },
        Scene {
            name: "backdrop_blur",
            html: r#"
                <b style="left:0;top:0;width:160px;height:120px;background:linear-gradient(90deg,#ef4444 10px,#f59e0b 10px 20px,#10b981 20px 30px,#3b82f6 30px 40px,#111827 40px 50px,#fff 50px 60px) 0 0/60px"></b>
                <b style="left:15px;top:15px;width:80px;height:50px;border-radius:14px;backdrop-filter:blur(3px)"></b>
                <b style="left:60px;top:45px;width:85px;height:60px;border-radius:14px;background:#fff6;backdrop-filter:blur(8px);border:1px solid #fff8"></b>"#,
            paint: |p| {
                stripes(p);
                p.backdrop_blur(&round(15.0, 15.0, 80.0, 50.0, 14.0), 3.0);
                let glass = round(60.0, 45.0, 85.0, 60.0, 14.0);
                p.backdrop_blur(&glass, 8.0);
                p.fill_rrect(&glass, &hex(0xffffff66).into());
                p.border(&glass, &Border::solid(1.0), &hex(0xffffff88).into());
            },
        },
        Scene {
            name: "blend_modes",
            html: r#"
                <b style="left:0;top:0;width:160px;height:120px;background:linear-gradient(90deg,#000,#f97316 40%,#38bdf8 70%,#fff)"></b>
                <b style="left:0;top:5px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:multiply"></b>
                <b style="left:0;top:20px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:screen"></b>
                <b style="left:0;top:35px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:overlay"></b>
                <b style="left:0;top:50px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:darken"></b>
                <b style="left:0;top:65px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:lighten"></b>
                <b style="left:0;top:80px;width:160px;height:12px;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:plus-lighter"></b>
                <b style="left:0;top:95px;width:160px;height:20px;border-radius:10px;opacity:.7;background:linear-gradient(90deg,#22c55e,#a21caf);mix-blend-mode:difference"></b>"#,
            paint: |p| {
                let all = rect(0.0, 0.0, 160.0, 120.0);
                let colors = [
                    (0.0, 0x000000ff),
                    (0.4, 0xf97316ff),
                    (0.7, 0x38bdf8ff),
                    (1.0, 0xffffffff),
                ];
                p.fill_rrect(&all.into(), &(&linear(all, 90.0, &colors)).into());
                let colors = [(0.0, 0x22c55eff), (1.0, 0xa21cafff)];
                let gradient = linear(all, 90.0, &colors);
                let modes = Blend::ALL.iter().filter(|b| **b != Blend::Normal);
                for (i, &blend) in modes.enumerate() {
                    let y = 5.0 + 15.0 * i as f32;
                    let (height, radius, opacity) = match blend {
                        Blend::Difference => (20.0, 10.0, 0.7),
                        _ => (12.0, 0.0, 1.0),
                    };
                    let shape = round(0.0, y, 160.0, height, radius);
                    p.push_layer(&Layer {
                        blend,
                        opacity,
                        ..Layer::new(shape.rect)
                    });
                    p.fill_rrect(&shape, &(&gradient).into());
                    p.pop_layer();
                }
            },
        },
        Scene {
            name: "rotated",
            html: r#"
                <b style="left:30px;top:30px;width:100px;height:60px;border-radius:12px;transform:rotate(12deg);background:#fff;border:2px solid #0f172a;
                    box-shadow:0 8px 16px #0f172a80"></b>
                <b style="left:55px;top:45px;width:30px;height:30px;transform:rotate(12deg);background:linear-gradient(#f43f5e,#3b82f6)"></b>
                <b style="left:5px;top:5px;width:20px;height:20px;transform:rotate(45deg);background:#16a34a"></b>
                <img src="{photo}" style="left:95px;top:50px;width:32px;height:24px;transform:rotate(-20deg)">"#,
            paint: |p| {
                p.save();
                p.transform(&Affine::rotate(12.0).around(at(80.0, 60.0)));
                let card = round(30.0, 30.0, 100.0, 60.0, 12.0);
                p.shadow(&card, &under(0.0, 8.0, 16.0, 0.0, 0x0f172a80));
                p.fill_rrect(&card.inset(1.0, 1.0, 1.0, 1.0), &hex(0xffffffff).into());
                p.border(&card, &Border::solid(2.0), &hex(0x0f172aff).into());
                p.restore();
                p.save();
                p.transform(&Affine::rotate(12.0).around(at(70.0, 60.0)));
                let r = rect(55.0, 45.0, 30.0, 30.0);
                let colors = [(0.0, 0xf43f5eff), (1.0, 0x3b82f6ff)];
                p.fill_rrect(&r.into(), &(&linear(r, 180.0, &colors)).into());
                p.restore();
                p.save();
                p.transform(&Affine::rotate(45.0).around(at(15.0, 15.0)));
                p.fill_rect(rect(5.0, 5.0, 20.0, 20.0), hex(0x16a34aff));
                p.restore();
                p.save();
                p.transform(&Affine::rotate(-20.0).around(at(111.0, 62.0)));
                p.image(&image(), rect(95.0, 50.0, 32.0, 24.0), 1.0);
                p.restore();
            },
        },
        Scene {
            name: "scaled",
            html: r#"
                <b style="left:0;top:0;width:80px;height:60px;transform-origin:0 0;transform:scale(1.5,1.25)">
                  <b style="left:10px;top:10px;width:60px;height:30px;border-radius:8px;background:#e0e7ff;border:1px solid #4f46e5;box-shadow:0 4px 6px #0006"></b></b>
                <b style="left:20px;top:75px;width:60px;height:30px;border-radius:8px;background:#fbbf24;transform:skewX(-20deg)"></b>
                <b style="left:110px;top:60px;width:40px;height:40px;border-radius:0 20px 20px 20px;background:conic-gradient(#0ea5e9,#f43f5e,#0ea5e9);transform:scale(-1,.8)"></b>"#,
            paint: |p| {
                p.save();
                p.transform(&Affine::scale(1.5, 1.25));
                let card = round(10.0, 10.0, 60.0, 30.0, 8.0);
                p.shadow(&card, &under(0.0, 4.0, 6.0, 0.0, 0x00000066));
                p.fill_rrect(&card.inset(0.5, 0.5, 0.5, 0.5), &hex(0xe0e7ffff).into());
                p.border(&card, &Border::solid(1.0), &hex(0x4f46e5ff).into());
                p.restore();
                p.save();
                let skew = Affine::new(1.0, 0.0, -0.363_970_25, 1.0, 0.0, 0.0);
                p.transform(&skew.around(at(50.0, 90.0)));
                p.fill_rrect(&round(20.0, 75.0, 60.0, 30.0, 8.0), &hex(0xfbbf24ff).into());
                p.restore();
                p.save();
                p.transform(&Affine::scale(-1.0, 0.8).around(at(130.0, 80.0)));
                let shape = RRect::new(rect(110.0, 60.0, 40.0, 40.0), [0.0, 20.0, 20.0, 20.0]);
                let colors = stops(&[(0.0, 0x0ea5e9ff), (0.5, 0xf43f5eff), (1.0, 0x0ea5e9ff)]);
                let gradient = Gradient::conic(at(130.0, 80.0), 0.0, colors);
                p.fill_rrect(&shape, &(&gradient).into());
                p.restore();
            },
        },
        Scene {
            name: "rotated_details",
            html: r#"
                <b style="left:30px;top:20px;width:100px;height:80px;transform:rotate(-8deg);border-radius:20px;background:#f8fafc;border:3px dashed #0ea5e9;box-shadow:inset 0 0 12px 2px #0369a180"></b>
                <b style="left:60px;top:45px;width:40px;height:30px;transform:rotate(30deg);border-radius:6px;overflow:hidden;background:#fde047"><b style="left:15px;top:0;width:25px;height:30px;background:#ca8a04"></b></b>"#,
            paint: |p| {
                p.save();
                p.transform(&Affine::rotate(-8.0).around(at(80.0, 60.0)));
                let card = round(30.0, 20.0, 100.0, 80.0, 20.0);
                p.fill_rrect(&card, &hex(0xf8fafcff).into());
                let mut inner = shadow(0.0, 0.0, 12.0, 2.0, 0x0369a180);
                inner.inset = true;
                p.shadow(&card.inset(3.0, 3.0, 3.0, 3.0), &inner);
                p.border(
                    &card,
                    &dashes(3.0, LineStyle::Dashed),
                    &hex(0x0ea5e9ff).into(),
                );
                p.restore();
                p.save();
                p.transform(&Affine::rotate(30.0).around(at(80.0, 60.0)));
                let shape = round(60.0, 45.0, 40.0, 30.0, 6.0);
                p.clip_rrect(&shape);
                p.fill_rrect(&shape, &hex(0xfde047ff).into());
                p.fill_rect(rect(75.0, 45.0, 25.0, 30.0), hex(0xca8a04ff));
                p.restore();
            },
        },
        Scene {
            name: "list",
            html: r#"
                <b style="left:0;top:0;width:160px;height:120px;background:#f8fafc"></b>
                <b style="left:8px;top:8px;width:144px;height:104px;border-radius:12px;background:#fff;box-shadow:0 1px 2px #0002,0 0 0 1px #0f172a14;overflow:hidden">
                  <b style="left:0;top:0;width:144px;height:34px;background:#eff6ff"></b>
                  <b style="left:0;top:34px;width:144px;height:1px;background:#e2e8f0"></b>
                  <b style="left:0;top:69px;width:144px;height:1px;background:#e2e8f0"></b>
                  <b style="left:10px;top:7px;width:20px;height:20px;border-radius:10px;background:#3b82f6"></b>
                  <b style="left:10px;top:42px;width:20px;height:20px;border-radius:10px;background:#f59e0b"></b>
                  <b style="left:10px;top:77px;width:20px;height:20px;border-radius:10px;background:#10b981"></b>
                  <b style="left:38px;top:13px;width:70px;height:8px;border-radius:4px;background:#334155"></b>
                  <b style="left:38px;top:48px;width:56px;height:8px;border-radius:4px;background:#94a3b8"></b>
                  <b style="left:38px;top:83px;width:84px;height:8px;border-radius:4px;background:#94a3b8"></b></b>"#,
            paint: |p| {
                p.fill_rect(rect(0.0, 0.0, 160.0, 120.0), hex(0xf8fafcff));
                let card = round(8.0, 8.0, 144.0, 104.0, 12.0);
                p.shadow(&card, &under(0.0, 0.0, 0.0, 1.0, 0x0f172a14));
                p.shadow(&card, &under(0.0, 1.0, 2.0, 0.0, 0x00000022));
                p.fill_rrect(&card, &hex(0xffffffff).into());
                p.save();
                p.clip_rrect(&card);
                p.transform(&Affine::translate(8.0, 8.0));
                p.fill_rect(rect(0.0, 0.0, 144.0, 34.0), hex(0xeff6ffff));
                p.fill_rect(rect(0.0, 34.0, 144.0, 1.0), hex(0xe2e8f0ff));
                p.fill_rect(rect(0.0, 69.0, 144.0, 1.0), hex(0xe2e8f0ff));
                let rows = [
                    (0x3b82f6ff, 70.0, 0x334155ff),
                    (0xf59e0bff, 56.0, 0x94a3b8ff),
                    (0x10b981ff, 84.0, 0x94a3b8ff),
                ];
                for (i, (dot, width, text)) in rows.into_iter().enumerate() {
                    let y = 35.0 * i as f32;
                    p.fill_rrect(&round(10.0, y + 7.0, 20.0, 20.0, 10.0), &hex(dot).into());
                    p.fill_rrect(&round(38.0, y + 13.0, width, 8.0, 4.0), &hex(text).into());
                }
                p.restore();
            },
        },
    ]
}
