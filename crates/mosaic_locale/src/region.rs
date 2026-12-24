//! What belongs to a region and not to its language: the week, and whether hours go to 12 or 24.

use crate::Locale;
use crate::table::{extension, region};

pub(crate) const SHARED: &str = include_str!("../data/shared.txt");

/// The days, from Monday.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// All seven, from Monday.
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// The day after so many days from Monday, which is 0.
    pub fn after_monday(days: i64) -> Weekday {
        Weekday::ALL[days.rem_euclid(7) as usize]
    }
}

/// Whether a line of the shared table that begins with `key` has a name in its list.
pub(crate) fn listed(key: &str, name: &str) -> bool {
    line_with(key, name).is_some()
}

/// The rest of the key in the line whose list has the name: `5` for `first-` and `EG`.
fn line_with(key: &str, name: &str) -> Option<&'static str> {
    SHARED.lines().find_map(|line| {
        let mut words = line.split(' ');
        let rest = words.next()?.strip_prefix(key)?;
        words.any(|word| word == name).then_some(rest)
    })
}

/// The region that somebody lives in: that of `-u-rg-chzzzz`, or that of the language.
fn home(tag: &str) -> Option<String> {
    let own = extension(tag, "rg")
        .and_then(|rg| rg.get(..2))
        .map(str::to_ascii_uppercase);
    own.or_else(|| region(tag).map(Into::into))
}

/// Whether hours usually go to 24 in the region of a tag, for languages whose table doesn't know it.
pub(crate) fn has_24_hours(tag: &str) -> Option<bool> {
    home(tag).map(|region| !listed("twelve", &region))
}

impl Locale<'_> {
    /// The day that weeks begin with in a calendar.
    pub fn first_weekday(&self) -> Weekday {
        const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
        if let Some(day) =
            extension(self.tag(), "fw").and_then(|fw| DAYS.iter().position(|d| *d == fw))
        {
            return Weekday::ALL[day];
        }
        let day = match home(self.tag()) {
            Some(region) => line_with("first-", &region).unwrap_or("0"),
            None => self.field(b'f', 0),
        };
        Weekday::after_monday(day.parse().unwrap_or(0))
    }

    /// The first and the last day of the weekend. They are the same where it has only one.
    pub fn weekend(&self) -> (Weekday, Weekday) {
        let days = match home(self.tag()) {
            Some(region) => line_with("weekend-", &region)
                .and_then(|days| days.split_once('-'))
                .unwrap_or(("5", "6")),
            None => (self.field(b'f', 1), self.field(b'f', 2)),
        };
        let day = |text: &str, usual| Weekday::after_monday(text.parse().unwrap_or(usual));
        (day(days.0, 5), day(days.1, 6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_follow_the_region() {
        let locale = |tag| Locale::new("f6|5|6\n", tag);
        assert_eq!(locale("en").first_weekday(), Weekday::Sunday);
        assert_eq!(locale("en-DE").first_weekday(), Weekday::Monday);
        assert_eq!(locale("ar-EG").first_weekday(), Weekday::Saturday);
        assert_eq!(locale("en-US-u-fw-mon").first_weekday(), Weekday::Monday);
        assert_eq!(locale("pt-PT-u-rg-brzzzz").first_weekday(), Weekday::Sunday);
        assert_eq!(
            locale("en-US").weekend(),
            (Weekday::Saturday, Weekday::Sunday)
        );
        assert_eq!(
            locale("ar-EG").weekend(),
            (Weekday::Friday, Weekday::Saturday)
        );
        assert_eq!(
            locale("hi-IN").weekend(),
            (Weekday::Sunday, Weekday::Sunday)
        );
        assert_eq!(locale("en").weekend(), (Weekday::Saturday, Weekday::Sunday));
    }

    #[test]
    fn hours_follow_the_region() {
        assert_eq!(has_24_hours("en-KR"), Some(false));
        assert_eq!(has_24_hours("en-JP"), Some(true));
        assert_eq!(has_24_hours("en-GB-u-rg-uszzzz"), Some(false));
        assert_eq!(has_24_hours("en"), None);
    }
}
