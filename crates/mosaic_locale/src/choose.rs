//! Which of a program's languages somebody gets.

use crate::table::{extension, region};

/// What was chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The place of the language in the program's list.
    pub index: usize,
    /// The tag for [`crate::Locale::new`]: the language of the program with the region of the person.
    pub tag: String,
}

/// Finds the program's language for somebody's languages, which are in the order of their preference. `rules` are those that
/// [`crate::data::rules`] makes for the program's languages. If there is none for them, it is the first, the program's own.
///
/// Languages come as systems write them: `de-AT`, `zh_TW.UTF-8`, `en-US-u-hc-h23`.
pub fn choose(rules: &str, languages: &[&str], wanted: &[&str]) -> Choice {
    let wanted: Vec<Tag> = wanted
        .iter()
        .filter_map(|tag| Tag::read(rules, tag))
        .collect();
    let known: Vec<(usize, Tag)> = languages
        .iter()
        .enumerate()
        .filter_map(|(i, tag)| Some((i, Tag::read(rules, tag)?)))
        .collect();
    for tag in &wanted {
        let best = |base: &str| {
            let same = known.iter().filter(|(_, own)| own.base == base);
            same.min_by_key(|(_, own)| own.distance(tag, rules))
        };
        let near = || {
            let of_tag =
                lines(rules, "near").filter(|(_, list)| list.split(' ').any(|l| l == tag.base));
            of_tag.map(|(base, _)| base).find_map(best)
        };
        if let Some((index, own)) = best(&tag.base).or_else(near) {
            return Choice {
                index: *index,
                tag: own.in_region(Some(tag), &wanted),
            };
        }
    }
    let own = known.first().map(|(_, own)| own.in_region(None, &wanted));
    Choice {
        index: 0,
        tag: own.unwrap_or_default(),
    }
}

/// The lines of a kind: what follows it, and the list after that.
fn lines<'r>(rules: &'r str, kind: &str) -> impl Iterator<Item = (&'r str, &'r str)> {
    rules
        .lines()
        .filter_map(move |line| line.strip_prefix(kind)?.strip_prefix(' ')?.split_once(' '))
}

/// A language in the form that tables have.
pub(crate) struct Tag {
    /// The language, with its script if that isn't the usual one: `zh-Hant`.
    pub base: String,
    /// The region, if there is one and it isn't the usual one: English is that of the United States.
    pub region: Option<String>,
    /// The region as it was written.
    written: Option<String>,
    /// Where the person lives, if that is another one: `FR` in `pt-PT-u-rg-frzzzz`.
    home: Option<String>,
    hours: Option<String>,
    first_day: Option<String>,
}

