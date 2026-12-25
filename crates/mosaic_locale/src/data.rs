//! The tables of all languages, and making those of a program from them. For tools: a program has only its own.

use crate::Languages;
use crate::choose::Tag;
use crate::table::base;

const TABLES: &str = include_str!("../data/cldr.txt");
/// Only which languages and regions there are, the forms of texts, and how numbers are shortened, which decides about the form of `1.2M`. The
/// checker needs no more, and so it stays small.
const FORMS: &str = include_str!("../data/forms.txt");
const NAMES: &str = include_str!("../data/names.txt");
const ENGLISH: &str = include_str!("../data/english.txt");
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
    FORMS.lines().filter_map(|line| line.strip_prefix('='))
}

/// The regions that a language has formats for: `AT`, `BE`, `CH`, ….
pub fn regions(language: &str) -> Vec<&'static str> {
    let forms = forms(language).unwrap_or("");
    forms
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

/// A tag without what is usual: `de` for `de-DE`, `zh-Hant` for `zh-TW`. Nothing if there is no table for the language.
pub fn plain(tag: &str) -> Option<String> {
    let own = Tag::read(RULES, tag)?;
    let language = language_of(tag)?;
    Some(match own.region {
        Some(region) => [language, "-", &region].concat(),
        None => language.to_owned(),
    })
}

/// The language that most people speak in the country with this code: `el` for `GR`. Only for those that some language has as its own.
pub fn language_of_region(region: &str) -> Option<&'static str> {
    let usual = RULES.lines().filter_map(|line| line.strip_prefix("usual "));
    let tag = usual
        .into_iter()
        .find(|tag| tag.rsplit('-').next() == Some(region))?;
    language_of(tag)
}

/// Whether there is a region with this code.
pub fn is_region(region: &str) -> bool {
    let has = |list: &str| list.split([' ', '-']).any(|word| word == region);
    let of_tables = || FORMS.lines().filter_map(|line| line.strip_prefix('@'));
    region.len() > 1
        && (RULES.lines().any(has)
            || crate::region::SHARED.lines().any(has)
            || of_tables().any(|line| line.split(['<', ' ']).any(|word| word == region)))
}

/// The whole table of a language.
pub fn table(tag: &str) -> Option<&'static str> {
    of_language(TABLES, language_of(tag)?)
}

/// The table of a language with only its regions, the forms of its texts and its short numbers.
pub fn forms(tag: &str) -> Option<&'static str> {
    of_language(FORMS, language_of(tag)?)
}

fn of_language(tables: &'static str, language: &str) -> Option<&'static str> {
    let start = tables
        .find(&["\n=", language, "\n"].concat())
        .map(|at| at + 1)
        .unwrap_or(0);
    let rest = &tables[start..];
    // The line break before the next language can be that of the name, if nothing is said about this one.
    let rest = &rest[rest.find('\n')?..];
    let end = rest.find("\n=").map_or(rest.len(), |end| end + 1);
    Some(&rest[1..end])
}

/// The one of `tags` from which a language takes what it doesn't have itself: `de` for `de-AT`, `es-419` before `es` for `es-MX`.
pub fn above<'a>(tag: &str, tags: &[&'a str]) -> Option<&'a str> {
    let own = Tag::read(RULES, tag)?;
    let others: Vec<(&str, Tag)> = tags
        .iter()
        .filter_map(|tag| Some((*tag, Tag::read(RULES, tag)?)))
        .filter(|(_, other)| other.base == own.base)
        .collect();
    own.chain(RULES).iter().skip(1).find_map(|region| {
        let is_it = |other: &Tag| other.region.as_deref().unwrap_or("") == region;
        others
            .iter()
            .find(|(_, other)| is_it(other))
            .map(|(tag, _)| *tag)
    })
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

/// What a language is called in English, for messages to people who write programs: `German`, `German (Belgium)`.
pub fn english_name(tag: &str) -> Option<&'static str> {
    let own = Tag::read(RULES, tag)?;
    let named = |tag: &str| {
        ENGLISH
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

/// The names of languages in the form that [`Languages::name`] wants, to be added to their rules.
pub fn names(languages: &[&str]) -> String {
    let bases: Vec<&str> = languages
        .iter()
        .filter_map(|tag| language_of(tag))
        .collect();
    let mut out = String::new();
    for (tag, name) in NAMES.lines().filter_map(|line| line.split_once('=')) {
        if bases.contains(&base(tag)) {
            out.push_str(&["name ", tag, " ", name, "\n"].concat());
        }
    }
    out
}

/// What a finished program has of its languages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    /// The rules for [`Languages::new`].
    pub rules: String,
    /// Lines about regions, which the functions for browsers want behind the rules. Those of this crate have them already.
    pub regions: String,
    /// The tag and the table of each language. The first one is the program's own.
    pub tables: Vec<(String, String)>,
}

impl Packed {
    /// Everything as one text, which [`Languages::read`] takes apart: the rules, then `=de` before each table.
    pub fn text(&self) -> String {
        let mut text = self.rules.clone();
        for (tag, table) in &self.tables {
            text += &["=", tag, "\n", table].concat();
        }
        text
    }
}

