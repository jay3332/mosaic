//! Reads the file of a place: all changes of its clocks until now, and a rule for those that come.

use crate::Date;

/// How many seconds the clocks are ahead of UTC, `at` seconds after 1970 began. `None` if this is no such file.
pub(super) fn offset(bytes: &[u8], at: i64) -> Option<i64> {
    let first = Head::read(bytes)?;
    if first.version == 0 {
        return first.offset(bytes, at, 4);
    }
    // The same follows once more with moments of 64 bits, and after that the rule.
    let bytes = bytes.get(HEAD + first.length(4)..)?;
    let head = Head::read(bytes)?;
    let last = head.count.checked_sub(1);
    let is_after_all = last.is_none_or(|last| head.moment(bytes, last, 8) <= Some(at));
    if is_after_all && let Some(ahead) = rule(bytes, HEAD + head.length(8), at) {
        return Some(ahead);
    }
    head.offset(bytes, at, 8)
}

const HEAD: usize = 44;

/// How much of everything there is.
struct Head {
    version: u8,
    /// Changes of the clocks.
    count: usize,
    kinds: usize,
    letters: usize,
    leaps: usize,
    /// Two lists of bytes at the end.
    flags: usize,
}

impl Head {
    fn read(bytes: &[u8]) -> Option<Self> {
        if !bytes.starts_with(b"TZif") {
            return None;
        }
        let number = |i: usize| Some(whole(bytes.get(20 + i * 4..24 + i * 4)?) as usize);
        Some(Self {
            version: *bytes.get(4)?,
            flags: number(0)? + number(1)?,
            leaps: number(2)?,
            count: number(3)?,
            kinds: number(4)?,
            letters: number(5)?,
        })
    }

    /// Of what follows the head, where a moment has so many bytes.
    fn length(&self, size: usize) -> usize {
        self.count * (size + 1)
            + self.kinds * 6
            + self.letters
            + self.leaps * (size + 4)
            + self.flags
    }

    fn moment(&self, bytes: &[u8], index: usize, size: usize) -> Option<i64> {
        let from = HEAD + index * size;
        Some(whole(bytes.get(from..from + size)?))
    }

    fn offset(&self, bytes: &[u8], at: i64, size: usize) -> Option<i64> {
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = usize::midpoint(low, high);
            if self.moment(bytes, middle, size)? <= at {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let kinds = HEAD + self.count * size;
        // Before the first change, the first kind counts.
        let kind = match low.checked_sub(1) {
            Some(last) => usize::from(*bytes.get(kinds + last)?),
            None => 0,
        };
        let from = kinds + self.count + kind * 6;
        Some(whole(bytes.get(from..from + 4)?))
    }
}

/// A whole number with the largest byte first.
fn whole(bytes: &[u8]) -> i64 {
    let start = match bytes.first() {
        Some(first) if first & 0x80 != 0 => -1,
        _ => 0,
    };
    bytes
        .iter()
        .fold(start, |sum, byte| sum << 8 | i64::from(*byte))
}

/// The file of a place out of the one that Android has for all of them.
#[cfg(not(windows))]
pub(super) fn of_packed<'a>(bytes: &'a [u8], zone: &str) -> Option<&'a [u8]> {
    const ENTRY: usize = 52;
    if !bytes.starts_with(b"tzdata") {
        return None;
    }
    let number = |from: usize| usize::try_from(whole(bytes.get(from..from + 4)?)).ok();
    let (index, data) = (number(12)?, number(16)?);
    let (entries, _) = bytes.get(index..data)?.as_chunks::<ENTRY>();
    let entry = entries.iter().find(|entry| {
        let name = &entry[..40];
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(40);
        &name[..end] == zone.as_bytes()
    })?;
    let (from, length) = (whole(&entry[40..44]), whole(&entry[44..48]));
    let from = data + usize::try_from(from).ok()?;
    bytes.get(from..from + usize::try_from(length).ok()?)
}

