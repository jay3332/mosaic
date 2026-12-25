//! Moments, days and times of day as texts, as RFC 3339 has them: `2026-12-25T09:30:00.250Z`.
//!
//! They are written in one way, and read in the ways that services write them.

/// The latest moment, in milliseconds, and the earliest one below zero. A `Date` of JavaScript has the same limits.
pub const LAST_MOMENT: f64 = 8.64e15;
const DAY: i64 = 86_400_000;

/// `2026-12-25T09:30:00.250Z`. What is below a millisecond is left out, moments beyond the limits are the last one there is, and NaN is 1970.
pub fn instant_iso(ms: f64) -> String {
    // NaN becomes 0 here.
    let ms = ms.floor().clamp(-LAST_MOMENT, LAST_MOMENT) as i64;
    let (year, month, day) = date_of(ms.div_euclid(DAY));
    let rest = ms.rem_euclid(DAY);
    let date = date_iso(year, month, day);
    let time = time_iso(
        (rest / 3_600_000) as i32,
        (rest / 60_000 % 60) as i32,
        (rest / 1000 % 60) as i32,
    );
    format!("{date}T{time}.{:03}Z", rest % 1000)
}

/// `2026-12-25`. A year before 0 or after 9999 has a sign and six digits, as in ISO 8601.
pub fn date_iso(year: i32, month: i32, day: i32) -> String {
    let year = match year {
        0..=9999 => format!("{year:04}"),
        _ => {
            let sign = if year < 0 { '-' } else { '+' };
            format!("{sign}{:06}", year.unsigned_abs())
        }
    };
    format!("{year}-{}-{}", two(month), two(day))
}

/// `09:30:00`
pub fn time_iso(hour: i32, minute: i32, second: i32) -> String {
    format!("{}:{}:{}", two(hour), two(minute), two(second))
}

/// Two characters at least. Fields can have any number, and a sign is a character too.
fn two(number: i32) -> String {
    format!("{:0>2}", number.to_string())
}

/// The milliseconds of a moment since 1970.
///
/// It needs a date, a `T` or a space, a time, and how far the clocks are from UTC: `Z`, `+02:00`, `+0200` or `+02`. Seconds may be missing, and
/// have any number of decimals, of which three count. A leap second is the one after it.
pub fn parse_instant(text: &str) -> Option<f64> {
    let mut text = Text(text.as_bytes());
    let day = text.date()?;
    text.one_of(b"Tt ")?;
    let (seconds, ms) = text.time(60)?;
    let sign = match text.one_of(b"Zz+-")? {
        b'+' => 1,
        b'-' => -1,
        _ => 0,
    };
    let mut offset = 0;
    if sign != 0 {
        offset = 60 * text.number(2, 23)?;
        if !text.0.is_empty() {
            _ = text.one_of(b":");
            offset += text.number(2, 59)?;
        }
    }
    let ms = day * DAY + seconds * 1000 + ms - sign * offset * 60_000;
    let is_there = text.0.is_empty() && ms.abs() as f64 <= LAST_MOMENT;
    is_there.then_some(ms as f64)
}

/// The year, the month and the day, from the year -9999 to 9999.
pub fn parse_date(text: &str) -> Option<(i32, i32, i32)> {
    parse_day(text).map(|days| date_of(days.into()))
}

/// The same as days after 1970-01-01.
pub fn parse_day(text: &str) -> Option<i32> {
    let mut text = Text(text.as_bytes());
    let day = text.date()?;
    let is_there =
        text.0.is_empty() && (days_until(-9999, 1, 1)..days_until(10000, 1, 1)).contains(&day);
    is_there.then_some(day as i32)
}

/// The seconds since midnight. Seconds may be missing, and decimals don't count.
pub fn parse_time(text: &str) -> Option<i32> {
    let mut text = Text(text.as_bytes());
    let (seconds, _) = text.time(59)?;
    text.0.is_empty().then_some(seconds as i32)
}

/// What is left to read.
struct Text<'t>(&'t [u8]);

impl Text<'_> {
    fn one_of(&mut self, all: &[u8]) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        all.contains(first).then(|| self.0 = rest)?;
        Some(*first)
    }

    /// Exactly this many digits.
    fn number(&mut self, digits: usize, most: i64) -> Option<i64> {
        let (number, rest) = self.0.split_at_checked(digits)?;
        let mut value = 0;
        for digit in number {
            value = value * 10 + i64::from(digit.is_ascii_digit().then(|| digit - b'0')?);
        }
        self.0 = rest;
        (value <= most).then_some(value)
    }

    /// The days since 1970-01-01.
    fn date(&mut self) -> Option<i64> {
        let year = match self.one_of(b"+-") {
            None => self.number(4, 9999)?,
            // There is no year -000000, ISO 8601 says.
            Some(b'-') => -Some(self.number(6, 999_999)?).filter(|year| *year > 0)?,
            Some(_) => self.number(6, 999_999)?,
        };
        self.one_of(b"-")?;
        let month = self.number(2, 12)?;
        self.one_of(b"-")?;
        let day = self.number(2, 31)?;
        let days = days_until(year, month, day);
        // The 30th of February is a day in March, and month 0 is one of the year before. No clock is a day beyond the last moment.
        let is_there = month > 0
            && days.abs() as f64 * DAY as f64 <= LAST_MOMENT
            && date_of(days) == (year as i32, month as i32, day as i32);
        is_there.then_some(days)
    }

    /// Seconds since midnight and milliseconds.
    fn time(&mut self, last_second: i64) -> Option<(i64, i64)> {
        let hour = self.number(2, 23)?;
        self.one_of(b":")?;
        let minute = self.number(2, 59)?;
        let (mut second, mut ms) = (0, 0);
        if self.one_of(b":").is_some() {
            second = self.number(2, last_second)?;
            if self.one_of(b".").is_some() {
                let digits = self.0.iter().take_while(|b| b.is_ascii_digit()).count();
                let (decimals, rest) = self.0.split_at(digits);
                let first = |i: usize| decimals.get(i).map_or(0, |d| i64::from(d - b'0'));
                ms = first(0) * 100 + first(1) * 10 + first(2);
                (digits > 0).then(|| self.0 = rest)?;
            }
        }
        Some((hour * 3600 + minute * 60 + second, ms))
    }
}

