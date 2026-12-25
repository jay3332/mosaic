//! Strings that aren't known.
//!
//! Nothing is known about the characters of an unknown string. What programs ask is how many there are, whether two strings are equal, and
//! (through layout) how wide they are in some font. Equal strings in the same font have the same width; apart from that, fonts can make
//! any string as wide as they want.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use mosaic_ir::{Dim, const_intrinsics};
use mosaic_solver::{Formula, Model, Rational, Term};

use crate::math::{Cx, LONGEST_INPUT, Range, is_false, is_true};
use crate::prove::{Measure, UsedFont, widths_of};
use letters::Widest;
pub use letters::widest;

mod letters;

/// How wide a word of usual length is at most, in sizes of the font. That is about 20 letters.
const USUAL_WORD: i64 = 10;

/// A string.
#[derive(Clone)]
pub struct Text(Rc<Kind>);

/// What a string is made of.
pub enum Kind {
    /// These characters.
    Const(Rc<str>),
    /// Any characters. The number says which unknown it is.
    Unknown(u32),
    /// One after another, never empty.
    Joined(Vec<Text>),
    /// A number as text.
    Number(Term, Shown),
    /// The first if the condition holds, otherwise the second. The number is how often such a choice is inside of another one.
    Either(Formula, Text, Text, u32),
}

/// How a number is written.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shown {
    /// An integer.
    Int,
    /// A `float`.
    Float,
    /// A `float32`.
    Float32,
    /// A dimension, with its unit.
    Dim(Dim),
    /// The character with this number.
    Char,
    /// `#rrggbbaa`
    Color,
}

/// Identifies a string that has no alternatives. Equal keys are equal strings.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// These characters.
    Const(Rc<str>),
    /// An unknown string.
    Unknown(u32),
    /// Parts.
    Joined(Vec<Key>),
    /// A number.
    Number(Term, Shown),
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.0 {
            Kind::Const(s) => write!(f, "{s:?}"),
            Kind::Unknown(id) => write!(f, "text{id}"),
            Kind::Joined(parts) => f.debug_list().entries(parts).finish(),
            Kind::Number(term, _) => write!(f, "{term:?}"),
            Kind::Either(when, a, b, _) => write!(f, "({when:?} ? {a:?} : {b:?})"),
        }
    }
}

impl Text {
    /// Exactly this string.
    pub fn constant(text: &str) -> Self {
        Self(Rc::new(Kind::Const(text.into())))
    }

    /// A number as text.
    pub fn number(value: Term, shown: Shown) -> Self {
        if let Some(text) = value.as_constant().and_then(|v| shown.write(v)) {
            return Self::constant(&text);
        }
        Self(Rc::new(Kind::Number(value, shown)))
    }

    /// One of two strings.
    pub fn either(when: &Formula, then: Self, otherwise: Self) -> Self {
        if is_true(when) || then.is_same(&otherwise) {
            return then;
        }
        if is_false(when) {
            return otherwise;
        }
        let depth = 1 + then.depth().max(otherwise.depth());
        Self(Rc::new(Kind::Either(when.clone(), then, otherwise, depth)))
    }

    /// How often one choice is inside of another one.
    pub fn depth(&self) -> u32 {
        match &*self.0 {
            Kind::Either(.., depth) => *depth,
            _ => 0,
        }
    }

    /// Strings one after another.
    pub fn joined(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut all: Vec<Self> = Vec::new();
        for part in parts {
            let more = match &*part.0 {
                Kind::Joined(parts) => parts.clone(),
                _ => vec![part],
            };
            for part in more {
                if let Some(next) = part.as_const() {
                    if next.is_empty() {
                        continue;
                    }
                    if let Some(before) = all.last().and_then(|t| t.as_const().map(String::from)) {
                        *all.last_mut().expect("there is one") = Self::constant(&(before + next));
                        continue;
                    }
                }
                all.push(part);
            }
        }
        match all.len() {
            0 => Self::constant(""),
            1 => all.remove(0),
            _ => Self(Rc::new(Kind::Joined(all))),
        }
    }

    /// What it is made of.
    pub fn kind(&self) -> &Kind {
        &self.0
    }

    /// The characters, if they are known.
    pub fn as_const(&self) -> Option<&str> {
        match &*self.0 {
            Kind::Const(text) => Some(text),
            _ => None,
        }
    }