/// What the rule at the end of the file says: `CET-1CEST,M3.5.0,M10.5.0/3`.
fn rule(bytes: &[u8], from: usize, at: i64) -> Option<i64> {
    let text = bytes.get(from..)?.strip_prefix(b"\n")?;
    let end = text.iter().position(|byte| *byte == b'\n')?;
    let mut rest = Rest(&text[..end]);
    rest.name()?;
    // These count to the west.
    let usual = -rest.time()?;
    if rest.0.is_empty() {
        return Some(usual);
    }
    rest.name()?;
    let summer = match rest.0.first() {
        Some(b',') => usual + 3600,
        _ => -rest.time()?,
    };
    let (start, stop) = (rest.day()?, rest.day()?);
    let year = year_of((at + usual).div_euclid(86400));
    let (start, stop) = (start.in_year(year) - usual, stop.in_year(year) - summer);
    let is_summer = if start < stop {
        start <= at && at < stop
    } else {
        at < stop || start <= at
    };
    Some(if is_summer { summer } else { usual })
}

fn year_of(days: i64) -> i32 {
    // This is never more than one too far.
    let mut year = (1970 + days.div_euclid(365)) as i32;
    if days >= 0 {
        year -= (days / 365 / 1460) as i32;
    }
    while first_day(year) > days {
        year -= 1;
    }
    while first_day(year + 1) <= days {
        year += 1;
    }
    year
}

fn first_day(year: i32) -> i64 {
    day(year, 1, 1)
}

fn day(year: i32, month: u8, day: u8) -> i64 {
    Date { year, month, day }.days()
}

/// When the clocks change in each year.
struct Change {
    day: Day,
    /// Seconds after midnight, also of another day.
    time: i64,
}

enum Day {
    /// The first, second and so on of a day of the week in a month, or the last with 5. Sunday is 0.
    Week(u8, i64, i64),
    /// From 1, and the 29th of February doesn't count.
    Same(i64),
    /// From 0.
    Count(i64),
}

impl Change {
    /// Seconds since 1970 began, as the clocks there show them.
    fn in_year(&self, year: i32) -> i64 {
        let first = first_day(year);
        let day = match self.day {
            Day::Count(count) => first + count,
            Day::Same(count) => {
                let is_leap = first_day(year + 1) - first == 366;
                first + count - i64::from(!is_leap || count < 60)
            }
            Day::Week(month, week, weekday) => {
                let first = day(year, month, 1);
                let next = match month {
                    12 => first_day(year + 1),
                    _ => day(year, month + 1, 1),
                };
                // 1970 began on a Thursday.
                let found = first + (weekday - (first + 4)).rem_euclid(7) + (week - 1) * 7;
                if found < next { found } else { found - 7 }
            }
        };
        day * 86400 + self.time
    }
}

/// What is left of the rule.
struct Rest<'a>(&'a [u8]);

