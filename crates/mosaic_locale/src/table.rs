//! Reading the table of a language.

use crate::region::has_24_hours;

/// A language with a region, ready to write texts.
pub struct Locale<'a> {
    tag: String,
    /// The fields of each part, by the letter of the part.
    parts: Vec<Vec<&'a str>>,
    /// Changes of the region to parts that have names instead of numbers.
    changes: Vec<(u8, &'a str, &'a str)>,
    hours: Option<bool>,
}

impl<'a> Locale<'a> {
    /// Reads the table of a language for a tag such as `de-AT`. `de-AT-u-hc-h12-fw-sun` also says that hours go to 12 and
    /// weeks begin on Sunday, whatever is usual there. A part that the table doesn't have gives empty texts.
    pub fn new(table: &'a str, tag: &str) -> Locale<'a> {
        let mut locale = Locale {
            tag: tag.into(),
            parts: vec![Vec::new(); 128],
            changes: Vec::new(),
            hours: match extension(tag, "hc") {
                Some("h23" | "h24") => Some(true),
                Some("h11" | "h12") => Some(false),
                _ => None,
            },
        };
        // The regions follow the language, each group with a line that begins with `@`.
        let end = table.find("\n@").map_or(table.len(), |at| at + 1);
        for line in table[..end].lines() {
            if let Some((part, fields)) = split_part(line) {
                locale.parts[part] = fields.split('|').collect();
            }
        }
        let regions = &table[end..];
        let known = region(tag).is_none_or(|region| locale.change(regions, region, 0));
        if !known {
            // Somebody in a region that isn't there wants what is usual in the world, not what is usual in the United States.
            locale.change(regions, "001", 0);
        }
        if locale.hours.is_none() && (!known || extension(tag, "rg").is_some()) {
            locale.hours = has_24_hours(tag);
        }
        locale
    }

    /// Applies what is different in a region, after the same for the region that it follows. `false` if it isn't there.
    fn change(&mut self, regions: &'a str, region: &str, depth: usize) -> bool {
        let mut lines = regions.lines();
        let Some(head) = lines.by_ref().find(|line| {
            line.strip_prefix('@').is_some_and(|head| {
                head.split('<')
                    .next()
                    .unwrap_or("")
                    .split(' ')
                    .any(|r| r == region)
            })
        }) else {
            return false;
        };
        if let Some((_, above)) = head.split_once('<')
            && depth < 4
        {
            self.change(regions, above, depth + 1);
        }
        for line in lines.take_while(|line| !line.starts_with('@')) {
            let (Some((part, rest)), true) = (split_part(line), line.contains('=')) else {
                continue;
            };
            let (field, value) = rest.split_once('=').unwrap_or((rest, ""));
            if field.is_empty() {
                self.parts[part] = value.split('|').collect();
            } else if let Ok(index) = field.parse::<usize>() {
                if let Some(place) = self.parts[part].get_mut(index) {
                    *place = value;
                }
            } else {
                self.changes.push((part as u8, field, value));
            }
        }
        true
    }

    /// The tag that it was made with.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Whether hours go to 24 here.
    pub fn has_24_hours(&self) -> bool {
        self.hours.unwrap_or_else(|| self.field(b't', 0) != "h")
    }

    /// Whether lines begin on the right.
    pub fn is_right_to_left(&self) -> bool {
        const LANGUAGES: [&str; 12] = [
            "ar", "arc", "ckb", "dv", "fa", "he", "ks", "ps", "sd", "ug", "ur", "yi",
        ];
        const SCRIPTS: [&str; 6] = ["Arab", "Hebr", "Thaa", "Syrc", "Nkoo", "Adlm"];
        let mut subtags = self.tag.split('-');
        let language = subtags.next().unwrap_or("");
        match subtags.next() {
            Some(script) if script.len() == 4 => SCRIPTS.contains(&script),
            _ => LANGUAGES.contains(&language),
        }
    }

    /// A field of a part, or nothing.
    pub(crate) fn field(&self, part: u8, index: usize) -> &'a str {
        self.parts[part as usize].get(index).copied().unwrap_or("")
    }

