//! What a compiler needs for programs that choose between the texts of their languages themselves.
//!
//! [`crate::choose`] and [`Locale::form`] decide while a program runs, from tables. For its own texts, a program has code instead: a
//! compiler makes it from [`bases`], which tells the languages apart by the tag of a locale, and from [`forms`], the rules for plural. Then
//! a program needs no tables for that, and what it doesn't show is known when it is built.

use crate::choose::{Tag, choose};
use crate::{Form, Locale, data};

/// Languages of a program with the same base, such as `pt-BR` and `pt-PT`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Base {
    /// What tags of these languages begin with: `pt`, `zh-Hant`.
    pub base: String,
    /// The place of the language for tags that have no region, or one that isn't in `regions`.
    pub usual: usize,
    /// Others, by regions.
    pub regions: Vec<(usize, Vec<String>)>,
}

/// How to find the language of a program for the tag of a locale, which [`crate::choose`] has made. Longer bases come first, because a tag
/// with `zh-Hant` begins with `zh` too.
pub fn bases(languages: &[&str]) -> Vec<Base> {
    let rules = data::rules(languages);
    let index = |tag: &str| choose(&rules, languages, &[tag]).index;
    let tags: Vec<Tag> = languages
        .iter()
        .filter_map(|tag| Tag::read(&rules, tag))
        .collect();
    let mut found: Vec<Base> = Vec::new();
    for tag in &tags {
        if found.iter().any(|base| base.base == tag.base) {
            continue;
        }
        let usual = index(&tag.base);
        let mut regions: Vec<(usize, Vec<String>)> = Vec::new();
        if tags.iter().filter(|other| other.base == tag.base).count() > 1 {
            for region in regions_of(&tag.base, &tags, &rules) {
                let own = index(&[&tag.base, "-", &region].concat());
                if own == usual {
                    continue;
                }
                match regions.iter_mut().find(|(index, _)| *index == own) {
                    Some((_, all)) => all.push(region),
                    None => regions.push((own, vec![region])),
                }
            }
        }
        found.push(Base {
            base: tag.base.clone(),
            usual,
            regions,
        });
    }
    found.sort_by_key(|base| std::cmp::Reverse(base.base.len()));
    found
}

/// All regions for which it matters which language of a base is taken.
fn regions_of(base: &str, tags: &[Tag], rules: &str) -> Vec<String> {
    let own = tags.iter().filter(|tag| tag.base == base);
    let mut regions: Vec<String> = own.filter_map(|tag| tag.region.clone()).collect();
    for line in rules.lines() {
        let list = line
            .strip_prefix("parent ")
            .and_then(|line| line.strip_prefix(base)?.strip_prefix('-'));
        // `parent zh-Hant-HK MO` says nothing about `zh`.
        if let Some(list) = list
            && !list.split(' ').next().unwrap_or("").contains('-')
        {
            regions.extend(list.split(' ').map(String::from));
        }
    }
    regions.sort();
    regions.dedup();
    regions
}

/// When a form is taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// The form.
    pub form: Form,
    /// It is taken if all relations in one of these hold.
    pub any: Vec<Vec<Relation>>,
}

/// `i % 10 = 2..4`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    /// What is looked at.
    pub operand: Operand,
    /// Only the rest of the division by this.
    pub modulo: Option<u64>,
    /// Whether it shall be in one of the ranges, or in none.
    pub is: bool,
    /// First and last numbers.
    pub ranges: Vec<(u64, u64)>,
}

/// What rules ask about a number without its sign, by the letters that CLDR uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operand {
    /// `n`: the number. One with a fraction is in no range.
    Number,
    /// `i`: the digits before the point.
    Whole,
    /// `v`: how many digits are shown after the point.
    Shown,
    /// `w`: the same without zeros at the end.
    Needed,
    /// `f`: the digits that are shown after the point, as a number.
    Fraction,
    /// `t`: the same without zeros at the end.
    FractionNeeded,
    /// `e`: the power of ten that a short number such as `1.2M` leaves out.
    Power,
}

/// The rules of a language for the forms of its texts, in their order. What none of them takes has the form [`Form::Other`].
pub fn forms(tag: &str) -> Vec<Rule> {
    let rules = data::forms(tag).map_or("", |table| Locale::new(table, tag).plural_rules());
    let rules = rules.split(';').filter_map(|rule| rule.split_once(':'));
    rules
        .map(|(form, condition)| Rule {
            form: Form::of_letter(form.as_bytes()[0]),
            any: condition
                .split('/')
                .map(|all| all.split('&').filter_map(relation).collect())
                .collect(),
        })
        .collect()
}

/// Reads `n%10=2..4,6`.
fn relation(text: &str) -> Option<Relation> {
    let (left, list) = text.split_once('=')?;
    let (left, is) = match left.strip_suffix('!') {
        Some(left) => (left, false),
        None => (left, true),
    };
    let (operand, modulo) = match left.split_once('%') {
        Some((operand, modulo)) => (operand, modulo.parse().ok()),
        None => (left, None),
    };
    let ranges = list.split(',').filter_map(|range| {
        let (low, high) = range.split_once("..").unwrap_or((range, range));
        Some((low.parse().ok()?, high.parse().ok()?))
    });
    Some(Relation {
        operand: match operand {
            "n" => Operand::Number,
            "i" => Operand::Whole,
            "v" => Operand::Shown,
            "w" => Operand::Needed,
            "f" => Operand::Fraction,
            "t" => Operand::FractionNeeded,
            _ => Operand::Power,
        },
        modulo,
        is,
        ranges: ranges.collect(),
    })
}

