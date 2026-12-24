//! The tables of all languages, and making those of a program from them. For tools: a program has only its own.

use crate::choose::Tag;

const TABLES: &str = include_str!("../data/cldr.txt");
const NAMES: &str = include_str!("../data/names.txt");
const RULES: &str = include_str!("../data/matching.txt");

/// What a program uses of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use<'a> {
    /// Forms of texts by a number.
    Plural,
    /// Forms of texts by a place: 1st, 2nd.
    Places,
    /// Numbers, also in percent.
    Numbers,
    /// Prices.
    Money,
    /// Short numbers: 1.2M.
    Compact,
    /// Dates, with the names of months and days.
    Dates,
    /// From one date to another.
    DateRanges,
    /// Times of the day.
    Times,
    /// From one time to another.
    TimeRanges,
    /// The first day of the week, the weekend, and the names of the days.
    Weeks,
    /// "3 days ago", long and short.
    Ago,
    /// Durations, long, short and narrow.
    Durations,
    /// Lists in sentences.
    Lists,
    /// One unit by its name in the table, such as `kmh`, long and short.
    Unit(&'a str),
}

impl Use<'_> {
    /// The parts of a table that it needs.
    fn parts(self) -> &'static str {
        match self {
            Use::Plural => "p",
            Use::Places => "o",
            Use::Numbers => "n",
            Use::Money => "n$c",
            Use::Compact => "nkp",
            Use::Dates => "ndmMsSwWxX",
            Use::DateRanges => "ndrmMsSwWxX",
            Use::Times => "nt",
            Use::TimeRanges => "ntrR",
            Use::Weeks => "fwWxXy",
            Use::Ago => "npaA",
            Use::Durations => "nphHJ",
            Use::Lists => "l",
            Use::Unit(_) => "npuU",
        }
    }
}

/// All languages with a table: `af`, `ak`, …, `zh-Hant`.
pub fn languages() -> impl Iterator<Item = &'static str> {
    TABLES.lines().filter_map(|line| line.strip_prefix('='))
}

/// The regions that a language has formats for: `AT`, `BE`, `CH`, ….
pub fn regions(language: &str) -> Vec<&'static str> {
    let table = table(language).unwrap_or("");
    table
        .lines()
        .filter_map(|line| line.strip_prefix('@'))
        .flat_map(|line| line.split('<').next().unwrap_or("").split(' '))
        .collect()
}

/// The language of a tag as tables name it: `zh-Hant` for `zh-TW`, `pt` for `pt-PT`. Nothing if there is no table for it.
pub fn language_of(tag: &str) -> Option<&'static str> {
    let base = Tag::read(RULES, tag)?.base;
    languages().find(|language| *language == base)
}

/// The whole table of a language.
pub fn table(tag: &str) -> Option<&'static str> {
    let language = language_of(tag)?;
    let start = TABLES
        .find(&["\n=", language, "\n"].concat())
        .map(|at| at + 1)
        .unwrap_or(0);
    let rest = &TABLES[start..];
    let rest = &rest[rest.find('\n')? + 1..];
    Some(rest.find("\n=").map_or(rest, |end| &rest[..=end]))
}

/// What a language or a region of it is called by those who speak it: `Deutsch`, `Österreichisches Deutsch`.
pub fn name(tag: &str) -> Option<&'static str> {
    let own = Tag::read(RULES, tag)?;
    let named = |tag: &str| {
        NAMES
            .lines()
            .find_map(|line| line.strip_prefix(tag)?.strip_prefix('='))
    };
    own.region
        .and_then(|region| named(&[&own.base, "-", &region].concat()))
        .or_else(|| named(&own.base))
}

