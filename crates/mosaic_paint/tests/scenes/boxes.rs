//! Rectangles, borders and shadows.

use mosaic_paint::{Border, Gradient, GradientShape, LineStyle, RRect, Side};

use super::{Scene, at, dashes, hex, linear, rect, round, shadow, stops, under};

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            name: "rects",
            html: r#"
                <b style="left:10px;top:10px;width:70px;height:50px;background:#2bc0de"></b>
                <b style="left:80px;top:10px;width:70px;height:50px;background:#e8468c"></b>
                <b style="left:10px;top:60px;width:70px;height:50px;background:#fbbf24"></b>
                <b style="left:80px;top:60px;width:70px;height:50px;background:#10b981"></b>
                <b style="left:40px;top:35px;width:80px;height:50px;background:#1e293b80"></b>"#,
            paint: |p| {
                p.fill_rect(rect(10.0, 10.0, 70.0, 50.0), hex(0x2bc0deff));
                p.fill_rect(rect(80.0, 10.0, 70.0, 50.0), hex(0xe8468cff));
                p.fill_rect(rect(10.0, 60.0, 70.0, 50.0), hex(0xfbbf24ff));
                p.fill_rect(rect(80.0, 60.0, 70.0, 50.0), hex(0x10b981ff));
                p.fill_rect(rect(40.0, 35.0, 80.0, 50.0), hex(0x1e293b80));
            },
        },
        Scene {
            name: "fractions",
            html: r##"{svg}
                <rect x="10.25" y="10.5" width="60.5" height="40.25" fill="#2563eb"/>
                <rect x="80.1" y="10.7" width="0.6" height="100" fill="#000"/>
                <rect x="90.5" y="10" width="1" height="100" fill="#000"/>
                <rect x="100" y="20.3" width="50" height="0.4" fill="#000"/>
                <rect x="100.4" y="40.6" width="49.3" height="60.1" rx="7.5" fill="#dc2626"/>
                <rect x="10.4" y="60.6" width="55" height="49.3" fill="#05966980"/></svg>"##,
            paint: |p| {
                p.fill_rect(rect(10.25, 10.5, 60.5, 40.25), hex(0x2563ebff));
                p.fill_rect(rect(80.1, 10.7, 0.6, 100.0), hex(0x000000ff));
                p.fill_rect(rect(90.5, 10.0, 1.0, 100.0), hex(0x000000ff));
                p.fill_rect(rect(100.0, 20.3, 50.0, 0.4), hex(0x000000ff));
                let shape = round(100.4, 40.6, 49.3, 60.1, 7.5);
                p.fill_rrect(&shape, &hex(0xdc2626ff).into());
                p.fill_rect(rect(10.4, 60.6, 55.0, 49.3), hex(0x05966980));
            },
        },
        Scene {
            name: "rounded",
            html: r#"
                <b style="left:10px;top:10px;width:40px;height:40px;background:#111;border-radius:2px"></b>
                <b style="left:60px;top:10px;width:40px;height:40px;background:#111;border-radius:8px"></b>
                <b style="left:110px;top:10px;width:40px;height:40px;background:#111;border-radius:20px"></b>
                <b style="left:10px;top:60px;width:90px;height:20px;background:#111;border-radius:99px"></b>
                <b style="left:110px;top:60px;width:20px;height:50px;background:#1118;border-radius:99px"></b>
                <b style="left:10px;top:90px;width:90px;height:20px;background:#111;border-radius:50%"></b>
                <b style="left:140px;top:60px;width:6px;height:6px;background:#111;border-radius:3px"></b>
                <b style="left:140px;top:75px;width:3px;height:3px;background:#111;border-radius:2px"></b>"#,
            paint: |p| {
                let black = hex(0x111111ff).into();
                p.fill_rrect(&round(10.0, 10.0, 40.0, 40.0, 2.0), &black);
                p.fill_rrect(&round(60.0, 10.0, 40.0, 40.0, 8.0), &black);
                p.fill_rrect(&round(110.0, 10.0, 40.0, 40.0, 20.0), &black);
                p.fill_rrect(&round(10.0, 60.0, 90.0, 20.0, 99.0), &black);
                p.fill_rrect(
                    &round(110.0, 60.0, 20.0, 50.0, 99.0),
                    &hex(0x11111188).into(),
                );
                let oval = RRect::with_radii(rect(10.0, 90.0, 90.0, 20.0), [at(45.0, 10.0); 4]);
                p.fill_rrect(&oval, &black);
                p.fill_rrect(&round(140.0, 60.0, 6.0, 6.0, 3.0), &black);
                p.fill_rrect(&round(140.0, 75.0, 3.0, 3.0, 2.0), &black);
            },
        },
        Scene {
            name: "four_radii",
            html: r#"
                <b style="left:10px;top:10px;width:140px;height:60px;background:#7c3aed;border-radius:40px 10px 25px 0"></b>
                <b style="left:10px;top:80px;width:60px;height:30px;background:#0891b2;border-radius:30px 6px / 12px 24px"></b>
                <b style="left:80px;top:80px;width:70px;height:30px;background:#ea580c;border-radius:60px 60px 0 0"></b>"#,
            paint: |p| {
                let shape = RRect::new(rect(10.0, 10.0, 140.0, 60.0), [40.0, 10.0, 25.0, 0.0]);
                p.fill_rrect(&shape, &hex(0x7c3aedff).into());
                let shape = RRect::with_radii(
                    rect(10.0, 80.0, 60.0, 30.0),
                    [at(30.0, 12.0), at(6.0, 24.0), at(30.0, 12.0), at(6.0, 24.0)],
                );
                p.fill_rrect(&shape, &hex(0x0891b2ff).into());
                let shape = RRect::new(rect(80.0, 80.0, 70.0, 30.0), [60.0, 60.0, 0.0, 0.0]);
                p.fill_rrect(&shape, &hex(0xea580cff).into());
            },
        },
        Scene {
            name: "borders",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:40px;border:1px solid #94a3b8"></b>
                <b style="left:85px;top:10px;width:60px;height:40px;border:1px solid #334155;border-radius:8px"></b>
                <b style="left:10px;top:65px;width:60px;height:40px;border:2px solid #0ea5e9;border-radius:12px;background:#e0f2fe"></b>
                <b style="left:85px;top:65px;width:60px;height:40px;border:8px solid #be123c80;border-radius:16px"></b>"#,
            paint: |p| {
                let shape = round(10.0, 10.0, 60.0, 40.0, 0.0);
                p.border(&shape, &Border::solid(1.0), &hex(0x94a3b8ff).into());
                let shape = round(85.0, 10.0, 60.0, 40.0, 8.0);
                p.border(&shape, &Border::solid(1.0), &hex(0x334155ff).into());
                let shape = round(10.0, 65.0, 60.0, 40.0, 12.0);
                p.fill_rrect(&shape.inset(1.0, 1.0, 1.0, 1.0), &hex(0xe0f2feff).into());
                p.border(&shape, &Border::solid(2.0), &hex(0x0ea5e9ff).into());
                let shape = round(85.0, 65.0, 60.0, 40.0, 16.0);
                p.border(&shape, &Border::solid(8.0), &hex(0xbe123c80).into());
            },
        },
        Scene {
            name: "border_sides",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:40px;border:0 solid #475569;border-bottom-width:1px"></b>
                <b style="left:85px;top:10px;width:60px;height:40px;border:solid #475569;border-width:2px 6px 10px 1px;border-radius:12px"></b>
                <b style="left:10px;top:65px;width:60px;height:40px;border:0 solid #16a34a;border-left-width:6px;border-radius:8px;background:#dcfce7"></b>
                <b style="left:85px;top:65px;width:60px;height:40px;border:solid #9333ea;border-width:0 0 4px 4px;border-radius:0 0 0 20px"></b>"#,
            paint: |p| {
                let sides = |widths| Border {
                    widths,
                    style: LineStyle::Solid,
                };
                let shape = round(10.0, 10.0, 60.0, 40.0, 0.0);
                p.border(
                    &shape,
                    &sides([0.0, 0.0, 1.0, 0.0]),
                    &hex(0x475569ff).into(),
                );
                let shape = round(85.0, 10.0, 60.0, 40.0, 12.0);
                p.border(
                    &shape,
                    &sides([2.0, 6.0, 10.0, 1.0]),
                    &hex(0x475569ff).into(),
                );
                let shape = round(10.0, 65.0, 60.0, 40.0, 8.0);
                p.fill_rrect(&shape, &hex(0xdcfce7ff).into());
                p.border(
                    &shape,
                    &sides([0.0, 0.0, 0.0, 6.0]),
                    &hex(0x16a34aff).into(),
                );
                let shape = RRect::new(rect(85.0, 65.0, 60.0, 40.0), [0.0, 0.0, 0.0, 20.0]);
                p.border(
                    &shape,
                    &sides([0.0, 0.0, 4.0, 4.0]),
                    &hex(0x9333eaff).into(),
                );
            },
        },
        // Every side has a color and a style of its own.
        Scene {
            name: "border_colors",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:40px;border:solid;border-width:8px 12px 4px 16px;border-color:#dc2626 #16a34a #2563eb #f59e0b"></b>
                <b style="left:85px;top:10px;width:60px;height:40px;border:1px solid #94a3b8;border-left:5px solid #7c3aed;border-radius:8px"></b>
                <b style="left:10px;top:65px;width:60px;height:40px;border:solid;border-width:8px 4px;border-color:#dc262680 #16a34a80;border-radius:20px"></b>
                <b style="left:85px;top:65px;width:60px;height:40px;border:6px solid #475569;border-bottom:6px dashed #db2777;border-right-color:#0ea5e9"></b>"#,
            paint: |p| {
                let side = |width, color| Side {
                    width,
                    style: LineStyle::Solid,
                    color: hex(color),
                };
                p.border_sides(
                    &round(10.0, 10.0, 60.0, 40.0, 0.0),
                    &[
                        side(8.0, 0xdc2626ff),
                        side(12.0, 0x16a34aff),
                        side(4.0, 0x2563ebff),
                        side(16.0, 0xf59e0bff),
                    ],
                );
                let gray = side(1.0, 0x94a3b8ff);
                p.border_sides(
                    &round(85.0, 10.0, 60.0, 40.0, 8.0),
                    &[gray, gray, gray, side(5.0, 0x7c3aedff)],
                );
                let (red, green) = (side(8.0, 0xdc262680), side(4.0, 0x16a34a80));
                p.border_sides(
                    &round(10.0, 65.0, 60.0, 40.0, 20.0),
                    &[red, green, red, green],
                );
                let gray = side(6.0, 0x475569ff);
                let dashed = Side {
                    style: LineStyle::Dashed,
                    ..side(6.0, 0xdb2777ff)
                };
                p.border_sides(
                    &round(85.0, 65.0, 60.0, 40.0, 0.0),
                    &[gray, side(6.0, 0x0ea5e9ff), dashed, gray],
                );
            },
        },
        // Corners that the inside has no room for.
        Scene {
            name: "border_corners",
            html: r#"
                <b style="left:5px;top:5px;width:70px;height:50px;background:#fde68a;border:6px solid #b45309;border-radius:50px 0"></b>
                <b style="left:85px;top:5px;width:70px;height:50px;border:solid #0f766e;border-width:20px 2px 2px;border-radius:25px 25px 0 0"></b>
                <b style="left:5px;top:65px;width:70px;height:50px;border:solid #4338ca;border-width:1px 1px 1px 16px;border-radius:8px 40px 40px 8px / 8px 25px 25px 8px"></b>
                <b style="left:85px;top:65px;width:70px;height:50px;border:10px solid #be123c80;border-radius:35px 0 35px 0 / 50px 0 0 0"></b>"#,
            paint: |p| {
                let sides = |widths| Border {
                    widths,
                    style: LineStyle::Solid,
                };
                let shape = RRect::new(rect(5.0, 5.0, 70.0, 50.0), [50.0, 0.0, 50.0, 0.0]);
                p.fill_rrect(&shape.inset(5.0, 5.0, 5.0, 5.0), &hex(0xfde68aff).into());
                p.border(&shape, &Border::solid(6.0), &hex(0xb45309ff).into());
                let shape = RRect::new(rect(85.0, 5.0, 70.0, 50.0), [25.0, 25.0, 0.0, 0.0]);
                p.border(
                    &shape,
                    &sides([20.0, 2.0, 2.0, 2.0]),
                    &hex(0x0f766eff).into(),
                );
                let radii = [at(8.0, 8.0), at(40.0, 25.0), at(40.0, 25.0), at(8.0, 8.0)];
                let shape = RRect::with_radii(rect(5.0, 65.0, 70.0, 50.0), radii);
                p.border(
                    &shape,
                    &sides([1.0, 1.0, 1.0, 16.0]),
                    &hex(0x4338caff).into(),
                );
                let radii = [at(35.0, 50.0), at(0.0, 0.0), at(35.0, 0.0), at(0.0, 0.0)];
                let shape = RRect::with_radii(rect(85.0, 65.0, 70.0, 50.0), radii);
                p.border(&shape, &Border::solid(10.0), &hex(0xbe123c80).into());
            },
        },
        Scene {
            name: "dashed_corners",
            html: r#"
                <b style="left:5px;top:5px;width:45px;height:50px;border:4px dashed #475569;border-radius:20px / 10px"></b>
                <b style="left:57px;top:5px;width:45px;height:50px;border:6px dashed #475569;border-radius:4px"></b>
                <b style="left:110px;top:5px;width:45px;height:50px;border:5px dashed #47556980;border-radius:40px 0"></b>
                <b style="left:5px;top:65px;width:45px;height:50px;border:dashed #475569;border-width:2px 4px 8px 6px;border-radius:12px"></b>
                <b style="left:57px;top:65px;width:45px;height:50px;border:dashed #47556980;border-width:2px 4px 8px 6px"></b>
                <b style="left:110px;top:65px;width:45px;height:50px;border:dotted #47556980;border-width:2px 4px 8px 6px"></b>"#,
            paint: |p| {
                let (gray, light) = (hex(0x475569ff).into(), hex(0x47556980).into());
                let boxed = |x, y| rect(x, y, 45.0, 50.0);
                let shape = RRect::with_radii(boxed(5.0, 5.0), [at(20.0, 10.0); 4]);
                p.border(&shape, &dashes(4.0, LineStyle::Dashed), &gray);
                let shape = RRect::uniform(boxed(57.0, 5.0), 4.0);
                p.border(&shape, &dashes(6.0, LineStyle::Dashed), &gray);
                let shape = RRect::new(boxed(110.0, 5.0), [40.0, 0.0, 40.0, 0.0]);
                p.border(&shape, &dashes(5.0, LineStyle::Dashed), &light);
                let sides = |style| Border {
                    widths: [2.0, 4.0, 8.0, 6.0],
                    style,
                };
                let shape = RRect::uniform(boxed(5.0, 65.0), 12.0);
                p.border(&shape, &sides(LineStyle::Dashed), &gray);
                p.border(&boxed(57.0, 65.0).into(), &sides(LineStyle::Dashed), &light);
                p.border(
                    &boxed(110.0, 65.0).into(),
                    &sides(LineStyle::Dotted),
                    &light,
                );
            },
        },
        Scene {
            name: "dashed",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:40px;border:1px dashed #475569"></b>
                <b style="left:85px;top:10px;width:60px;height:40px;border:4px dashed #475569"></b>
                <b style="left:10px;top:65px;width:60px;height:40px;border:2px dashed #475569;border-radius:10px"></b>
                <b style="left:85px;top:65px;width:60px;height:40px;border:4px dashed #47556980;border-radius:16px"></b>"#,
            paint: |p| {
                let color = hex(0x475569ff).into();
                p.border(
                    &round(10.0, 10.0, 60.0, 40.0, 0.0),
                    &dashes(1.0, LineStyle::Dashed),
                    &color,
                );
                p.border(
                    &round(85.0, 10.0, 60.0, 40.0, 0.0),
                    &dashes(4.0, LineStyle::Dashed),
                    &color,
                );
                p.border(
                    &round(10.0, 65.0, 60.0, 40.0, 10.0),
                    &dashes(2.0, LineStyle::Dashed),
                    &color,
                );
                let color = hex(0x47556980).into();
                p.border(
                    &round(85.0, 65.0, 60.0, 40.0, 16.0),
                    &dashes(4.0, LineStyle::Dashed),
                    &color,
                );
            },
        },
        Scene {
            name: "dotted",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:40px;border:1px dotted #475569"></b>
                <b style="left:85px;top:10px;width:60px;height:40px;border:4px dotted #475569"></b>
                <b style="left:10px;top:65px;width:60px;height:40px;border:3px dotted #475569;border-radius:10px"></b>
                <b style="left:85px;top:65px;width:60px;height:40px;border:dotted #47556980;border-width:4px 8px;border-radius:16px"></b>"#,
            paint: |p| {
                let color = hex(0x475569ff).into();
                p.border(
                    &round(10.0, 10.0, 60.0, 40.0, 0.0),
                    &dashes(1.0, LineStyle::Dotted),
                    &color,
                );
                p.border(
                    &round(85.0, 10.0, 60.0, 40.0, 0.0),
                    &dashes(4.0, LineStyle::Dotted),
                    &color,
                );
                p.border(
                    &round(10.0, 65.0, 60.0, 40.0, 10.0),
                    &dashes(3.0, LineStyle::Dotted),
                    &color,
                );
                let border = Border {
                    widths: [4.0, 8.0, 4.0, 8.0],
                    style: LineStyle::Dotted,
                };
                p.border(
                    &round(85.0, 65.0, 60.0, 40.0, 16.0),
                    &border,
                    &hex(0x47556980).into(),
                );
            },
        },
        Scene {
            name: "shadow_card",
            html: r#"
                <b style="left:0;top:0;width:160px;height:120px;background:#f1f5f9"></b>
                <b style="left:25px;top:20px;width:110px;height:70px;background:#fff;border-radius:10px;
                    box-shadow:0 1px 3px #0000001a,0 10px 24px #0000002e"></b>"#,
            paint: |p| {
                p.fill_rect(rect(0.0, 0.0, 160.0, 120.0), hex(0xf1f5f9ff));
                let shape = round(25.0, 20.0, 110.0, 70.0, 10.0);
                p.shadow(&shape, &under(0.0, 10.0, 24.0, 0.0, 0x0000002e));
                p.shadow(&shape, &under(0.0, 1.0, 3.0, 0.0, 0x0000001a));
                p.fill_rrect(&shape, &hex(0xffffffff).into());
            },
        },
        Scene {
            name: "shadow_large",
            html: r#"
                <b style="left:50px;top:40px;width:60px;height:30px;background:#6366f1;border-radius:15px;
                    box-shadow:0 20px 60px #6366f1"></b>"#,
            paint: |p| {
                let shape = round(50.0, 40.0, 60.0, 30.0, 15.0);
                p.shadow(&shape, &under(0.0, 20.0, 60.0, 0.0, 0x6366f1ff));
                p.fill_rrect(&shape, &hex(0x6366f1ff).into());
            },
        },
        Scene {
            name: "shadow_shapes",
            html: r#"
                <b style="left:15px;top:15px;width:50px;height:35px;border-radius:20px 0 8px 3px;box-shadow:0 0 6px 4px #0f172a"></b>
                <b style="left:95px;top:15px;width:50px;height:35px;border-radius:10px;box-shadow:0 12px 10px -6px #0f172a"></b>
                <b style="left:15px;top:70px;width:50px;height:35px;border-radius:12px;background:#fde04780;box-shadow:6px 6px 0 #0f172a"></b>
                <b style="left:95px;top:70px;width:50px;height:35px;border-radius:12px;background:#fde04780;box-shadow:4px 5px 4px 0 #0f172a80"></b>"#,
            paint: |p| {
                let shape = RRect::new(rect(15.0, 15.0, 50.0, 35.0), [20.0, 0.0, 8.0, 3.0]);
                p.shadow(&shape, &shadow(0.0, 0.0, 6.0, 4.0, 0x0f172aff));
                let shape = round(95.0, 15.0, 50.0, 35.0, 10.0);
                p.shadow(&shape, &shadow(0.0, 12.0, 10.0, -6.0, 0x0f172aff));
                let shape = round(15.0, 70.0, 50.0, 35.0, 12.0);
                p.shadow(&shape, &shadow(6.0, 6.0, 0.0, 0.0, 0x0f172aff));
                p.fill_rrect(&shape, &hex(0xfde04780).into());
                let shape = round(95.0, 70.0, 50.0, 35.0, 12.0);
                p.shadow(&shape, &shadow(4.0, 5.0, 4.0, 0.0, 0x0f172a80));
                p.fill_rrect(&shape, &hex(0xfde04780).into());
            },
        },
        Scene {
            name: "shadow_inset",
            html: r#"
                <b style="left:10px;top:10px;width:60px;height:45px;background:#e2e8f0;border-radius:10px;box-shadow:inset 0 2px 6px #0008"></b>
                <b style="left:90px;top:10px;width:60px;height:45px;background:#e2e8f0;box-shadow:inset 0 0 0 3px #2563eb"></b>
                <b style="left:10px;top:65px;width:60px;height:45px;background:#e2e8f0;border-radius:30px 6px;box-shadow:inset 6px 6px 12px 4px #000"></b>
                <b style="left:90px;top:65px;width:60px;height:45px;background:#e2e8f0;border-radius:22px;box-shadow:inset 0 -8px 16px -4px #dc2626"></b>"#,
            paint: |p| {
                let fill = hex(0xe2e8f0ff).into();
                let mut card = |shape: RRect, mut shadow: mosaic_paint::Shadow| {
                    shadow.inset = true;
                    p.fill_rrect(&shape, &fill);
                    p.shadow(&shape, &shadow);
                };
                card(
                    round(10.0, 10.0, 60.0, 45.0, 10.0),
                    shadow(0.0, 2.0, 6.0, 0.0, 0x00000088),
                );
                card(
                    round(90.0, 10.0, 60.0, 45.0, 0.0),
                    shadow(0.0, 0.0, 0.0, 3.0, 0x2563ebff),
                );
                card(
                    RRect::new(rect(10.0, 65.0, 60.0, 45.0), [30.0, 6.0, 30.0, 6.0]),
                    shadow(6.0, 6.0, 12.0, 4.0, 0x000000ff),
                );
                card(
                    round(90.0, 65.0, 60.0, 45.0, 22.0),
                    shadow(0.0, -8.0, 16.0, -4.0, 0xdc2626ff),
                );
            },
        },
        Scene {
            name: "linear_gradients",
            html: r#"
                <b style="left:5px;top:5px;width:45px;height:50px;background:linear-gradient(#f43f5e,#3b82f6)"></b>
                <b style="left:55px;top:5px;width:45px;height:50px;background:linear-gradient(90deg,#f43f5e,#3b82f6)"></b>
                <b style="left:105px;top:5px;width:50px;height:50px;background:linear-gradient(45deg,#f43f5e,#3b82f6)"></b>
                <b style="left:5px;top:60px;width:70px;height:55px;background:linear-gradient(200deg,#fde047,#16a34a 30%,#1e3a8a)"></b>
                <b style="left:80px;top:60px;width:75px;height:55px;border-radius:12px;background:linear-gradient(-30deg,#000,#fff0)"></b>"#,
            paint: |p| {
                let colors = [(0.0, 0xf43f5eff), (1.0, 0x3b82f6ff)];
                let r = rect(5.0, 5.0, 45.0, 50.0);
                p.fill_rrect(&r.into(), &(&linear(r, 180.0, &colors)).into());
                let r = rect(55.0, 5.0, 45.0, 50.0);
                p.fill_rrect(&r.into(), &(&linear(r, 90.0, &colors)).into());
                let r = rect(105.0, 5.0, 50.0, 50.0);
                p.fill_rrect(&r.into(), &(&linear(r, 45.0, &colors)).into());
                let r = rect(5.0, 60.0, 70.0, 55.0);
                let colors = [(0.0, 0xfde047ff), (0.3, 0x16a34aff), (1.0, 0x1e3a8aff)];
                p.fill_rrect(&r.into(), &(&linear(r, 200.0, &colors)).into());
                let shape = round(80.0, 60.0, 75.0, 55.0, 12.0);
                let colors = [(0.0, 0x000000ff), (1.0, 0xffffff00)];
                p.fill_rrect(&shape, &(&linear(shape.rect, -30.0, &colors)).into());
            },
        },
        Scene {
            name: "gradient_stops",
            html: r#"
                <b style="left:5px;top:5px;width:150px;height:30px;background:linear-gradient(90deg,#111 25%,#f97316 25%,#f97316 50%,#22c55e 50%,#22c55e 75%,#111 75%)"></b>
                <b style="left:5px;top:40px;width:150px;height:30px;background:linear-gradient(90deg,red,#ff0,#0f0,#0ff,#00f,#f0f,red)"></b>
                <b style="left:5px;top:75px;width:150px;height:40px;background:linear-gradient(100deg,#f000 10%,#f00 40%,#00f8 60%,#00f0 90%)"></b>"#,
            paint: |p| {
                let (black, orange, green) = (0x111111ff, 0xf97316ff, 0x22c55eff);
                let colors = [
                    (0.25, black),
                    (0.25, orange),
                    (0.5, orange),
                    (0.5, green),
                    (0.75, green),
                    (0.75, black),
                ];
                let r = rect(5.0, 5.0, 150.0, 30.0);
                p.fill_rrect(&r.into(), &(&linear(r, 90.0, &colors)).into());
                let colors = [
                    (0.0, 0xff0000ff),
                    (1.0 / 6.0, 0xffff00ff),
                    (2.0 / 6.0, 0x00ff00ff),
                    (3.0 / 6.0, 0x00ffffff),
                    (4.0 / 6.0, 0x0000ffff),
                    (5.0 / 6.0, 0xff00ffff),
                    (1.0, 0xff0000ff),
                ];
                let r = rect(5.0, 40.0, 150.0, 30.0);
                p.fill_rrect(&r.into(), &(&linear(r, 90.0, &colors)).into());
                let colors = [
                    (0.1, 0xff000000),
                    (0.4, 0xff0000ff),
                    (0.6, 0x0000ff88),
                    (0.9, 0x0000ff00),
                ];
                let r = rect(5.0, 75.0, 150.0, 40.0);
                p.fill_rrect(&r.into(), &(&linear(r, 100.0, &colors)).into());
            },
        },
        Scene {
            name: "radial_gradients",
            html: r#"
                <b style="left:5px;top:5px;width:70px;height:110px;background:radial-gradient(circle 40px at 35px 40px,#fff,#0ea5e9 60%,#0c4a6e)"></b>
                <b style="left:85px;top:5px;width:70px;height:50px;background:radial-gradient(35px 25px,#fde047,#ea580c)"></b>
                <b style="left:85px;top:65px;width:50px;height:50px;border-radius:50%;background:radial-gradient(circle 40px at 15px 12px,#fff,#be185d)"></b>"#,
            paint: |p| {
                let colors = stops(&[(0.0, 0xffffffff), (0.6, 0x0ea5e9ff), (1.0, 0x0c4a6eff)]);
                let gradient = Gradient::radial(at(40.0, 45.0), 40.0, colors);
                p.fill_rrect(&round(5.0, 5.0, 70.0, 110.0, 0.0), &(&gradient).into());
                let gradient = Gradient {
                    shape: GradientShape::Radial {
                        center: at(120.0, 30.0),
                        radius: at(35.0, 25.0),
                    },
                    stops: stops(&[(0.0, 0xfde047ff), (1.0, 0xea580cff)]),
                };
                p.fill_rrect(&round(85.0, 5.0, 70.0, 50.0, 0.0), &(&gradient).into());
                let colors = stops(&[(0.0, 0xffffffff), (1.0, 0xbe185dff)]);
                let gradient = Gradient::radial(at(100.0, 77.0), 40.0, colors);
                p.fill_rrect(&round(85.0, 65.0, 50.0, 50.0, 25.0), &(&gradient).into());
            },
        },
        Scene {
            name: "conic_gradients",
            html: r#"
                <b style="left:5px;top:5px;width:70px;height:70px;border-radius:50%;background:conic-gradient(red,#ff0,#0f0,#0ff,#00f,#f0f,red)"></b>
                <b style="left:85px;top:5px;width:70px;height:70px;background:conic-gradient(from 45deg at 20px 50px,#0f172a,#38bdf8)"></b>
                <b style="left:5px;top:85px;width:150px;height:30px;background:conic-gradient(#111 25%,#eee 25%,#eee 50%,#111 50%,#111 75%,#eee 75%)"></b>"#,
            paint: |p| {
                let colors = stops(&[
                    (0.0, 0xff0000ff),
                    (1.0 / 6.0, 0xffff00ff),
                    (2.0 / 6.0, 0x00ff00ff),
                    (3.0 / 6.0, 0x00ffffff),
                    (4.0 / 6.0, 0x0000ffff),
                    (5.0 / 6.0, 0xff00ffff),
                    (1.0, 0xff0000ff),
                ]);
                let gradient = Gradient::conic(at(40.0, 40.0), 0.0, colors);
                p.fill_rrect(&round(5.0, 5.0, 70.0, 70.0, 35.0), &(&gradient).into());
                let colors = stops(&[(0.0, 0x0f172aff), (1.0, 0x38bdf8ff)]);
                let gradient = Gradient::conic(at(105.0, 55.0), 45.0, colors);
                p.fill_rrect(&round(85.0, 5.0, 70.0, 70.0, 0.0), &(&gradient).into());
                let (dark, light) = (0x111111ff, 0xeeeeeeff);
                let colors = stops(&[
                    (0.25, dark),
                    (0.25, light),
                    (0.5, light),
                    (0.5, dark),
                    (0.75, dark),
                    (0.75, light),
                ]);
                let gradient = Gradient::conic(at(80.0, 100.0), 0.0, colors);
                p.fill_rrect(&round(5.0, 85.0, 150.0, 30.0, 0.0), &(&gradient).into());
            },
        },
        Scene {
            name: "button",
            html: r#"
                <b style="left:0;top:0;width:160px;height:120px;background:#0f172a"></b>
                <b style="left:20px;top:20px;width:120px;height:36px;border-radius:8px;background:linear-gradient(#6366f1,#4338ca);
                    box-shadow:0 4px 12px #6366f180,inset 0 1px 0 #fff4"></b>
                <b style="left:20px;top:70px;width:52px;height:30px;border-radius:15px;background:#22c55e"></b>
                <b style="left:44px;top:72px;width:26px;height:26px;border-radius:13px;background:#fff;box-shadow:0 2px 4px #0005"></b>
                <b style="left:90px;top:70px;width:50px;height:30px;border-radius:6px;background:#1e293b;border:1px solid #475569"></b>"#,
            paint: |p| {
                p.fill_rect(rect(0.0, 0.0, 160.0, 120.0), hex(0x0f172aff));
                let shape = round(20.0, 20.0, 120.0, 36.0, 8.0);
                p.shadow(&shape, &under(0.0, 4.0, 12.0, 0.0, 0x6366f180));
                let colors = [(0.0, 0x6366f1ff), (1.0, 0x4338caff)];
                p.fill_rrect(&shape, &(&linear(shape.rect, 180.0, &colors)).into());
                let mut top = shadow(0.0, 1.0, 0.0, 0.0, 0xffffff44);
                top.inset = true;
                p.shadow(&shape, &top);
                p.fill_rrect(
                    &round(20.0, 70.0, 52.0, 30.0, 15.0),
                    &hex(0x22c55eff).into(),
                );
                let shape = round(44.0, 72.0, 26.0, 26.0, 13.0);
                p.shadow(&shape, &under(0.0, 2.0, 4.0, 0.0, 0x00000055));
                p.fill_rrect(&shape, &hex(0xffffffff).into());
                let shape = round(90.0, 70.0, 50.0, 30.0, 6.0);
                p.fill_rrect(&shape.inset(0.5, 0.5, 0.5, 0.5), &hex(0x1e293bff).into());
                p.border(&shape, &Border::solid(1.0), &hex(0x475569ff).into());
            },
        },
    ]
}
