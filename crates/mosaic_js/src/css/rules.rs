//! The style sheets that are written by hand, `layout.css` and `runtime/reset.css`, as data: which rules an element gets, and what comes of them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// The style sheet of `docs/design/css-mapping.md`.
pub(crate) const LAYOUT: &str = include_str!("layout.css");

/// A property and its value.
pub(crate) type Decl = (String, String);

/// A rule of a style sheet.
#[derive(Clone, Debug)]
pub(crate) struct Rule {
    pub selector: String,
    pub decls: Vec<Decl>,
    /// The comment in front of it, if there is one.
    pub note: Option<String>,
}

/// Reads rules without queries in them.
pub(crate) fn parse(css: &str) -> Vec<Rule> {
    let mut rules = Vec::new();
    let (mut rest, mut note) = (css.trim_start(), None);
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("/*") {
            let (text, after) = after.split_once("*/").unwrap_or((after, ""));
            note = Some(text.trim().to_string());
            rest = after.trim_start();
            continue;
        }
        let Some((selector, after)) = rest.split_once('{') else {
            break;
        };
        let (body, after) = after.split_once('}').unwrap_or((after, ""));
        let decls = body.split(';').filter_map(|decl| {
            let (name, value) = decl.split_once(':')?;
            Some((name.trim().to_string(), minified(value.trim())))
        });
        rules.push(Rule {
            selector: minified_selector(selector.trim()),
            decls: decls.collect(),
            note: note.take(),
        });
        rest = after.trim_start();
    }
    rules
}

fn minified(value: &str) -> String {
    let value = value
        .replace(", ", ",")
        .replace(" * ", "*")
        .replace(" !", "!");
    value.replace(" / ", "/").replace("0.", ".")
}

fn minified_selector(selector: &str) -> String {
    selector
        .replace(", ", ",")
        .replace(" > ", ">")
        .replace(",\n", ",")
}

macro_rules! classes {
    ($($name:ident = $text:literal,)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        enum Number { $($name,)* }
        /// The classes and elements of the layout style sheet.
        #[allow(non_upper_case_globals)]
        impl Classes { $(pub const $name: Self = Self { bits: 1 << Number::$name as u32, columns: 0 };)* }
        const NAMES: &[&str] = &[$($text,)*];
    };
}

classes! {
    M = "m", ROW = "R", COLUMN = "C", CELLS = "B", FLOW = "flow", BOX = "box", GRID = "grid", SPAN = "sp", FIT = "fit", LIMIT = "limit",
    OX = "ox", OY = "oy", TX = "tx", CL = "cl", CUT = "cut", ELL = "ell", CLIP = "clip", AREA = "area", SY = "Sy", SX = "Sx", SB = "Sb", X = "X", Y = "Y", Z = "Z", SCROLL = "scroll",
    AS = "as", AM = "am", AB = "ab", W = "w", FX = "fx", HX = "hx", FL = "fl", H = "h", FY = "fy", HY = "hy", P = "p", ST = "st", S = "s",
    PIC = "pic", RATIO = "ratio", COVER = "cover", ICON = "icon", BY = "by", REL = "rel", OVER = "over", WR = "wr", L = "L", LX = "lx", LY = "ly",
    KT = "kt", KB = "kb", KS = "ks", KE = "ke", AL = "al", STR = "str", BL = "bl",
    // Elements.
    IMG = "img", CANVAS = "canvas", INPUT = "input", TEXTAREA = "textarea",
}

/// A set of classes of an element. The names of a few elements are in it too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Classes {
    bits: u64,
    /// `cN`: the number of columns, or 0.
    pub columns: u32,
}

impl Classes {
    pub const NONE: Self = Self {
        bits: 0,
        columns: 0,
    };

    const ELEMENTS: Self = Self {
        bits: Self::IMG.bits | Self::CANVAS.bits | Self::INPUT.bits | Self::TEXTAREA.bits,
        columns: 0,
    };