    /// A field, or the same of another part if this one has none. For names that stand alone.
    pub(crate) fn field_or(&self, part: u8, other: u8, index: usize) -> &'a str {
        match self.field(part, index) {
            "" => self.field(other, index),
            field => field,
        }
    }

    /// What a part says about a name: `€` for `EUR` in `EUR€`, or `# km` for `km` in `km=# km`.
    pub(crate) fn named(&self, part: u8, name: &str) -> Option<&'a str> {
        if let Some((_, _, value)) = self
            .changes
            .iter()
            .rev()
            .find(|(p, field, _)| *p == part && *field == name)
        {
            return Some(value);
        }
        self.parts[part as usize].iter().find_map(|field| {
            let rest = field.strip_prefix(name)?;
            if part == b'c' {
                Some(rest)
            } else {
                rest.strip_prefix('=')
            }
        })
    }
}

/// The letter of a line's part, and the rest.
fn split_part(line: &str) -> Option<(usize, &str)> {
    let first = *line.as_bytes().first()?;
    (first.is_ascii() && first != b'@' && first != b'=').then(|| (first as usize, &line[1..]))
}

/// `AT` in `de-AT`, `HK` in `zh-Hant-HK`.
pub(crate) fn region(tag: &str) -> Option<&str> {
    tag.split('-')
        .skip(1)
        .take_while(|part| part.len() > 1)
        .find(|part| match part.len() {
            2 => part.bytes().all(|b| b.is_ascii_alphabetic()),
            3 => part.bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        })
}

/// `zh-Hant` in `zh-Hant-HK`: the language with its script.
pub(crate) fn base(tag: &str) -> &str {
    region(tag).map_or(tag, |region| {
        let end = region.as_ptr().addr() - tag.as_ptr().addr();
        &tag[..end - 1]
    })
}

/// What stands after a key in the part of a tag that begins with `-u-`: `h23` for `hc`.
pub(crate) fn extension<'t>(tag: &'t str, key: &str) -> Option<&'t str> {
    let (_, rest) = tag.split_once("-u-")?;
    let mut parts = rest.split('-').take_while(|part| part.len() > 1);
    parts.by_ref().find(|part| *part == key)?;
    parts.next().filter(|value| value.len() > 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str =
        "n,|.|-\ncEUR€|USD$\n@AT CH\nn1=\u{a0}\n@CH LI<AT\nn0=.\ncEUR=EUR\n@LU\nn=.|,|+|%\n";

    #[test]
    fn regions_change_their_language() {
        let de = Locale::new(TABLE, "de");
        assert_eq!([de.field(b'n', 0), de.field(b'n', 1)], [",", "."]);
        assert_eq!(
            (de.named(b'c', "USD"), de.named(b'c', "GBP")),
            (Some("$"), None)
        );
        let at = Locale::new(TABLE, "de-AT-u-hc-h12");
        assert_eq!([at.field(b'n', 0), at.field(b'n', 1)], [",", "\u{a0}"]);
        let li = Locale::new(TABLE, "de-LI");
        assert_eq!([li.field(b'n', 0), li.field(b'n', 1)], [".", "\u{a0}"]);
        assert_eq!(li.named(b'c', "EUR"), Some("EUR"));
        let lu = Locale::new(TABLE, "de-LU");
        assert_eq!(
            [lu.field(b'n', 2), lu.field(b'n', 3), lu.field(b'n', 9)],
            ["+", "%", ""]
        );
    }

    #[test]
    fn tags_have_parts() {
        assert_eq!(region("de"), None);
        assert_eq!(region("zh-Hant-HK"), Some("HK"));
        assert_eq!(region("es-419"), Some("419"));
        assert_eq!(region("en-u-hc-h23"), None);
        assert_eq!([base("de"), base("zh-Hant-HK")], ["de", "zh-Hant"]);
        assert_eq!(extension("en-US-u-fw-mon-hc-h23", "hc"), Some("h23"));
        assert_eq!(extension("en-US-u-fw-mon-hc-h23", "fw"), Some("mon"));
        assert_eq!(extension("en-US-u-fw-mon", "hc"), None);
        assert!(Locale::new("", "de-u-hc-h23").has_24_hours());
        assert!(!Locale::new("", "de-u-hc-h12").has_24_hours());
    }

    #[test]
    fn some_begin_on_the_right() {
        let right = |tag| Locale::new("", tag).is_right_to_left();
        assert!(right("ar-EG") && right("he") && right("kk-Arab") && right("pa-Arab-PK"));
        assert!(!right("de") && !right("sd-Deva") && !right("uz-Latn"));
    }
}
