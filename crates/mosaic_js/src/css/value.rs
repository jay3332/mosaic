//! Constants of a program as values of properties, and their text. Their parts are in the order of `std/core/style.mos`.

use mosaic_ir::{Const, Conversion, Expr, ExprKind, TokenId};

use super::length::Length;
use super::text::{color, number, percent, px, quoted};

/// The expression inside of optionals and conversions that change nothing.
pub(crate) fn bare(mut e: &Expr) -> &Expr {
    while let ExprKind::Some(inner)
    | ExprKind::Convert(Conversion::Wrap | Conversion::Refine, inner) = &e.kind
    {
        e = inner;
    }
    e
}

pub(crate) fn float(e: &Expr) -> f64 {
    match bare(e).kind {
        ExprKind::Const(Const::Float(v)) => v,
        ExprKind::Const(Const::Int(v)) => v as f64,
        _ => f64::NAN,
    }
}

pub(crate) fn int(e: &Expr) -> i64 {
    match bare(e).kind {
        ExprKind::Const(Const::Int(v)) => i64::try_from(v).unwrap_or(i64::MAX),
        ExprKind::Const(Const::Float(v)) => v as i64,
        _ => 0,
    }
}

pub(crate) fn boolean(e: &Expr) -> bool {
    matches!(bare(e).kind, ExprKind::Const(Const::Bool(true)))
}

pub(crate) fn string(e: &Expr) -> &str {
    match &bare(e).kind {
        ExprKind::Const(Const::Str(text)) => text.as_str(),
        _ => "",
    }
}

pub(crate) fn rgba(e: &Expr) -> u32 {
    match bare(e).kind {
        ExprKind::Const(Const::Color(v)) => v,
        _ => 0,
    }
}

/// The number of an enum case, or of a `bool` where a property takes one for on and off, and what the case holds.
pub(crate) fn case(e: &Expr) -> Option<(u32, &[Expr])> {
    match &bare(e).kind {
        ExprKind::Variant(case, parts) => Some((*case, parts)),
        ExprKind::Const(Const::Bool(on)) => Some((u32::from(*on), &[])),
        _ => None,
    }
}

/// Whether two expressions surely have the same value, and calculating one of them does nothing else. False for all that has locals or calls something.
pub(crate) fn repeats(a: &Expr, b: &Expr) -> bool {
    use ExprKind as E;
    let all =
        |a: &[Expr], b: &[Expr]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| repeats(a, b));
    a.ty == b.ty
        && match (&a.kind, &b.kind) {
            (E::Const(Const::Float(a)), E::Const(Const::Float(b))) => a.to_bits() == b.to_bits(),
            (E::Const(a), E::Const(b)) => a == b,
            (E::None, E::None) => true,
            (E::Cell(a), E::Cell(b)) => a == b,
            (E::Token(a), E::Token(b)) => a == b,
            (E::Some(a), E::Some(b)) => repeats(a, b),
            (E::Convert(c, a), E::Convert(d, b)) => c == d && repeats(a, b),
            (E::Field(a, i), E::Field(b, j)) => i == j && repeats(a, b),
            (E::Unary(o, a), E::Unary(p, b)) => o == p && repeats(a, b),
            (E::Binary(o, a, c), E::Binary(p, b, d)) => o == p && repeats(a, b) && repeats(c, d),
            (E::And(a, c), E::And(b, d)) | (E::Or(a, c), E::Or(b, d)) => {
                repeats(a, b) && repeats(c, d)
            }
            (E::If(a, c, Some(e)), E::If(b, d, Some(f))) => {
                repeats(a, b) && repeats(c, d) && repeats(e, f)
            }
            (E::Struct(a), E::Struct(b)) => all(a, b),
            (E::Variant(c, a), E::Variant(d, b)) => c == d && all(a, b),
            _ => false,
        }
}

/// The case of an enum that holds only a token, and which one that is, as in `.color(color.accent)`.
pub(crate) fn token_in(e: &Expr) -> Option<(u32, TokenId)> {
    let ExprKind::Variant(case, parts) = &bare(e).kind else {
        return None;
    };
    match &parts[..] {
        [
            Expr {
                kind: ExprKind::Token(id),
                ..
            },
        ] => Some((*case, *id)),
        _ => None,
    }
}