    pub const fn columns(count: u32) -> Self {
        Self {
            bits: 0,
            columns: count,
        }
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
            columns: if other.columns > 0 {
                other.columns
            } else {
                self.columns
            },
        }
    }

    #[must_use]
    pub const fn when(self, holds: bool) -> Self {
        if holds { self } else { Self::NONE }
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self {
            bits: self.bits & !other.bits,
            columns: if other.columns == self.columns {
                0
            } else {
                self.columns
            },
        }
    }

    /// Those in both.
    #[must_use]
    pub const fn both(self, other: Self) -> Self {
        Self {
            bits: self.bits & other.bits,
            columns: if other.columns == self.columns {
                self.columns
            } else {
                0
            },
        }
    }

    /// Those that are asked for. A number of columns there means any.
    pub const fn needed(self, asked: Self) -> Self {
        Self {
            bits: self.bits & asked.bits,
            columns: if asked.columns > 0 { self.columns } else { 0 },
        }
    }

    pub const fn has(self, other: Self) -> bool {
        self.bits & other.bits == other.bits
            && (other.columns == 0 || other.columns == self.columns)
    }

    /// Each by itself.
    pub fn each(self) -> impl Iterator<Item = Self> {
        let bits = (0..u64::BITS)
            .map(|i| 1 << i)
            .filter(move |bit| self.bits & bit != 0);
        let columns = (self.columns > 0).then(|| Self::columns(self.columns));
        bits.map(|bits| Self { bits, columns: 0 }).chain(columns)
    }

    /// Names of the classes, without those of elements.
    pub fn names(self) -> impl Iterator<Item = String> {
        self.without(Self::ELEMENTS)
            .each()
            .map(|class| match class.columns {
                0 => NAMES[class.bits.trailing_zeros() as usize].to_string(),
                n => format!("c{n}"),
            })
    }

    fn named(name: &str) -> Self {
        let number = NAMES.iter().position(|known| *known == name);
        assert!(
            number.is_some(),
            "layout.css has a class {name} that isn't known here"
        );
        Self {
            bits: 1 << number.unwrap_or(0),
            columns: 0,
        }
    }
}

/// Names that classes of views can't have.
pub(crate) fn reserved() -> impl Iterator<Item = &'static str> {
    NAMES.iter().copied()
}

/// What an element is asked for: classes that it has, and classes that it hasn't.
#[derive(Clone, Copy, Debug, Default)]
struct Compound {
    has: Classes,
    not: Classes,
    /// `.cN`, for any number.
    any_columns: bool,
}

impl Compound {
    fn new(text: &str) -> Self {
        let mut out = Self::default();
        let mut rest = text;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix(":not(") {
                let (list, after) = after.split_once(')').unwrap_or((after, ""));
                for class in list.split(',') {
                    out.not = out.not.with(Classes::named(class.trim_start_matches('.')));
                }
                rest = after;
                continue;
            }
            let start = usize::from(rest.starts_with('.'));
            let end = rest[start..]
                .find(['.', ':'])
                .map_or(rest.len(), |i| i + start);
            let name = &rest[start..end];
            rest = &rest[end..];
            match name {
                "*" => {}
                "c1" | "c2" | "c3" | "c4" => out.any_columns = true,
                name => out.has = out.has.with(Classes::named(name)),
            }
        }
        out
    }

    fn matches(&self, classes: Classes) -> bool {
        classes.has(self.has)
            && self.not.bits & classes.bits == 0
            && (!self.any_columns || classes.columns > 0)
    }

    /// Classes, then elements, as CSS counts them. A `:not` counts as one of what is in it.
    fn weight(&self) -> (u32, u32) {
        let elements = (self.has.bits & Classes::ELEMENTS.bits).count_ones();
        let classes = self.has.bits.count_ones() - elements;
        let not_class = self.not.bits & !Classes::ELEMENTS.bits != 0;
        let not_element = !not_class && self.not.bits != 0;
        (
            classes + u32::from(not_class) + u32::from(self.any_columns),
            elements + u32::from(not_element),
        )
    }
}

