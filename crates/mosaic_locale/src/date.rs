//! Dates and times, alone and from one to another.

use crate::words::Width;
use crate::{Locale, Weekday};

/// A day of the calendar that is used all over the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// `2026`
    pub year: i32,
    /// From 1 to 12.
    pub month: u8,
    /// From 1.
    pub day: u8,
}

impl Date {
    /// The number of days since 1970-01-01.
    pub fn days(self) -> i64 {
        // A year that begins in March has its leap day at the end.
        let year = i64::from(self.year) - i64::from(self.month < 3);
        let month = (i64::from(self.month) + 9) % 12;
        let of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year
            - 719_468
    }

    /// Its day of the week.
    pub fn weekday(self) -> Weekday {
        // 1970 began on a Thursday.
        Weekday::after_monday(self.days() + 3)
    }
}

/// A time of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    /// From 0 to 23.
    pub hour: u8,
    /// From 0 to 59.
    pub minute: u8,
    /// From 0 to 59.
    pub second: u8,
}

/// What is written of a date, and how. The examples are English and German.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateStyle {
    /// 12/24/26, 24.12.26
    Short,
    /// Dec 24, 2026, 24.12.2026
    Medium,
    /// December 24, 2026, 24. Dezember 2026
    Long,
    /// Thursday, December 24, 2026, Donnerstag, 24. Dezember 2026
    Full,
    /// December 24, 24. Dezember
    Day,
    /// Dec 24, 24. Dez.
    DayShort,
    /// Thursday, December 24, Donnerstag, 24. Dezember
    WeekdayAndDay,
    /// Thu, Dec 24, Do., 24. Dez.
    WeekdayAndDayShort,
    /// December 2026, Dezember 2026
    Month,
    /// Dec 2026, Dez. 2026
    MonthShort,
    /// 2026
    Year,
}

impl DateStyle {
    /// All styles, in the order in which tables have their patterns.
    pub const ALL: [DateStyle; 11] = [
        DateStyle::Short,
        DateStyle::Medium,
        DateStyle::Long,
        DateStyle::Full,
        DateStyle::Day,
        DateStyle::DayShort,
        DateStyle::WeekdayAndDay,
        DateStyle::WeekdayAndDayShort,
        DateStyle::Month,
        DateStyle::MonthShort,
        DateStyle::Year,
    ];
}

/// Where the patterns that join a date and a time begin, for the first four styles.
const JOINS: usize = 11;

/// What a pattern is filled with.
#[derive(Clone, Copy, Default)]
struct Moment {
    date: Option<Date>,
    time: Option<Time>,
}

