//! Finds out which characters of a font look the same whatever is next to them.
//!
//! Most text is made of such characters, and to put it together takes only their glyphs, their widths, and the kerning
//! of each pair. A font says in its tables what else can happen: every rule names the glyphs that it needs, place by
//! place, and can't apply where none of those for one place is followed by one of those for the next. So for each
//! rule, some pairs of characters are left out, those that are missed least. No rule applies to text without them.

use read_fonts::{ReadError, TableProvider, model::Font};
use std::cell::Cell;

/// The flags of each rule, and what it applies to: some characters next to each other, one of each set.
type Rules = Vec<(usize, Vec<u128>)>;

/// Sets of ASCII characters, one bit each.
#[derive(Default)]
pub(super) struct Letters {
    /// Nothing but kerning happens in text made of these, unless it has a pair that is left out.
    pub plain: u128,
    /// Those for which it matters what comes after them: they may be kerned with it, or a pair is left out.
    pub paired: u128,
    /// For each character, those that make a pair with it that is left out.
    pub apart: Vec<u128>,
    /// Whether this is true for text in Latin, and for text without letters. The font can have other rules for each.
    holds: [bool; 2],
}

/// What the shaper turns on for any text that is read from the left, and what styles can ask for.
const FEATURES: &[u8] = b"rvrnltraltrmrandtrakHarfHARFBuzzBUZZabvmblwmccmplocl\
    markmkmkrligcaltcligcursdistkernligarclttnum";

/// Flags of rules that look past letters or ligatures.
const SKIPS: usize = 6;

/// Most rules that are looked at, and most tables of them.
const MANY: usize = 1 << 16;

/// Most entries of tables that are looked at. Many rules can share a table, so a small font could keep this busy for
/// hours.
const MOST: usize = 1 << 21;

/// Characters that text has a lot of.
const COMMON: u128 = {
    let all = b" 0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.,-:/'$%!?";
    let (mut out, mut i) = (0, 0);
    while i < all.len() {
        out |= 1 << all[i];
        i += 1;
    }
    out
};

impl Letters {
    pub fn of(font: &Font) -> Self {
        let charmap = font.charmap();
        let mut glyphs = Glyphs {
            left: Cell::new(MOST),
            ..Glyphs::default()
        };
        for c in 0x20..0x7Fu32 {
            let glyph = charmap.map_unicode(c).map_or(0, |g| g.to_u32());
            if glyph != 0 {
                glyphs.add(glyph as usize, 1 << c);
            }
        }
        let mut out = Self {
            plain: glyphs.all.iter().fold(0, |all, g| all | g.1),
            paired: 0,
            apart: vec![0; 128],
            holds: [true; 2],
        };
        // A font with rules of an unknown kind is left to the shaper.
        let read = out.read(font, &mut glyphs);
        if read.is_none() {
            out.plain = 0;
        }
        out
    }

    /// Whether this is true for text in a script.
    pub fn hold_for(&self, script: [u8; 4]) -> bool {
        match &script {
            b"Latn" => self.holds[0],
            b"Zyyy" => self.holds[1],
            _ => false,
        }
    }