/// The table of a language with only what a program uses.
pub fn pack(tag: &str, uses: &[Use]) -> Option<String> {
    let mut out = String::new();
    // Regions without a difference stay, because one that isn't there gets what is usual in the world. Those with the same
    // differences go into one group.
    let mut groups: Vec<(Vec<&str>, &str, String)> = Vec::new();
    for line in table(tag)?.lines() {
        if let Some(head) = line.strip_prefix('@') {
            let (regions, above) = head.split_once('<').unwrap_or((head, ""));
            groups.push((regions.split(' ').collect(), above, String::new()));
            continue;
        }
        let part = &line[..1];
        if !uses.iter().any(|u| u.parts().contains(part)) {
            continue;
        }
        let target = groups.last_mut().map_or(&mut out, |(_, _, text)| text);
        if !matches!(part, "u" | "U") {
            target.push_str(line);
            target.push('\n');
            continue;
        }
        let used = |field: &&str| {
            uses.iter().any(|u| matches!(u, Use::Unit(name) if field.strip_prefix(name).is_some_and(|rest| rest.starts_with('='))))
        };
        let fields: Vec<&str> = line[1..].split('|').filter(used).collect();
        if !fields.is_empty() {
            target.push_str(part);
            target.push_str(&fields.join("|"));
            target.push('\n');
        }
    }
    let mut done: Vec<(Vec<&str>, &str, String)> = Vec::new();
    for (regions, above, text) in groups {
        match done.iter_mut().find(|(_, a, t)| *a == above && *t == text) {
            Some((all, _, _)) => all.extend(regions),
            None => done.push((regions, above, text)),
        }
    }
    for (regions, above, text) in done {
        out.push('@');
        out.push_str(&regions.join(" "));
        if !above.is_empty() {
            out.push('<');
            out.push_str(above);
        }
        out.push('\n');
        out.push_str(&text);
    }
    Some(out)
}

/// The rules by which [`crate::choose`] finds one of these languages for somebody.
pub fn rules(languages: &[&str]) -> String {
    let bases: Vec<String> = languages
        .iter()
        .filter_map(|tag| Some(Tag::read(RULES, tag)?.base))
        .collect();
    let mut known: Vec<&str> = bases
        .iter()
        .map(|base| base.split('-').next().unwrap_or(""))
        .collect();
    let near = |line: &str| {
        bases.iter().any(|base| {
            line.strip_prefix(base.as_str())
                .is_some_and(|rest| rest.starts_with(' '))
        })
    };
    // Those who get one of these languages because theirs is near.
    for line in RULES
        .lines()
        .filter_map(|line| line.strip_prefix("near "))
        .filter(|line| near(line))
    {
        known.extend(
            line.split(' ')
                .map(|tag| tag.split('-').next().unwrap_or("")),
        );
    }
    let mut out = String::new();
    for line in RULES.lines() {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let language = |tag: &str| known.contains(&tag.split([' ', '-']).next().unwrap_or(""));
        let keep = match kind {
            "near" => near(rest),
            "old" => rest.split_once(' ').is_some_and(|(_, new)| language(new)),
            _ => language(rest),
        };
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Date, DateStyle, Locale, choose};

    #[test]
    fn languages_have_tables_and_names() {
        assert!(languages().count() > 100);
        for language in languages() {
            assert!(
                table(language).is_some_and(|table| table.starts_with(['p', 'o', 'f'])),
                "{language}"
            );
            assert!(name(language).is_some(), "{language}");
        }
        assert_eq!(language_of("zh-TW"), Some("zh-Hant"));
        assert_eq!(language_of("tlh"), None);
        assert_eq!(name("de-AT"), Some("Österreichisches Deutsch"));
        assert_eq!(name("pt-BR"), Some("Português"));
        assert!(regions("de").contains(&"AT"));
    }

    #[test]
    fn programs_have_only_what_they_use() {
        let day = Date {
            year: 2026,
            month: 1,
            day: 24,
        };
        let packed = pack("de", &[Use::Dates, Use::Unit("km")]).unwrap_or_default();
        assert!(packed.contains("ukm=# km\n") && !packed.contains('€'));
        let whole = table("de").unwrap_or("");
        for tag in ["de", "de-AT", "de-LI", "de-XX"] {
            let (small, large) = (Locale::new(&packed, tag), Locale::new(whole, tag));
            for style in DateStyle::ALL {
                assert_eq!(small.date(day, style), large.date(day, style), "{tag}");
            }
        }
        assert!(pack("tlh", &[]).is_none());
    }

    #[test]
    fn rules_are_those_of_the_program() {
        let rules = rules(&["en", "de", "zh-Hant"]);
        assert!(rules.len() < 700, "{rules}");
        for (wanted, language) in [
            ("gsw", 1),
            ("yue-HK", 2),
            ("zh-MO", 2),
            ("zh-CN", 0),
            ("lb-LU", 1),
            ("fr", 0),
        ] {
            assert_eq!(
                choose(&rules, &["en", "de", "zh-Hant"], &[wanted]).index,
                language,
                "{wanted}"
            );
        }
    }
}
