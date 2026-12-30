//! How much space the characters of a string take at most, whatever the font.
//!
//! A font can make a letter as wide as it wants, and then nothing could be said about `"99+"` in a badge. So the model takes for granted that
//! the usual characters of European languages have a limit, see [`widest`]. `tests/fonts.rs` asks the fonts that come with Mosaic.

use std::rc::Rc;

use mosaic_solver::{Model, Rational, Term};

use super::{Key, Shown, Texts, is_break, unknown_parts};
use crate::math::{Cx, Range};

/// How wide a character is at most, in sizes of the font. `None` if there is no limit: one character of some scripts is as wide as a word.
///
/// Digits and most small letters fit into a square even in very wide fonts. The widest capital letters take about 1.3 of them.
pub fn widest(c: char) -> Option<Rational> {
    match c {
        c if is_break(c) => Some(Rational::ZERO),
        'm' | 'w' | '%' | '&' | '@' | 'A'..='Z' => Some(Rational::new(3, 2)),
        ' '..='~' => Some(Rational::ONE),
        '\u{a0}'..='\u{17f}' | '\u{370}'..='\u{45f}' | '\u{2010}'..='\u{2026}' | '€' | '−' => {
            Some(Rational::new(3, 2))
        }
        _ => None,
    }
}

/// Numbers of characters by their greatest width.
#[derive(Clone, Debug)]
pub(super) struct Letters {
    /// Of those that fit into a square.
    narrow: Term,
    /// Of the others.
    wide: i64,
}

impl Letters {
    /// `None` if one has no limit.
    fn of(text: &str) -> Option<(i64, i64)> {
        let (mut narrow, mut wide) = (0, 0);
        for c in text.chars().filter(|c| !is_break(*c)) {
            if widest(c)? > Rational::ONE {
                wide += 1;
            } else {
                narrow += 1;
            }
        }
        Some((narrow, wide))
    }
}

/// How wide one character is at most in a font.
pub(super) struct Widest {
    narrow: Term,
    wide: Term,
}

impl Widest {
    /// `parts` are those of [`super::Font`].
    pub(super) fn new(cx: &mut Cx, parts: &[Term]) -> Self {
        let [size, _, tracking, ..] = parts else {
            unreachable!("fonts have six numbers")
        };
        let more = cx.positive(tracking.clone());
        // In a terminal every character is 8 px wide.
        let mut one = |sizes: Rational| cx.max([size.clone() * sizes, 8.into()]) + &more;
        Self {
            narrow: one(Rational::ONE),
            wide: one(Rational::new(3, 2)),
        }
    }

    /// How wide any character is at most.
    pub(super) fn one(&self) -> &Term {
        &self.wide
    }

    /// How wide these characters are at most.
    pub(super) fn all(&self, cx: &mut Cx, letters: &Letters) -> Term {
        let wide = self.wide.clone() * letters.wide;
        let one = &self.narrow;
        let narrow = if one.as_constant().is_some() || letters.narrow.as_constant().is_some() {
            cx.mul(one, &letters.narrow)
        } else {
            // A product of two unknown numbers would only make every question harder.
            let most = cx.range(&letters.narrow).hi.unwrap_or(Rational::ZERO);
            one.clone() * most
        };
        narrow + wide
    }

    /// How wide the widest of some parts is at most.
    fn most(&self, cx: &mut Cx, mut parts: Vec<(i64, i64)>) -> Term {
        parts.sort_unstable();
        parts.dedup();
        let all = parts.clone();
        // Those of which another one has more of each kind don't matter.
        parts.retain(|a| !all.iter().any(|b| a != b && a.0 <= b.0 && a.1 <= b.1));
        let widths: Vec<Term> = parts
            .into_iter()
            .map(|(narrow, wide)| self.narrow.clone() * narrow + self.wide.clone() * wide)
            .collect();
        if widths.is_empty() {
            return Term::zero();
        }
        cx.max(widths)
    }

    /// How wide the longest line of a constant is at most, and its longest part that is never broken. `is_cut` if there may be a `…` too.
    pub(super) fn of_text(&self, cx: &mut Cx, text: &str, is_cut: bool) -> Option<(Term, Term)> {
        let more = i64::from(is_cut);
        let count = |parts: &mut dyn Iterator<Item = &str>| {
            let counts = parts.map(|part| Letters::of(part).map(|(n, w)| (n, w + more)));
            counts.collect::<Option<Vec<_>>>()
        };
        let lines = count(&mut text.split(is_break))?;
        let words = count(&mut unbroken(text).into_iter())?;
        Some((self.most(cx, lines), self.most(cx, words)))
    }
}

/// The parts of a text in which there is never a line break. A line can end after a space between letters or digits; next to anything else,
/// such as `!`, it depends.
fn unbroken(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    for line in text.split(is_break) {
        let mut start = 0;
        let mut last = 'a';
        let mut chars = line.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let is_end = c == ' ' && last.is_alphanumeric();
            if is_end && chars.peek().is_some_and(|(_, next)| next.is_alphanumeric()) {
                parts.push(&line[start..=at]);
                start = at + 1;
            }
            last = c;
        }
        parts.push(&line[start..]);
    }
    parts
}