    fn read(&mut self, font: &Font, glyphs: &mut Glyphs) -> Option<()> {
        let tables = font.tables();
        let mut rules = Vec::new();
        // Older ways to say the same, which the shaper may choose instead. The table `trak` doesn't matter: it adds as
        // much to every glyph.
        if exists(tables.kerx()).is_some() || exists(tables.morx()).is_some() {
            return None;
        }
        if let Some(gsub) = exists(tables.gsub()) {
            let table = Table(gsub.ok()?.offset_data().as_bytes());
            self.languages(table, glyphs, false)?;
            self.layout(table, glyphs, false, &mut rules)?;
        }
        // Many fonts have this only for older programs. The shaper uses it where the newer table has no kerning, and moves
        // both glyphs of a pair then.
        let old_kerning = exists(tables.kern()).is_some();
        if let Some(gpos) = exists(tables.gpos()) {
            let table = Table(gpos.ok()?.offset_data().as_bytes());
            self.languages(table, glyphs, old_kerning)?;
            self.layout(table, glyphs, true, &mut rules)?;
        } else if old_kerning {
            return None;
        }
        if let Some(gdef) = exists(tables.gdef()) {
            let gdef = Table(gdef.ok()?.offset_data().as_bytes());
            // Kerning looks past marks.
            if gdef.get(4)? != 0 {
                self.plain &= !glyphs.classes(gdef.follow(4)?)?.get(3).unwrap_or(&0);
            }
        }
        // Short rules leave less choice, and what is left out for them often prevents longer ones too.
        let mut len = 0;
        while !rules.is_empty() {
            rules.retain(|(flags, sets)| {
                let longer = sets.len() > len && len < 64;
                if !longer {
                    self.prevent(*flags, sets);
                }
                longer
            });
            len += 1;
        }
        Some(())
    }

    /// Finds out for which of the two scripts one of the tables with rules has something in any language that isn't looked
    /// at here: a feature that is on whatever its name is, or no kerning although the table has to have it.
    fn languages(&mut self, table: Table<'_>, glyphs: &Glyphs, must_kern: bool) -> Option<()> {
        let (scripts, features) = (table.follow(4)?, table.follow(6)?);
        glyphs.spend(scripts.get(0)?)?;
        let find = |name: &[u8; 4]| {
            let mut all = (0..scripts.get(0)?).map(|n| 2 + n * 6);
            all.find(|at| scripts.0.get(*at..at + 4) == Some(name))
        };
        for (script, holds) in [b"latn", b"zyyy"].into_iter().zip(&mut self.holds) {
            // The shaper takes the first of these that the font has.
            let found = [script, b"DFLT", b"dflt", b"latn"]
                .into_iter()
                .find_map(find);
            let Some(at) = found else {
                *holds &= !must_kern;
                continue;
            };
            let script = scripts.follow(at + 4)?;
            glyphs.spend(script.get(2)?)?;
            for n in 0..=script.get(2)? {
                // The one for all languages comes first. Without it, those that aren't listed have no features.
                let at = if n == 0 { 0 } else { 2 + n * 6 };
                if script.get(at)? == 0 {
                    *holds &= !must_kern;
                    continue;
                }
                let language = script.follow(at)?;
                *holds &= language.get(2)? == 0xFFFF;
                if must_kern {
                    glyphs.spend(language.get(4)?)?;
                    let name = |n| {
                        let at = 2 + language.get(6 + n * 2)? * 6;
                        features.0.get(at..at + 4)
                    };
                    *holds &= (0..language.get(4)?).any(|n| name(n) == Some(b"kern"));
                }
            }
        }
        Some(())
    }

