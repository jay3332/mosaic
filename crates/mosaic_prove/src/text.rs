//! Strings that aren't known.
//!
//! Nothing is known about the characters of an unknown string. What programs ask is how many there are, whether two strings are equal, and
//! (through layout) how wide they are in some font. Equal strings in the same font have the same width; apart from that, fonts can make
//! any string as wide as they want.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_ir::const_intrinsics;
use mosaic_solver::{Formula, Model, Rational, Term};

use crate::math::{Cx, LONGEST_INPUT, Range, is_false};
use crate::prove::{Measure, UsedFont, widths_of};
use crate::value::same_formula;
use letters::Widest;
pub use letters::widest;
pub use string::{Key, Kind, Shown, Text};

mod letters;
mod string;

/// How wide a word of usual length is at most, in sizes of the font. That is about 20 letters.
const USUAL_WORD: i64 = 10;

/// The most pairs of alternatives that are compared to find out whether two strings are equal.
const MOST_PAIRS: u32 = 1024;

/// How many pairs of strings are said to look the same if they are equal.
const MOST_TIED: usize = 512;

/// How many comparisons with a constant are looked at to find out what a string is.
const MOST_DECIDED: usize = 32;

/// How many unknown parts a string has at most for this.
const MOST_LEFT_OUT: usize = 3;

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

/// A string, another one that it may be equal to, and in which font they were measured. `None` if it is about their lines.
type Tie = (Key, Key, Option<(Rc<str>, Rc<str>)>);