/// The parts of a struct, tuple or list.
pub(crate) fn parts(e: &Expr) -> &[Expr] {
    match &bare(e).kind {
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) | ExprKind::List(parts) => parts,
        _ => &[],
    }
}

/// A length, weight or percentage: none is below 0, and there is a largest one.
pub(crate) fn positive(value: f64) -> f64 {
    if value > 0.0 { value.min(1e9) } else { 0.0 }
}

/// `Extent`, and lengths by themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Extent {
    Auto,
    Hug,
    Weight(f64),
    Px(f64),
    Part(f64),
}

pub(crate) fn extent(e: &Expr) -> Extent {
    let Some((case, parts)) = case(e) else {
        return Extent::Px(positive(float(e)));
    };
    let part = || positive(parts.first().map_or(0.0, float));
    match case {
        0 => Extent::Auto,
        1 => Extent::Hug,
        2 => Extent::Weight(part()),
        3 => Extent::Px(part()),
        _ => Extent::Part(part()),
    }
}

/// The cases of `Tracks` with as many columns as fit: `.fit`, and `.fill` without those in which nothing stands.
pub(crate) const FIT: u8 = 1;
pub(crate) const FILL: u8 = 3;

/// The list in `Tracks`, if it is one.
fn listed(e: &Expr) -> Option<&[Expr]> {
    match case(e) {
        Some((2, list)) => Some(list.first().map_or(&[][..], parts)),
        _ => None,
    }
}

/// `Tracks` as `grid-template-columns`, and the number of columns. That is 1 for as many as fit, and the distance between them is in `--cg`.
pub(crate) fn columns(e: &Expr) -> (String, u32) {
    match (listed(e), case(e)) {
        (Some([]), _) => columns_of(1),
        (Some(list), _) => (list_of(list), list.len() as u32),
        (_, Some((case, [least, rest @ ..]))) if case != 0 => {
            let most = rest.first().and_then(most_columns);
            let most = most.map(|n| format!("{n}.5"));
            let least = Length::Px(positive(float(least)));
            let gap = Length::Text("var(--cg,0px)".into());
            let text = as_many(&least, most, &gap, case == u32::from(FILL));
            (text, 1)
        }
        (_, Some((_, [count, ..]))) => columns_of(int(count)),
        _ => columns_of(int(e)),
    }
}

/// As many equal columns as fit. `most` is their greatest number and a half. `fills` leaves out those in which nothing stands.
pub(crate) fn as_many(least: &Length, most: Option<String>, gap: &Length, fills: bool) -> String {
    let inner = |length: &Length| match length {
        length if length.is_zero() => "0px".into(),
        length => length.text(),
    };
    let mut least = format!("min({},100%)", inner(least));
    if let Some(most) = most {
        // That is how wide a column is when so many fit. If none is narrower, there are never more than the whole part of it.
        let gap = inner(gap);
        least = format!("max({least},(100% + {gap})/{most} - {gap})");
    }
    let word = if fills { "auto-fit" } else { "auto-fill" };
    format!("repeat({word},minmax({least},1fr))")
}

/// Nothing is wide enough for as many columns.
pub(crate) const NO_LIMIT: i64 = 1_000_000;

/// `most` of `Tracks`, if it is a limit.
pub(crate) fn most_columns(e: &Expr) -> Option<i64> {
    Some(int(e)).filter(|n| (1..NO_LIMIT).contains(n))
}

/// The rows of a grid as `grid-template-rows`.
pub(crate) fn rows(e: &Expr) -> String {
    match listed(e) {
        None | Some([]) => "none".into(),
        Some(list) => list_of(list),
    }
}

/// The sizes of columns or rows.
fn list_of(list: &[Expr]) -> String {
    let text = |e: &Expr| match extent(e) {
        Extent::Px(v) => px(v),
        Extent::Weight(w) => format!("minmax(0,{}fr)", number(w)),
        _ => "max-content".into(),
    };
    let texts: Vec<String> = list.iter().map(text).collect();
    short_list(&texts)
}

/// Whether one of the columns takes what is free.
pub(crate) fn columns_fill(e: &Expr) -> bool {
    listed(e).is_none_or(|columns| columns.is_empty() || has_weight(columns))
}

/// Whether one of the rows does.
pub(crate) fn rows_fill(e: &Expr) -> bool {
    listed(e).is_some_and(has_weight)
}