    /// Goes through the rules of one of the two tables that have them.
    fn layout(
        &mut self,
        table: Table<'_>,
        glyphs: &mut Glyphs,
        places: bool,
        found: &mut Rules,
    ) -> Option<()> {
        // Rules for some settings of a variable font only, or places beyond 16 bits.
        let minor = table.get(2)?;
        if minor > 1 || minor == 1 && table.long(10)? != 0 {
            return None;
        }
        let (features, lookups) = (table.follow(6)?, table.follow(8)?);
        let mut wanted = vec![false; lookups.get(0)?];
        let mut steps = 0;
        for n in 0..features.get(0)? {
            let at = 2 + n * 6;
            let name = features.0.get(at..at + 4)?;
            if FEATURES.as_chunks::<4>().0.iter().any(|f| f == name) {
                let feature = features.follow(at + 4)?;
                let count = feature.get(2)?;
                steps += count;
                for n in 0..count {
                    *wanted.get_mut(feature.get(4 + n * 2)?)? = true;
                }
            }
        }

        let mut rules = Vec::new();
        for (index, _) in wanted.iter().enumerate().filter(|w| *w.1) {
            let lookup = lookups.follow(2 + index * 2)?;
            let count = lookup.get(4)?;
            steps += count;
            // No font has this much, unless it means to waste time.
            if steps > MANY {
                return None;
            }
            for n in 0..count {
                let (mut kind, mut rule) = (lookup.get(0)?, lookup.follow(6 + n * 2)?);
                if kind == if places { 9 } else { 7 } {
                    kind = rule.get(2)?;
                    rule = Table(rule.0.get(rule.long(4)?..)?);
                }
                rules.push((kind, lookup.get(2)?, rule));
            }
        }
        if !places {
            // Glyphs that take the place of others on their own.
            let mut before = 0;
            while before != glyphs.all.len() {
                before = glyphs.all.len();
                for (kind, _, rule) in &rules {
                    if *kind == 1 {
                        glyphs.replace(*rule)?;
                    }
                }
            }
        }
        for (kind, flags, rule) in rules {
            // Formats that came later have wider numbers.
            let format = rule.get(0)?;
            let formats = match (places, kind) {
                (false, 5 | 6) | (true, 7 | 8) => 3,
                (_, 1) | (true, 2) => 2,
                _ => 1,
            };
            if format > formats {
                return None;
            }
            match (places, kind) {
                (false, 1) => {}
                (false, 4) => glyphs.ligatures(rule, flags, found)?,
                (false, 6) | (true, 8) => glyphs.chain(rule, flags, found)?,
                _ => {
                    // What it applies to is at the same place in all of them, but for the third kind of context.
                    let context = kind == if places { 7 } else { 5 };
                    let at = if context && format == 3 { 6 } else { 2 };
                    let set = glyphs.covered(rule.follow(at)?)?;
                    // Kerning that neither moves the second glyph nor looks past others.
                    if places && kind == 2 && rule.get(6)? == 0 && flags & SKIPS == 0 {
                        self.paired |= set;
                    } else {
                        self.plain &= !set;
                    }
                }
            }
        }
        Some(())
    }

    /// Leaves out one pair of sets, or one set, so that a rule never applies.
    fn prevent(&mut self, flags: usize, sets: &[u128]) {
        // Rules that look past other glyphs apply to characters that aren't next to each other.
        let pairs = flags & SKIPS == 0 && sets.len() > 1;
        let mut least = (u32::MAX, 0, 0);
        for (n, set) in sets.iter().enumerate() {
            let set = set & self.plain;
            if set == 0 {
                return;
            }
            let mut value = value(set);
            let mut second = 0;
            if pairs {
                let Some(next) = sets.get(n + 1) else {
                    break;
                };
                second = next & self.plain;
                if each(set).all(|c| self.apart[c] & second == second) {
                    return;
                }
                value *= self::value(second);
            }
            if value < least.0 {
                least = (value, set, second);
            }
        }
        let (_, first, second) = least;
        if !pairs {
            self.plain &= !first;
            return;
        }
        self.paired |= first;
        for c in each(first) {
            self.apart[c] |= second;
        }
    }
}

/// How much is lost without these characters.
fn value(set: u128) -> u32 {
    (set & COMMON).count_ones() * 8 + set.count_ones()
}

/// The numbers of the characters in a set.
fn each(mut set: u128) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let first = set.trailing_zeros() as usize;
        set &= set.wrapping_sub(1);
        (first < 128).then_some(first)
    })
}

/// A table, unless the font has none of this kind.
fn exists<T>(table: Result<T, ReadError>) -> Option<Result<T, ReadError>> {
    match table {
        Err(ReadError::TableIsMissing(_)) => None,
        found => Some(found),
    }
}

/// Glyphs that characters can become on their own, in order, and those characters.
#[derive(Default)]
struct Glyphs {
    all: Vec<(usize, u128)>,
    /// How many entries of tables may still be looked at.
    left: Cell<usize>,
}