/// One selector of a layout rule: the element, the one around it, and the one around that.
#[derive(Clone, Copy, Debug)]
struct Selector {
    this: Compound,
    parent: Option<Compound>,
    outer: Option<Compound>,
}

/// An element with what is around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    pub parent: Classes,
    pub outer: Classes,
}

/// A property, its value, and whether that is `!important`.
type Weighted = (String, String, bool);

struct LayoutRule {
    rule: Rule,
    selectors: Vec<Selector>,
    /// With shorthands taken apart. The last part says whether it is `!important`. None for a rule about `::before`, which is no element, or
    /// about `:empty`, which only the browser knows.
    decls: Vec<Weighted>,
}

/// Ends of selectors that say nothing about the element for the compiler.
const ENDS: [&str; 2] = ["::before", ":empty"];

static LAYOUT_RULES: LazyLock<Vec<LayoutRule>> = LazyLock::new(|| {
    let rules = parse(LAYOUT).into_iter();
    // The rules for numbers of columns are one, for all numbers.
    let rules = rules.filter(|r| !matches!(r.selector.as_str(), ".c2>.m" | ".c3>.m" | ".c4>.m"));
    rules
        .map(|rule| {
            let texts: Vec<&str> = split_list(&rule.selector).collect();
            let has_end = |text: &str| ENDS.iter().any(|end| text.ends_with(end));
            let says_nothing = texts.iter().any(|text| has_end(text));
            let each = texts.iter().flat_map(|text| alternatives(text));
            let selectors = each.map(|text| {
                let text = ENDS
                    .iter()
                    .fold(&*text, |text, end| text.trim_end_matches(end));
                let mut parts = text.rsplit('>').map(Compound::new);
                Selector {
                    this: parts.next().unwrap_or_default(),
                    parent: parts.next(),
                    outer: parts.next(),
                }
            });
            let mut decls = Vec::new();
            for (name, value) in rule.decls.iter().filter(|_| !says_nothing) {
                let (value, important) = match value.strip_suffix("!important") {
                    Some(value) => (value, true),
                    None => (value.as_str(), false),
                };
                for (name, value) in longhands(name, value) {
                    decls.push((name, value, important));
                }
            }
            LayoutRule {
                selectors: selectors.collect(),
                rule,
                decls,
            }
        })
        .collect()
});

/// A selector for each of the parts of its `:is()`. In the layout style sheet they all count the same.
fn alternatives(selector: &str) -> Vec<String> {
    let found = selector
        .split_once(":is(")
        .and_then(|(before, rest)| Some((before, rest.split_once(')')?)));
    let Some((before, (list, after))) = found else {
        return vec![selector.to_string()];
    };
    list.split(',')
        .flat_map(|part| alternatives(&format!("{before}{part}{after}")))
        .collect()
}

/// The parts of a list, without cutting inside of parentheses.
pub(crate) fn split_list(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    text.split(move |c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 0
    })
}

impl Place {
    /// Only what the rules for a view look at.
    pub fn seen(self) -> Self {
        static SEEN: LazyLock<(Classes, Classes)> = LazyLock::new(|| {
            let selectors = || LAYOUT_RULES.iter().flat_map(|rule| &rule.selectors);
            let classes = |compounds: &mut dyn Iterator<Item = Compound>| {
                let each = compounds.map(|c| c.has.with(c.not));
                each.fold(Classes::NONE, Classes::with)
            };
            (
                classes(&mut selectors().filter_map(|s| s.parent)).with(Classes::REL),
                classes(&mut selectors().filter_map(|s| s.outer)),
            )
        });
        let (parent, outer) = *SEEN;
        let columns = self.parent.columns;
        Self {
            parent: Classes {
                columns,
                ..self.parent.both(parent)
            },
            outer: if self.parent.has(Classes::Y) {
                self.outer.both(outer)
            } else {
                Classes::NONE
            },
        }
    }
}

