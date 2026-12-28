//! Values of CSS that stand in quotes, as in `pad: "8px 16px"`.

use mosaic_base::FixStatus::{self, Certain, Likely};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{Dim, Ty, TyId, TypeTable};

use super::Body;

const GRADIENT: &str =
    "`gradient([color.accent, color.danger], angle: 90deg)` spreads colors along a line";
const PICTURE: &str = "a picture is a view of its own, and the first view in a `Box` is behind the others: `Box { Image(…); Text(…) }`";
const HSL: &str = "`oklch(lightness, chroma, hue)` makes colors by how light they look, how strong they are, and an angle for the hue";
const CALC: &str = "lengths are calculated like numbers, as in `self.width - 10px`, and `.fill` takes the space that is left";
/// An offset is the one length where both are added.
const SUM: &str = "`Offset(-8px, 100%)` adds a length and a part of the view's own size";
const VARIABLES: &str =
    "the variables of a page are the tokens of a theme here, such as `color.accent` and `space.md`";
const REM: &str = "lengths are in `px`, and `1rem` of a web page is `16px`; text sizes come from the tokens in `font`";
const WINDOW: &str = "`window.width` and `window.height` are the size of the window, and `.fill` takes the space that is left";

/// What a value of CSS is in Mosaic.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Css {
    /// What to write, and how sure that is.
    write: Option<(FixStatus, String)>,
    note: Option<&'static str>,
}

impl Css {
    fn write(status: FixStatus, new: impl Into<String>) -> Option<Css> {
        Some(Css {
            write: Some((status, new.into())),
            note: None,
        })
    }

    fn note(note: &'static str) -> Option<Css> {
        Some(Css {
            write: None,
            note: Some(note),
        })
    }

    /// Adds it to the message about the text at `span`, which is `written`.
    pub(super) fn say(self, mut diagnostic: Diagnostic, written: &str, span: Span) -> Diagnostic {
        diagnostic.notes.extend(self.note.map(str::to_owned));
        let Some((status, new)) = self.write else {
            return diagnostic;
        };
        let title = match in_quotes(written) == Some(&new) {
            true => "write it without quotes".to_owned(),
            false => format!("write `{new}`"),
        };
        diagnostic.fix(status, title, span, new)
    }
}

/// What stands in a text that is only written, without the quotes.
fn in_quotes(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['\\', '$', '"', '\n'])).then_some(inner)
}

/// `12` and `1.5`.
fn number(text: &str) -> Option<f64> {
    let is_plain = text.starts_with(|c: char| c.is_ascii_digit())
        && text.ends_with(|c: char| c.is_ascii_digit())
        && text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if is_plain { text.parse().ok() } else { None }
}

/// A length, and what it is called here. A number alone counts `px`.
fn length(text: &str) -> Option<(FixStatus, String)> {
    if let Some(count) = text.strip_suffix("px") {
        return number(count).map(|_| (Certain, text.to_owned()));
    }
    if let Some(count) = text.strip_suffix("rem").or_else(|| text.strip_suffix("em")) {
        return number(count).map(|count| (Likely, format!("{}px", count * 16.0)));
    }
    number(text).map(|_| (Likely, format!("{text}px")))
}

/// Lengths with spaces between them.
fn lengths(text: &str) -> Option<Vec<String>> {
    let all = text.split_whitespace().map(|one| Some(length(one)?.1));
    all.collect()
}

/// `name(a, b)`: what stands in the parentheses, also with spaces between.
fn arguments<'t>(text: &'t str, name: &str) -> Option<Vec<&'t str>> {
    let inner = text
        .strip_prefix(name)?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let parts = inner.split([',', '/', ' ']).map(str::trim);
    Some(parts.filter(|part| !part.is_empty()).collect())
}

/// `#fff` and `rgb(0, 0, 0)`.
fn color(text: &str) -> Option<Css> {
    if let Some(digits) = text.strip_prefix('#') {
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match digits.len() {
            3 | 4 => {
                let long: String = digits.chars().flat_map(|c| [c, c]).collect();
                Css::write(Certain, format!("#{long}"))
            }
            6 | 8 => Css::write(Certain, text),
            _ => None,
        };
    }
    let channels = arguments(text, "rgb").or_else(|| arguments(text, "rgba"));
    if let Some(channels) = channels {
        let [red, green, blue, ref alpha @ ..] = channels[..] else {
            return None;
        };
        if [red, green, blue].iter().any(|c| c.parse::<u8>().is_err()) {
            return None;
        }
        let share = match alpha {
            [] => return Css::write(Likely, format!("rgb({red}, {green}, {blue})")),
            [alpha] => share(alpha)?,
            _ => return None,
        };
        return Css::write(Likely, format!("rgb({red}, {green}, {blue}, {share})"));
    }
    let starts = |names: &[&str]| names.iter().any(|name| text.starts_with(name));
    if starts(&["hsl(", "hsla(", "hwb("]) {
        return Css::note(HSL);
    }
    None
}