impl Texts {
    /// The characters of a string whose longest line isn't known to be shorter than all of it. `None` if there may be some without a limit.
    pub(super) fn letters(&mut self, cx: &mut Cx, key: &Key) -> Option<Letters> {
        match key {
            Key::Const(text) => {
                let (narrow, wide) = Letters::of(text)?;
                Some(Letters {
                    narrow: narrow.into(),
                    wide,
                })
            }
            Key::Number(_, Shown::Int) => Some(Letters {
                narrow: self.count_of(cx, key),
                wide: 0,
            }),
            Key::Joined(parts) => {
                let mut all = Letters {
                    narrow: Term::zero(),
                    wide: 0,
                };
                for part in parts.iter() {
                    let part = self.letters(cx, part)?;
                    all.narrow += part.narrow;
                    all.wide += part.wide;
                }
                Some(all)
            }
            _ => None,
        }
    }

    /// How wide a string and the widest of its words are at most in an example, if the example leaves no choice what the string is. An example that
    /// needs more isn't one: with no font, `"Play"` is as wide as a sentence.
    pub(crate) fn most_in(
        &self,
        model: &Model,
        key: &Key,
        font: &Rc<str>,
        visible: &str,
    ) -> Option<[Rational; 2]> {
        let left_out: Vec<Key> = unknown_parts(key)
            .into_iter()
            .filter(|id| model.eval(&self.unknown[*id as usize].count).is_zero())
            .map(Key::Unknown)
            .collect();
        let is_known = match key {
            Key::Joined(parts) => {
                let mut rest = parts.iter().filter(|part| !left_out.contains(part));
                rest.all(|part| self.is_known_in(model, part))
            }
            key => self.is_known_in(model, key),
        };
        if !is_known {
            return None;
        }
        let parts = &self.fonts.get(font)?.parts;
        let (size, tracking) = (model.eval(&parts[0]), model.eval(&parts[2]));
        let more = tracking.max(Rational::ZERO);
        let one = |sizes: Rational| (&size * &sizes).max(8.into()) + &more;
        let (narrow, wide) = (one(Rational::ONE), one(Rational::new(3, 2)));
        let cut = i64::from(!visible.is_empty());
        let widest = |parts: &mut dyn Iterator<Item = &str>| {
            let mut most = Rational::ZERO;
            for part in parts {
                let (n, w) = Letters::of(part)?;
                let width = &narrow * &Rational::from(n) + &wide * &Rational::from(w + cut);
                most = most.max(width);
            }
            Some(most)
        };
        let text = self.example_of(model, key);
        let line = widest(&mut text.split(is_break))?;
        let word = widest(&mut unbroken(&text).into_iter())?;
        Some([line, word])
    }

    /// Whether every part of a string is one that the program or a condition says.
    fn is_known_in(&self, model: &Model, key: &Key) -> bool {
        match key {
            Key::Const(_) | Key::Number(_, Shown::Int) => true,
            Key::Unknown(_) => self.equal.iter().any(|((a, b), equal)| {
                let is_constant = |x: &Key, y: &Key| x == key && matches!(y, Key::Const(_));
                (is_constant(a, b) || is_constant(b, a))
                    && model.knows_all_of(equal)
                    && model.holds(equal)
            }),
            Key::Joined(_) | Key::Number(..) => false,
        }
    }
}

/// How many characters a whole number has.
pub(super) fn digits(cx: &mut Cx, number: &Term) -> Term {
    if let Some(number) = number.as_constant() {
        return (number.to_string().len() as i64).into();
    }
    let range = cx.range(number);
    let length = |end: Option<Rational>| end.map_or(40, |end| end.to_string().len() as i64);
    let most = length(range.lo).max(length(range.hi));
    let count = cx.int("the digits of a number", Range::new(1, most));
    let mut power = Rational::ONE;
    let ten = Rational::from(10);
    for digits in 1..most {
        // At most this many from `1 - 10ᵈ⁻¹` to `10ᵈ - 1`, with the sign.
        let next = &power * &ten;
        let short = number.gt(-&power) & number.lt(&next);
        cx.fact(short.implies(count.le(digits)));
        let long = number.ge(&next) | number.le(-&power);
        cx.fact(long.implies(count.ge(digits + 1)));
        power = next;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_as_many_characters_as_they_need() {
        for number in [
            0,
            7,
            9,
            10,
            99,
            100,
            12345,
            -1,
            -9,
            -10,
            -99,
            -100,
            i32::MIN,
            i32::MAX,
        ] {
            let mut cx = Cx::new();
            let n = cx.int("n", Range::new(i64::from(i32::MIN), i64::from(i32::MAX)));
            let count = digits(&mut cx, &n);
            cx.fact(n.eq(i64::from(number)));
            let expected = number.to_string().len() as i64;
            assert!(cx.surely(&count.eq(expected)), "{number}");
        }
    }

    #[test]
    fn words_end_at_spaces_between_letters() {
        assert_eq!(unbroken("one two\nthree"), ["one ", "two", "three"]);
        assert_eq!(unbroken("wait !  now"), ["wait !  now"]);
        assert_eq!(unbroken("a\u{a0}b c"), ["a\u{a0}b ", "c"]);
    }

    #[test]
    fn the_widest_line_counts() {
        let mut cx = Cx::new();
        let font = [16, 400, 0, 0, 0].map(Term::from);
        let widest = Widest::new(&mut cx, &font);
        let widths = widest.of_text(&mut cx, "99+\nMM and", false);
        let (line, word) = widths.expect("usual letters");
        assert_eq!(line.as_constant(), Some(&Rational::from(2 * 24 + 4 * 16)));
        assert_eq!(word.as_constant(), Some(&Rational::from(2 * 24 + 16)));
        assert!(widest.of_text(&mut cx, "日本", false).is_none());
    }
}
