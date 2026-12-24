//! "3 days ago", durations, units and lists.

use crate::date::put_two;
use crate::{Date, Locale};

/// How much room a text may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Width {
    /// 2 hours, 5 minutes
    Long,
    /// 2 hr, 5 min
    Short,
    /// 2h 5m
    Narrow,
}

/// What stands before the last item of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Join {
    /// A, B, and C
    And,
    /// A, B, or C
    Or,
}

/// A unit for "3 days ago" and "in 3 days".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs)]
pub enum TimeUnit {
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Locale<'_> {
    /// How long ago something was, or how soon it will be. `seconds` is negative for the past. The days are those of the
    /// calendar where the person is: 23 hours ago can be yesterday or the day before.
    pub fn ago(&self, seconds: i64, then: Date, now: Date, width: Width) -> String {
        let minutes = seconds.abs() / 60;
        let sign = if seconds < 0 { -1 } else { 1 };
        match minutes {
            0 => self.ago_field(width, 0).into(),
            1..60 => self.ago_in(sign * minutes, TimeUnit::Minute, width),
            // An evening is "3 hours ago" also when midnight was in between.
            60..720 => self.ago_in(sign * (minutes / 60), TimeUnit::Hour, width),
            _ if then == now => self.ago_in(sign * (minutes / 60), TimeUnit::Hour, width),
            _ => self.days_ago(then, now, width),
        }
    }

    /// The same for days without a time: `today`, `yesterday`, `in 3 days`, `2 weeks ago`.
    pub fn days_ago(&self, then: Date, now: Date, width: Width) -> String {
        let days = then.days() - now.days();
        let sign = days.signum();
        if days.abs() <= 2 {
            let name = self.ago_field(width, (3 + days) as usize);
            if !name.is_empty() {
                return name.into();
            }
        }
        // A month is over when its day comes again.
        let (first, last) = if days < 0 { (then, now) } else { (now, then) };
        let months = (i64::from(last.year) - i64::from(first.year)) * 12 + i64::from(last.month)
            - i64::from(first.month)
            - i64::from(last.day < first.day);
        if months >= 12 {
            self.ago_in(sign * (months / 12), TimeUnit::Year, width)
        } else if months >= 1 {
            self.ago_in(sign * months, TimeUnit::Month, width)
        } else if days.abs() >= 7 {
            self.ago_in(sign * (days.abs() / 7), TimeUnit::Week, width)
        } else {
            self.ago_in(days, TimeUnit::Day, width)
        }
    }

    /// `3 hours ago` for -3, `in 3 hours` for 3.
    pub fn ago_in(&self, amount: i64, unit: TimeUnit, width: Width) -> String {
        let forms = self.ago_field(width, 6 + 2 * unit as usize + usize::from(amount > 0));
        let number = amount.unsigned_abs().to_string();
        self.choose_form(forms, &number, 0)
            .replacen('#', &self.number(&number), 1)
    }

    fn ago_field(&self, width: Width, index: usize) -> &str {
        self.field(if width == Width::Long { b'a' } else { b'A' }, index)
    }

    /// How long something takes, with at most so many units: `2 hr, 5 min`. The last one is rounded. Below ten seconds there is a
    /// digit after the point, and below one there are milliseconds.
    pub fn duration(&self, milliseconds: i64, units: usize, width: Width) -> String {
        const SECONDS: [u64; 4] = [86_400, 3_600, 60, 1];
        let part = [b'h', b'H', b'J'][width as usize];
        let (negative, length) = (milliseconds < 0, milliseconds.unsigned_abs());
        let mut texts = Vec::new();
        let mut add = |unit: usize, number: &str| {
            let sign = if negative && texts.is_empty() {
                self.field(b'n', 2)
            } else {
                ""
            };
            let forms = self.field(part, 4 + unit);
            let text = self
                .choose_form(forms, number, 0)
                .replacen('#', &self.number(number), 1);
            texts.push([sign, &text].concat());
        };
        if length > 0 && length < 1000 {
            add(4, &length.to_string());
        } else if length < 9_950 && !length.is_multiple_of(1000) {
            let tenths = (length + 50) / 100;
            let number = [(tenths / 10).to_string(), (tenths % 10).to_string()].join(".");
            add(3, number.trim_end_matches(".0"));
        } else {
            let mut seconds = (length + 500) / 1000;
            // Rounding can reach the next unit: 59 minutes and 59 seconds are an hour, if there is only one unit.
            let first = loop {
                let first = SECONDS
                    .iter()
                    .position(|unit| seconds >= *unit)
                    .unwrap_or(3);
                let last = SECONDS[(first + units.max(1) - 1).min(3)];
                let rounded = (seconds + last / 2) / last * last;
                if rounded == seconds {
                    break first;
                }
                seconds = rounded;
            };
            for (i, unit) in SECONDS.iter().enumerate().skip(first) {
                let count = seconds / unit;
                seconds %= unit;
                if count > 0 || (i == first && length == 0) {
                    add(i, &count.to_string());
                }
            }
        }
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.join(&texts, part, 0)
    }