    /// Certainly the same string. `false` says nothing.
    pub fn is_same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
            || match (&*self.0, &*other.0) {
                (Kind::Const(a), Kind::Const(b)) => a == b,
                (Kind::Unknown(a), Kind::Unknown(b)) => a == b,
                (Kind::Number(a, x), Kind::Number(b, y)) => a == b && x == y,
                (Kind::Joined(a), Kind::Joined(b)) => {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_same(b))
                }
                _ => false,
            }
    }

    /// The strings that it can be, each with its condition.
    pub fn alternatives(&self) -> Vec<(Formula, Key)> {
        match &*self.0 {
            Kind::Const(text) => vec![(Formula::TRUE, Key::Const(text.clone()))],
            Kind::Unknown(id) => vec![(Formula::TRUE, Key::Unknown(*id))],
            Kind::Number(term, shown) => vec![(Formula::TRUE, Key::Number(term.clone(), *shown))],
            Kind::Either(when, a, b, _) => {
                let mut all = Vec::new();
                for (when, text) in [(when.clone(), a), (!when, b)] {
                    for (inner, key) in text.alternatives() {
                        let both = when.clone() & inner;
                        if !is_false(&both) {
                            all.push((both, key));
                        }
                    }
                }
                all
            }
            Kind::Joined(parts) => {
                let mut all = vec![(Formula::TRUE, Vec::new())];
                for part in parts {
                    let mut next = Vec::new();
                    for (inner, key) in part.alternatives() {
                        for (when, before) in &all {
                            let both = when.clone() & &inner;
                            if !is_false(&both) {
                                let mut keys: Vec<Key> = before.clone();
                                keys.push(key.clone());
                                next.push((both, keys));
                            }
                        }
                    }
                    all = next;
                }
                all.into_iter()
                    .map(|(when, keys)| (when, Key::joined(keys)))
                    .collect()
            }
        }
    }
}

impl Key {
    fn joined(parts: Vec<Self>) -> Self {
        let mut all: Vec<Self> = Vec::new();
        for part in parts {
            match (all.last_mut(), &part) {
                (_, Self::Const(text)) if text.is_empty() => {}
                (Some(Self::Const(before)), Self::Const(text)) => {
                    *before = format!("{before}{text}").into();
                }
                _ => all.push(part),
            }
        }
        match all.len() {
            0 => Self::Const("".into()),
            1 => all.remove(0),
            _ => Self::Joined(all),
        }
    }
}

impl Shown {
    /// The number as a program would write it. `None` for something that isn't a value of its kind.
    pub fn write(self, value: &Rational) -> Option<String> {
        Some(match self {
            Self::Int | Self::Dim(Dim::Bytes) => value.to_string(),
            Self::Float => const_intrinsics::float_to_string(value.to_f64()),
            Self::Float32 => const_intrinsics::float32_to_string(value.to_f64() as f32),
            Self::Dim(dim) => const_intrinsics::dimension_to_string(dim, value.to_f64()),
            Self::Char => char::from_u32(value.to_i64()?.try_into().ok()?)?.to_string(),
            Self::Color => const_intrinsics::color_hex(value.to_i64()?.try_into().ok()?),
        })
    }
}

/// How wide a string is in a font.
#[derive(Clone, Debug)]
pub struct Widths {
    /// Without wrapping.
    pub natural: Term,
    /// The longest part that doesn't wrap.
    pub least: Term,
}

/// An unknown string.
struct Unknown {
    /// Where it comes from: `person.name`.
    path: Rc<str>,
    count: Term,
    /// How many line breaks are in it, if someone asked.
    breaks: Option<Term>,
}

/// What decides how wide a text is, besides its characters.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Font {
    /// The family.
    pub family: Key,
    /// Size, weight, tracking, and 1 or 0 for italic, tabular and ligatures.
    pub parts: Vec<Term>,
}

/// Identifies widths: the string, the font, and how many of its lines are shown if it may have more than one.
type Measured = (Key, Rc<str>, Rc<str>);