fn has_weight(list: &[Expr]) -> bool {
    let mut all = list.iter();
    all.any(|e| matches!(extent(e), Extent::Weight(_)))
}

fn columns_of(count: i64) -> (String, u32) {
    let count = count.clamp(1, 1000) as u32;
    let all = vec!["minmax(0,1fr)".to_string(); count as usize];
    (short_list(&all), count)
}

/// Equal columns are written once if that is shorter.
fn short_list(texts: &[String]) -> String {
    let long = texts.join(" ");
    let short = format!("repeat({},{})", texts.len(), texts[0]);
    let same = texts.iter().all(|text| *text == texts[0]);
    if same && short.len() < long.len() {
        short
    } else {
        long
    }
}

/// How the longer side of the box is written in a gradient that goes outward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Longer {
    /// Its length in px, as bits of an `f32`.
    Px(u32),
    /// By the size of the nearest element around that can be asked for it.
    Asked,
    /// About, for elements that can't have others in them.
    Guessed,
}

/// The distance from the middle of a gradient to the farthest side, as a part of the longer one. `None` if it can be a part of the other one.
fn farthest(x: f64, y: f64) -> Option<f64> {
    let (across, down) = (x.max(1.0 - x), y.max(1.0 - y));
    (across == down).then_some(across)
}

/// Whether a gradient that goes outward is anywhere in a paint, and CSS has no size for it that follows the longer side. It has one if the farthest side always
/// belongs to that.
pub(crate) fn goes_outward(e: &Expr) -> bool {
    match case(e) {
        Some((2, [x, y, ..])) => {
            let is_known = |e: &Expr| matches!(bare(e).kind, ExprKind::Const(_));
            !is_known(x) || !is_known(y) || farthest(float(x), float(y)).is_none()
        }
        Some((4, layers)) => layers.iter().flat_map(parts).any(goes_outward),
        _ => false,
    }
}

/// `Paint` as `background`.
pub(crate) fn paint(e: &Expr, longer: Longer, address: &dyn Fn(&str) -> String) -> String {
    let mut layers = Vec::new();
    paint_layers(e, longer, address, &mut layers);
    // What is behind something that can't be seen through can't be seen.
    if let Some(last) = layers.iter().position(|(_, opaque)| *opaque) {
        layers.truncate(last + 1);
    }
    let last = layers.len().saturating_sub(1);
    let text = |(i, (text, _)): (usize, (String, bool))| {
        let is_color = !text.contains('(');
        if is_color && i < last {
            format!("linear-gradient({text} 0 0)")
        } else {
            text
        }
    };
    let texts: Vec<String> = layers.into_iter().enumerate().map(text).collect();
    if texts.is_empty() {
        "0 0".into()
    } else {
        texts.join(",")
    }
}

