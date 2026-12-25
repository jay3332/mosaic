//! Line break opportunities. UAX 14, rules LB1 to LB31, except that signs such as the point of ".app" and the slash of
//! "/usr" belong to the word that they begin: see [`begins_word`].

use super::{Props, lb};

/// What may happen before a character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Break {
    /// The line can't end here.
    Never,
    /// The line may end here.
    Allowed,
    /// The line ends here.
    Mandatory,
}

/// A character together with the marks and joiners after it (rule LB9).
#[derive(Clone, Copy)]
struct Unit {
    class: u8,
    flags: u8,
    /// Characters it is made of.
    len: u32,
}

// The first four are bits of the character's properties, in the same order.
const EAST_ASIAN: u8 = 1;
const INITIAL: u8 = 2;
const FINAL: u8 = 4;
const RESERVED: u8 = 8;
const JOINER_LAST: u8 = 16;
const _: () = assert!(
    super::WIDE >> FIRST_FLAG == EAST_ASIAN as u32
        && super::INITIAL_QUOTE >> FIRST_FLAG == INITIAL as u32
        && super::FINAL_QUOTE >> FIRST_FLAG == FINAL as u32
        && super::RESERVED_PICT >> FIRST_FLAG == RESERVED as u32
);
const FIRST_FLAG: u32 = super::WIDE.trailing_zeros();

impl Unit {
    const fn is(self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// Finds line breaks, keeping its working memory between texts.
#[derive(Default, Debug)]
pub struct LineBreaker {
    units: Vec<Unit>,
}

impl std::fmt::Debug for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Unit")
    }
}

impl LineBreaker {
    /// Creates one.
    pub fn new() -> Self {
        Self::default()
    }

    /// Calls `out` with the number of each character after the first that a line may or must start with.
    pub fn run(&mut self, text: impl Iterator<Item = Props>, mut out: impl FnMut(usize, Break)) {
        self.collect(text);
        let units = &self.units;
        let mut at = 0;
        // The last unit that isn't a space, for the rules that look past spaces.
        let mut solid = 0;
        // Regional indicators in a row before here.
        let mut flags = 0u32;
        let mut number = Number::None;
        for i in 1..units.len() {
            let a = units[i - 1];
            at += a.len as usize;
            if a.class != lb::SP {
                solid = i - 1;
            }
            flags = if a.class == lb::RI { flags + 1 } else { 0 };
            number = number.after(a.class);
            // Most text needs none of the rules below: words never part, and a line may start with each.
            let b = units[i].class;
            if plain(b)
                && plain(units[solid].class)
                && (a.class == lb::SP || plain(a.class))
                && !a.is(JOINER_LAST)
            {
                if a.class == lb::SP {
                    out(at, Break::Allowed);
                }
                continue;
            }
            match decide(units, i, solid, flags, number) {
                Break::Never => {}
                b => out(at, b),
            }
        }
    }

    fn collect(&mut self, text: impl Iterator<Item = Props>) {
        self.units.clear();
        for c in text {
            let mut class = c.line();
            let joiner = if class == lb::ZWJ { JOINER_LAST } else { 0 };
            if matches!(class, lb::CM | lb::ZWJ) {
                if let Some(u) = self.units.last_mut()
                    && !matches!(u.class, lb::BK | lb::CR | lb::LF | lb::NL | lb::SP | lb::ZW)
                {
                    u.len += 1;
                    u.flags = u.flags & !JOINER_LAST | joiner;
                    continue;
                }
                class = lb::AL;
            }
            self.units.push(Unit {
                class,
                flags: joiner | (c.bits >> FIRST_FLAG & 15) as u8,
                len: 1,
            });
        }
    }
}

/// Progress through `NU (SY | IS)* (CL | CP)?`, for rule LB25.
#[derive(Clone, Copy, PartialEq)]
enum Number {
    None,
    Digits,
    Closed,
}

impl Number {
    fn after(self, class: u8) -> Self {
        match (self, class) {
            (_, lb::NU) => Self::Digits,
            (Self::Digits, lb::SY | lb::IS) => Self::Digits,
            (Self::Digits, lb::CL | lb::CP) => Self::Closed,
            _ => Self::None,
        }
    }
}