impl Tag {
    pub fn read(rules: &str, text: &str) -> Option<Tag> {
        // `zh_TW.UTF-8@big5` is how Linux writes it, `C` is no language.
        let text = text
            .split(['.', '@'])
            .next()
            .unwrap_or("")
            .replace('_', "-");
        let (plain, _) = text.split_once("-u-").unwrap_or((&text, ""));
        let mut language = plain.split('-').next().unwrap_or("").to_ascii_lowercase();
        if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let mut script = None;
        if let Some((_, new)) = lines(rules, "old").find(|(old, _)| *old == language) {
            let (new, own) = new
                .split_once('-')
                .map_or((new, None), |(new, own)| (new, Some(own.to_string())));
            language = new.into();
            script = own;
        }
        for part in plain.split('-').skip(1) {
            if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
                script = Some(part[..1].to_ascii_uppercase() + &part[1..].to_ascii_lowercase());
            }
        }
        let written = region(&plain.to_ascii_uppercase()).map(String::from);
        // Chinese in Taiwan is written with other characters than elsewhere.
        if script.is_none()
            && let Some(region) = &written
        {
            script = lines(rules, "script").find_map(|(tag, regions)| {
                let own = tag.strip_prefix(language.as_str())?.strip_prefix('-')?;
                regions
                    .split(' ')
                    .any(|r| r == region)
                    .then(|| own.to_string())
            });
        }
        // `usual zh-Hans-CN` and `usual zh-Hant-TW`: the first one of a language has its usual script.
        let mut usual = rules.lines().filter_map(|line| {
            let mut parts = line.strip_prefix("usual ")?.split('-');
            (parts.next()? == language).then_some((parts.next()?, parts.next()?))
        });
        let first = usual.next();
        let own = match &script {
            Some(script) => first.into_iter().chain(usual).find(|(s, _)| s == script),
            None => first,
        };
        let base = match script {
            Some(script) if first.is_none_or(|(usual, _)| usual != script) => {
                [&language, "-", &script].concat()
            }
            _ => language,
        };
        let region = written
            .clone()
            .filter(|region| own.is_none_or(|(_, usual)| usual != region));
        let keep = |key| extension(&text, key).map(str::to_ascii_lowercase);
        Some(Tag {
            base,
            region,
            written,
            home: keep("rg").and_then(|rg| Some(rg.get(..2)?.to_ascii_uppercase())),
            hours: keep("hc"),
            first_day: keep("fw"),
        })
    }

    /// The region, those that it follows, and at last the language alone: `AU`, `001`.
    pub fn chain(&self, rules: &str) -> Vec<String> {
        let mut out: Vec<String> = self.region.iter().cloned().collect();
        while let Some(last) = out.last()
            && out.len() < 5
        {
            let above = lines(rules, "parent").find_map(|(tag, regions)| {
                let own = tag.strip_prefix(self.base.as_str())?.strip_prefix('-')?;
                regions
                    .split(' ')
                    .any(|r| r == last)
                    .then(|| own.to_string())
            });
            match above {
                Some(above) => out.push(above),
                None => break,
            }
        }
        out.push(String::new());
        out
    }

    /// How far this one is from what somebody wants: 0 if it is that, or if that is a part of it.
    fn distance(&self, wanted: &Tag, rules: &str) -> (usize, usize) {
        let own = self.chain(rules);
        let steps = wanted
            .chain(rules)
            .iter()
            .position(|region| own.contains(region));
        (steps.unwrap_or(usize::MAX), own.len())
    }

    /// The tag with the region of a person, and with what they have set for hours and weeks.
    fn in_region(&self, chosen: Option<&Tag>, wanted: &[Tag]) -> String {
        let home = (wanted.iter()).find_map(|tag| tag.home.as_ref().or(tag.written.as_ref()));
        let mut out = self.base.clone();
        let mut more = String::new();
        // Portuguese as in Portugal stays that for somebody in France: only weeks and hours are French.
        let same = chosen.is_some_and(|tag| tag.base == self.base && tag.written.as_ref() == home);
        match (home, &self.region) {
            (Some(home), Some(own)) if !same && home != own => {
                out = [&out, "-", own].concat();
                if home.len() == 2 {
                    more = ["-rg-", &home.to_ascii_lowercase(), "zzzz"].concat();
                }
            }
            (Some(home), _) => out = [&out, "-", home].concat(),
            (None, Some(own)) => out = [&out, "-", own].concat(),
            (None, None) => {}
        }
        let set = |key: &str, of: fn(&Tag) -> &Option<String>| {
            wanted
                .iter()
                .find_map(|tag| of(tag).as_ref())
                .map(|value| ["-", key, "-", value].concat())
                .unwrap_or_default()
        };
        // In the order of the alphabet, as the standard wants it.
        let extensions = [
            set("fw", |tag| &tag.first_day),
            set("hc", |tag| &tag.hours),
            more,
        ]
        .concat();
        if extensions.is_empty() {
            out
        } else {
            [&out, "-u", &extensions].concat()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "script sr-Latn ME\nscript zh-Hant HK TW\nusual de-Latn-DE\nusual en-Latn-US\nusual pt-Latn-BR\n\
        usual sr-Cyrl-RS\nusual sr-Latn-RS\nusual zh-Hans-CN\nusual zh-Hant-TW\nparent en-001 150 AU GB\nparent en-150 DE\n\
        parent pt-PT AO\nold iw he\nold sh sr-Latn\nnear de gsw lb\nnear sr sr-Latn\nnear zh-Hant yue\n";

    #[track_caller]
    fn check(languages: &[&str], wanted: &[&str], language: &str, tag: &str) {
        let choice = choose(RULES, languages, wanted);
        assert_eq!(
            (languages[choice.index], choice.tag.as_str()),
            (language, tag)
        );
    }

    #[test]
    fn people_get_their_language() {
        check(&["en", "de"], &["de-AT", "en"], "de", "de-AT");
        check(&["en", "de"], &["fr", "de"], "de", "de");
        check(&["en", "de"], &["gsw-CH", "en"], "de", "de-CH");
        check(&["en", "de"], &["ja-JP"], "en", "en-JP");
        check(&["en", "de"], &[], "en", "en");
        check(
            &["en", "de"],
            &["C", "POSIX", "de_DE.UTF-8@euro"],
            "de",
            "de-DE",
        );
        check(&["en", "he"], &["iw-IL"], "he", "he-IL");
    }

    #[test]
    fn scripts_are_never_mixed_up() {
        check(
            &["en", "zh-Hans", "zh-Hant"],
            &["zh-TW"],
            "zh-Hant",
            "zh-Hant-TW",
        );
        check(
            &["en", "zh-Hans", "zh-Hant"],
            &["zh_CN"],
            "zh-Hans",
            "zh-CN",
        );
        check(
            &["en", "zh-Hans", "zh-Hant"],
            &["zh-hant-hk"],
            "zh-Hant",
            "zh-Hant-HK",
        );
        check(&["en", "zh-Hans"], &["zh-TW"], "en", "en-TW");
        check(&["en", "zh-Hant"], &["yue-HK"], "zh-Hant", "zh-Hant-HK");
        check(&["en", "sr"], &["sr-Latn-RS"], "sr", "sr-RS");
        check(
            &["en", "sr-Latn", "sr"],
            &["sr-ME"],
            "sr-Latn",
            "sr-Latn-ME",
        );
        check(&["en", "sr-Latn"], &["sh"], "sr-Latn", "sr-Latn");
    }

    #[test]
    fn regions_go_to_their_relatives() {
        check(&["en", "en-GB"], &["en-AU"], "en-GB", "en-AU");
        check(&["en", "en-GB"], &["en-DE"], "en-GB", "en-DE");
        check(&["en-GB", "en"], &["en-US"], "en", "en-US");
        check(&["en-GB", "en"], &["en"], "en", "en");
        check(&["pt-BR", "pt-PT"], &["pt-AO"], "pt-PT", "pt-AO");
        check(&["pt-BR", "pt-PT"], &["pt"], "pt-BR", "pt");
        check(&["pt-PT"], &["pt-BR"], "pt-PT", "pt-BR");
    }

    #[test]
    fn regions_and_settings_come_from_the_person() {
        check(&["en"], &["de-DE", "en-US"], "en", "en-DE");
        check(&["pt-PT"], &["fr-FR"], "pt-PT", "pt-PT-u-rg-frzzzz");
        check(
            &["pt-PT"],
            &["fr-FR", "pt-PT"],
            "pt-PT",
            "pt-PT-u-rg-frzzzz",
        );
        check(
            &["en"],
            &["en-US-u-hc-h23", "de-u-fw-mon"],
            "en",
            "en-US-u-fw-mon-hc-h23",
        );
    }
}
