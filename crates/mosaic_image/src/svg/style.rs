//! How elements look: presentation attributes, `style` attributes, and simple style sheets.

use super::stroke::{Cap, Join};
use super::values::{Length, Scanner, color, fraction};
use super::xml::Document;

/// What an area is painted with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Paint<'a> {
    None,
    /// The value of the `color` property.
    Current,
    Color([u8; 4]),
    /// A gradient, and what to use if there is none with this name.
    Server(&'a str, Option<[u8; 4]>),
}

impl<'a> Paint<'a> {
    fn read(text: &'a str) -> Option<Paint<'a>> {
        if let Some((id, fallback)) = url(text) {
            return Some(Paint::Server(id, color(fallback)));
        }
        match text {
            "none" => Some(Paint::None),
            _ if text.eq_ignore_ascii_case("currentcolor") => Some(Paint::Current),
            _ => color(text).map(Paint::Color),
        }
    }
}

/// Splits `url(#name) rest`.
fn url(text: &str) -> Option<(&str, &str)> {
    let (id, rest) = text.strip_prefix("url(")?.split_once(')')?;
    let id = id.trim_matches(|c: char| c.is_ascii_whitespace() || matches!(c, '"' | '\''));
    Some((id.strip_prefix('#')?, rest))
}

/// All properties of an element that matter here.
#[derive(Clone)]
pub(super) struct Style<'a> {
    // Those that elements take over from the one around them.
    pub color: [u8; 4],
    pub fill: Paint<'a>,
    pub fill_opacity: f32,
    pub fill_even_odd: bool,
    pub clip_even_odd: bool,
    pub stroke: Paint<'a>,
    pub stroke_opacity: f32,
    pub stroke_width: Length,
    pub join: Join,
    pub cap: Cap,
    pub miter: f32,
    pub dashes: Vec<Length>,
    pub dash_offset: Length,
    pub is_visible: bool,
    // The others.
    pub is_displayed: bool,
    pub opacity: f32,
    pub clip: Option<&'a str>,
    pub mask: Option<&'a str>,
    pub mask_uses_alpha: bool,
    pub transform: Option<&'a str>,
    pub is_overflow_visible: bool,
    pub stop_color: Paint<'a>,
    pub stop_opacity: f32,
}

impl Default for Style<'_> {
    fn default() -> Self {
        const BLACK: [u8; 4] = [0, 0, 0, 255];
        Style {
            color: BLACK,
            fill: Paint::Color(BLACK),
            fill_opacity: 1.0,
            fill_even_odd: false,
            clip_even_odd: false,
            stroke: Paint::None,
            stroke_opacity: 1.0,
            stroke_width: Length::new(1.0),
            join: Join::Miter,
            cap: Cap::Butt,
            miter: 4.0,
            dashes: Vec::new(),
            dash_offset: Length::new(0.0),
            is_visible: true,
            is_displayed: true,
            opacity: 1.0,
            clip: None,
            mask: None,
            mask_uses_alpha: false,
            transform: None,
            is_overflow_visible: false,
            stop_color: Paint::Color(BLACK),
            stop_opacity: 1.0,
        }
    }
}