/// Texts of the layers of a paint, and whether each is a color that hides all behind it.
fn paint_layers(
    e: &Expr,
    longer: Longer,
    address: &dyn Fn(&str) -> String,
    out: &mut Vec<(String, bool)>,
) {
    let Some((case, parts)) = case(e) else {
        let rgba = rgba(e);
        if rgba & 0xff != 0 {
            out.push((color(rgba), rgba & 0xff == 0xff));
        }
        return;
    };
    let at = |x: &Expr, y: &Expr| {
        let (x, y) = (float(x), float(y));
        if (x, y) == (0.5, 0.5) {
            String::new()
        } else {
            format!(" at {} {}", percent(x), percent(y))
        }
    };
    let gradient = |name: &str, first: String, list: &Expr, scale: f64| {
        let list = self::parts(list);
        match list {
            [] => None,
            [only] => Some(color(rgba(&self::parts(only)[0]))),
            _ => Some(format!("{name}({first}{})", stops(list, scale))),
        }
    };
    let text = match (case, parts) {
        (0, [solid]) => return paint_layers(solid, longer, address, out),
        (1, [angle, list]) => {
            let angle = match number(float(angle)).as_str() {
                "180" => String::new(),
                "0" => "0deg,".into(),
                angle => format!("{angle}deg,"),
            };
            gradient("linear-gradient", angle, list, 1.0)
        }
        (2, [x, y, radius, list]) => {
            let radius = positive(float(radius));
            let guess = || {
                float(x)
                    .max(1.0 - float(x))
                    .max(float(y).max(1.0 - float(y)))
            };
            let farthest = match longer {
                Longer::Px(_) => None,
                Longer::Asked => farthest(float(x), float(y)),
                Longer::Guessed => Some(guess()),
            };
            if let Some(farthest) = farthest {
                let first = format!("circle farthest-side{},", at(x, y));
                out.extend(
                    gradient("radial-gradient", first, list, radius / farthest).map(as_layer),
                );
                return;
            }
            let radius = match longer {
                Longer::Px(side) => px(radius * f64::from(f32::from_bits(side))),
                _ => format!("{}cqmax", number(radius * 100.0)),
            };
            // A circle without a size would be as large as the box.
            let radius = if radius == "0" { "0px".into() } else { radius };
            gradient(
                "radial-gradient",
                format!("{radius}{},", at(x, y)),
                list,
                1.0,
            )
        }
        (3, [x, y, angle, list]) => {
            let angle = match number(float(angle)).as_str() {
                "0" => String::new(),
                angle => format!("from {angle}deg"),
            };
            let first = format!("{angle}{}", at(x, y));
            let first = first.trim_start();
            let comma = if first.is_empty() { "" } else { "," };
            gradient("conic-gradient", format!("{first}{comma}"), list, 1.0)
        }
        (4, [list]) => {
            for layer in self::parts(list) {
                paint_layers(layer, longer, address, out);
            }
            None
        }
        (5, [image]) => {
            let address = address(string(image));
            Some(format!("url({}) 50%/cover", unquoted_address(&address)))
        }
        _ => None,
    };
    out.extend(text.map(as_layer));
}

/// A layer, and whether it is a color that hides all behind it, as the gradient of a single color can be.
fn as_layer(text: String) -> (String, bool) {
    let opaque = !text.contains('(') && !(text.starts_with('#') && matches!(text.len(), 5 | 9));
    (text, opaque)
}

fn unquoted_address(address: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:?&=%~+,;@!*".contains(c);
    if address.chars().all(plain) {
        address.into()
    } else {
        quoted(address)
    }
}

fn stops(list: &[Expr], scale: f64) -> String {
    let last = list.len() - 1;
    let text = |(i, stop): (usize, &Expr)| {
        let [rgba_at, at] = parts(stop) else {
            return String::new();
        };
        let (color, at) = (color(rgba(rgba_at)), float(at) * scale);
        let usual = i == 0 && at == 0.0 || i == last && at == 1.0;
        if usual {
            color
        } else {
            format!("{color} {}", percent(at))
        }
    };
    list.iter()
        .enumerate()
        .map(text)
        .collect::<Vec<_>>()
        .join(",")
}

/// `Shadow` as `box-shadow`.
pub(crate) fn shadow(e: &Expr) -> String {
    let layers = parts(e).first().map(parts).unwrap_or_default();
    let texts: Vec<String> = layers.iter().filter_map(shadow_layer).collect();
    if texts.is_empty() {
        "none".into()
    } else {
        texts.join(",")
    }
}

fn shadow_layer(e: &Expr) -> Option<String> {
    let [x, y, blur, spread, tint, inset] = parts(e) else {
        return None;
    };
    let tint = rgba(tint);
    if tint & 0xff == 0 {
        return None;
    }
    let mut text = if boolean(inset) {
        "inset ".to_string()
    } else {
        String::new()
    };
    text += &format!("{} {}", px(float(x)), px(float(y)));
    let (blur, spread) = (px(positive(float(blur))), px(float(spread)));
    if (blur.as_str(), spread.as_str()) != ("0", "0") {
        text += &format!(" {blur}");
    }
    if spread != "0" {
        text += &format!(" {spread}");
    }
    Some(format!("{text} {}", color(tint)))
}

/// `Font` as `font`. Its `tracking`, `tabular` and `ligatures` are properties of their own.
pub(crate) fn font(e: &Expr) -> String {
    let [family, size, line, weight, _, italic, ..] = parts(e) else {
        return "inherit".into();
    };
    let limited = |e: &Expr, most: f64| px(positive(float(e)).min(most));
    let mut text = String::new();
    if boolean(italic) {
        text += "italic ";
    }
    let weight = int(weight).clamp(1, 1000);
    if weight != 400 {
        text += &format!("{weight} ");
    }
    let (size, line) = (limited(size, 10_000.0), limited(line, 100_000.0));
    let line = if line == "0" { "0px" } else { &line };
    format!("{text}{size}/{line} {}", family_list(string(family)))
}