    /// A number with a unit: `80 km/h`. The names of units are those of the table, such as `kmh`. It says nothing about a unit
    /// that the table doesn't have.
    pub fn unit(&self, number: &str, unit: &str, width: Width) -> String {
        let forms = self
            .named(if width == Width::Long { b'U' } else { b'u' }, unit)
            .unwrap_or("#");
        let (negative, digits) = match number.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, number),
        };
        // -5 °C has its minus at the number, wherever that stands.
        let written = self.number(if negative { number } else { digits });
        self.choose_form(forms, digits, 0)
            .replacen('#', &written, 1)
    }

    /// A list in a sentence: `A, B, and C`.
    pub fn listed(&self, items: &[&str], join: Join) -> String {
        self.join(items, b'l', if join == Join::And { 0 } else { 4 })
    }

    /// Joins with four fields: between two, after the first, in the middle, and before the last.
    fn join(&self, items: &[&str], part: u8, at: usize) -> String {
        let (last, before) = match items {
            [] => return String::new(),
            [one] => return (*one).into(),
            [before @ .., last] => (*last, before),
        };
        let mut out = before[0].to_string();
        for (i, item) in before.iter().enumerate().skip(1) {
            out = self.join_two(
                &out,
                item,
                self.field(part, at + if i == 1 { 1 } else { 2 }),
            );
        }
        let text = self.field(part, at + if before.len() == 1 { 0 } else { 3 });
        let changed = if part == b'l' {
            self.join_that_sounds(text, last)
        } else {
            None
        };
        self.join_two(&out, last, changed.as_deref().unwrap_or(text))
    }

    fn join_two(&self, first: &str, second: &str, between: &str) -> String {
        if between.contains('@') {
            put_two(&["#", between].concat(), first, second)
        } else {
            [first, between, second].concat()
        }
    }

    /// In Spanish, "y" and "o" change before a word that begins with the same sound, and in Hebrew "and" has a hyphen before
    /// other letters.
    fn join_that_sounds(&self, between: &str, next: &str) -> Option<String> {
        let language = self.tag().split('-').next().unwrap_or("");
        let start = next.to_lowercase();
        let changed = match (language, between.trim_end()) {
            ("es", text) if text.ends_with(" y") => {
                let hi = start
                    .strip_prefix("hi")
                    .is_some_and(|rest| !rest.starts_with(['a', 'e']));
                (start.starts_with('i') || hi).then(|| between.replacen(" y ", " e ", 1))
            }
            ("es", text) if text.ends_with(" o") => {
                let eleven = start
                    .strip_prefix("11")
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
                (start.starts_with(['o', '8']) || start.starts_with("ho") || eleven)
                    .then(|| between.replacen(" o ", " u ", 1))
            }
            ("he", text) if text.ends_with('ו') => {
                let hebrew = start.starts_with(|c| {
                    ('\u{591}'..='\u{5f4}').contains(&c) || ('\u{fb1d}'..='\u{fb4f}').contains(&c)
                });
                (!hebrew && !start.is_empty()).then(|| [between, "-"].concat())
            }
            _ => None,
        };
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "po:i=1&v=0\nn.|,|-|%||||#%\n\
        anow||yesterday|today|tomorrow||# minute ago~# minutes ago|in # minute~in # minutes|# hour ago~# hours ago|in # hour~in # hours|# day ago~# days ago|in # day~in # days|# week ago~# weeks ago|in # week~in # weeks|# month ago~# months ago|in # month~in # months|# year ago~# years ago|in # year~in # years\n\
        l and |, |, |, and | or |, |, |, or \n\
        H, |, |, |, |# day~# days|# hr|# min|# sec|# ms\n\
        ukm=# km|c=#°C\n";

    fn day(month: u8, day: u8) -> Date {
        Date {
            year: 2026,
            month,
            day,
        }
    }

    #[test]
    fn the_past_is_told_as_people_do() {
        let locale = Locale::new(TABLE, "en");
        let now = day(12, 24);
        let ago = |seconds, then| locale.ago(seconds, then, now, Width::Long);
        assert_eq!(ago(-59, now), "now");
        assert_eq!(ago(-60, now), "1 minute ago");
        assert_eq!(ago(59 * 60, now), "in 59 minutes");
        assert_eq!(ago(-3 * 3600, day(12, 23)), "3 hours ago");
        assert_eq!(ago(-13 * 3600, now), "13 hours ago");
        assert_eq!(ago(-13 * 3600, day(12, 23)), "yesterday");
        assert_eq!(ago(-47 * 3600, day(12, 22)), "2 days ago");
        let days = |then| locale.days_ago(then, now, Width::Long);
        assert_eq!(
            [days(now), days(day(12, 25)), days(day(12, 30))],
            ["today", "tomorrow", "in 6 days"]
        );
        assert_eq!(
            [days(day(12, 17)), days(day(11, 25)), days(day(11, 24))],
            ["1 week ago", "4 weeks ago", "1 month ago"]
        );
        assert_eq!(days(day(1, 1)), "11 months ago");
        assert_eq!(
            days(Date {
                year: 2025,
                month: 12,
                day: 24
            }),
            "1 year ago"
        );
        assert_eq!(
            days(Date {
                year: 2029,
                month: 12,
                day: 23
            }),
            "in 2 years"
        );
    }

    #[test]
    fn durations_have_a_few_units() {
        let locale = Locale::new(TABLE, "en");
        let text = |ms, units| locale.duration(ms, units, Width::Short);
        assert_eq!(
            [
                text(0, 2),
                text(5, 2),
                text(1500, 2),
                text(9_949, 2),
                text(9_950, 2)
            ],
            ["0 sec", "5 ms", "1.5 sec", "9.9 sec", "10 sec"]
        );
        assert_eq!(text(7_500_000, 2), "2 hr, 5 min");
        assert_eq!(text(7_503_000, 2), "2 hr, 5 min");
        assert_eq!(text(7_503_000, 4), "2 hr, 5 min, 3 sec");
        assert_eq!(text(3_599_600, 1), "1 hr");
        assert_eq!(text(3_599_000, 2), "59 min, 59 sec");
        assert_eq!(text(86_399_000, 2), "1 day");
        assert_eq!(text(-172_800_000, 2), "-2 days");
    }

    #[test]
    fn units_have_numbers() {
        let locale = Locale::new(TABLE, "en");
        assert_eq!(locale.unit("1234.5", "km", Width::Short), "1,234.5 km");
        assert_eq!(locale.unit("-5", "c", Width::Short), "-5°C");
    }

    #[test]
    fn lists_are_joined() {
        let locale = Locale::new(TABLE, "en");
        let listed = |items: &[&str]| locale.listed(items, Join::And);
        assert_eq!(
            [listed(&[]), listed(&["A"]), listed(&["A", "B"])],
            ["", "A", "A and B"]
        );
        assert_eq!(listed(&["A", "B", "C", "D"]), "A, B, C, and D");
        assert_eq!(locale.listed(&["A", "B", "C"], Join::Or), "A, B, or C");
        let es = Locale::new("l y |, |, | y | o |, |, | o \n", "es-MX");
        assert_eq!(es.listed(&["padre", "hijo"], Join::And), "padre e hijo");
        assert_eq!(es.listed(&["agua", "hielo"], Join::And), "agua y hielo");
        assert_eq!(es.listed(&["siete", "ocho"], Join::Or), "siete u ocho");
        let he = Locale::new("l ו|, |, | ו\n", "he");
        assert_eq!(he.listed(&["א", "ב"], Join::And), "א וב");
        assert_eq!(he.listed(&["א", "Mosaic"], Join::And), "א ו-Mosaic");
        let mi = Locale::new("l me @ hoki\n", "mi");
        assert_eq!(mi.listed(&["A", "B"], Join::And), "A me B hoki");
    }
}