/// Everything known about strings.
#[derive(Default)]
pub struct Texts {
    unknown: Vec<Unknown>,
    counts: HashMap<Key, Term>,
    lines: HashMap<Key, Term>,
    equal: HashMap<(Key, Key), Formula>,
    /// The same in the order they were compared. Facts always have to come in the same order, or answers could differ.
    compared: Vec<(Key, Key, Formula)>,
    widths: HashMap<Measured, Widths>,
    /// The same in the order they were asked for.
    listed: Vec<Measured>,
    fonts: HashMap<Rc<str>, Font>,
    ascents: HashMap<(Rc<str>, Term), Term>,
    mixed: u32,
    /// The widths in an example, by string, font, and how lines are left out.
    pub(crate) given: Option<Rc<GivenWidths>>,
    /// Texts of the program are only as wide as this says, and words from outside have a usual length. For questions whose answer is only
    /// good for finding an example.
    pub(crate) usual: Option<Rc<dyn Measure>>,
}

/// Natural and least widths of strings in an example.
pub type GivenWidths = HashMap<(String, String, String), (Rational, Rational)>;

impl Texts {
    /// A string from outside.
    pub fn outside(&mut self, cx: &mut Cx, path: &str) -> Text {
        self.any(cx, path, LONGEST_INPUT)
    }

    /// A string of which nothing is known.
    pub fn unknown(&mut self, cx: &mut Cx, path: &str) -> Text {
        self.any(cx, path, i64::from(i32::MAX))
    }

    fn any(&mut self, cx: &mut Cx, path: &str, longest: i64) -> Text {
        let count = cx.int(&format!("{path}.count"), Range::new(0, longest));
        self.unknown.push(Unknown {
            path: path.into(),
            count,
            breaks: None,
        });
        Text(Rc::new(Kind::Unknown(self.unknown.len() as u32 - 1)))
    }

    /// What an unknown string is called.
    pub fn path(&self, id: u32) -> &str {
        &self.unknown[id as usize].path
    }

    /// The number of characters.
    pub fn count(&mut self, cx: &mut Cx, text: &Text) -> Term {
        self.by_alternative(cx, text, |texts, cx, key| texts.count_of(cx, key))
    }

    fn by_alternative(
        &mut self,
        cx: &mut Cx,
        text: &Text,
        mut f: impl FnMut(&mut Self, &mut Cx, &Key) -> Term,
    ) -> Term {
        let mut all = text.alternatives().into_iter().rev();
        let Some((_, last)) = all.next() else {
            return Term::zero();
        };
        let mut result = f(self, cx, &last);
        for (when, key) in all {
            let term = f(self, cx, &key);
            result = cx.ite(&when, term, result);
        }
        result
    }

    fn count_of(&mut self, cx: &mut Cx, key: &Key) -> Term {
        match key {
            Key::Const(text) => (const_intrinsics::count(text) as i64).into(),
            Key::Unknown(id) => self.unknown[*id as usize].count.clone(),
            Key::Joined(parts) => parts.iter().map(|part| self.count_of(cx, part)).sum(),
            Key::Number(number, shown) => {
                if let Some(known) = self.counts.get(key) {
                    return known.clone();
                }
                let count = if *shown == Shown::Int {
                    letters::digits(cx, number)
                } else {
                    let why = cx.note("how many characters a number has");
                    cx.loose_int(why, Range::new(1, 400))
                };
                self.counts.insert(key.clone(), count.clone());
                count
            }
        }
    }

    /// The lines that line breaks in the string make.
    pub fn hard_lines(&mut self, cx: &mut Cx, text: &Text) -> Term {
        self.by_alternative(cx, text, |texts, cx, key| texts.lines_of(cx, key))
    }

    fn lines_of(&mut self, cx: &mut Cx, key: &Key) -> Term {
        if let Key::Const(text) = key {
            return hard_lines(text).into();
        }
        if !may_break(key) {
            return 1.into();
        }
        if let Some(known) = self.lines.get(key) {
            return known.clone();
        }
        // A break at the end adds no line, and two parts can make one break of `\r` and `\n`.
        let merged = match key {
            Key::Joined(parts) => parts.len() as i64 - 1,
            _ => 0,
        };
        let breaks = self.breaks_of(cx, key);
        let why = cx.note("how many lines the line breaks in a text make");
        let lines = cx.loose_int(why, Range::from(1));
        cx.fact(lines.le(&breaks + 1) & lines.ge(&breaks - merged));
        if let Key::Unknown(_) = key {
            // There is something after the last line break, or the break before it is the end.
            let count = self.count_of(cx, key);
            cx.fact(breaks.le(0) | lines.le(&breaks) | count.ge(&breaks + 1));
            cx.usual.push(lines.eq(&breaks + 1));
        }
        self.lines.insert(key.clone(), lines.clone());
        lines
    }

