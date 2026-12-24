//! Colors in a document, which editors show as small squares and let people choose.

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_ir::const_intrinsics::color;

use crate::pictures::{color_of, hex};
use crate::protocol::{Problem, Reply, range, text_edit};
use crate::question::Question;
use crate::walk::{Node, visit};

/// Answers `textDocument/documentColor`.
pub fn reply(question: &Question) -> Reply {
    let mut out: Vec<Json> = Vec::new();
    let mut last: Option<Span> = None;
    visit(&question.parsed().module, &mut |node| {
        let Node::Expr(expr) = node else {
            return;
        };
        // `(#fff)` is one color, not two.
        if last.is_some_and(|last| last.start <= expr.span.start && expr.span.end <= last.end) {
            return;
        }
        if let Some(color) = color_of(expr) {
            last = Some(expr.span);
            let channel = |shift: u32| f64::from(color >> shift & 0xff) / 255.0;
            out.push(obj! {
                "range" => range(question.source(), expr.span),
                "color" => obj! {
                    "red" => channel(24),
                    "green" => channel(16),
                    "blue" => channel(8),
                    "alpha" => channel(0),
                },
            });
        }
    });
    Ok(out.into())
}

/// Answers `textDocument/colorPresentation`.
pub fn presentations(question: &Question) -> Reply {
    let channel = |name: &str| {
        let value = question
            .params
            .get("color")
            .and_then(|color| color.get(name)?.as_f64());
        value.map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u32)
    };
    let (Some(red), Some(green), Some(blue)) = (channel("red"), channel("green"), channel("blue"))
    else {
        return Err(Problem::Invalid(
            "a color needs `red`, `green` and `blue`".into(),
        ));
    };
    let alpha = channel("alpha").unwrap_or(255);
    let color = red << 24 | green << 16 | blue << 8 | alpha;
    let span = question.span()?;
    let written = question.project.sources().slice(span);
    let mut texts = vec![hex(color), in_oklch(color)];
    if written.starts_with("oklch") {
        texts.swap(0, 1);
    }
    let texts = texts.into_iter().map(|text| {
        obj! { "label" => text.as_str(), "textEdit" => text_edit(question.source(), span, &text) }
    });
    Ok(Json::Arr(texts.collect()))
}

/// The same color as `oklch(0.7, 0.1, 230.0)`, with as many digits as it needs to be the same.
fn in_oklch(color: u32) -> String {
    let (lightness, chroma, hue) = (
        color::lightness(color),
        color::chroma(color),
        color::hue(color),
    );
    let mut out = String::new();
    for digits in 2..6 {
        let round = |value: f64, digits: usize| {
            let text = format!("{value:.digits$}");
            let text = text.trim_end_matches('0');
            if text.ends_with('.') {
                format!("{text}0")
            } else {
                text.to_owned()
            }
        };
        let parts = [
            round(lightness, digits + 1),
            round(chroma, digits + 1),
            round(hue, digits - 1),
        ];
        let [l, c, h] = parts.each_ref().map(|part| part.parse().unwrap_or(0.0));
        out = format!("oklch({}", parts.join(", "));
        if color::oklch(l, c, h, 1.0) >> 8 == color >> 8 {
            break;
        }
    }
    let alpha = color & 0xff;
    if alpha != 0xff {
        out.push_str(&format!(", alpha: {:.1}%", f64::from(alpha) / 2.55));
    }
    out + ")"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_color_can_be_written() {
        for color in [
            0x2bc0deff, 0x000000ff, 0xffffffff, 0x808080ff, 0xff0000ff, 0x01fe7aff,
        ] {
            let text = in_oklch(color);
            let parsed = mosaic_syntax::parse(mosaic_base::FileId(0), &format!("const a = {text}"));
            let mosaic_syntax::ast::ItemKind::Const(a) = &parsed.module.items[0].kind else {
                panic!("{text}")
            };
            assert_eq!(color_of(&a.value).map(hex), Some(hex(color)), "{text}");
        }
        assert!(in_oklch(0x2bc0de80).ends_with(", alpha: 50.2%)"));
    }
}
