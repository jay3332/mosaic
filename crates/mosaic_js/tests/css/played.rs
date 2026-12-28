//! `enter` and `exit` at many moments in a real browser, against the formulas of the specification.

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::builder::{boolean, float};
use mosaic_ir::style::{Cond, Style, StyleRule, Widths};
use mosaic_ir::{Expr, Program};
use mosaic_js::css::{Css, Meaning, Options, Played};

use super::browser;
use super::style::{structure, value, variant};
use super::trees::Rng;

/// Numbers of a transition, in the order of its fields. Of the offsets only the lengths.
type Far = [f64; 5];

/// One of these, but often the first.
fn any(rng: &mut Rng, of: &[f64]) -> f64 {
    if rng.below(2) == 0 {
        of[0]
    } else {
        of[rng.below(of.len())]
    }
}

/// A case of `Motion` with its numbers.
fn motion(rng: &mut Rng) -> (u32, Vec<f64>) {
    let delay = any(rng, &[0.0, 80.0]);
    match rng.below(3) {
        0 => (1, vec![400.0, 0.0, 0.0, 1.0, 1.0, delay]),
        1 => (1, vec![250.0, 0.16, 1.0, 0.3, 1.0, delay]),
        _ => (
            2,
            vec![
                any(rng, &[420.0, 180.0]),
                any(rng, &[38.0, 14.0, 60.0]),
                1.0,
                delay,
            ],
        ),
    }
}

#[test]
fn views_come_and_go_as_the_specification_says() {
    if !browser::is_there() {
        return;
    }
    let mut rng = Rng(browser::setting("MOSAIC_SEED", 1));
    let program = Program::default();
    let options = Options {
        can_mirror: true,
        ..Options::default()
    };
    let mut css = Css::new(&program, options);
    let mut facts = Vec::new();
    for _ in 0..browser::setting("MOSAIC_VIEWS", 400) {
        let own = [
            any(&mut rng, &[1.0, 0.5, 0.8]),
            any(&mut rng, &[0.0, 7.0]),
            any(&mut rng, &[0.0, -5.0]),
            any(&mut rng, &[1.0, 1.5, 0.5]),
            any(&mut rng, &[0.0, 90.0, 30.0]),
        ];
        let props = [
            PropId::Opacity,
            PropId::OffsetX,
            PropId::OffsetY,
            PropId::Scale,
            PropId::Rotate,
        ];
        let far: Far = [
            any(&mut rng, &[1.0, 0.0, 0.4]),
            any(&mut rng, &[0.0, 30.0, -8.0]),
            any(&mut rng, &[0.0, 12.0]),
            any(&mut rng, &[1.0, 0.9, 0.0]),
            any(&mut rng, &[0.0, -360.0, 45.0]),
        ];
        let (case, numbers) = motion(&mut rng);
        let (delay, repeats) = (any(&mut rng, &[0.0, 50.0]), rng.below(3) as u32);
        let floats = |list: &[f64]| list.iter().copied().map(float).collect::<Vec<Expr>>();
        // Parts of its own size. Of a view that is turned, only the ends are as the specification says.
        let share = match own[4] {
            0.0 => [
                any(&mut rng, &[0.0, 1.0, -0.5]),
                any(&mut rng, &[0.0, -1.0]),
            ],
            _ => [0.0, 0.0],
        };
        let [opacity, x, y, scale, rotate] = far;
        let offset = |length, part| structure(floats(&[length, part]));
        let mut parts = vec![float(opacity), offset(x, share[0]), offset(y, share[1])];
        parts.extend(floats(&[scale, rotate]));
        parts.extend([
            boolean(false),
            variant(case, floats(&numbers)),
            float(delay),
        ]);
        parts.extend([variant(repeats, vec![]), boolean(rng.below(2) == 0)]);
        let mut style = Style {
            base: props
                .into_iter()
                .zip(own)
                .map(|(prop, v)| (prop, value(&float(v))))
                .collect(),
            rules: Vec::new(),
        };
        // An opacity that isn't always the same.
        let varies = rng.below(2) == 0;
        if varies {
            style.rules.push(StyleRule {
                cond: Cond::WindowWidth(Widths {
                    from: 1.0,
                    below: f32::INFINITY,
                }),
                values: vec![(PropId::Opacity, value(&float(0.7)))],
            });
        }
        let is_enter = rng.below(4) != 0;
        let prop = if is_enter {
            PropId::Enter
        } else {
            PropId::Exit
        };
        style.base.push((prop, value(&structure(parts))));
        let view = css.view(
            NodeKind::Box,
            (&style, &[]),
            None,
            Meaning::default(),
            "view",
        );
        css.put_in_window(view);
        let mut own = own;
        if varies {
            own[0] = 0.7;
        }
        let repeats = if is_enter { repeats } else { 0 };
        facts.push(format!(
            "{own:?},{far:?},[{case},{numbers:?}],{delay:?},{repeats},{is_enter},{share:?}"
        ));
    }
    let sheet = css.finish();
    let mut text =
        String::from("<!doctype html><meta charset=utf-8><style>div{height:40px;width:20px}");
    text += &sheet.text;
    text += "</style><body class=C>";
    let mut views = Vec::new();
    for (view, fact) in sheet.views.iter().zip(facts) {
        text += &format!("<div class=\"{}\"></div>", view.classes[0]);
        let played = match (&view.enter, &view.exit) {
            (Some(Played::Script { text, .. }), None)
            | (None, Some(Played::Script { text, .. })) => text,
            (None, None) => "null",
            other => panic!("{other:?}"),
        };
        views.push(format!("[{fact},{played}]"));
    }
    let folder = browser::folder("css_played");
    std::fs::write(folder.join("page.html"), text).expect("a page");
    std::fs::write(
        folder.join("views.js"),
        format!("views = [\n{}\n]", views.join(",\n")),
    )
    .expect("the views");
    println!("{}", browser::run(&folder, "played.js"));
}