    /// The number of line breaks.
    fn breaks_of(&mut self, cx: &mut Cx, key: &Key) -> Term {
        match key {
            Key::Const(text) => (breaks(text) as i64).into(),
            Key::Number(term, Shown::Char) => {
                let is = |a: i64, b: i64| term.ge(a) & term.le(b);
                let line_end = is(0x0a, 0x0d) | is(0x85, 0x85) | is(0x2028, 0x2029);
                cx.ite(&line_end, 1.into(), Term::zero())
            }
            Key::Number(..) => Term::zero(),
            Key::Joined(parts) => parts.iter().map(|part| self.breaks_of(cx, part)).sum(),
            Key::Unknown(id) => {
                let unknown = &mut self.unknown[*id as usize];
                if let Some(breaks) = &unknown.breaks {
                    return breaks.clone();
                }
                let name = format!("line breaks in {}", unknown.path);
                let breaks = cx.int(&name, Range::new(0, i64::from(i32::MAX)));
                cx.fact(breaks.le(&unknown.count));
                cx.usual.push(breaks.eq(0));
                unknown.breaks = Some(breaks.clone());
                breaks
            }
        }
    }

    /// Whether two strings are equal.
    pub fn equal(&mut self, cx: &mut Cx, a: &Text, b: &Text) -> Formula {
        if a.is_same(b) {
            return Formula::TRUE;
        }
        let mut any = Vec::new();
        for (x, a) in a.alternatives() {
            for (y, b) in b.alternatives() {
                let both = x.clone() & y;
                if !is_false(&both) {
                    any.push(both & self.keys_equal(cx, &a, &b));
                }
            }
        }
        Formula::or(any)
    }

    fn keys_equal(&mut self, cx: &mut Cx, a: &Key, b: &Key) -> Formula {
        if a == b {
            return Formula::TRUE;
        }
        match (a, b) {
            (Key::Const(_), Key::Const(_)) => return Formula::FALSE,
            (Key::Number(a, x), Key::Number(b, y))
                if x == y && !matches!(x, Shown::Float | Shown::Float32) =>
            {
                return cx.eq(a, b);
            }
            (Key::Joined(parts), other) | (other, Key::Joined(parts)) => {
                // Equal parts at the start and end don't matter.
                let others = match other {
                    Key::Joined(others) => others.clone(),
                    other => vec![other.clone()],
                };
                let (mut x, mut y) = (&parts[..], &others[..]);
                while let ([p, rest @ ..], [q, more @ ..]) = (x, y)
                    && p == q
                {
                    (x, y) = (rest, more);
                }
                while let ([rest @ .., p], [more @ .., q]) = (x, y)
                    && p == q
                {
                    (x, y) = (rest, more);
                }
                if x.len() < parts.len() {
                    let (x, y) = (Key::joined(x.to_vec()), Key::joined(y.to_vec()));
                    return self.keys_equal(cx, &x, &y);
                }
            }
            _ => {}
        }
        for pair in [(a.clone(), b.clone()), (b.clone(), a.clone())] {
            if let Some(known) = self.equal.get(&pair) {
                return known.clone();
            }
        }
        let (x, y) = (self.count_of(cx, a), self.count_of(cx, b));
        let same_count = cx.eq(&x, &y);
        for (some, other) in [(a, &y), (b, &x)] {
            if matches!(some, Key::Const(text) if text.is_empty()) {
                return cx.le(other, &Term::zero());
            }
        }
        if is_false(&same_count) {
            return Formula::FALSE;
        }
        let equal = cx.boolean("");
        cx.fact(equal.clone().implies(same_count));
        let (no_x, no_y) = (cx.le(&x, &Term::zero()), cx.le(&y, &Term::zero()));
        cx.fact((no_x & no_y).implies(equal.clone()));
        // A string is equal to at most one of several constants.
        for (c, d, other) in &self.compared {
            let (old, fixed) = match (c, d) {
                (Key::Const(text), old) | (old, Key::Const(text)) => (old, text),
                _ => continue,
            };
            let clashes = |x: &Key, y: &Key| matches!(y, Key::Const(t) if t != fixed) && x == old;
            if clashes(a, b) || clashes(b, a) {
                cx.fact(!(equal.clone() & other));
            }
        }
        self.equal.insert((a.clone(), b.clone()), equal.clone());
        self.compared.push((a.clone(), b.clone(), equal.clone()));
        self.both_or_neither(cx, a, b, &equal);
        equal
    }