/// Letters and digits, which never part and don't care what else is next to them.
const fn plain(class: u8) -> bool {
    matches!(class, lb::AL | lb::NU)
}
const fn letter(class: u8) -> bool {
    matches!(class, lb::AL | lb::HL | lb::DOTTED_CIRCLE)
}
/// Signs that end a word nearly always.
const fn sign(class: u8) -> bool {
    matches!(class, lb::IS | lb::SY | lb::EX)
}
const fn aksara(class: u8) -> bool {
    matches!(class, lb::AK | lb::DOTTED_CIRCLE)
}
const fn hangul(class: u8) -> bool {
    matches!(class, lb::JL | lb::JV | lb::JT | lb::H2 | lb::H3)
}
const fn picture(class: u8) -> bool {
    matches!(class, lb::ID | lb::EB | lb::EM)
}

/// True if points, commas, slashes and the like from a unit on belong to what comes after them, as in ".5", ".gitignore"
/// and "/usr/bin". The algorithm of Unicode only knows this for numbers, and otherwise keeps "and .app" together. Browsers
/// break there too.
fn begins_word(units: &[Unit], i: usize) -> bool {
    use lb::*;
    let next = units[i..].iter().find(|u| !sign(u.class));
    next.is_some_and(|u| letter(u.class) || picture(u.class) || hangul(u.class) || u.class == NU)
}