/// `tracking` of a `Font` as `letter-spacing`.
pub(crate) fn tracking(e: &Expr) -> String {
    let tracking = parts(e).get(4).map_or(0.0, float);
    px(tracking.clamp(-10_000.0, 10_000.0))
}

/// Whether a `Font` has digits of equal width.
pub(crate) fn tabular(e: &Expr) -> bool {
    parts(e).get(6).is_some_and(boolean)
}

/// Whether a `Font` draws some letters and signs as one.
pub(crate) fn ligatures(e: &Expr) -> bool {
    parts(e).get(7).is_none_or(boolean)
}

/// A family with what to use when there is none with this name.
pub(crate) fn family_list(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "system" | "" => "system-ui,sans-serif".into(),
        "system_mono" => "ui-monospace,Menlo,Consolas,monospace".into(),
        "system_serif" => "ui-serif,Georgia,serif".into(),
        "system_rounded" => "ui-rounded,system-ui,sans-serif".into(),
        _ => format!("{},system-ui,sans-serif", family(name)),
    }
}

/// The name of a family. Words that mean something in CSS need quotes.
pub(crate) fn family(name: &str) -> String {
    let is_name = |word: &str| {
        word.starts_with(|c: char| c.is_ascii_alphabetic())
            && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let words = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "math",
        "emoji",
        "inherit",
        "initial",
        "unset",
        "revert",
        "revert-layer",
        "default",
        "none",
    ];
    let lower = name.to_ascii_lowercase();
    let reserved =
        words.contains(&lower.as_str()) || lower.starts_with("ui-") || lower == "system-ui";
    let plain = !name.is_empty() && !name.contains("  ") && name.split(' ').all(is_name);
    if plain && !reserved {
        name.into()
    } else {
        quoted(name)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use mosaic_ir::builder::{boolean, color, float, int, make, string};
    use mosaic_ir::{Expr, ExprKind, TypeTable};

    use super::*;

    pub fn variant(case: u32, parts: Vec<Expr>) -> Expr {
        make(ExprKind::Variant(case, parts), TypeTable::VOID)
    }

    pub fn structure(parts: Vec<Expr>) -> Expr {
        make(ExprKind::Struct(parts), TypeTable::VOID)
    }

    pub fn list(parts: Vec<Expr>) -> Expr {
        make(ExprKind::List(parts), TypeTable::VOID)
    }

    pub fn font_of(size: f64, weight: i32, tracking: f64) -> Expr {
        structure(vec![
            string("system"),
            float(size),
            float(size * 1.5),
            int(weight),
            float(tracking),
            boolean(false),
            boolean(false),
            boolean(true),
        ])
    }

    fn stop(rgba: u32, at: f64) -> Expr {
        structure(vec![color(rgba), float(at)])
    }

    fn painted(e: &Expr) -> String {
        paint(e, Longer::Asked, &|path| format!("assets/{path}"))
    }

    #[test]
    fn paints() {
        let two = || list(vec![stop(0xff0000ff, 0.0), stop(0x0000ffff, 1.0)]);
        let linear = |angle| variant(1, vec![float(angle), two()]);
        assert_eq!(painted(&variant(0, vec![color(0xffffffff)])), "#fff");
        assert_eq!(painted(&color(0)), "0 0");
        assert_eq!(painted(&linear(180.0)), "linear-gradient(red,#00f)");
        assert_eq!(painted(&linear(90.0)), "linear-gradient(90deg,red,#00f)");
        let late = list(vec![stop(0xff0000ff, 0.25), stop(0x0000ff80, 0.5)]);
        let radial = variant(2, vec![float(0.5), float(0.0), float(0.5), late]);
        assert_eq!(
            painted(&radial),
            "radial-gradient(50cqmax at 50% 0,red 25%,#0000ff80 50%)"
        );
        let known = paint(&radial, Longer::Px(200f32.to_bits()), &|_| String::new());
        assert_eq!(
            known,
            "radial-gradient(100px at 50% 0,red 25%,#0000ff80 50%)"
        );
        // From the middle, the farthest side is half of the longer one away.
        let even = |x: f64, r: f64| variant(2, vec![float(x), float(x), float(r), two()]);
        assert_eq!(
            painted(&even(0.5, 0.5)),
            "radial-gradient(circle farthest-side,red,#00f)"
        );
        assert_eq!(
            painted(&even(0.5, 0.25)),
            "radial-gradient(circle farthest-side,red,#00f 50%)"
        );
        assert_eq!(
            painted(&even(0.0, 1.0)),
            "radial-gradient(circle farthest-side at 0 0,red,#00f)"
        );
        assert!(goes_outward(&radial) && !goes_outward(&even(0.0, 1.0)));
        let conic = variant(3, vec![float(0.5), float(0.5), float(0.0), two()]);
        assert_eq!(painted(&conic), "conic-gradient(red,#00f)");
        // A color in front of something is a gradient of itself, and nothing behind an opaque one is painted.
        let layers = vec![
            color(0x00000080),
            linear(180.0),
            color(0xffffffff),
            linear(90.0),
        ];
        let layers = variant(4, vec![list(layers)]);
        assert_eq!(
            painted(&layers),
            "linear-gradient(#00000080 0 0),linear-gradient(red,#00f),#fff"
        );
        assert!(goes_outward(&variant(
            4,
            vec![list(vec![linear(0.0), radial])]
        )));
        assert!(!goes_outward(&layers));
        let picture = variant(5, vec![string("a b.png")]);
        assert_eq!(painted(&picture), "url(\"assets/a b.png\") 50%/cover");
    }

    #[test]
    fn shadows_and_fonts() {
        let layer = |x: f64, blur: f64, spread: f64, inset| {
            let numbers = [x, 1.0, blur, spread].map(float);
            let rest = [color(0x00000080), boolean(inset)];
            structure(numbers.into_iter().chain(rest).collect())
        };
        let shadow_of = |layers| shadow(&structure(vec![list(layers)]));
        assert_eq!(shadow_of(vec![]), "none");
        assert_eq!(
            shadow_of(vec![
                layer(0.0, 2.0, 0.0, false),
                layer(1.0, 0.0, -2.0, true)
            ]),
            "0 1px 2px #00000080,inset 1px 1px 0 -2px #00000080"
        );
        assert_eq!(
            font(&font_of(14.0, 500, 0.0)),
            "500 14px/21px system-ui,sans-serif"
        );
        assert_eq!(
            font(&font_of(16.0, 400, 0.0)),
            "16px/24px system-ui,sans-serif"
        );
        assert_eq!(tracking(&font_of(16.0, 400, -0.5)), "-.5px");
        assert_eq!(family("Inter Display"), "Inter Display");
        assert_eq!(family("serif"), "\"serif\"");
        assert_eq!(family("Font 2"), "\"Font 2\"");
    }

    #[test]
    fn tracks() {
        let count = |n| columns(&variant(0, vec![int(n)]));
        assert_eq!(count(1), ("minmax(0,1fr)".into(), 1));
        assert_eq!(count(3), ("repeat(3,minmax(0,1fr))".into(), 3));
        let fit = |case, most| columns(&variant(case, vec![float(240.0), int(most)])).0;
        assert_eq!(fit(1, 0), "repeat(auto-fill,minmax(min(240px,100%),1fr))");
        assert_eq!(fit(3, 0), "repeat(auto-fit,minmax(min(240px,100%),1fr))");
        let gap = "var(--cg,0px)";
        assert_eq!(
            fit(1, 3),
            format!(
                "repeat(auto-fill,minmax(max(min(240px,100%),(100% + {gap})/3.5 - {gap}),1fr))"
            )
        );
        let of = |all| variant(2, vec![list(all)]);
        let sizes = of(vec![
            float(200.0),
            variant(1, vec![]),
            variant(2, vec![float(2.0)]),
        ]);
        let text = "200px max-content minmax(0,2fr)";
        assert_eq!(columns(&sizes), (text.into(), 3));
        assert_eq!(rows(&sizes), text);
        assert_eq!(rows(&of(vec![])), "none");
        assert!(rows_fill(&sizes) && !rows_fill(&of(vec![variant(1, vec![])])));
    }
}