    /// Of two equal strings, both are equal to a constant or neither is. Without this, strings that are known to be `"a"` and `"b"` could still
    /// be equal.
    fn both_or_neither(&mut self, cx: &mut Cx, a: &Key, b: &Key, equal: &Formula) {
        let is_const = |key: &Key| matches!(key, Key::Const(_));
        // Each time: a string, what it is compared with now, and what it has been compared with.
        let mut pairs = Vec::new();
        for (one, other) in [(a, b), (b, a)] {
            if is_const(one) {
                continue;
            }
            for (x, y, known) in &self.compared {
                let third = match (x == one, y == one) {
                    (true, false) if y != other => y,
                    (false, true) if x != other => x,
                    _ => continue,
                };
                if is_const(third) != is_const(other) {
                    pairs.push((other.clone(), third.clone(), known.clone()));
                }
            }
        }
        for (other, third, known) in pairs {
            let last = self.keys_equal(cx, &other, &third);
            cx.fact((equal.clone() & &known).implies(last.clone()));
            cx.fact((equal.clone() & &last).implies(known.clone()));
            cx.fact((known & last).implies(equal.clone()));
        }
    }

    /// The name of a font. Equal names are equal fonts.
    pub fn font(&mut self, font: Font) -> Rc<str> {
        let name: Rc<str> = font.name().into();
        self.fonts.entry(name.clone()).or_insert(font);
        name
    }

    /// The name of a font in an example.
    pub fn font_in(&self, model: &Model, name: &Rc<str>) -> String {
        match self.fonts.get(name) {
            Some(font) => {
                let family = Key::Const(self.example_of(model, &font.family).into());
                let font = Font {
                    family,
                    parts: font.parts.iter().map(|p| model.eval(p).into()).collect(),
                };
                font.name()
            }
            None => name.to_string(),
        }
    }

    /// The name of a font that no other text has.
    pub fn mixed_font(&mut self) -> Rc<str> {
        self.mixed += 1;
        format!("several fonts {}", self.mixed).into()
    }

    /// The distance from the top of a line to the baseline: half of the line, and a bit that only the font knows.
    pub fn ascent(&mut self, cx: &mut Cx, font: &Rc<str>, line: &Term) -> Term {
        let id = (font.clone(), line.clone());
        if let Some(known) = self.ascents.get(&id) {
            return known.clone();
        }
        if self.given.is_some() {
            // Any place is possible, and this is a usual one.
            let size = self.fonts.get(font).map(|f| f.parts[0].clone());
            return line / 2 + size.unwrap_or_default() * Rational::new(3, 10);
        }
        let more = cx.real("the baseline of a font", Range::ANY);
        if let Some(font) = self.fonts.get(font) {
            let size = cx.positive(font.parts[0].clone());
            cx.fact(more.le(&size) & more.ge(-size));
        }
        let ascent = line / 2 + more;
        self.ascents.insert(id, ascent.clone());
        ascent
    }

    /// Widths of a string in the font with this name. `visible` says how many lines are shown and how others are left out, which matters to
    /// a text with line breaks.
    pub fn widths(&mut self, cx: &mut Cx, text: &Text, font: &Rc<str>, visible: &str) -> Widths {
        let mut all = text.alternatives().into_iter().rev();
        let Some((_, last)) = all.next() else {
            return Widths {
                natural: Term::zero(),
                least: Term::zero(),
            };
        };
        let mut result = self.widths_of(cx, &last, font, visible);
        for (when, key) in all {
            let widths = self.widths_of(cx, &key, font, visible);
            result = Widths {
                natural: cx.ite(&when, widths.natural, result.natural),
                least: cx.ite(&when, widths.least, result.least),
            };
        }
        result
    }