/// `0.5` and `50%`, as a part of the whole.
fn share(text: &str) -> Option<String> {
    if text.strip_suffix('%').and_then(number).is_some() {
        return Some(text.to_owned());
    }
    let percent = number(text).filter(|n| (0.0..=1.0).contains(n))? * 100.0;
    // 0.07 * 100.0 isn't exactly 7.
    Some(format!("{}%", (percent * 1000.0).round() / 1000.0))
}

/// What a text stands for where a type with this name is expected.
fn read(text: &str, target: &str) -> Option<Css> {
    let text = text.trim();
    let fix = |(status, new)| Css::write(status, new);
    match target {
        "Color" => color(text),
        "Paint" => {
            if text.contains("-gradient(") {
                return Css::note(GRADIENT);
            }
            if text.starts_with("url(") {
                return Css::note(PICTURE);
            }
            color(text)
        }
        "Insets" | "Corners" => match (&lengths(text)?[..], target) {
            ([_], _) => length(text).and_then(fix),
            ([y, x], "Insets") => Css::write(Likely, format!("Insets.xy(x: {x}, y: {y})")),
            ([top, x, bottom], "Insets") => Css::write(
                Likely,
                format!("Insets(top: {top}, end: {x}, bottom: {bottom}, start: {x})"),
            ),
            ([top, end, bottom, start], "Insets") => Css::write(
                Likely,
                format!("Insets(top: {top}, end: {end}, bottom: {bottom}, start: {start})"),
            ),
            ([a, b, c, d], "Corners") => Css::write(Likely, format!("Corners({a}, {b}, {c}, {d})")),
            _ => None,
        },
        "Offset" if text.starts_with("calc(") => Css::note(SUM),
        "Offset" => {
            let (sign, size) = match text.strip_prefix('-') {
                Some(size) => ("-", size),
                None => ("", text),
            };
            let new = match size.strip_suffix('%') {
                Some(part) => number(part).map(|_| size.to_owned()),
                None => length(size).map(|(_, new)| new),
            };
            Css::write(Likely, format!("{sign}{}", new?))
        }
        "Extent" | "px" => {
            if text.starts_with("calc(") {
                return Css::note(CALC);
            }
            if ["vw", "vh", "dvh", "svh"]
                .iter()
                .any(|unit| text.ends_with(unit))
            {
                return Css::note(WINDOW);
            }
            let is_relative = text.ends_with("em");
            let mut css = length(text).and_then(fix)?;
            css.note = is_relative.then_some(REM);
            Some(css)
        }
        "Ratio" => {
            let status = if text.ends_with('%') { Certain } else { Likely };
            Css::write(status, share(text)?)
        }
        "Font" => font(text),
        _ => None,
    }
}

/// `bold 14px/20px Inter`
fn font(text: &str) -> Option<Css> {
    let mut parts = Vec::new();
    let mut rest = text;
    loop {
        let (word, after) = rest.split_once(' ')?;
        rest = after.trim_start();
        let weight = match word {
            "normal" => continue,
            "italic" => {
                parts.push("italic: true".to_owned());
                continue;
            }
            "bold" => Some("700"),
            _ => (word.len() == 3 && number(word).is_some()).then_some(word),
        };
        if let Some(weight) = weight {
            parts.push(format!("weight: {weight}"));
            continue;
        }
        let (size, line) = word
            .split_once('/')
            .map_or((word, None), |(a, b)| (a, Some(b)));
        parts.push(format!("size: {}", length(size)?.1));
        if let Some(line) = line.and_then(|line| line.strip_suffix("px")) {
            number(line)?;
            parts.push(format!("line: {line}px"));
        }
        break;
    }
    let family = rest.split(',').next()?.trim().trim_matches('\'');
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_');
    if family.is_empty() || !family.chars().all(is_plain) {
        return None;
    }
    parts.push(format!("family: \"{family}\""));
    Css::write(Likely, format!("font.body.with({})", parts.join(", ")))
}