/// Decides between units `i - 1` and `i`.
fn decide(units: &[Unit], i: usize, solid: usize, flags: u32, number: Number) -> Break {
    use Break::{Allowed, Mandatory, Never};
    use lb::*;

    let (ua, ub) = (units[i - 1], units[i]);
    let (a, b) = (ua.class, ub.class);
    let before = |n: usize| n.checked_sub(1).map(|n| units[n]);
    let next = units.get(i + 1);
    let next_class = next.map(|u| u.class);

    // LB4 to LB7
    match (a, b) {
        (CR, LF) => return Never,
        (BK | CR | LF | NL, _) => return Mandatory,
        (_, BK | CR | LF | NL | SP | ZW) => return Never,
        _ => {}
    }
    let s = units[solid];
    // LB8, LB8a
    if s.class == ZW {
        return Allowed;
    }
    if ua.is(JOINER_LAST) {
        return Never;
    }
    // LB11 to LB13
    if a == WJ || b == WJ || a == GL || b == GL && !matches!(a, SP | HY | HH) {
        return Never;
    }
    if matches!(b, CL | CP) || matches!(b, EX | SY) && !(a == SP && begins_word(units, i)) {
        return Never;
    }
    // LB14, LB15a
    if s.class == OP
        || s.class == QU
            && s.is(INITIAL)
            && before(solid)
                .is_none_or(|u| matches!(u.class, BK | CR | LF | NL | OP | QU | GL | SP | ZW))
    {
        return Never;
    }
    // LB15b
    if b == QU
        && ub.is(FINAL)
        && next_class.is_none_or(|c| {
            matches!(
                c,
                SP | GL | WJ | CL | QU | CP | EX | IS | SY | BK | CR | LF | NL | ZW
            )
        })
    {
        return Never;
    }
    // LB15c, LB15d
    if b == IS {
        return if a == SP && begins_word(units, i) {
            Allowed
        } else {
            Never
        };
    }
    // LB16 to LB18
    if matches!(s.class, CL | CP) && b == NS || s.class == B2 && b == B2 {
        return Never;
    }
    if a == SP {
        return Allowed;
    }
    // Not "in /" and "usr".
    if sign(a)
        && begins_word(units, i)
        && (units[..i].iter().rfind(|u| !sign(u.class)))
            .is_none_or(|u| matches!(u.class, SP | BK | CR | LF | NL))
    {
        return Never;
    }
    // LB19, LB19a
    if b == QU && (!ub.is(INITIAL) || !ua.is(EAST_ASIAN) || next.is_none_or(|u| !u.is(EAST_ASIAN)))
        || a == QU
            && (!ua.is(FINAL)
                || !ub.is(EAST_ASIAN)
                || before(i - 1).is_none_or(|u| !u.is(EAST_ASIAN)))
    {
        return Never;
    }
    // LB20, LB20a
    if a == CB || b == CB {
        return Allowed;
    }
    let hyphen = matches!(a, HY | HH);
    let two_back = before(i - 1).map(|u| u.class);
    if hyphen
        && letter(b)
        && two_back.is_none_or(|c| matches!(c, BK | CR | LF | NL | SP | ZW | CB | GL))
    {
        return Never;
    }
    // LB21 to LB22
    if matches!(b, BA | HH | HY | NS | IN)
        || a == BB
        || hyphen && two_back == Some(HL) && b != HL
        || a == SY && b == HL
    {
        return Never;
    }
    let joined = match (a, b) {
        // LB23 to LB24
        (AL | HL | DOTTED_CIRCLE, NU | PR | PO) | (NU | PR | PO, AL | HL | DOTTED_CIRCLE) => true,
        (PR, ID | EB | EM) => true,
        (_, PO) if picture(a) => true,
        // LB25
        (_, PO | PR) if number != Number::None => true,
        (PO | PR, OP) => {
            next_class == Some(NU)
                || next_class == Some(IS) && units.get(i + 2).is_some_and(|u| u.class == NU)
        }
        (PO | PR | HY | IS, NU) => true,
        (_, NU) if number == Number::Digits => true,
        // LB26, LB27
        (JL, JL | JV | H2 | H3) | (JV | H2, JV | JT) | (JT | H3, JT) => true,
        (_, PO) if hangul(a) => true,
        (PR, _) if hangul(b) => true,
        // LB28 to LB29
        (AL | HL | DOTTED_CIRCLE | IS, AL | HL | DOTTED_CIRCLE) => true,
        // LB30a, LB30b
        (RI, RI) => flags % 2 == 1,
        (EB, EM) => true,
        (_, EM) if ua.is(RESERVED) => true,
        _ => false,
    };
    // LB28a
    let syllable = |c| aksara(c) || c == AS;
    let joined = joined
        || a == AP && syllable(b)
        || syllable(a) && matches!(b, VF | VI)
        || a == VI && aksara(b) && two_back.is_some_and(syllable)
        || syllable(a) && syllable(b) && next_class == Some(VF);
    // LB30
    let joined = joined
        || (letter(a) || a == NU) && b == OP && !ub.is(EAST_ASIAN)
        || a == CP && !ua.is(EAST_ASIAN) && (letter(b) || b == NU);
    if joined { Never } else { Allowed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(s: &str) -> Vec<String> {
        let chars: Vec<char> = s.chars().collect();
        let mut cuts = vec![0];
        LineBreaker::new().run(chars.iter().map(|c| Props::of(*c)), |i, _| cuts.push(i));
        cuts.push(chars.len());
        cuts.windows(2)
            .map(|w| chars[w[0]..w[1]].iter().collect())
            .collect()
    }

    #[test]
    fn everyday_text() {
        assert_eq!(pieces("Hello, world!"), ["Hello, ", "world!"]);
        assert_eq!(pieces("well-known fact"), ["well-", "known ", "fact"]);
        assert_eq!(pieces("$1,234.50 (net)"), ["$1,234.50 ", "(net)"]);
        assert_eq!(pieces("今日は。"), ["今", "日", "は。"]);
        assert_eq!(pieces("a\u{A0}b\u{200B}c"), ["a\u{A0}b\u{200B}", "c"]);
        assert_eq!(pieces("one\ntwo\r\nthree"), ["one\n", "two\r\n", "three"]);
    }

    #[test]
    fn signs_that_begin_a_word() {
        assert_eq!(pieces("a.b, .app and .5"), ["a.b, ", ".app ", "and ", ".5"]);
        assert_eq!(pieces("in /usr/bin"), ["in ", "/usr/", "bin"]);
        assert_eq!(
            pieces("then ./run !important"),
            ["then ", "./run ", "!important"]
        );
        // Signs that stand alone stay where they are, as in French.
        assert_eq!(
            pieces("Vraiment ? Non ; si !"),
            ["Vraiment ? ", "Non ; ", "si !"]
        );
        assert_eq!(pieces("a / b ... (c /d)"), ["a / ", "b ... ", "(c ", "/d)"]);
        assert_eq!(pieces("( /d )"), ["( /d )"]);
        assert_eq!(pieces("/usr/bin"), ["/usr/", "bin"]);
    }

    #[test]
    fn newlines_are_mandatory() {
        let mut all = Vec::new();
        LineBreaker::new().run("a b\nc\n".chars().map(Props::of), |i, b| all.push((i, b)));
        assert_eq!(all, [(2, Break::Allowed), (4, Break::Mandatory)]);
    }
}