/// What the layout style sheet gives an element: values by property, and whether they are `!important`.
pub(crate) fn layout(this: Classes, place: Place) -> BTreeMap<String, (String, bool)> {
    let mut found: Vec<(bool, (u32, u32), &Weighted)> = Vec::new();
    for rule in LAYOUT_RULES.iter() {
        if let Some(weight) = weight_for(rule, this, place) {
            found.extend(rule.decls.iter().map(|decl| (decl.2, weight, decl)));
        }
    }
    found.sort_by_key(|(important, weight, _)| (*important, *weight));
    let mut out = BTreeMap::new();
    for (important, _, (name, value, _)) in found {
        let value = match place.parent.columns {
            n if name == "--in" => n.to_string(),
            _ => value.clone(),
        };
        out.insert(name.clone(), (value, important));
    }
    out
}

fn weight_for(rule: &LayoutRule, this: Classes, place: Place) -> Option<(u32, u32)> {
    let matching = rule.selectors.iter().filter(|s| {
        let fits =
            |compound: Option<Compound>, classes| compound.is_none_or(|c| c.matches(classes));
        s.this.matches(this) && fits(s.parent, place.parent) && fits(s.outer, place.outer)
    });
    let weigh = |s: &Selector| {
        let parts = [Some(s.this), s.parent, s.outer];
        let weights = parts.into_iter().flatten().map(|c| c.weight());
        weights.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    };
    matching.map(weigh).max()
}

/// Which of the layout rules a page needs.
#[derive(Debug, Default)]
pub(crate) struct Used {
    rules: Vec<bool>,
    columns: BTreeSet<u32>,
}

impl Used {
    /// Adds the rules for an element.
    pub fn add(&mut self, this: Classes, place: Place) {
        self.rules.resize(LAYOUT_RULES.len(), false);
        for (used, rule) in self.rules.iter_mut().zip(LAYOUT_RULES.iter()) {
            if weight_for(rule, this, place).is_none() {
                continue;
            }
            if rule
                .selectors
                .iter()
                .any(|s| s.parent.is_some_and(|p| p.any_columns))
            {
                // Only spans ask for the number of columns.
                if this.has(Classes::SPAN) {
                    self.columns.insert(place.parent.columns);
                }
                continue;
            }
            *used = true;
        }
    }

    /// The classes that these rules ask for.
    pub fn classes(&self) -> Classes {
        let mut out = Classes::NONE;
        for (used, rule) in self.rules.iter().zip(LAYOUT_RULES.iter()) {
            let compounds = rule
                .selectors
                .iter()
                .flat_map(|s| [Some(s.this), s.parent, s.outer]);
            if *used {
                out = compounds
                    .flatten()
                    .fold(out, |out, c| out.with(c.has).with(c.not));
            }
        }
        // Any number stands for all of them.
        out.columns = u32::from(!self.columns.is_empty());
        out
    }

    /// The rules, with those for numbers of columns.
    pub fn rules(&self) -> Vec<Rule> {
        let mut out = Vec::new();
        for (used, rule) in self.rules.iter().zip(LAYOUT_RULES.iter()) {
            if rule
                .selectors
                .iter()
                .any(|s| s.parent.is_some_and(|p| p.any_columns))
            {
                out.extend(self.columns.iter().map(|n| Rule {
                    selector: format!(".c{n}>.m"),
                    decls: vec![("--in".into(), n.to_string())],
                    note: None,
                }));
            } else if *used {
                out.push(rule.rule.clone());
            }
        }
        out
    }
}