impl Locale<'_> {
    /// A date.
    pub fn date(&self, date: Date, style: DateStyle) -> String {
        self.pattern(
            self.field(b'd', style as usize),
            Moment {
                date: Some(date),
                time: None,
            },
            None,
        )
    }

    /// A time: `6:05 PM`, `18:05`.
    pub fn time(&self, time: Time, with_seconds: bool) -> String {
        let index = 1 + 2 * usize::from(self.has_24_hours()) + usize::from(with_seconds);
        self.pattern(
            self.field(b't', index),
            Moment {
                date: None,
                time: Some(time),
            },
            None,
        )
    }

    /// A date with a time: `December 24, 2026 at 6:05 PM`.
    pub fn moment(&self, date: Date, time: Time, style: DateStyle) -> String {
        // Other styles are as short as the medium one.
        let join = if style as usize <= DateStyle::Full as usize {
            style
        } else {
            DateStyle::Medium
        };
        let join = self.field(b'd', JOINS + join as usize);
        put_two(join, &self.time(time, false), &self.date(date, style))
    }

    /// From one day to another: `Dec 24 – 26, 2026`. What both have in common is there only once, where the language does so.
    /// Days of different years have their year, even in a style without it.
    pub fn dates(&self, first: Date, last: Date, style: DateStyle) -> String {
        let index = style as usize;
        let difference = if first.year != last.year {
            0
        } else if first.month != last.month && index < DateStyle::Year as usize {
            1
        } else if first.day != last.day && index < DateStyle::Month as usize {
            2
        } else {
            return self.date(first, style);
        };
        // The first field stands between two dates. Then there are three for each style with days (other days, other months,
        // other years), two for those with months, and one for years.
        let field = match index {
            0..=7 => index * 3 + 3 - difference,
            8..=9 => 25 + (index - 8) * 2 + 1 - difference,
            _ => 29,
        };
        let pattern = self.field(b'r', field);
        let (first_day, last_day) = (
            Moment {
                date: Some(first),
                time: None,
            },
            Moment {
                date: Some(last),
                time: None,
            },
        );
        if !pattern.is_empty() {
            return self.pattern(pattern, first_day, Some(last_day));
        }
        let style = match style {
            DateStyle::Day if difference == 0 => DateStyle::Long,
            DateStyle::DayShort | DateStyle::WeekdayAndDayShort if difference == 0 => {
                DateStyle::Medium
            }
            DateStyle::WeekdayAndDay if difference == 0 => DateStyle::Full,
            style => style,
        };
        put_two(
            self.field(b'r', 0),
            &self.date(first, style),
            &self.date(last, style),
        )
    }

    /// From one time to another on the same day: `9:00 – 11:30 AM`.
    pub fn times(&self, first: Time, last: Time) -> String {
        if (first.hour, first.minute) == (last.hour, last.minute) {
            return self.time(first, false);
        }
        let index = if self.has_24_hours() {
            2
        } else {
            usize::from(self.part_of_day(first) == self.part_of_day(last))
        };
        let pattern = self.field(b'R', index);
        if pattern.is_empty() {
            return put_two(
                self.field(b'r', 0),
                &self.time(first, false),
                &self.time(last, false),
            );
        }
        self.pattern(
            pattern,
            Moment {
                date: None,
                time: Some(first),
            },
            Some(Moment {
                date: None,
                time: Some(last),
            }),
        )
    }

    /// The name of a day where it stands alone: `Thursday`, `Thu`, `T`.
    pub fn weekday(&self, day: Weekday, width: Width) -> &str {
        match width {
            Width::Long => self.field_or(b'W', b'w', day as usize),
            Width::Short => self.field_or(b'X', b'x', day as usize),
            Width::Narrow => self.field(b'y', day as usize),
        }
    }

    /// The name of a month from 1 to 12 where it stands alone: `December`, `Dec`. There is no narrow one.
    pub fn month(&self, month: u8, width: Width) -> &str {
        let index = usize::from(month.max(1) - 1);
        match width {
            Width::Long => self.field_or(b'M', b'm', index),
            Width::Short | Width::Narrow => self.field_or(b'S', b's', index),
        }
    }

    /// `AM`, or what the language says in the evening if it has more than two parts of the day.
    fn part_of_day(&self, time: Time) -> &str {
        let parts = self.field(b't', 7);
        if parts.is_empty() {
            return self.field(b't', 5 + usize::from(time.hour >= 12));
        }
        let mut found = "";
        for part in parts.split('~') {
            let digits = part.bytes().take_while(u8::is_ascii_digit).count();
            if part[..digits]
                .parse::<u8>()
                .is_ok_and(|hour| hour <= time.hour)
            {
                found = &part[digits..];
            }
        }
        found
    }

    /// Fills a pattern such as `d. MMMM y`. With `then`, whatever begins with a letter that was there already is of that.
    fn pattern(&self, pattern: &str, mut now: Moment, mut then: Option<Moment>) -> String {
        let mut out = String::with_capacity(pattern.len() + 16);
        let mut seen = 0u64;
        let mut rest = pattern;
        while let Some(c) = rest.chars().next() {
            if c == '\'' {
                let text = &rest[1..];
                let end = text.find('\'').unwrap_or(text.len());
                out.push_str(&text[..end]);
                rest = text.get(end + 1..).unwrap_or("");
                continue;
            }
            if !c.is_ascii_alphabetic() {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
            let count = rest.bytes().take_while(|b| *b == c as u8).count();
            rest = &rest[count..];
            // Months and days of the week have a second letter for names that stand alone.
            let letter = match c {
                'L' => 'M',
                'c' => 'E',
                _ => c,
            };
            let bit = 1 << (letter as u8 - b'A');
            if seen & bit != 0
                && let Some(last) = then.take()
            {
                now = last;
            }
            seen |= bit;
            if let Some(date) = now.date {
                self.date_field(&mut out, c, count, date);
            }
            if let Some(time) = now.time {
                self.time_field(&mut out, c, count, time);
            }
        }
        out
    }

    fn date_field(&self, out: &mut String, letter: char, count: usize, date: Date) {
        let (month, day) = (usize::from(date.month.max(1) - 1), date.weekday() as usize);
        match (letter, count) {
            ('y', 2) => self.push_number(out, i64::from(date.year.rem_euclid(100)), 2),
            ('y', _) => self.push_number(out, date.year.into(), 1),
            ('M' | 'L', 1 | 2) => self.push_number(out, date.month.into(), count),
            ('M', 3) => out.push_str(self.field(b's', month)),
            ('M', _) => out.push_str(self.field(b'm', month)),
            ('L', 3) => out.push_str(self.field_or(b'S', b's', month)),
            ('L', _) => out.push_str(self.field_or(b'M', b'm', month)),
            ('d', _) => self.push_number(out, date.day.into(), count),
            ('E', 4) => out.push_str(self.field(b'w', day)),
            ('E', _) => out.push_str(self.field(b'x', day)),
            ('c', 4) => out.push_str(self.field_or(b'W', b'w', day)),
            ('c', _) => out.push_str(self.field_or(b'X', b'x', day)),
            _ => {}
        }
    }

    fn time_field(&self, out: &mut String, letter: char, count: usize, time: Time) {
        let hour = time.hour % 12;
        match letter {
            'H' => self.push_number(out, time.hour.into(), count),
            'h' => self.push_number(out, if hour == 0 { 12 } else { hour.into() }, count),
            // In Japan, noon is 0.
            'K' => self.push_number(out, hour.into(), count),
            'm' => self.push_number(out, time.minute.into(), count),
            's' => self.push_number(out, time.second.into(), count),
            'a' => out.push_str(self.field(b't', 5 + usize::from(time.hour >= 12))),
            'B' => out.push_str(self.part_of_day(time)),
            _ => {}
        }
    }

    fn push_number(&self, out: &mut String, number: i64, digits: usize) {
        let text = number.to_string();
        out.push_str(
            &self.own_digits(["0".repeat(digits.saturating_sub(text.len())), text].concat()),
        );
    }
}