    fn widths_of(&mut self, cx: &mut Cx, key: &Key, font: &Rc<str>, visible: &str) -> Widths {
        if matches!(key, Key::Const(text) if text.is_empty()) {
            return Widths {
                natural: Term::zero(),
                least: Term::zero(),
            };
        }
        let breaks = may_break(key);
        let visible = if breaks { visible } else { "" };
        let id: Measured = (key.clone(), font.clone(), visible.into());
        if let Some(known) = self.widths.get(&id) {
            return known.clone();
        }
        if let (Some(given), Key::Const(text)) = (&self.given, key) {
            let widths = given_width(given, text, font, visible, self.fonts.get(font));
            self.widths.insert(id, widths.clone());
            return widths;
        }
        if let (Some(measure), Key::Const(text)) = (&self.usual, key)
            && let Some(font) = UsedFont::read(font)
        {
            let (natural, least) = widths_of(text, &font, &**measure);
            let widths = Widths {
                natural: natural.into(),
                least: least.into(),
            };
            self.widths.insert(id.clone(), widths.clone());
            self.listed.push(id);
            return widths;
        }
        let name = match key {
            Key::Const(text) => format!("width of {text:?}"),
            Key::Unknown(id) => format!("width of {}", self.path(*id)),
            _ => "width of a text".into(),
        };
        let natural = cx.real(&name, Range::from(0));
        let word =
            matches!(key, Key::Const(text) if text.bytes().all(|b| b.is_ascii_alphanumeric()));
        let least = if word {
            // There is no place where it could wrap.
            natural.clone()
        } else {
            let least = cx.real("least width of a text", Range::from(0));
            cx.fact(least.le(&natural));
            least
        };
        let widths = Widths { natural, least };
        if self.usual.is_some()
            && let Some(font) = self.fonts.get(font)
        {
            let longest = font.parts[0].clone() * USUAL_WORD;
            cx.fact(widths.least.le(longest));
        }
        self.limit(cx, key, font, visible, &widths);
        if breaks {
            // Without line breaks it doesn't matter how many lines are shown.
            let other = self
                .listed
                .iter()
                .find(|(k, f, _)| k == key && f == font)
                .map(|id| self.widths[id].clone());
            if let Some(other) = other {
                let same = widths.natural.eq(&other.natural) & widths.least.eq(&other.least);
                let breaks = self.breaks_of(cx, key);
                cx.fact(breaks.eq(0).implies(same));
            }
        }
        let count = self.count_of(cx, key);
        cx.fact(count.eq(0).implies(widths.natural.eq(0)));
        self.widths.insert(id.clone(), widths.clone());
        self.listed.push(id);
        widths
    }

    /// Adds that a string isn't wider than its characters can be.
    fn limit(&mut self, cx: &mut Cx, key: &Key, font: &Rc<str>, visible: &str, widths: &Widths) {
        let Some(font) = self.fonts.get(font) else {
            return;
        };
        let widest = Widest::new(cx, &font.parts);
        // A text that is cut ends in one more character.
        let is_cut = !visible.is_empty();
        if let Key::Const(text) = key {
            if let Some((line, word)) = widest.of_text(cx, text, is_cut) {
                cx.fact(widths.natural.le(line) & widths.least.le(word));
            }
        } else if let Some(letters) = self.letters(cx, key) {
            let mut most = widest.all(cx, &letters);
            if is_cut {
                most += widest.one();
            }
            cx.fact(widths.natural.le(most));
        }
    }

    /// Every string whose width was asked for, with its font and how it is cut.
    pub fn measured(&self) -> impl Iterator<Item = (&Key, &Rc<str>, &Rc<str>, &Widths)> {
        self.listed
            .iter()
            .map(|id| (&id.0, &id.1, &id.2, &self.widths[id]))
    }

    /// The constant strings whose width was asked for, with their fonts and how they are cut.
    pub fn widths_asked(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.widths
            .keys()
            .filter_map(|(key, font, visible)| match key {
                Key::Const(text) => Some((&**text, &**font, &**visible)),
                _ => None,
            })
    }

    /// The numbers of characters of the strings from outside.
    pub fn counts(&self) -> impl Iterator<Item = &Term> {
        self.unknown.iter().map(|text| &text.count)
    }

    /// The characters of a string in an example. Strings that aren't known to be equal are different, if they are long enough.
    pub fn example(&self, model: &Model, text: &Text) -> String {
        for (when, key) in text.alternatives() {
            if model.holds(&when) {
                return self.example_of(model, &key);
            }
        }
        String::new()
    }

