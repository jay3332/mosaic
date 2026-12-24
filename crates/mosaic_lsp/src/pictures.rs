//! Small pictures of colors and icons, for documentation that is shown as Markdown.

use mosaic_ir::const_intrinsics::color::oklch;
use mosaic_syntax::ast::{ArgKind, Expr, ExprKind, NumberValue, StrPart, Unit};

/// The color that an expression is, if that can be seen without running it: `#2bc0de`, `oklch(0.7, 0.1, 200)` or
/// `rgb(255, 0, 0)`.
pub fn color_of(value: &Expr) -> Option<u32> {
    match &value.kind {
        ExprKind::Color(color) => Some(*color),
        ExprKind::Paren(value) => color_of(value),
        ExprKind::Call(call) => {
            let ExprKind::Name(name) = &call.callee.kind else {
                return None;
            };
            let names: &[&str] = match name.as_str() {
                "oklch" => &["lightness", "chroma", "hue", "alpha"],
                "rgb" => &["red", "green", "blue", "alpha"],
                _ => return None,
            };
            let mut values = [None, None, None, Some(1.0)];
            for (i, arg) in call.args.as_ref()?.iter().enumerate() {
                let ArgKind::Value { name, value, .. } = &arg.kind else {
                    return None;
                };
                let at = match name {
                    Some(name) => names.iter().position(|n| name.name == *n)?,
                    None => i,
                };
                *values.get_mut(at)? = Some(number(value)?);
            }
            let [a, b, c, alpha] = values;
            let (a, b, c, alpha) = (a?, b?, c?, alpha?);
            if name.as_str() == "oklch" {
                return Some(oklch(a, b, c, alpha));
            }
            let byte = |n: f64| n.round().clamp(0.0, 255.0) as u32;
            Some(byte(a) << 24 | byte(b) << 16 | byte(c) << 8 | byte(alpha * 255.0))
        }
        _ => None,
    }
}

fn number(value: &Expr) -> Option<f64> {
    match &value.kind {
        ExprKind::Number(number) => {
            let value = match number.value {
                NumberValue::Int(n) => n as f64,
                NumberValue::Float(n) => n,
            };
            match number.unit {
                None => Some(value),
                Some(Unit::Percent) => Some(value / 100.0),
                Some(_) => None,
            }
        }
        ExprKind::Paren(value) => number(value),
        _ => None,
    }
}

/// `#2bc0de`, or `#2bc0de80` for a color that lets something through.
pub fn hex(color: u32) -> String {
    match color & 0xff {
        0xff => format!("#{:06x}", color >> 8),
        _ => format!("#{color:08x}"),
    }
}

/// A square in a color.
pub fn swatch(color: u32) -> String {
    let (rgb, alpha) = (color >> 8, f64::from(color & 0xff) / 255.0);
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' rx='3' \
         fill='#{rgb:06x}' fill-opacity='{alpha:.3}' stroke='#888' stroke-opacity='.5'/></svg>"
    );
    image(&svg)
}

/// The lines of an icon, from the value that declares it: `IconData("x", path: "M18 6 6 18")`.
pub fn icon_path(value: &Expr) -> Option<&str> {
    let ExprKind::Call(call) = &value.kind else {
        return None;
    };
    call.args.iter().flatten().find_map(|arg| match &arg.kind {
        ArgKind::Value {
            name: Some(name),
            value,
            ..
        } if name.name == "path" => match &value.kind {
            ExprKind::Str(parts) => match parts.as_slice() {
                [StrPart::Text(path)] => Some(path.as_str()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

/// An icon that can be seen on light and dark ground.
pub fn icon(path: &str, size: u32) -> String {
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' viewBox='0 0 24 24' fill='none' \
         stroke='#8a8f98' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='{path}'/></svg>"
    );
    image(&svg)
}

fn image(svg: &str) -> String {
    format!("![](data:image/svg+xml;base64,{})", base64(svg.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            match i <= three.len() {
                true => out.push(LETTERS[(bits >> (18 - 6 * i) & 63) as usize] as char),
                false => out.push('='),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use mosaic_base::FileId;
    use mosaic_syntax::ast::ItemKind;
    use mosaic_syntax::parse;

    use super::*;

    #[test]
    fn colors() {
        for (text, wanted) in [
            ("#2bc0de", Some("#2bc0de")),
            ("#2bc0de80", Some("#2bc0de80")),
            ("rgb(255, 128, 0)", Some("#ff8000")),
            (
                "rgb(blue: 1, red: 2, green: 3, alpha: 50%)",
                Some("#02030180"),
            ),
            ("oklch(1.0, 0.0, 0)", Some("#ffffff")),
            ("oklch(lightness: 0, chroma: 0, hue: 0)", Some("#000000")),
            ("rgb(255, 128)", None),
            ("rgb(x, 1, 2)", None),
            ("mix(#fff, #000)", None),
        ] {
            let parsed = parse(FileId(0), &format!("const a = {text}"));
            let ItemKind::Const(a) = &parsed.module.items[0].kind else {
                panic!("{text}")
            };
            assert_eq!(color_of(&a.value).map(hex).as_deref(), wanted, "{text}");
        }
    }

    #[test]
    fn letters() {
        for (text, wanted) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj")] {
            assert_eq!(base64(text.as_bytes()), wanted);
        }
    }
}