/// How a language writes short numbers of one length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Short {
    /// The power of ten that a word stands for: 6 in `1.2M`, 0 without a word.
    pub power: u32,
    /// How many digits stand after the point at most.
    pub digits: u32,
}

/// How a language writes short numbers with 1, 2, … 15 digits before the point.
pub fn short(tag: &str) -> Vec<Short> {
    let locale = Locale::new(data::forms(tag).unwrap_or(""), tag);
    (0..15)
        .map(|magnitude| {
            let (power, digits) = locale.compact_step(magnitude);
            Short { power, digits }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a program does with [`bases`].
    fn index(bases: &[Base], tag: &str) -> usize {
        let (plain, _) = tag.split_once("-u-").unwrap_or((tag, ""));
        for base in bases {
            let rest = plain.strip_prefix(base.base.as_str());
            let Some(rest) = rest.filter(|rest| rest.is_empty() || rest.starts_with('-')) else {
                continue;
            };
            let region = rest.trim_start_matches('-');
            let has = |all: &Vec<String>| all.iter().any(|own| own == region);
            let own = base.regions.iter().find(|(_, all)| has(all));
            return own.map_or(base.usual, |(index, _)| *index);
        }
        0
    }

    #[test]
    fn a_tag_leads_to_its_language() {
        let programs: [&[&str]; 9] = [
            &["en", "de"],
            &["de", "en", "de-AT", "de-CH"],
            &["en", "en-GB", "fr"],
            &["en-GB", "en"],
            &["en", "zh", "zh-Hant", "zh-HK"],
            &["pt-BR", "pt-PT", "es", "es-419", "es-MX"],
            &["en", "sr", "sr-Latn"],
            &["en", "fil", "fi", "he"],
            &["ja"],
        ];
        for languages in programs {
            let (bases, rules) = (bases(languages), data::rules(languages));
            for language in data::languages() {
                let regions = [
                    "", "AT", "CH", "GB", "US", "AU", "001", "150", "419", "MX", "AR", "PT", "AO",
                    "HK", "MO", "TW", "IN", "ME",
                ];
                for region in regions {
                    let wanted = [language, "-", region, "-u-hc-h23"].concat();
                    // What a program gets as the tag of its locale.
                    let choice = choose(&rules, languages, &[&wanted]);
                    let expected = choose(&rules, languages, &[&choice.tag]).index;
                    assert_eq!(
                        index(&bases, &choice.tag),
                        expected,
                        "{wanted} is {} in {languages:?}, by {bases:?}",
                        choice.tag
                    );
                }
            }
        }
    }

    #[test]
    fn only_what_matters_is_there() {
        let found = bases(&["en", "de", "de-AT", "zh-Hant"]);
        let names: Vec<&str> = found.iter().map(|base| base.base.as_str()).collect();
        assert_eq!(names, ["zh-Hant", "en", "de"]);
        assert_eq!(found[1].regions, []);
        assert_eq!(found[2].usual, 1);
        assert_eq!(found[2].regions, [(2, vec!["AT".to_owned()])]);
    }

    /// The operands of numbers as they are shown.
    fn holds(relation: &Relation, whole: u64, fraction: &str, power: u64) -> bool {
        let short = fraction.trim_end_matches('0');
        let value = match relation.operand {
            Operand::Number if !short.is_empty() => return !relation.is,
            Operand::Number | Operand::Whole => whole,
            Operand::Shown => fraction.len() as u64,
            Operand::Needed => short.len() as u64,
            Operand::Fraction => fraction.parse().unwrap_or(0),
            Operand::FractionNeeded => short.parse().unwrap_or(0),
            Operand::Power => power,
        };
        let value = relation.modulo.map_or(value, |by| value % by);
        let mut ranges = relation.ranges.iter();
        ranges.any(|(low, high)| (*low..=*high).contains(&value)) == relation.is
    }

    #[test]
    fn rules_say_what_the_tables_do() {
        for language in data::languages() {
            let rules = forms(language);
            let locale = Locale::new(data::table(language).unwrap(), language);
            for whole in (0..130).chain([1000, 1_000_000, 2_000_001]) {
                for fraction in ["", "0", "1", "10", "02", "25"] {
                    let taken = rules.iter().find(|rule| {
                        let all = |all: &Vec<Relation>| {
                            all.iter().all(|one| holds(one, whole, fraction, 0))
                        };
                        rule.any.iter().any(all)
                    });
                    let dot = if fraction.is_empty() { "" } else { "." };
                    let number = format!("{whole}{dot}{fraction}");
                    assert_eq!(
                        taken.map_or(Form::Other, |rule| rule.form),
                        locale.form(&number),
                        "{number} in {language}"
                    );
                }
            }
        }
    }

    #[test]
    fn short_numbers_have_their_words() {
        let english = short("en");
        assert_eq!((english[0].power, english[0].digits), (0, 1));
        assert_eq!((english[2].power, english[2].digits), (0, 0));
        assert_eq!((english[3].power, english[3].digits), (3, 1));
        assert_eq!((english[7].power, english[7].digits), (6, 0));
        // `1234` has no word in German.
        assert_eq!(short("de")[3].power, 0);
        assert_eq!(short("ja")[4].power, 4);
    }
}