impl Glyphs {
    /// Gives up if a font takes too long.
    fn spend(&self, steps: usize) -> Option<()> {
        self.left.set(self.left.get().checked_sub(steps)?);
        Some(())
    }

    fn place(&self, glyph: usize) -> Result<usize, usize> {
        self.all.binary_search_by_key(&glyph, |g| g.0)
    }

    fn add(&mut self, glyph: usize, chars: u128) {
        match self.place(glyph) {
            Ok(n) => self.all[n].1 |= chars,
            Err(n) => self.all.insert(n, (glyph, chars)),
        }
    }

    fn of(&self, glyph: usize) -> u128 {
        self.place(glyph).map_or(0, |n| self.all[n].1)
    }

    /// The glyphs that are in a table, as places in this list, and the number of each in the table. In a table of
    /// classes that is its class.
    fn find(&self, table: Table<'_>, classes: bool) -> Option<Vec<(usize, usize)>> {
        let format = table.get(0)?;
        let (start, count) = match format {
            1 if classes => (table.get(2)?, table.get(4)?),
            1 | 2 => (0, table.get(2)?),
            _ => return None,
        };
        let mut out = Vec::new();
        self.spend(1 + count)?;
        // Tables are in order, so the place is near the last one.
        let mut from = 0;
        for n in 0..count {
            let (first, last, value) = if format == 2 {
                let at = 4 + n * 6;
                (table.get(at)?, table.get(at + 2)?, table.get(at + 4)?)
            } else if classes {
                (start + n, start + n, table.get(6 + n * 2)?)
            } else {
                let glyph = table.get(4 + n * 2)?;
                (glyph, glyph, n)
            };
            while from > 0 && self.all[from - 1].0 >= first {
                from -= 1;
            }
            while from < self.all.len() && self.all[from].0 < first {
                from += 1;
            }
            for (at, (glyph, _)) in self.all.iter().enumerate().skip(from) {
                if *glyph > last {
                    break;
                }
                self.spend(1)?;
                out.push((
                    at,
                    if classes {
                        value
                    } else {
                        value + glyph - first
                    },
                ));
            }
        }
        Some(out)
    }

    /// The characters whose glyphs are in a table.
    fn covered(&self, coverage: Table<'_>) -> Option<u128> {
        let found = self.find(coverage, false)?;
        Some(found.iter().fold(0, |all, (at, _)| all | self.all[*at].1))
    }

    /// The characters of each class.
    fn classes(&self, classes: Table<'_>) -> Option<Vec<u128>> {
        let mut out = vec![0];
        let mut others = self.all.clone();
        self.spend(others.len())?;
        for (at, class) in self.find(classes, true)? {
            if out.len() <= class {
                self.spend(class)?;
                out.resize(class + 1, 0);
            }
            out[class] |= self.all[at].1;
            others[at].1 = 0;
        }
        // Those that no class has are in the first.
        for (_, chars) in others {
            out[0] |= chars;
        }
        Some(out)
    }

    /// Adds the glyphs that these are replaced with one by one.
    fn replace(&mut self, rule: Table<'_>) -> Option<()> {
        let old = self.all.clone();
        self.spend(old.len())?;
        for (at, index) in self.find(rule.follow(2)?, false)? {
            let (glyph, chars) = old[at];
            let new = match rule.get(0)? {
                1 => (glyph + rule.get(4)?) & 0xFFFF,
                2 => rule.get(6 + index * 2)?,
                _ => return None,
            };
            // What comes after it moves.
            self.spend(1 + self.all.len() / 16)?;
            self.add(new, chars);
        }
        Some(())
    }

    fn ligatures(&self, rule: Table<'_>, flags: usize, found: &mut Rules) -> Option<()> {
        for (at, index) in self.find(rule.follow(2)?, false)? {
            let set = rule.follow(6 + index * 2)?;
            for n in 0..set.get(0)? {
                let ligature = set.follow(2 + n * 2)?;
                self.spend(1 + ligature.get(2)?)?;
                let mut sets = vec![self.all[at].1];
                for n in 1..ligature.get(2)? {
                    sets.push(self.of(ligature.get(2 + n * 2)?));
                }
                keep(found, flags, sets)?;
            }
        }
        Some(())
    }

