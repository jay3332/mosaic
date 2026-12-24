//! Finds out which characters of a font look the same whatever is next to them.
//!
//! Most text is made of such characters, and to put it together takes only their glyphs, their widths, and the kerning
//! of each pair. A font says in its tables what else can happen: every rule names the glyphs that it needs, place by
//! place, and can't apply where none of those for one place is followed by one of those for the next. So for each
//! rule, some pairs of characters are left out, those that are missed least. No rule applies to text without them.

use read_fonts::{ReadError, TableProvider, model::Font};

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
}

/// What the shaper turns on for any text that is read from the left, and what styles can ask for.
const FEATURES: &[u8] = b"rvrnltraltrmrandtrakHarfHARFBuzzBUZZabvmblwmccmplocl\
    markmkmkrligcaltcligcursdistkernligarclttnum";

/// Flags of rules that look past letters or ligatures.
const SKIPS: usize = 6;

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
        let mut glyphs = Glyphs::default();
        for c in 0x20..0x7Fu32 {
            let glyph = charmap.map_unicode(c).map_or(0, |g| g.to_u32());
            if glyph != 0 {
                glyphs.add(glyph as usize, 1 << c);
            }
        }
        let mut out = Self {
            plain: glyphs.0.iter().fold(0, |all, g| all | g.1),
            paired: 0,
            apart: vec![0; 128],
        };
        // A font with rules of an unknown kind is left to the shaper.
        if out.read(font, &mut glyphs).is_none() {
            out.plain = 0;
        }
        out
    }

    fn read(&mut self, font: &Font, glyphs: &mut Glyphs) -> Option<()> {
        let tables = font.tables();
        let mut rules = Vec::new();
        // Older ways to say the same, which the shaper may choose instead.
        if exists(tables.kern()).is_some()
            || exists(tables.kerx()).is_some()
            || exists(tables.morx()).is_some()
            || exists(tables.trak()).is_some()
        {
            return None;
        }
        if let Some(gsub) = exists(tables.gsub()) {
            self.layout(
                Table(gsub.ok()?.offset_data().as_bytes()),
                glyphs,
                false,
                &mut rules,
            )?;
        }
        if let Some(gpos) = exists(tables.gpos()) {
            self.layout(
                Table(gpos.ok()?.offset_data().as_bytes()),
                glyphs,
                true,
                &mut rules,
            )?;
        }
        if let Some(gdef) = exists(tables.gdef()) {
            let gdef = Table(gdef.ok()?.offset_data().as_bytes());
            // Kerning looks past marks.
            if gdef.get(4)? != 0 {
                self.plain &= !glyphs.classes(gdef.follow(4)?)?.get(3).unwrap_or(&0);
            }
        }
        // Short rules leave less choice, and what is left out for them often prevents longer ones too.
        rules.sort_by_key(|(_, sets)| sets.len());
        for (flags, sets) in rules {
            self.prevent(flags, sets);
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
        let (scripts, features, lookups) = (table.follow(4)?, table.follow(6)?, table.follow(8)?);
        for n in 0..scripts.get(0)? {
            let script = scripts.follow(6 + n * 6)?;
            for at in (0..=script.get(2)?).map(|n| if n == 0 { 0 } else { 2 + n * 6 }) {
                // It has a feature that is on whatever its name is.
                if script.get(at)? != 0 && script.follow(at)?.get(2)? != 0xFFFF {
                    return None;
                }
            }
        }
        let mut wanted = Vec::new();
        for at in (0..features.get(0)?).map(|n| 2 + n * 6) {
            let name = features.0.get(at..at + 4)?;
            if FEATURES.chunks_exact(4).any(|f| f == name) {
                let feature = features.follow(at + 4)?;
                for n in 0..feature.get(2)? {
                    wanted.push(feature.get(4 + n * 2)?);
                }
            }
        }
        wanted.sort_unstable();
        wanted.dedup();

        let mut rules = Vec::new();
        for index in wanted {
            let lookup = lookups.follow(2 + index * 2)?;
            for n in 0..lookup.get(4)? {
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
            while before != glyphs.0.len() {
                before = glyphs.0.len();
                for (_, _, rule) in rules.iter().filter(|r| r.0 == 1) {
                    glyphs.replace(*rule)?;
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
                (true, 2) => {
                    let set = glyphs.covered(rule.follow(2)?)?;
                    // Neither moves the second glyph nor looks past others.
                    if rule.get(6)? == 0 && flags & SKIPS == 0 {
                        self.paired |= set;
                    } else {
                        self.plain &= !set;
                    }
                }
                // What all others apply to is at the same place, but for the third kind of context.
                (false, 5) | (true, 7) if format == 3 => {
                    self.plain &= !glyphs.covered(rule.follow(6)?)?;
                }
                _ => self.plain &= !glyphs.covered(rule.follow(2)?)?,
            }
        }
        Some(())
    }

    /// Leaves pairs out so that a rule never applies.
    fn prevent(&mut self, flags: usize, mut sets: Vec<u128>) {
        let value = |set: u128| (set & COMMON).count_ones() * 8 + set.count_ones();
        let has = |set: u128, c: usize| set >> c & 1 != 0;
        sets.iter_mut().for_each(|set| *set &= self.plain);
        let pairs = sets.windows(2).map(|s| (s[0], s[1]));
        let is_apart = |(first, second): (u128, u128)| {
            (0..128).all(|c| !has(first, c) || self.apart[c] & second == second)
        };
        if sets.contains(&0) || flags & SKIPS == 0 && pairs.clone().any(is_apart) {
            return;
        }
        let least = pairs.min_by_key(|(a, b)| value(*a) * value(*b));
        if let Some((first, second)) = least
            && flags & SKIPS == 0
        {
            self.paired |= first;
            for (c, apart) in self.apart.iter_mut().enumerate() {
                if has(first, c) {
                    *apart |= second;
                }
            }
        } else if let Some(set) = sets.iter().min_by_key(|set| value(**set)) {
            self.plain &= !set;
        }
    }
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
struct Glyphs(Vec<(usize, u128)>);

impl Glyphs {
    fn add(&mut self, glyph: usize, chars: u128) {
        match self.0.binary_search_by_key(&glyph, |g| g.0) {
            Ok(n) => self.0[n].1 |= chars,
            Err(n) => self.0.insert(n, (glyph, chars)),
        }
    }

    fn of(&self, glyph: usize) -> u128 {
        let found = self.0.binary_search_by_key(&glyph, |g| g.0);
        found.map_or(0, |n| self.0[n].1)
    }

    fn ligatures(&self, rule: Table<'_>, flags: usize, found: &mut Rules) -> Option<()> {
        let coverage = rule.follow(2)?;
        for (glyph, chars) in &self.0 {
            let Some(index) = coverage.index(*glyph)? else {
                continue;
            };
            let set = rule.follow(6 + index * 2)?;
            for n in 0..set.get(0)? {
                let ligature = set.follow(2 + n * 2)?;
                let mut sets = vec![*chars];
                for n in 1..ligature.get(2)? {
                    sets.push(self.of(ligature.get(2 + n * 2)?));
                }
                found.push((flags, sets));
            }
        }
        Some(())
    }

    /// Rules that apply to some glyphs if there are certain others before and after them.
    fn chain(&self, rule: Table<'_>, flags: usize, found: &mut Rules) -> Option<()> {
        match rule.get(0)? {
            1 => {
                let coverage = rule.follow(2)?;
                for (glyph, chars) in &self.0 {
                    if let Some(index) = coverage.index(*glyph)? {
                        let at = 6 + index * 2;
                        chains(rule, at, *chars, &|_, glyph| self.of(glyph), flags, found)?;
                    }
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
                let of = |part: usize, class| classes[part].get(class).map_or(0, |c| *c);
                for class in 0..rule.get(10)? {
                    let first = of(1, class) & coverage;
                    chains(rule, 12 + class * 2, first, &of, flags, found)?;
                }
            }
            3 => {
                let sets = rule.parts(2, 0, &|_, at| self.covered(rule.follow(at)?))?;
                found.push((flags, sets));
            }
            _ => return None,
        }
        Some(())
    }

    /// The characters whose glyphs are in a table.
    fn covered(&self, coverage: Table<'_>) -> Option<u128> {
        let mut out = 0;
        let count = coverage.get(2)?;
        if count < self.0.len() {
            for n in 0..count {
                let (first, last) = match coverage.get(0)? {
                    1 => (4 + n * 2, 4 + n * 2),
                    2 => (4 + n * 6, 6 + n * 6),
                    _ => return None,
                };
                let (first, last) = (coverage.get(first)?, coverage.get(last)?);
                let from = self.0.partition_point(|g| g.0 < first);
                let inside = self.0[from..].iter().take_while(|g| g.0 <= last);
                out |= inside.fold(0, |all, g| all | g.1);
            }
            return Some(out);
        }
        for (glyph, chars) in &self.0 {
            if coverage.index(*glyph)?.is_some() {
                out |= chars;
            }
        }
        Some(out)
    }

    /// The characters of each class.
    fn classes(&self, classes: Table<'_>) -> Option<Vec<u128>> {
        let mut out = Vec::new();
        for (glyph, chars) in &self.0 {
            let class = classes.class(*glyph)?;
            if out.len() <= class {
                out.resize(class + 1, 0);
            }
            out[class] |= chars;
        }
        Some(out)
    }

    /// Adds the glyphs that these are replaced with one by one.
    fn replace(&mut self, rule: Table<'_>) -> Option<()> {
        let coverage = rule.follow(2)?;
        for (glyph, chars) in self.0.clone() {
            if let Some(index) = coverage.index(glyph)? {
                let new = match rule.get(0)? {
                    1 => (glyph + rule.get(4)?) & 0xFFFF,
                    2 => rule.get(6 + index * 2)?,
                    _ => return None,
                };
                self.add(new, chars);
            }
        }
        Some(())
    }
}

/// Rules that start with the same characters. The numbers in them stand for sets that depend on the part.
fn chains(
    table: Table<'_>,
    at: usize,
    first: u128,
    of: &dyn Fn(usize, usize) -> u128,
    flags: usize,
    found: &mut Rules,
) -> Option<()> {
    if table.get(at)? == 0 || first == 0 {
        return Some(());
    }
    let set = table.follow(at)?;
    for n in 0..set.get(0)? {
        let rule = set.follow(2 + n * 2)?;
        let mut sets = rule.parts(0, 1, &|part, at| Some(of(part, rule.get(at)?)))?;
        sets.insert(rule.get(0)?, first);
        found.push((flags, sets));
    }
    Some(())
}

/// A table of a font, or a part of one. What is past its end is `None`.
#[derive(Clone, Copy)]
struct Table<'a>(&'a [u8]);

impl Table<'_> {
    fn get(self, at: usize) -> Option<usize> {
        let bytes = self.0.get(at..at + 2)?;
        Some(usize::from(bytes[0]) << 8 | usize::from(bytes[1]))
    }

    fn long(self, at: usize) -> Option<usize> {
        Some(self.get(at)? << 16 | self.get(at + 2)?)
    }

    /// The part that the offset at a place leads to.
    fn follow(self, at: usize) -> Option<Self> {
        self.0.get(self.get(at)?..).map(Self)
    }

    /// Finds the range that a glyph is in, and returns where the range starts and its value.
    fn range(self, glyph: usize) -> Option<Option<(usize, usize)>> {
        let (mut low, mut high) = (0, self.get(2)?);
        while low < high {
            let middle = (low + high) / 2;
            let at = 4 + middle * 6;
            let start = self.get(at)?;
            if glyph < start {
                high = middle;
            } else if glyph > self.get(at + 2)? {
                low = middle + 1;
            } else {
                return Some(Some((start, self.get(at + 4)?)));
            }
        }
        Some(None)
    }

    /// Number of a glyph in a coverage table.
    fn index(self, glyph: usize) -> Option<Option<usize>> {
        match self.get(0)? {
            1 => {
                let all = self.0.get(4..4 + self.get(2)? * 2)?.as_chunks().0;
                let glyph = (glyph as u16).to_be_bytes();
                Some(all.binary_search(&glyph).ok())
            }
            2 => Some(
                self.range(glyph)?
                    .map(|(start, value)| value + glyph - start),
            ),
            _ => None,
        }
    }

    /// Class of a glyph, 0 if the table has none for it.
    fn class(self, glyph: usize) -> Option<usize> {
        match self.get(0)? {
            1 => match glyph.checked_sub(self.get(2)?) {
                Some(n) if n < self.get(4)? => self.get(6 + n * 2),
                _ => Some(0),
            },
            2 => Some(self.range(glyph)?.map_or(0, |r| r.1)),
            _ => None,
        }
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
        // Signs move up next to capital letters and digits, "x" becomes a cross between digits, and arrows are drawn.
        let apart = ["->", "=>", "5-", "-5", "A-", "5x", "A:", "(A"];
        let together = ["th", "fi", "To", "AV", "e-", "s,", ". ", "19", "a:", " N"];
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
}