impl<'a> Style<'a> {
    /// The style of an element inside of one with this style.
    pub fn of(
        &self,
        document: &'a Document<'_>,
        rules: &'a [Rule<'a>],
        element: usize,
    ) -> Style<'a> {
        let new = Style::default();
        let mut style = Style {
            is_displayed: new.is_displayed,
            opacity: new.opacity,
            clip: new.clip,
            mask: new.mask,
            mask_uses_alpha: new.mask_uses_alpha,
            transform: new.transform,
            is_overflow_visible: new.is_overflow_visible,
            stop_color: new.stop_color,
            stop_opacity: new.stop_opacity,
            ..self.clone()
        };
        for (name, value) in document.attributes(element) {
            style.set(name, value);
        }
        let class = document.get(element, "class").unwrap_or("");
        let id = document.get(element, "id").unwrap_or("");
        let fitting = rules
            .iter()
            .filter(|rule| rule.applies_to(document.elements[element].name, id, class));
        let own = document.get(element, "style");
        for text in fitting.clone().map(|rule| rule.properties).chain(own) {
            style.set_all(text, false);
        }
        // Important ones count even more than the element's own.
        for text in fitting
            .map(|rule| rule.properties)
            .filter(|text| text.contains('!'))
        {
            style.set_all(text, true);
        }
        style
    }

    /// Changes the properties that are important, or the others.
    fn set_all(&mut self, text: &'a str, important: bool) {
        for (name, value) in text
            .split(';')
            .filter_map(|property| property.split_once(':'))
        {
            let (value, mark) = value.split_once('!').unwrap_or((value, ""));
            if mark.is_empty() != important {
                self.set(name.trim_ascii(), value);
            }
        }
    }

    /// Changes a property. Ignores what is unknown or wrong.
    fn set(&mut self, name: &str, value: &'a str) {
        let value = value.trim_ascii();
        // What is taken over is already there.
        if value == "inherit" {
            return;
        }
        fn put<T>(property: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *property = value;
            }
        }
        let number = || Scanner::new(value).number();
        match name {
            "color" => put(&mut self.color, color(value)),
            "fill" => put(&mut self.fill, Paint::read(value)),
            "fill-opacity" => put(&mut self.fill_opacity, fraction(value)),
            "fill-rule" => self.fill_even_odd = value == "evenodd",
            "clip-rule" => self.clip_even_odd = value == "evenodd",
            "stroke" => put(&mut self.stroke, Paint::read(value)),
            "stroke-opacity" => put(&mut self.stroke_opacity, fraction(value)),
            "stroke-width" => put(&mut self.stroke_width, Length::read(value)),
            "stroke-linejoin" => {
                self.join = match value {
                    "round" => Join::Round,
                    "bevel" => Join::Bevel,
                    _ => Join::Miter,
                }
            }
            "stroke-linecap" => {
                self.cap = match value {
                    "round" => Cap::Round,
                    "square" => Cap::Square,
                    _ => Cap::Butt,
                }
            }
            "stroke-miterlimit" => put(&mut self.miter, number()),
            "stroke-dasharray" => {
                let lengths = value
                    .split([',', ' ', '\t', '\n'])
                    .filter(|v| !v.is_empty());
                self.dashes = lengths.map_while(Length::read).collect();
            }
            "stroke-dashoffset" => put(&mut self.dash_offset, Length::read(value)),
            "visibility" => self.is_visible = value == "visible",
            "display" => self.is_displayed = value != "none",
            "opacity" => put(&mut self.opacity, fraction(value)),
            "clip-path" => self.clip = url(value).map(|(id, _)| id),
            "mask" => self.mask = url(value).map(|(id, _)| id),
            "mask-type" => self.mask_uses_alpha = value == "alpha",
            "transform" => self.transform = Some(value),
            "overflow" => self.is_overflow_visible = matches!(value, "visible" | "auto"),
            "stop-color" => put(&mut self.stop_color, Paint::read(value)),
            "stop-opacity" => put(&mut self.stop_opacity, fraction(value)),
            _ => {}
        }
    }

    /// The color of a paint that has only one, if `opacity` applies to it.
    pub fn solid(&self, paint: Paint<'a>, opacity: f32) -> Option<[u8; 4]> {
        let [r, g, b, a] = match paint {
            Paint::None => return None,
            Paint::Current => self.color,
            Paint::Color(color) => color,
            Paint::Server(_, fallback) => fallback?,
        };
        Some([r, g, b, (f32::from(a) * opacity + 0.5) as u8])
    }
}

/// Properties for the elements that a selector fits.
pub(super) struct Rule<'a> {
    /// Parts of the selector, empty for anything. Classes are separated by dots.
    tag: &'a str,
    id: &'a str,
    classes: &'a str,
    weight: usize,
    properties: &'a str,
}

impl<'a> Rule<'a> {
    fn applies_to(&self, tag: &str, id: &str, class: &str) -> bool {
        (self.tag.is_empty() || self.tag == tag)
            && (self.id.is_empty() || self.id == id)
            && self
                .classes
                .split('.')
                .all(|c| c.is_empty() || class.split_ascii_whitespace().any(|name| name == c))
    }