    /// Rules that apply to some glyphs if there are certain others before and after them.
    fn chain(&self, rule: Table<'_>, flags: usize, found: &mut Rules) -> Option<()> {
        match rule.get(0)? {
            1 => {
                let of = |_, glyph| {
                    self.spend(1)?;
                    Some(self.of(glyph))
                };
                for (at, index) in self.find(rule.follow(2)?, false)? {
                    let (at, first) = (6 + index * 2, self.all[at].1);
                    chains(rule, at, first, &of, flags, found)?;
                }
            }
            2 => {
                let coverage = self.covered(rule.follow(2)?)?;
                let mut classes = [const { Vec::new() }; 3];
                for (n, classes) in classes.iter_mut().enumerate() {
                    let at = 4 + n * 2;
                    *classes = if rule.get(at)? == 0 {
                        vec![u128::MAX]
                    } else {
                        self.classes(rule.follow(at)?)?
                    };
                }
                let of = |part: usize, class| {
                    self.spend(1)?;
                    Some(classes[part].get(class).map_or(0, |c| *c))
                };
                for class in 0..rule.get(10)? {
                    let first = of(1, class)? & coverage;
                    chains(rule, 12 + class * 2, first, &of, flags, found)?;
                }
            }
            3 => {
                let sets = rule.parts(2, 0, &|_, at| self.covered(rule.follow(at)?))?;
                keep(found, flags, sets)?;
            }
            _ => return None,
        }
        Some(())
    }
}

/// Rules that start with the same characters. The numbers in them stand for sets that depend on the part.
fn chains(
    table: Table<'_>,
    at: usize,
    first: u128,
    of: &dyn Fn(usize, usize) -> Option<u128>,
    flags: usize,
    found: &mut Rules,
) -> Option<()> {
    if table.get(at)? == 0 || first == 0 {
        return Some(());
    }
    let set = table.follow(at)?;
    for n in 0..set.get(0)? {
        let rule = set.follow(2 + n * 2)?;
        let mut sets = rule.parts(0, 1, &|part, at| of(part, rule.get(at)?))?;
        sets.insert(rule.get(0)?, first);
        keep(found, flags, sets)?;
    }
    Some(())
}

/// Adds a rule. Gives up if there are too many.
fn keep(found: &mut Rules, flags: usize, sets: Vec<u128>) -> Option<()> {
    found.push((flags, sets));
    (found.len() < MANY).then_some(())
}

/// A table of a font, or a part of one. What is past its end is `None`.
#[derive(Clone, Copy)]
struct Table<'a>(&'a [u8]);