/// A shorthand as its parts, for those that both sheets and views have.
pub(crate) fn longhands(name: &str, value: &str) -> Vec<Decl> {
    let words: Vec<&str> = value.split(' ').collect();
    let sides = |names: [&str; 4]| -> Vec<Decl> {
        let at = |i: usize| match (words.len(), i) {
            (1, _) => words[0],
            (_, 0 | 1) => words[i],
            (n, 2) => words[if n > 2 { 2 } else { 0 }],
            (n, _) => words[if n > 3 { 3 } else { 1 }],
        };
        let decls = names.iter().enumerate();
        decls
            .map(|(i, name)| ((*name).to_string(), at(i).to_string()))
            .collect()
    };
    let pair = |names: [&str; 2]| -> Vec<Decl> {
        let last = words.last().copied().unwrap_or_default();
        vec![
            (names[0].into(), words[0].into()),
            (names[1].into(), last.into()),
        ]
    };
    match name {
        "flex" if value == "none" => longhands("flex", "0 0 auto"),
        "flex" if words.len() == 3 => {
            let names = ["flex-grow", "flex-shrink", "flex-basis"];
            names
                .iter()
                .zip(&words)
                .map(|(n, w)| ((*n).into(), (*w).into()))
                .collect()
        }
        "padding" => sides([
            "padding-block-start",
            "padding-inline-end",
            "padding-block-end",
            "padding-inline-start",
        ]),
        "margin" => sides([
            "margin-block-start",
            "margin-inline-end",
            "margin-block-end",
            "margin-inline-start",
        ]),
        "inset" => sides([
            "inset-block-start",
            "inset-inline-end",
            "inset-block-end",
            "inset-inline-start",
        ]),
        "inset-block" => pair(["inset-block-start", "inset-block-end"]),
        "inset-inline" => pair(["inset-inline-start", "inset-inline-end"]),
        "overflow" => pair(["overflow-x", "overflow-y"]),
        "border" => {
            let mut out: Vec<Decl> = BORDER_WIDTHS
                .map(|name| (name.to_string(), words[0].to_string()))
                .into();
            let style = *words.get(1).unwrap_or(&"none");
            out.extend(BORDER_STYLES.map(|name| (name.into(), style.into())));
            out
        }
        "grid-template" => match value.split_once('/') {
            Some((rows, columns)) => vec![
                ("grid-template-rows".into(), rows.into()),
                ("grid-template-columns".into(), columns.into()),
            ],
            None => vec![(name.into(), value.into())],
        },
        "grid-area" => match value.split_once('/') {
            Some((row, column)) => vec![
                ("grid-row".into(), row.into()),
                ("grid-column".into(), column.into()),
            ],
            None => vec![(name.into(), value.into())],
        },
        _ => vec![(name.into(), value.into())],
    }
}

pub(crate) const BORDER_WIDTHS: [&str; 4] = [
    "border-block-start-width",
    "border-inline-end-width",
    "border-block-end-width",
    "border-inline-start-width",
];

pub(crate) const BORDER_COLORS: [&str; 4] = [
    "border-block-start-color",
    "border-inline-end-color",
    "border-block-end-color",
    "border-inline-start-color",
];