/// The days from 1970-01-01 to a day. Years are counted from March, so that the leap day is the last of one. An era is 400 years.
fn days_until(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let (era, year) = (year.div_euclid(400), year.rem_euclid(400));
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + year * 365 + year / 4 - year / 100 + day_of_year - 719_468
}

fn date_of(days: i64) -> (i32, i32, i32) {
    let shifted = days + 719_468;
    let (era, day) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    (
        year as i32,
        month as i32,
        (day - (153 * shifted + 2) / 5 + 1) as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_as_services_write_them() {
        for (text, iso) in [
            // JavaScript, Go, Python, PostgreSQL in JSON and as a text, .NET, Java, Ruby, GitHub and Stripe's signatures.
            ("2018-02-14T09:30:00.250Z", "2018-02-14T09:30:00.250Z"),
            ("2018-02-14T09:30:00.25+01:00", "2018-02-14T08:30:00.250Z"),
            (
                "2018-02-14T09:30:00.123456+00:00",
                "2018-02-14T09:30:00.123Z",
            ),
            ("2018-02-14 09:30:00.1239+00", "2018-02-14T09:30:00.123Z"),
            ("2018-02-14T09:30:00.1234567Z", "2018-02-14T09:30:00.123Z"),
            ("2018-02-14T09:30Z", "2018-02-14T09:30:00.000Z"),
            ("2018-02-14T09:30:00-0330", "2018-02-14T13:00:00.000Z"),
            ("2018-02-14t09:30:00z", "2018-02-14T09:30:00.000Z"),
            ("2016-12-31T23:59:60Z", "2017-01-01T00:00:00.000Z"),
            ("1969-12-31T23:59:59.999Z", "1969-12-31T23:59:59.999Z"),
            ("0000-02-29T00:00:00Z", "0000-02-29T00:00:00.000Z"),
            ("-000001-12-31T00:00:00Z", "-000001-12-31T00:00:00.000Z"),
            ("+010000-01-01T00:00:00Z", "+010000-01-01T00:00:00.000Z"),
            ("+275760-09-13T00:00:00Z", "+275760-09-13T00:00:00.000Z"),
        ] {
            let ms = parse_instant(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(instant_iso(ms), iso, "{text}");
            assert_eq!(parse_instant(iso), Some(ms));
        }
        for text in [
            "",
            "2018-02-14",
            "2018-02-14T09:30:00",
            "2018-02-14T09:30:00.Z",
            "2018-02-14T24:00:00Z",
            "2018-02-14T09:60:00Z",
            "2018-02-14T09:30:61Z",
            "2018-02-14T09:30:00+24:00",
            "2018-02-14T09:30:00+01:",
            "2018-02-14T09:30:00+01:0",
            "2018-02-14T09:30:00Z ",
            " 2018-02-14T09:30:00Z",
            "2018-02-29T09:30:00Z",
            "2018-13-01T09:30:00Z",
            "2018-00-01T09:30:00Z",
            "2018-01-00T09:30:00Z",
            "18-01-01T09:30:00Z",
            "+275760-09-13T00:00:00.001Z",
            "2018-02-14T9:30:00Z",
            "-000000-01-01T09:30:00Z",
            "+275760-09-14T00:00:00+01:00",
            "２018-02-14T09:30:00Z",
        ] {
            assert_eq!(parse_instant(text), None, "{text}");
        }
        assert_eq!(instant_iso(f64::NAN), "1970-01-01T00:00:00.000Z");
        assert_eq!(instant_iso(f64::INFINITY), "+275760-09-13T00:00:00.000Z");
        assert_eq!(instant_iso(-0.5), "1969-12-31T23:59:59.999Z");
    }

    #[test]
    fn days_and_times() {
        assert_eq!(parse_day("1970-01-02"), Some(1));
        assert_eq!(parse_day("-009999-01-01"), Some(-4_371_587));
        for text in [
            "-010000-12-31",
            "+010000-01-01",
            "2026-2-1",
            "2026-02-30",
            "2026-02-01 ",
        ] {
            assert_eq!(parse_day(text), None, "{text}");
        }
        for days in (-4_371_587..2_932_897).step_by(97) {
            let (year, month, day) = date_of(days);
            assert_eq!(parse_day(&date_iso(year, month, day)), Some(days as i32));
        }
        assert_eq!(date_iso(2026, 13, -5), "2026-13--5");
        assert_eq!(parse_time("09:30"), Some(34_200));
        assert_eq!(parse_time("23:59:59.9"), Some(86_399));
        assert_eq!(parse_time("23:59:60"), None);
        assert_eq!(parse_time("09:30Z"), None);
        assert_eq!(time_iso(9, 5, 0), "09:05:00");
    }
}