/// Puts two texts in the places of `#` and `@`.
pub(crate) fn put_two(pattern: &str, first: &str, second: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + first.len() + second.len());
    for c in pattern.chars() {
        match c {
            '#' => out.push_str(first),
            '@' => out.push_str(second),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Date = Date {
        year: 2026,
        month: 12,
        day: 24,
    };
    const TABLE: &str = "d'day' d.MM.yy|cccc L y||||||||||@, #|@, #|@ at #|@ at #\nth|h:mm a|K:mm:ss a|HH:mm|HH:mm:ss|AM|PM|0night~6morning~18evening\n\
        mJ|F|M|A|M|J|J|A|S|O|N|December\nwMonday|T|W|Thursday|F|S|S\nWmon|T|W|thu|F|S|S\nr# to @|d – d.M.y||d.M.y – d.M.y\nRh:mm a – h:mm a|h:mm – h:mm a|\n";

    #[test]
    fn days_are_counted() {
        assert_eq!(
            Date {
                year: 1970,
                month: 1,
                day: 1
            }
            .days(),
            0
        );
        assert_eq!(
            Date {
                year: 2000,
                month: 3,
                day: 1
            }
            .days(),
            11017
        );
        assert_eq!(
            Date {
                year: 1600,
                month: 2,
                day: 29
            }
            .days(),
            -135_081
        );
        assert_eq!(DAY.weekday(), Weekday::Thursday);
        assert_eq!(
            Date {
                year: 1,
                month: 1,
                day: 1
            }
            .weekday(),
            Weekday::Monday
        );
    }

    #[test]
    fn patterns_are_filled() {
        let locale = Locale::new(TABLE, "en");
        assert_eq!(locale.date(DAY, DateStyle::Short), "day 24.12.26");
        assert_eq!(locale.date(DAY, DateStyle::Medium), "thu 12 2026");
        let time = |hour, minute| Time {
            hour,
            minute,
            second: 7,
        };
        assert_eq!(locale.time(time(0, 5), false), "12:05 AM");
        assert_eq!(locale.time(time(12, 5), true), "0:05:07 PM");
        assert_eq!(
            Locale::new(TABLE, "en-u-hc-h23").time(time(18, 5), false),
            "18:05"
        );
        assert_eq!(
            locale.moment(DAY, time(18, 5), DateStyle::Short),
            "day 24.12.26, 6:05 PM"
        );
        assert_eq!(
            [time(5, 0), time(6, 0), time(23, 0)].map(|t| locale.part_of_day(t)),
            ["night", "morning", "evening"]
        );
    }

    #[test]
    fn ranges_say_once_what_is_the_same() {
        let locale = Locale::new(TABLE, "en");
        let to = |year, month, day| locale.dates(DAY, Date { year, month, day }, DateStyle::Short);
        assert_eq!(to(2026, 12, 24), "day 24.12.26");
        assert_eq!(to(2026, 12, 26), "24 – 26.12.2026");
        assert_eq!(to(2026, 11, 26), "day 24.12.26 to day 26.11.26");
        assert_eq!(to(2027, 1, 2), "24.12.2026 – 2.1.2027");
        let time = |hour| Time {
            hour,
            minute: 30,
            second: 0,
        };
        assert_eq!(locale.times(time(7), time(9)), "7:30 – 9:30 AM");
        assert_eq!(locale.times(time(9), time(19)), "9:30 AM – 7:30 PM");
        assert_eq!(locale.times(time(9), time(9)), "9:30 AM");
    }
}