pub(crate) const BORDER_STYLES: [&str; 4] = [
    "border-block-start-style",
    "border-inline-end-style",
    "border-block-end-style",
    "border-inline-start-style",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_the_sheet_of_the_document() {
        let document = include_str!("../../../../docs/design/css-mapping.md");
        let sheet = document
            .split_once("## Stylesheet")
            .and_then(|(_, rest)| rest.split_once("```css\n"));
        let sheet = sheet
            .and_then(|(_, rest)| rest.split_once("```"))
            .map(|(css, _)| css);
        assert!(
            sheet == Some(LAYOUT),
            "copy the style sheet of css-mapping.md to layout.css"
        );
    }

    #[test]
    fn selectors_with_choices_and_pseudo_elements() {
        type C = Classes;
        assert_eq!(
            alternatives(".a>:is(b,c):is(.d,.e)"),
            [".a>b.d", ".a>b.e", ".a>c.d", ".a>c.e"]
        );
        let grid = C::CELLS.with(C::GRID);
        let filled = C::M.with(C::PIC).with(C::FY);
        let height = |this| get(this, grid, "height");
        assert_eq!(height(filled.with(C::IMG)).as_deref(), Some("auto"));
        assert_eq!(height(filled.with(C::REL)).as_deref(), Some("100%"));
        // The padding is that of `::before`, and not of the icon.
        let icon = C::M.with(C::PIC).with(C::ICON).with(C::HY).with(C::REL);
        let icon = icon.with(C::BY);
        assert_eq!(get(icon, grid, "padding-block-start").as_deref(), Some("0"));
        let mut used = Used::default();
        used.add(icon, Place::default());
        let is_used = |used: &Used| used.rules().iter().any(|r| r.selector == ".by::before");
        assert!(is_used(&used));
        let mut used = Used::default();
        used.add(icon.without(C::BY), Place::default());
        assert!(!is_used(&used));
        // What is in a grid with limits is only hidden while it is empty.
        let limit = Place {
            parent: C::LIMIT,
            outer: C::NONE,
        };
        let inner = layout(C::CELLS.with(C::GRID), limit);
        assert_eq!(
            inner.get("display").map(|(value, _)| &**value),
            Some("grid")
        );
        used.add(C::CELLS.with(C::GRID), limit);
        assert!(used.rules().iter().any(|r| r.selector == ".limit>:empty"));
    }

    fn get(this: Classes, parent: Classes, name: &str) -> Option<String> {
        let place = Place {
            parent,
            outer: Classes::NONE,
        };
        layout(this, place)
            .get(name)
            .map(|(value, _)| value.clone())
    }

    #[test]
    fn rules_apply_by_strength_and_order() {
        type C = Classes;
        let view = C::M.with(C::FX);
        assert_eq!(get(C::M, C::NONE, "flex-shrink").as_deref(), Some("0"));
        assert_eq!(get(C::M, C::ROW, "flex-shrink").as_deref(), Some("1"));
        assert_eq!(get(view, C::ROW, "flex-grow").as_deref(), Some("var(--fx)"));
        assert_eq!(get(view, C::COLUMN, "width").as_deref(), Some("100%"));
        // `!important` wins, and is known as such.
        let filled = view.with(C::FL);
        let place = Place {
            parent: C::ROW,
            outer: C::NONE,
        };
        assert_eq!(layout(filled, place)["width"], ("auto".into(), true));
        // `:not` with a list.
        let scroll = C::M.with(C::S);
        assert_eq!(get(scroll, C::COLUMN, "flex-shrink").as_deref(), Some("1"));
        assert_eq!(
            get(scroll.with(C::H), C::COLUMN, "flex-shrink").as_deref(),
            Some("0")
        );
        // Two levels.
        let inner = Place {
            parent: C::COLUMN.with(C::Y),
            outer: C::SY,
        };
        assert_eq!(layout(C::M.with(C::FY), inner)["flex-basis"].0, "0px");
        assert_eq!(
            get(C::M, C::CELLS.with(C::columns(7)), "--in").as_deref(),
            Some("7")
        );
    }

    #[test]
    fn only_used_rules_are_written() {
        let mut used = Used::default();
        let grid = Place {
            parent: Classes::CELLS.with(Classes::GRID).with(Classes::columns(3)),
            outer: Classes::NONE,
        };
        used.add(Classes::M.with(Classes::W), grid);
        let selectors = |used: &Used| {
            used.rules()
                .into_iter()
                .map(|r| r.selector)
                .collect::<Vec<_>>()
        };
        assert_eq!(selectors(&used), [".m", ".grid:not(.fit)>.m"]);
        used.add(Classes::M.with(Classes::SPAN), grid);
        assert_eq!(
            selectors(&used),
            [".m", ".B>.sp", ".c3>.m", ".grid:not(.fit)>.m"]
        );
    }
}