/// Everything known about strings.
#[derive(Default)]
pub struct Texts {
    unknown: Vec<Unknown>,
    counts: HashMap<Key, Term>,
    lines: HashMap<Key, Term>,
    /// The same in the order they were asked for.
    lined: Vec<Key>,
    equal: HashMap<(Key, Key), Formula>,
    /// The same in the order they were compared. Facts always have to come in the same order, or answers could differ.
    compared: Vec<(Key, Key, Formula)>,
    widths: HashMap<Measured, Widths>,
    /// The same in the order they were asked for.
    listed: Vec<Measured>,
    /// What [`Texts::tie`] has said.
    tied: HashSet<Tie>,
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
        Text::new(Kind::Unknown(self.unknown.len() as u32 - 1))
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
        self.lined.push(key.clone());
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
        if a.leaves().saturating_mul(b.leaves()) > MOST_PAIRS {
            if let (Kind::Either(when, a, b, _), Kind::Either(same, x, y, _)) = (a.kind(), b.kind())
                && same_formula(when, same)
            {
                let (then, otherwise) = (self.equal(cx, a, x), self.equal(cx, b, y));
                return Formula::ite(when.clone(), then, otherwise);
            }
            let why = cx.note("whether two of many strings are equal");
            return cx.loose_truth(why);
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
                let is_shorter = x.len() < parts.len();
                let (mut x, mut y) = (x.to_vec(), y.to_vec());
                let Some(is_cut) = cut_same_ends(&mut x, &mut y) else {
                    return Formula::FALSE;
                };
                if is_shorter || is_cut {
                    return self.keys_equal(cx, &Key::joined(x), &Key::joined(y));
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

    /// Says that strings look the same if they are equal: they are as wide in each font, and have as many lines. That is asked for once
    /// everything has been measured and compared so far, since the program can do one or the other first. Without this, a condition such as
    /// `action == "Play"` says nothing about how wide `action` is.
    pub(crate) fn tie(&mut self, cx: &mut Cx) {
        // To measure another string can add it to the list.
        let mut index = 0;
        while let Some((key, font, visible)) = self.listed.get(index).cloned() {
            index += 1;
            for (other, equal) in self.may_equal(&key) {
                let place = Some((font.clone(), visible.clone()));
                if !self.is_new_tie(&key, &other, place) {
                    continue;
                }
                let own = self.widths[&(key.clone(), font.clone(), visible.clone())].clone();
                let widths = self.widths_of(cx, &other, &font, &visible);
                let same = own.natural.eq(&widths.natural) & own.least.eq(&widths.least);
                cx.fact(equal.implies(same));
            }
        }
        let mut index = 0;
        while let Some(key) = self.lined.get(index).cloned() {
            index += 1;
            for (other, equal) in self.may_equal(&key) {
                if !self.is_new_tie(&key, &other, None) {
                    continue;
                }
                let lines = self.lines_of(cx, &key).eq(self.lines_of(cx, &other));
                let breaks = self.breaks_of(cx, &key).eq(self.breaks_of(cx, &other));
                cx.fact(equal.implies(lines & breaks));
            }
        }
    }

    /// Where strings come from that can only be one constant, as far as is known so far, and that constant.
    pub(crate) fn decided(&self, cx: &mut Cx) -> Vec<(Rc<str>, Rc<str>)> {
        let with_constant = self
            .compared
            .iter()
            .filter_map(|(a, b, equal)| match (a, b) {
                (Key::Unknown(id), Key::Const(text)) | (Key::Const(text), Key::Unknown(id)) => {
                    Some((&self.unknown[*id as usize].path, text, equal))
                }
                _ => None,
            });
        let is_always = with_constant
            .take(MOST_DECIDED)
            .filter(|(_, _, equal)| cx.prove_near(equal).is_some());
        is_always
            .map(|(path, text, _)| (path.clone(), text.clone()))
            .collect()
    }

    fn is_new_tie(&mut self, key: &Key, other: &Key, place: Option<(Rc<str>, Rc<str>)>) -> bool {
        self.tied.len() < MOST_TIED && self.tied.insert((key.clone(), other.clone(), place))
    }

    /// What a string is if one of the comparisons so far is true, for the whole string and for each of its parts.
    fn may_equal(&self, key: &Key) -> Vec<(Key, Formula)> {
        let parts = match key {
            Key::Const(_) => return Vec::new(),
            Key::Joined(parts) => &parts[..],
            _ => &[],
        };
        let with = |old: &Key, new: Option<&Key>| {
            let new = match new {
                Some(Key::Joined(new)) => new.clone(),
                Some(new) => vec![new.clone()],
                None => Vec::new(),
            };
            let parts = parts.iter().flat_map(|part| match part == old {
                true => new.clone(),
                false => vec![part.clone()],
            });
            Key::joined(parts.collect())
        };
        let mut all = Vec::new();
        for (a, b, equal) in &self.compared {
            for (one, other) in [(a, b), (b, a)] {
                if one == key {
                    all.push((other.clone(), equal.clone()));
                } else if !matches!(one, Key::Const(_)) && parts.contains(one) {
                    all.push((with(one, Some(other)), equal.clone()));
                }
            }
        }
        for id in unknown_parts(key) {
            let is_empty = self.unknown[id as usize].count.le(0);
            all.push((with(&Key::Unknown(id), None), is_empty));
        }
        all
    }

    /// That two strings from outside look the same: as long, with as many lines, and as wide wherever both are measured. For the search for an
    /// example, where one string stands for both.
    pub(crate) fn look_alike(&mut self, cx: &mut Cx, a: &Text, b: &Text) -> Formula {
        let (Kind::Unknown(a), Kind::Unknown(b)) = (a.kind(), b.kind()) else {
            return Formula::TRUE;
        };
        let (a, b) = (Key::Unknown(*a), Key::Unknown(*b));
        let mut all = vec![self.count_of(cx, &a).eq(self.count_of(cx, &b))];
        all.push(self.breaks_of(cx, &a).eq(self.breaks_of(cx, &b)));
        if let (Some(x), Some(y)) = (self.lines.get(&a), self.lines.get(&b)) {
            all.push(x.eq(y));
        }
        let of_a = self.listed.iter().filter(|(key, ..)| *key == a);
        for (_, font, visible) in of_a {
            let id = (b.clone(), font.clone(), visible.clone());
            let own = (a.clone(), font.clone(), visible.clone());
            if let (Some(x), Some(y)) = (self.widths.get(&own), self.widths.get(&id)) {
                all.push(x.natural.eq(&y.natural) & x.least.eq(&y.least));
            }
        }
        Formula::and(all)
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
        use std::fmt::Write;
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
    let first = |same: &dyn Fn(&str) -> bool| {
        let all = given.keys().filter(|id| id.1 == font && same(&id.0));
        given.get(all.min()?)
    };
    let known = given.get(&id).or_else(|| {
        // How lines are left out only matters to a text with line breaks.
        id.2.clear();
        given.get(&id).or_else(|| first(&|other| other == text))
    });
    // A number in a text may be another one than expected, since the model doesn't know exactly how it is rounded.
    let known = known.or_else(|| {
        let digits = |text: &str| text.replace(|c: char| c.is_ascii_digit(), "0");
        let shape = digits(text);
        let has_digits = shape.contains('0');
        has_digits.then(|| first(&|other| digits(other) == shape))?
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

/// The parts of a string of which it is said how it looks without them. With many of them there would be too many such strings.
fn unknown_parts(key: &Key) -> Vec<u32> {
    let Key::Joined(parts) = key else {
        return Vec::new();
    };
    let ids = parts.iter().filter_map(|part| match part {
        Key::Unknown(id) => Some(*id),
        _ => None,
    });
    let ids: Vec<u32> = ids.collect();
    if ids.len() > MOST_LEFT_OUT {
        return Vec::new();
    }
    ids
}

/// Leaves out what two strings both begin and end with, as far as that is known. `None` if they begin or end differently, and otherwise whether
/// there was something.
fn cut_same_ends(a: &mut Vec<Key>, b: &mut Vec<Key>) -> Option<bool> {
    let mut is_cut = false;
    for at_start in [true, false] {
        let end = |all: &[Key]| {
            let key = if at_start { all.first() } else { all.last() };
            match key {
                // Every string begins with an empty one. To leave that out would ask the same again.
                Some(Key::Const(text)) if !text.is_empty() => Some(text.clone()),
                _ => None,
            }
        };
        let (Some(x), Some(y)) = (end(a), end(b)) else {
            continue;
        };
        let without = |long: &str, short: &str| -> Option<Rc<str>> {
            let rest = if at_start {
                long.strip_prefix(short)
            } else {
                long.strip_suffix(short)
            };
            rest.map(Into::into)
        };
        let (long, short, rest) = if let Some(rest) = without(&x, &y) {
            (&mut *a, &mut *b, rest)
        } else {
            (&mut *b, &mut *a, without(&y, &x)?)
        };
        let place = |all: &[Key]| if at_start { 0 } else { all.len() - 1 };
        let (i, j) = (place(long), place(short));
        long[i] = Key::Const(rest);
        short.remove(j);
        is_cut = true;
    }
    Some(is_cut)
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