    /// The characters of a string without alternatives in an example. What was asked about the string after the example was found has no value
    /// in it, and counts as *not equal* and *no line breaks*.
    pub fn example_of(&self, model: &Model, key: &Key) -> String {
        match key {
            Key::Const(text) => text.to_string(),
            Key::Joined(parts) => parts.iter().map(|p| self.example_of(model, p)).collect(),
            Key::Number(term, shown) => shown.write(&model.eval(term)).unwrap_or_default(),
            Key::Unknown(id) => {
                // The first known string that it is equal to, looking through other unknown ones that came before.
                let mut fixed: Vec<(&Key, &Key)> = self
                    .equal
                    .iter()
                    .filter(|(_, equal)| model.knows_all_of(equal) && model.holds(equal))
                    .flat_map(|((a, b), _)| [(a, b), (b, a)])
                    .filter(|(a, _)| *a == key)
                    .collect();
                fixed.sort_by_key(|(_, b)| match b {
                    Key::Const(text) => (0, 0, text.to_string()),
                    Key::Unknown(other) => (1, *other, String::new()),
                    _ => (2, 0, String::new()),
                });
                for (_, other) in fixed {
                    match other {
                        Key::Const(text) => return text.to_string(),
                        Key::Unknown(other) if other < id => {
                            return self.example_of(model, &Key::Unknown(*other));
                        }
                        _ => {}
                    }
                }
                let unknown = &self.unknown[*id as usize];
                let whole = |term: &Term| match model.knows(term) {
                    true => model.eval(term).to_i64().unwrap_or(0).clamp(0, 200),
                    false => 0,
                };
                let count = whole(&unknown.count);
                let breaks = unknown.breaks.as_ref().map_or(0, whole);
                let first = char::from(b'a' + (*id % 26) as u8);
                // Line breaks come before the last letters.
                let breaks = count - breaks - 1..count - 1;
                (0..count)
                    .map(|i| match i {
                        _ if count == 1 && breaks.start < 0 => '\n',
                        i if breaks.contains(&i) => '\n',
                        i if i % 6 == 5 && i + 1 < count => ' ',
                        _ => first,
                    })
                    .collect()
            }
        }
    }
}

impl Font {
    /// Read by [`UsedFont::read`] if all its parts are known.
    fn name(&self) -> String {
        use fmt::Write;
        let mut name = match &self.family {
            Key::Const(family) => family.to_string(),
            other => format!("{other:?}"),
        };
        for part in &self.parts {
            match part.as_constant() {
                Some(number) => write!(name, " {number}"),
                None => write!(name, " {part:?}"),
            }
            .expect("strings don't fail");
        }
        name
    }
}

/// The widths of a string in an example. One that it doesn't mention is as wide as usual text.
fn given_width(
    given: &GivenWidths,
    text: &str,
    font: &str,
    visible: &str,
    parts: Option<&Font>,
) -> Widths {
    let mut id = (text.to_owned(), font.to_owned(), visible.to_owned());
    let known = given.get(&id).or_else(|| {
        // How lines are left out only matters to a text with line breaks.
        id.2.clear();
        let same = |other: &&(String, String, String)| other.0 == text && other.1 == font;
        given.get(&id).or_else(|| {
            let mut all: Vec<_> = given.keys().filter(same).collect();
            all.sort();
            given.get(*all.first()?)
        })
    });
    if let Some((natural, least)) = known {
        return Widths {
            natural: natural.clone().into(),
            least: least.clone().into(),
        };
    }
    let size = parts.and_then(|f| f.parts[0].as_constant().cloned());
    let letter = size.unwrap_or(16.into()) / Rational::from(2);
    let wide = |count: usize| Term::from(&letter * &Rational::from(count as i64));
    let words = text.split(char::is_whitespace);
    let longest = words.map(const_intrinsics::count).max().unwrap_or(0);
    let lines = text.split(is_break);
    let widest = lines.map(const_intrinsics::count).max().unwrap_or(0);
    Widths {
        natural: wide(widest as usize),
        least: wide(longest as usize),
    }
}

/// Whether a character ends a line, as in `mosaic_text`.
fn is_break(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// How many times a line ends. `\r\n` ends one line.
fn breaks(text: &str) -> usize {
    let pairs = text.matches("\r\n").count();
    text.chars().filter(|c| is_break(*c)).count() - pairs
}

/// The number of lines of a text at any width.
pub fn hard_lines(text: &str) -> i64 {
    let ends = text.chars().next_back().is_some_and(is_break);
    (breaks(text) + usize::from(!ends)).max(1) as i64
}

/// Whether a string can have line breaks.
fn may_break(key: &Key) -> bool {
    match key {
        Key::Const(text) => breaks(text) > 0,
        Key::Unknown(_) => true,
        Key::Joined(parts) => parts.iter().any(may_break),
        Key::Number(_, Shown::Char) => true,
        Key::Number(..) => false,
    }
}