    /// Reads a selector of a name, an id and classes. Others are not supported.
    fn read(selector: &'a str, properties: &'a str) -> Option<Rule<'a>> {
        let selector = selector.trim_ascii();
        if selector.is_empty()
            || selector.contains(|c: char| c.is_ascii_whitespace() || "[]:>+~()@".contains(c))
        {
            return None;
        }
        let (front, classes) = selector.split_at(selector.find('.').unwrap_or(selector.len()));
        let (tag, id) = front.split_once('#').unwrap_or((front, ""));
        let tag = if tag == "*" { "" } else { tag };
        // An id after a class is so rare that it is left out.
        if classes.contains('#') {
            return None;
        }
        let count = classes.matches('.').count();
        let weight =
            usize::from(!id.is_empty()) << 16 | count.min(255) << 8 | usize::from(!tag.is_empty());
        Some(Rule {
            tag,
            id,
            classes,
            weight,
            properties,
        })
    }
}

/// Removes comments from a style sheet.
pub(super) fn without_comments(text: &str) -> String {
    let mut parts = text.split("/*");
    let mut result = parts.next().unwrap_or("").to_owned();
    parts
        .filter_map(|part| part.split_once("*/"))
        .for_each(|(_, after)| result.push_str(after));
    result
}

/// Reads a style sheet without comments. Later rules come first only if they weigh less.
pub(super) fn read_rules(mut text: &str) -> Vec<Rule<'_>> {
    let mut rules = Vec::new();
    while let Some((selectors, after)) = text.split_once('{') {
        // Rules that start with `@` can end at a semicolon, or contain other rules, which are skipped.
        let selectors = selectors.rsplit(';').next().unwrap_or("");
        if selectors.trim_ascii_start().starts_with('@') {
            let mut depth = 1;
            let end = after.bytes().position(|b| {
                depth += i32::from(b == b'{') - i32::from(b == b'}');
                depth == 0
            });
            text = end.map_or("", |end| &after[end + 1..]);
            continue;
        }
        let (properties, after) = after.split_once('}').unwrap_or((after, ""));
        rules.extend(
            selectors
                .split(',')
                .filter_map(|selector| Rule::read(selector, properties)),
        );
        text = after;
    }
    rules.sort_by_key(|rule| rule.weight);
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_sheets_apply_by_weight_and_order() {
        let sheet = without_comments(
            "@import 'x'; /* a{ */ g{stroke-dasharray:4!important;fill:tan} .a, rect { fill: red; stroke: blue } @media print { .a { fill: lime } g {} } \
             #i{fill:#010203}/**/ .a.b{fill:green;fill-opacity:50%} * {fill: black; opacity: .5} g > .a{fill:tan}",
        );
        let rules = read_rules(&sheet);
        let text = "<svg stroke-width='3'><rect class='b a' fill='white' opacity='1'/><rect id='i' class='a b'/>\
                    <g class='a' style='fill:url(#x) tan;stroke : inherit; stroke-dasharray:1,2 3%'/></svg>";
        let document = Document::read(text, false).unwrap();
        let base = Style {
            opacity: 0.1,
            clip: Some("x"),
            ..Style::default()
        };
        let root = base.of(&document, &rules, 0);
        assert_eq!(root.clip, None);
        let style = root.of(&document, &rules, 1);
        assert_eq!(
            (style.fill, style.fill_opacity),
            (Paint::Color([0, 128, 0, 255]), 0.5)
        );
        assert_eq!(
            (style.stroke, style.opacity),
            (Paint::Color([0, 0, 255, 255]), 0.5)
        );
        assert_eq!(style.stroke_width, Length::new(3.0));
        assert_eq!(
            root.of(&document, &rules, 2).fill,
            Paint::Color([1, 2, 3, 255])
        );
        let style = root.of(&document, &rules, 3);
        assert_eq!(style.fill, Paint::Server("x", Some([210, 180, 140, 255])));
        assert_eq!(style.stroke, Paint::Color([0, 0, 255, 255]));
        assert_eq!(style.dashes, [Length::new(4.0)]);
    }
}