impl Body<'_, '_> {
    /// What the value of CSS that stands in quotes at `span` is here.
    pub(super) fn css_at(&mut self, target: TyId, span: Span) -> Option<Css> {
        let text = in_quotes(self.c.text(span))?;
        let name = self.show(target);
        // `var(--accent)` and `var(--color-accent)`
        let variable = text
            .strip_prefix("var(--")
            .and_then(|t| t.strip_suffix(')'));
        if let Some(variable) = variable {
            let word = variable.replace('-', "_");
            let last = ["color_", "space_", "radius_", "shadow_", "font_"]
                .iter()
                .find_map(|group| word.strip_prefix(group));
            return match self.token_for(target, last.unwrap_or(&word)) {
                Some((token, _)) => Css::write(Likely, token),
                None => Css::note(VARIABLES),
            };
        }
        match name.as_str() {
            "Border" => self.border_of_css(text),
            "Corners" if matches!(text, "50%" | "100%") => {
                let full = self.token_for(target, "full");
                full.and_then(|(token, _)| Css::write(Likely, token))
            }
            _ if *self.c.kind(target) == Ty::Dim(Dim::Ratio) => read(text, "Ratio"),
            _ if matches!(self.c.kind(target), Ty::Float | Ty::Int(_)) => {
                let is_whole = !text.contains('.') || *self.c.kind(target) == Ty::Float;
                let bare = number(text).filter(|_| is_whole);
                bare.and_then(|_| Css::write(Likely, text))
            }
            "Font" if self.theme.is_some() => None,
            name => read(text, name),
        }
    }

    /// `1px solid red`
    fn border_of_css(&mut self, text: &str) -> Option<Css> {
        let [width, "solid", color_of] = text.splitn(3, ' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let (_, width) = length(width)?;
        let written = color(color_of).and_then(|css| css.write);
        let line = match written {
            Some((_, color)) => color,
            None => self.token_for(TypeTable::COLOR, "line")?.0,
        };
        let new = match width.as_str() {
            "1px" => line,
            _ => format!("Border({line}, {width})"),
        };
        Css::write(Likely, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_css_are_read() {
        let write = |text: &str, target: &str| {
            let css = read(text, target)?;
            css.write.map(|(_, new)| new)
        };
        for (target, text, new) in [
            ("Color", "#fff", "#ffffff"),
            ("Color", "#102030", "#102030"),
            ("Paint", "rgb(1, 2, 3)", "rgb(1, 2, 3)"),
            ("Color", "rgba(1,2,3,0.5)", "rgb(1, 2, 3, 50%)"),
            ("Color", "rgb(1 2 3 / 7%)", "rgb(1, 2, 3, 7%)"),
            ("Insets", "8px 16px", "Insets.xy(x: 16px, y: 8px)"),
            ("Insets", "8", "8px"),
            (
                "Insets",
                "1px 2px 3px",
                "Insets(top: 1px, end: 2px, bottom: 3px, start: 2px)",
            ),
            ("Corners", "0", "0px"),
            ("Corners", "1px 2px 0 4px", "Corners(1px, 2px, 0px, 4px)"),
            ("Extent", "1.5rem", "24px"),
            ("Offset", "-50%", "-50%"),
            ("px", "12", "12px"),
            ("Ratio", "0.07", "7%"),
            (
                "Font",
                "bold 14px/20px 'Open Sans', sans-serif",
                "font.body.with(weight: 700, size: 14px, line: 20px, family: \"Open Sans\")",
            ),
        ] {
            assert_eq!(write(text, target).as_deref(), Some(new), "{text}");
        }
        for (target, text) in [
            ("Color", "#ff"),
            ("Color", "rgb(1, 2)"),
            ("Color", "rgb(300, 2, 3)"),
            ("Insets", "8px wide"),
            ("Extent", "wide"),
            ("Ratio", "2"),
            ("Font", "Inter"),
            ("Font", "14px"),
        ] {
            assert_eq!(read(text, target), None, "{text}");
        }
        assert_eq!(read("calc(100% - 1px)", "Extent"), Css::note(CALC));
        assert_eq!(read("calc(100% - 1px)", "Offset"), Css::note(SUM));
        assert_eq!(read("100vh", "Extent"), Css::note(WINDOW));
        assert_eq!(read("url(a.png)", "Paint"), Css::note(PICTURE));
    }
}