// This only happens once for each font, so small code is better than fast code.
impl Table<'_> {
    #[inline(never)]
    fn get(self, at: usize) -> Option<usize> {
        let bytes = self.0.get(at..at + 2)?;
        Some(usize::from(bytes[0]) << 8 | usize::from(bytes[1]))
    }

    fn long(self, at: usize) -> Option<usize> {
        Some(self.get(at)? << 16 | self.get(at + 2)?)
    }

    /// The part that the offset at a place leads to.
    #[inline(never)]
    fn follow(self, at: usize) -> Option<Self> {
        self.0.get(self.get(at)?..).map(Self)
    }

    /// Goes through the three parts of a rule: what is before, what it applies to, without the first `left_out`, and
    /// what comes after. Returns the sets for them in the order of the text.
    fn parts(
        self,
        mut at: usize,
        left_out: usize,
        of: &dyn Fn(usize, usize) -> Option<u128>,
    ) -> Option<Vec<u128>> {
        let mut out = Vec::new();
        for part in 0..3 {
            let count = self.get(at)?;
            for _ in if part == 1 { left_out } else { 0 }..count {
                at += 2;
                out.push(of(part, at)?);
            }
            if part == 0 {
                // The nearest came first.
                out.reverse();
            }
            at += 2;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether characters are plain, and whether pairs of them are left out.
    fn check(data: &'static [u8], plain: &str, apart: &[&str], together: &[&str]) {
        let letters = Letters::of(&Font::new(data, 0).unwrap());
        let has = |set: u128, c: u8| set >> c & 1 != 0;
        for c in b' '..=b'~' {
            assert_eq!(
                has(letters.plain, c),
                plain.contains(c as char),
                "{}",
                c as char
            );
        }
        for (pairs, expected) in [(apart, true), (together, false)] {
            for pair in pairs {
                let [first, second] = pair.as_bytes() else {
                    panic!("{pair}")
                };
                assert_eq!(
                    has(letters.apart[*first as usize], *second),
                    expected,
                    "{pair}"
                );
            }
        }
    }

    #[test]
    fn what_rules_can_reach() {
        let all: String = (' '..='~').collect();
        // Signs move up next to capital letters and digits. This copy draws no arrows and no crosses.
        let apart = ["5-", "-5", "A-", "A:", "(A"];
        let together = [
            "th", "fi", "To", "AV", "e-", "s,", ". ", "19", "a:", " N", "->", "=>", "5x",
        ];
        check(crate::assets::INTER, &all, &apart, &together);
        // This one only has arrows and the like.
        let apart = ["->", "!=", "||"];
        check(
            crate::assets::JETBRAINS_MONO,
            &all,
            &apart,
            &["th", "5-", "A:"],
        );
    }

    /// Inter with other tables. Those that are empty are left out.
    fn with_tables(changed: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut tables = tables_of(crate::assets::INTER);
        for (name, data) in changed {
            tables.retain(|t| t.0 != **name);
            tables.push((**name, data.clone()));
        }
        tables.retain(|t| !t.1.is_empty());
        tables.sort();
        let mut out = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut at = out.len() + tables.len() * 16;
        for (name, data) in &tables {
            out.extend(name);
            out.extend([0; 4]);
            out.extend((at as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            at += data.len().next_multiple_of(4);
        }
        for (_, data) in &tables {
            out.extend(data);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        out
    }

    fn tables_of(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        let all = Table(font);
        let table = |n: usize| {
            let at = 12 + n * 16;
            let (from, len) = (all.long(at + 8).unwrap(), all.long(at + 12).unwrap());
            let name = font[at..at + 4].try_into().unwrap();
            (name, font[from..from + len].to_vec())
        };
        (0..all.get(4).unwrap()).map(table).collect()
    }

    /// The width of texts in a font of one file, which has to be the same when every run is shaped at once.
    fn widths(font: &[u8]) -> Vec<f32> {
        let shape = |at_once| {
            let mut db = crate::FontDb::new();
            db.shaper.at_once = at_once;
            db.register(crate::FontData::from(font.to_vec())).unwrap();
            let style = crate::TextStyle {
                family: db.family("Inter"),
                size: 100.0,
                ..crate::TextStyle::default()
            };
            let mut width = |text| {
                let mut text = crate::Paragraph::plain(text, style);
                text.layout(&mut db, f32::INFINITY);
                let glyphs = text.runs(0).flat_map(|run| run.glyphs());
                let glyphs: Vec<_> = glyphs.collect();
                (text.natural_width(&mut db), glyphs)
            };
            // The second time, everything about the letters is known.
            ["AV", "AVAVA To", "12-3", "12-3 AVA", "AVAVA To", "12-3"].map(&mut width)
        };
        let (parts, whole) = (shape(false), shape(true));
        assert_eq!(parts, whole);
        parts.into_iter().map(|p| p.0).collect()
    }

    /// Most fonts still have the table `kern` for older programs. It counts only where the newer one has no kerning.
    #[test]
    fn older_kerning_beside_the_newer_one() {
        let inter = Font::new(crate::assets::INTER, 0).unwrap();
        let glyph = |c: char| inter.charmap().map_unicode(c).unwrap().to_u32() as u16;
        let mut pairs = [
            (glyph('A'), glyph('V'), -900i16),
            (glyph('1'), glyph('2'), -900),
        ];
        pairs.sort();
        // Version, one table, its version, length and kind, and how to find a pair in it.
        let mut kern: Vec<u8> = [0, 1, 0, 26, 1, 2, 12, 1, 0]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        for (first, second, by) in pairs {
            kern.extend([first.to_be_bytes(), second.to_be_bytes()].concat());
            kern.extend(by.to_be_bytes());
        }
        let of = |font: &[u8]| {
            let letters = Letters::of(&Font::new(font.to_vec(), 0).unwrap());
            (letters.plain != 0).then_some(letters.holds)
        };
        let before = widths(crate::assets::INTER);

        let both = with_tables(&[(b"kern", kern.clone())]);
        assert_eq!(of(&both), Some([true, true]));
        assert_eq!(widths(&both), before);

        // Without kerning in the newer one.
        let tables = tables_of(crate::assets::INTER);
        let gpos = &tables.iter().find(|t| &t.0 == b"GPOS").unwrap().1;
        let mut other = gpos.clone();
        let features = Table(gpos).get(6).unwrap();
        for n in 0..Table(gpos).get(features).unwrap() {
            let name = &mut other[features + 2 + n * 6..][..4];
            if name == b"kern" {
                name.copy_from_slice(b"kerm");
            }
        }
        let old = with_tables(&[(b"kern", kern.clone()), (b"GPOS", other)]);
        assert_eq!(of(&old), Some([false, false]));
        let after = widths(&old);
        assert!(after[0] < before[0] && after[2] < before[2], "{after:?}");

        // Without the newer one.
        let old = with_tables(&[(b"kern", kern.clone()), (b"GPOS", Vec::new())]);
        assert_eq!(of(&old), None);
        widths(&old);

        // With kerning for Latin alone, as Liberation Sans has it: here, that for others has no features.
        let scripts = Table(gpos).get(4).unwrap();
        let mut other = gpos.clone();
        for n in 0..Table(gpos).get(scripts).unwrap() {
            let at = scripts + 2 + n * 6;
            if matches!(&gpos[at..at + 4], b"DFLT") {
                let script = scripts + Table(gpos).get(at + 4).unwrap();
                other[script..script + 2].fill(0);
            }
        }
        let some = with_tables(&[(b"kern", kern), (b"GPOS", other)]);
        assert_eq!(of(&some), Some([true, false]));
        let after = widths(&some);
        assert_eq!(after[0], before[0]);
        assert!(after[2] < before[2], "{after:?}");
    }

    /// DejaVu Sans has one that is only for text without letters.
    #[test]
    fn a_feature_that_is_always_on() {
        let tables = tables_of(crate::assets::INTER);
        let mut gsub = tables.into_iter().find(|t| &t.0 == b"GSUB").unwrap().1;
        let all = Table(&gsub);
        let scripts = all.get(4).unwrap();
        let mut places = (0..all.get(scripts).unwrap()).map(|n| scripts + 2 + n * 6);
        let at = places.find(|at| &gsub[*at..at + 4] == b"DFLT").unwrap();
        // A script with one language, whose first feature is on and which has no others.
        let end = (gsub.len() - scripts) as u16;
        gsub[at + 4..at + 6].copy_from_slice(&end.to_be_bytes());
        gsub.extend([0, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
        let font = with_tables(&[(b"GSUB", gsub)]);
        let letters = Letters::of(&Font::new(font.clone(), 0).unwrap());
        assert_eq!(letters.holds, [true, false]);
        assert_eq!(widths(&font), widths(crate::assets::INTER));
    }
}