/// Packs what a program needs. `functions` are those of the standard library that it calls, by their names there. The units that it
/// uses are among `words`, which may have any other text too. A language without a table is left out, and with none it is English.
pub fn packed(languages: &[&str], functions: &[&str], words: &[&str]) -> Packed {
    let mut uses: Vec<Use> = Vec::new();
    for function in functions {
        uses.extend(uses_of(function));
    }
    if functions.contains(&"unit_text") {
        uses.extend(words.iter().map(|word| Use::Unit(word)));
    }
    let tags = known(languages);
    let mut rules = rules(&tags);
    if functions.contains(&"locale_name") {
        rules += &names(&tags);
    }
    let mut regions = String::new();
    for line in crate::region::SHARED.lines() {
        let (kind, names) = line.split_once(' ').unwrap_or((line, ""));
        let (kind, value) = kind.split_once('-').unwrap_or((kind, "12"));
        let used = match kind {
            "digits" => functions.contains(&"money_digits"),
            "twelve" => uses.iter().any(|u| u.parts().contains('t')),
            "first" => functions.contains(&"locale_first_weekday"),
            _ => functions.contains(&"locale_is_weekend"),
        };
        if used {
            regions += &[kind, " ", value, " ", names, "\n"].concat();
        }
    }
    let tables = tags
        .iter()
        .filter_map(|tag| Some((String::from(*tag), pack(tag, &uses)?)));
    Packed {
        rules,
        regions,
        tables: tables.collect(),
    }
}

/// Those that have a table, or English.
fn known<'a>(languages: &[&'a str]) -> Vec<&'a str> {
    let mut tags = languages.to_vec();
    tags.retain(|tag| table(tag).is_some());
    if tags.is_empty() {
        tags.push("en");
    }
    tags
}

/// Languages with everything that there is about them, for programs that run without being built. Those without a table are left
/// out, and with none at all it is English.
pub fn whole(languages: &[&str]) -> Languages {
    let tags = known(languages);
    let tables = tags
        .iter()
        .filter_map(|tag| Some((String::from(*tag).into(), table(tag)?)));
    Languages::new(rules(&tags) + &names(&tags), tables.collect())
}

/// What a function of the standard library needs, by its name there. Nothing for those that need no table.
pub fn uses_of(function: &str) -> &'static [Use<'static>] {
    match function {
        "number_text" | "read_number" | "percent_text" => &[Use::Numbers],
        "compact_text" => &[Use::Compact],
        "money_text" => &[Use::Money],
        // The units themselves are found out by who asks.
        "unit_text" => &[Use::Numbers, Use::Plural],
        "duration_text" => &[Use::Durations],
        "list_text" => &[Use::Lists],
        "date_text" => &[Use::Dates],
        "dates_text" => &[Use::DateRanges],
        "time_text" | "locale_has_24_hours" => &[Use::Times],
        "times_text" => &[Use::TimeRanges],
        "moment_text" => &[Use::Dates, Use::Times],
        "weekday_text" | "locale_first_weekday" | "locale_is_weekend" => &[Use::Weeks],
        "month_text" => &[Use::Dates],
        "ago_text" | "days_ago_text" => &[Use::Ago],
        _ => &[],
    }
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
    fn the_short_tables_say_the_same() {
        let is_in = |line: &&str| line.starts_with(['=', '@', 'p', 'o', 'k']);
        let lines = |text: &'static str| text.lines().filter(is_in).collect::<Vec<_>>();
        assert_eq!(FORMS.lines().collect::<Vec<_>>(), lines(TABLES));
        // Some have no forms at all.
        for language in languages() {
            let all = table(language).unwrap();
            let forms: Vec<&str> = forms(language).unwrap().lines().collect();
            assert_eq!(forms, lines(all), "{language}");
        }
        assert_eq!(forms("tlh"), None);
    }

    /// `en-US` is written as `en`, and not as English is in the rest of the world.
    #[test]
    fn a_language_is_that_of_its_usual_region() {
        let day = Date {
            year: 2026,
            month: 1,
            day: 24,
        };
        let evening = crate::Time {
            hour: 18,
            minute: 5,
            second: 0,
        };
        // Arabic without a region is that of the whole world, with other digits than in Egypt.
        for language in languages().filter(|language| *language != "ar") {
            let (own, script) = language.split_once('-').unwrap_or((language, ""));
            let usual = RULES.lines().find_map(|line| {
                let (script_there, region) = line
                    .strip_prefix("usual ")?
                    .strip_prefix(own)?
                    .strip_prefix('-')?
                    .split_once('-')?;
                (script.is_empty() || script == script_there).then_some(region)
            });
            let tag = [language, "-", usual.unwrap_or("")].concat();
            let whole = table(language).unwrap_or("");
            let texts = |tag: &str| {
                let locale = Locale::new(whole, tag);
                let dates = DateStyle::ALL.map(|style| locale.moment(day, evening, style));
                let money = locale.money("-1234567.50", "USD");
                (dates, money, locale.first_weekday(), locale.weekend())
            };
            assert_eq!(texts(language), texts(&tag), "{tag}");
        }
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
    fn a_program_can_have_everything_in_one_text() {
        for tags in [&["en"][..], &["de", "en", "zh-Hant"], &["no language"]] {
            let packed = packed(tags, &["date_text", "locale_name"], &[]);
            let tables = packed.tables.iter().map(|(tag, table)| {
                let table: &str = Box::leak(table.clone().into_boxed_str());
                (tag.clone().into(), table)
            });
            let apart = Languages::new(packed.rules.clone(), tables.collect());
            let read = Languages::read(Box::leak(packed.text().into_boxed_str()));
            for tag in ["en-GB", "de-AT", "zh-TW", "fr"] {
                assert_eq!(read.choose(&[tag]), apart.choose(&[tag]));
                assert_eq!(read.name(tag), apart.name(tag));
                let text = |languages: &Languages| languages.date_text(2026, 12, 24, 3, tag);
                assert_eq!(text(&read), text(&apart));
                assert!(text(&read).len() > 10, "{}", text(&read));
            }
        }
        // Something that isn't such a text gives a program without marks and names, as one without a table.
        assert_eq!(Languages::read("").number_text("1234", "en"), "1234");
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
