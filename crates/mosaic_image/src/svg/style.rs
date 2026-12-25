//! How elements look: presentation attributes, `style` attributes, and simple style sheets.

use super::budget::{Budget, TEXT};
use super::stroke::{Cap, Join};
use super::values::{Length, Scanner, color, fraction};
use super::xml::Document;
use crate::Error;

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
#[derive(Clone, Copy)]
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
    /// The lengths as they are written, as only strokes need them.
    pub dashes: &'a str,
    pub dash_offset: Length,
    pub is_visible: bool,
    // The others.
    pub is_displayed: bool,
    pub opacity: f32,
    pub clip: Option<&'a str>,
    pub mask: Option<&'a str>,
    pub mask_uses_alpha: bool,
    pub transform: Option<&'a str>,
    /// What the transform turns around.
    pub origin: Option<&'a str>,
    /// Only drawn behind the whole picture.
    pub background: [u8; 4],
    pub is_overflow_visible: bool,
    /// Whether strokes are as wide as if nothing was scaled.
    pub keeps_width: bool,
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
            dashes: "",
            dash_offset: Length::new(0.0),
            is_visible: true,
            is_displayed: true,
            opacity: 1.0,
            clip: None,
            mask: None,
            mask_uses_alpha: false,
            transform: None,
            origin: None,
            background: [0; 4],
            is_overflow_visible: false,
            keeps_width: false,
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
        budget: &mut Budget,
    ) -> Result<Style<'a>, Error> {
        budget.spend(200 + document.cost(element))?;
        let new = Style::default();
        let mut style = Style {
            is_displayed: new.is_displayed,
            opacity: new.opacity,
            clip: new.clip,
            mask: new.mask,
            mask_uses_alpha: new.mask_uses_alpha,
            transform: new.transform,
            origin: new.origin,
            background: new.background,
            is_overflow_visible: new.is_overflow_visible,
            keeps_width: new.keeps_width,
            stop_color: new.stop_color,
            stop_opacity: new.stop_opacity,
            ..*self
        };
        // The background is not among the properties that can be attributes.
        let attributes = document.attributes(element).iter();
        for (name, value) in attributes.filter(|(name, _)| !name.starts_with("background")) {
            style.set(name, value, self);
        }
        let tag = document.elements[element].name;
        let id = document.get(element, "id").unwrap_or("");
        let class = document.get(element, "class").unwrap_or("");
        let count = class.split_ascii_whitespace().count() as u64;
        let own = document.get(element, "style");
        // Important ones count more than all others.
        for important in [false, true] {
            let mut has_others = false;
            budget.spend(5 * rules.len() as u64)?;
            for rule in rules {
                if !rule.can_apply_to(tag, id) {
                    continue;
                }
                budget.spend(10 * count * u64::from(rule.count))?;
                if rule.has_classes(class) {
                    budget.spend(TEXT * rule.properties.len() as u64)?;
                    has_others |= style.set_all(rule.properties, important, self);
                }
            }
            has_others |= style.set_all(own.unwrap_or(""), important, self);
            if !has_others {
                break;
            }
        }
        Ok(style)
    }

    /// Changes the properties that are important, or the others. Returns whether there are others.
    fn set_all(&mut self, text: &'a str, important: bool, parent: &Style<'a>) -> bool {
        let mut has_others = false;
        for (name, value) in text
            .split(';')
            .filter_map(|property| property.split_once(':'))
        {
            let (value, mark) = value.split_once('!').unwrap_or((value, ""));
            if mark.is_empty() != important {
                self.set(name.trim_ascii(), value, parent);
            } else {
                has_others = true;
            }
        }
        has_others
    }

    /// Changes a property. Ignores what is unknown or wrong.
    fn set(&mut self, name: &str, value: &'a str, parent: &Style<'a>) {
        let mut value = value.trim_ascii();
        // No variable has a value.
        while let Some(rest) = value.strip_prefix("var(") {
            let fallback = rest.rsplit_once(')').and_then(|(v, _)| v.split_once(','));
            let Some((_, fallback)) = fallback else {
                return;
            };
            value = fallback.trim_ascii();
        }
        /// Reads the value, or takes over the one of the parent.
        fn put<'a, T>(
            property: &mut T,
            parent: T,
            value: &'a str,
            read: impl FnOnce(&'a str) -> Option<T>,
        ) {
            let value = if value == "inherit" {
                Some(parent)
            } else {
                read(value)
            };
            if let Some(value) = value {
                *property = value;
            }
        }
        macro_rules! put {
            ($property:ident, $read:expr) => {
                put(&mut self.$property, parent.$property, value, $read)
            };
        }
        let is_even_odd = |v: &str| Some(v == "evenodd");
        let id = |v: &'a str| Some(url(v).map(|(id, _)| id));
        match name {
            "color" => put!(color, color),
            "fill" => put!(fill, Paint::read),
            "fill-opacity" => put!(fill_opacity, fraction),
            "fill-rule" => put!(fill_even_odd, is_even_odd),
            "clip-rule" => put!(clip_even_odd, is_even_odd),
            "stroke" => put!(stroke, Paint::read),
            "stroke-opacity" => put!(stroke_opacity, fraction),
            "stroke-width" => put!(stroke_width, Length::read),
            "stroke-linejoin" => put!(join, |v| Some(match v {
                "round" => Join::Round,
                "bevel" => Join::Bevel,
                _ => Join::Miter,
            })),
            "stroke-linecap" => put!(cap, |v| Some(match v {
                "round" => Cap::Round,
                "square" => Cap::Square,
                _ => Cap::Butt,
            })),
            "stroke-miterlimit" => put!(miter, |v| Scanner::new(v).number()),
            "stroke-dasharray" => put!(dashes, Some),
            "stroke-dashoffset" => put!(dash_offset, Length::read),
            "visibility" => put!(is_visible, |v| Some(v == "visible")),
            "display" => put!(is_displayed, |v| Some(v != "none")),
            "opacity" => put!(opacity, fraction),
            "clip-path" => put!(clip, id),
            "mask" => put!(mask, id),
            "mask-type" => put!(mask_uses_alpha, |v| Some(v == "alpha")),
            "transform" => put!(transform, |v| Some(Some(v))),
            "transform-origin" => put!(origin, |v| Some(Some(v))),
            "background-color" => put!(background, color),
            // Whatever else is in there, it replaces the color.
            "background" => put!(background, |v| {
                let mut words = v.split_ascii_whitespace().take(8);
                Some(color(v).or_else(|| words.find_map(color)).unwrap_or([0; 4]))
            }),
            "overflow" => put!(is_overflow_visible, |v| Some(matches!(
                v,
                "visible" | "auto"
            ))),
            "vector-effect" => put!(keeps_width, |v| Some(v == "non-scaling-stroke")),
            "stop-color" => put!(stop_color, Paint::read),
            "stop-opacity" => put!(stop_opacity, fraction),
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

/// Reads the lengths of dashes and gaps, up to the first thing that is none.
pub(super) fn read_lengths(text: &str) -> impl Iterator<Item = Length> {
    text.split([',', ' ', '\t', '\n'])
        .filter(|v| !v.is_empty())
        .map_while(Length::read)
}

/// Properties for the elements that a selector fits.
pub(super) struct Rule<'a> {
    /// Parts of the selector, empty for anything. Classes are separated by dots.
    tag: &'a str,
    id: &'a str,
    classes: &'a str,
    /// The number of classes.
    count: u32,
    weight: u32,
    properties: &'a str,
}

impl<'a> Rule<'a> {
    fn can_apply_to(&self, tag: &str, id: &str) -> bool {
        (self.tag.is_empty() || self.tag == tag) && (self.id.is_empty() || self.id == id)
    }

    /// Whether all classes of the selector are among those of an element.
    fn has_classes(&self, class: &str) -> bool {
        self.classes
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
        let count = classes.matches('.').count() as u32;
        let weight =
            u32::from(!id.is_empty()) << 16 | count.min(255) << 8 | u32::from(!tag.is_empty());
        Some(Rule {
            tag,
            id,
            classes,
            count,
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
                    <g class='a' style='fill:url(#x) tan;stroke : inherit; stroke-dasharray:1,2 3%; opacity:1!important'/></svg>";
        let document = Document::read(text, false).unwrap();
        let base = Style {
            opacity: 0.1,
            clip: Some("x"),
            ..Style::default()
        };
        let budget = &mut Budget::small();
        let root = base.of(&document, &rules, 0, budget).unwrap();
        assert_eq!(root.clip, None);
        let style = root.of(&document, &rules, 1, budget).unwrap();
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
            root.of(&document, &rules, 2, budget).unwrap().fill,
            Paint::Color([1, 2, 3, 255])
        );
        let style = root.of(&document, &rules, 3, budget).unwrap();
        assert_eq!(style.fill, Paint::Server("x", Some([210, 180, 140, 255])));
        assert_eq!((style.stroke, style.opacity), (Paint::None, 1.0));
        assert_eq!(
            read_lengths(style.dashes).collect::<Vec<_>>(),
            [Length::new(4.0)]
        );
    }
}