impl Rest<'_> {
    fn take(&mut self, wanted: u8) -> bool {
        let is_there = self.0.first() == Some(&wanted);
        if is_there {
            self.0 = &self.0[1..];
        }
        is_there
    }

    /// `CET`, or `<+0330>` with other signs than letters.
    fn name(&mut self) -> Option<()> {
        let length = match self.0.first()? {
            b'<' => self.0.iter().position(|byte| *byte == b'>')? + 1,
            _ => {
                let mut letters = self.0.iter();
                letters
                    .position(|byte| !byte.is_ascii_alphabetic())
                    .unwrap_or(self.0.len())
            }
        };
        self.0 = &self.0[length..];
        (length > 0).then_some(())
    }

    fn number(&mut self) -> Option<i64> {
        let mut digits = self.0.iter();
        let length = digits
            .position(|byte| !byte.is_ascii_digit())
            .unwrap_or(self.0.len());
        let (digits, rest) = self.0.split_at(length);
        self.0 = rest;
        std::str::from_utf8(digits).ok()?.parse().ok()
    }

    /// `-3:30:00`, in seconds.
    fn time(&mut self) -> Option<i64> {
        let sign = if self.take(b'-') { -1 } else { 1 };
        self.take(b'+');
        let mut seconds = self.number()? * 3600;
        for size in [60, 1] {
            if self.take(b':') {
                seconds += self.number()? * size;
            }
        }
        Some(sign * seconds)
    }

    /// `,M3.5.0/2`, `,J60` or `,59`.
    fn day(&mut self) -> Option<Change> {
        if !self.take(b',') {
            return None;
        }
        let day = if self.take(b'M') {
            let month = u8::try_from(self.number()?).ok();
            let month = month.filter(|month| (1..=12).contains(month))?;
            self.take(b'.');
            let week = self.number()?;
            self.take(b'.');
            Day::Week(month, week, self.number()?)
        } else if self.take(b'J') {
            Day::Same(self.number()?)
        } else {
            Day::Count(self.number()?)
        };
        let time = if self.take(b'/') { self.time()? } else { 7200 };
        Some(Change { day, time })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(date: (i32, u8, u8), hour: i64) -> i64 {
        day(date.0, date.1, date.2) * 86400 + hour * 3600
    }

    fn ruled(text: &str, at: i64) -> i64 {
        rule(format!("\n{text}\n").as_bytes(), 0, at).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn summer_begins_and_ends() {
        let vienna = "CET-1CEST,M3.5.0,M10.5.0/3";
        for (date, hour, ahead) in [
            ((2026, 1, 1), 0, 1),
            ((2026, 3, 29), 0, 1),
            ((2026, 3, 29), 1, 2),
            ((2026, 10, 25), 0, 2),
            ((2026, 10, 25), 1, 1),
            ((2027, 12, 31), 23, 1),
        ] {
            assert_eq!(ruled(vienna, at(date, hour)), ahead * 3600, "{date:?}");
        }
        let sydney = "AEST-10AEDT,M10.1.0,M4.1.0/3";
        assert_eq!(ruled(sydney, at((2026, 1, 1), 0)), 11 * 3600);
        assert_eq!(ruled(sydney, at((2026, 4, 4), 16)), 10 * 3600);
        assert_eq!(ruled(sydney, at((2026, 12, 31), 20)), 11 * 3600);
    }

    #[test]
    fn other_rules() {
        assert_eq!(ruled("<+0330>-3:30", 0), 12600);
        assert_eq!(ruled("UTC0", 0), 0);
        // In Dublin, winter is what differs from the usual time.
        let dublin = "IST-1GMT0,M10.5.0,M3.5.0/1";
        assert_eq!(ruled(dublin, at((2026, 1, 1), 0)), 0);
        assert_eq!(ruled(dublin, at((2026, 7, 1), 0)), 3600);
        // In Greenland the clocks change on the day before.
        let nuuk = "<-02>2<-01>,M3.5.0/-1,M10.5.0/0";
        assert_eq!(ruled(nuuk, at((2026, 3, 29), 0)), -7200);
        assert_eq!(ruled(nuuk, at((2026, 3, 29), 1)), -3600);
        assert_eq!(ruled("AAA3BBB,J60,J300", at((2024, 3, 1), 4)), -10800);
        assert_eq!(ruled("AAA3BBB,J60,J300", at((2024, 3, 1), 5)), -7200);
        assert_eq!(ruled("AAA3BBB,59/2,300", at((2025, 3, 1), 5)), -7200);
    }

    #[test]
    fn years() {
        for year in [-9999, -1, 0, 1600, 1900, 1969, 1970, 2000, 2026, 2400, 9999] {
            assert_eq!(year_of(first_day(year)), year);
            assert_eq!(year_of(first_day(year) - 1), year - 1);
        }
    }

    #[test]
    fn small_tables() {
        // Two kinds, and a change at 100.
        let head = |version: u8, count: u8, kinds: u8| {
            let mut bytes = b"TZif".to_vec();
            bytes.push(version);
            bytes.extend([0; 15 + 12]);
            bytes.extend([0, 0, 0, count, 0, 0, 0, kinds, 0, 0, 0, 0]);
            bytes
        };
        let kinds = [0, 0, 0, 60, 0, 0, 255, 255, 255, 196, 1, 0];
        let mut old = head(0, 1, 2);
        old.extend([0, 0, 0, 100, 1]);
        old.extend(kinds);
        assert_eq!(offset(&old, 99), Some(60));
        assert_eq!(offset(&old, 100), Some(-60));
        let mut new = head(b'2', 0, 0);
        new.extend(head(b'2', 1, 2));
        new.extend([0, 0, 0, 0, 0, 0, 0, 100, 1]);
        new.extend(kinds);
        let mut ruled = new.clone();
        new.extend(b"\n\n");
        ruled.extend(b"\nABC1\n");
        assert_eq!(offset(&new, 100), Some(-60));
        assert_eq!(offset(&ruled, 99), Some(60));
        assert_eq!(offset(&ruled, 100), Some(-3600));
        for end in 0..ruled.len() {
            let _ = offset(&ruled[..end], 100);
        }
        assert_eq!(offset(b"no table", 0), None);
    }
}
