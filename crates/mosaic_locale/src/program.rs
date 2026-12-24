//! The languages of a program while it runs, and what its standard library calls.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use crate::table::base;
use crate::{Date, DateStyle, Join, Locale, Time, Weekday, Width, choose, fixed, shorten};

/// How many locales stay ready. Most programs show one at a time, and a page about languages several.
const READY: usize = 8;

/// The languages that a program has. Its functions say the tag of a locale with every call, and get the same one again.
pub struct Languages {
    rules: Cow<'static, str>,
    /// Their tags and tables. The first is the program's own.
    tables: Vec<(Cow<'static, str>, &'static str)>,
    /// Those that were used last, by the tags that were asked for.
    ready: RefCell<Vec<(String, Rc<Locale<'static>>)>>,
}

impl Languages {
    /// `rules` are those for the languages, with lines for their names if [`Languages::name`] is called. A program without a table has
    /// texts without marks and names.
    pub fn new(
        rules: impl Into<Cow<'static, str>>,
        tables: Vec<(Cow<'static, str>, &'static str)>,
    ) -> Languages {
        Languages {
            rules: rules.into(),
            tables,
            ready: RefCell::default(),
        }
    }

    /// Takes one text with rules and tables apart, as `data::Packed` writes it.
    pub fn read(text: &'static str) -> Languages {
        let start = |text: &str| {
            let begins = text.starts_with('=').then_some(0);
            begins.or_else(|| text.find("\n=").map(|at| at + 1))
        };
        let (rules, mut rest) = text.split_at(start(text).unwrap_or(text.len()));
        let mut tables = Vec::new();
        while let Some((tag, table)) = rest.strip_prefix('=').and_then(|r| r.split_once('\n')) {
            let (table, next) = table.split_at(start(table).unwrap_or(table.len()));
            tables.push((tag.into(), table));
            rest = next;
        }
        Languages::new(rules, tables)
    }

    /// The tag of the nearest locale that the program has, for languages in the order of somebody's preference.
    pub fn choose(&self, wanted: &[&str]) -> String {
        self.nearest(wanted).0
    }

    fn nearest(&self, wanted: &[&str]) -> (String, &'static str) {
        let tags: Vec<&str> = self.tables.iter().map(|(tag, _)| &**tag).collect();
        let choice = choose(&self.rules, &tags, wanted);
        let table = self.tables.get(choice.index).map_or("", |(_, table)| table);
        (choice.tag, table)
    }

    /// The locale for a tag, or for what is nearest to it.
    pub fn locale(&self, tag: &str) -> Rc<Locale<'static>> {
        let mut ready = self.ready.borrow_mut();
        if let Some(at) = ready.iter().position(|(asked, _)| asked == tag) {
            // The one that is used most stays in front, where it is found first.
            ready[..=at].rotate_right(1);
            return ready[0].1.clone();
        }
        let (nearest, table) = self.nearest(&[tag]);
        let locale = Rc::new(Locale::new(table, &nearest));
        ready.truncate(READY - 1);
        ready.insert(0, (tag.into(), locale.clone()));
        locale
    }

    /// What a language is called by those who speak it, with its region if there is a name for both. The tag itself if there is none.
    pub fn name(&self, tag: &str) -> String {
        let tag = self.nearest(&[tag]).0;
        let tag = tag.split_once("-u-").map_or(&*tag, |(tag, _)| tag);
        let named = |tag: &str| {
            let mut lines = self.rules.lines();
            lines.find_map(|line| {
                line.strip_prefix("name ")?
                    .strip_prefix(tag)?
                    .strip_prefix(' ')
            })
        };
        named(tag)
            .or_else(|| named(base(tag)))
            .unwrap_or(tag)
            .into()
    }
}

/// Functions of the standard library, under the names that they have there. A width is 0 for long, 1 for short and 2 for narrow, a
/// style counts as [`DateStyle`] does, and a day of the week from Monday. The tag of the locale comes last.
#[expect(
    missing_docs,
    reason = "std/core/locale.mos and dates.mos say what they do"
)]
impl Languages {
    pub fn number_text(&self, number: &str, tag: &str) -> String {
        self.locale(tag).number(number)
    }

    pub fn percent_text(&self, part: &str, tag: &str) -> String {
        self.locale(tag).percent(part)
    }

    pub fn compact_text(&self, number: &str, tag: &str) -> String {
        self.locale(tag).compact(number)
    }

    pub fn money_text(&self, number: &str, currency: &str, tag: &str) -> String {
        self.locale(tag).money(number, currency)
    }

    pub fn unit_text(&self, number: &str, unit: &str, width: i32, tag: &str) -> String {
        self.locale(tag).unit(number, unit, self::width(width))
    }

    pub fn duration_text(&self, ms: f64, units: i32, width: i32, tag: &str) -> String {
        let units = usize::try_from(units).unwrap_or(0);
        (self.locale(tag)).duration(whole(ms.round()), units, self::width(width))
    }

    pub fn list_text(&self, items: &[&str], is_or: bool, tag: &str) -> String {
        let join = if is_or { Join::Or } else { Join::And };
        self.locale(tag).listed(items, join)
    }

    pub fn read_number(&self, text: &str, tag: &str) -> Option<String> {
        self.locale(tag).read_number(text)
    }

    pub fn locale_tag(&self, wanted: &str) -> String {
        self.choose(&[wanted])
    }

    pub fn locale_name(&self, tag: &str) -> String {
        self.name(tag)
    }

    pub fn locale_right_to_left(&self, tag: &str) -> bool {
        self.locale(tag).is_right_to_left()
    }

    pub fn locale_has_24_hours(&self, tag: &str) -> bool {
        self.locale(tag).has_24_hours()
    }

    pub fn locale_first_weekday(&self, tag: &str) -> i32 {
        self.locale(tag).first_weekday() as i32
    }

    pub fn locale_is_weekend(&self, day: i32, tag: &str) -> bool {
        let (first, last) = self.locale(tag).weekend();
        // It can begin on Sunday and end on Monday.
        (i64::from(day) - first as i64).rem_euclid(7) <= (last as i64 - first as i64).rem_euclid(7)
    }

    pub fn date_text(&self, year: i32, month: i32, day: i32, style: i32, tag: &str) -> String {
        self.locale(tag)
            .date(date(year, month, day), self::style(style))
    }

    #[expect(clippy::too_many_arguments, reason = "two dates have six parts")]
    pub fn dates_text(
        &self,
        year: i32,
        month: i32,
        day: i32,
        to_year: i32,
        to_month: i32,
        to_day: i32,
        style: i32,
        tag: &str,
    ) -> String {
        let (first, last) = (date(year, month, day), date(to_year, to_month, to_day));
        self.locale(tag).dates(first, last, self::style(style))
    }

    pub fn time_text(
        &self,
        hour: i32,
        minute: i32,
        second: i32,
        seconds: bool,
        tag: &str,
    ) -> String {
        self.locale(tag).time(time(hour, minute, second), seconds)
    }

    pub fn times_text(
        &self,
        hour: i32,
        minute: i32,
        to_hour: i32,
        to_minute: i32,
        tag: &str,
    ) -> String {
        self.locale(tag)
            .times(time(hour, minute, 0), time(to_hour, to_minute, 0))
    }

    #[expect(clippy::too_many_arguments, reason = "a moment has five parts")]
    pub fn moment_text(
        &self,
        year: i32,
        month: i32,
        day: i32,
        hour: i32,
        minute: i32,
        style: i32,
        tag: &str,
    ) -> String {
        let (day, time) = (date(year, month, day), time(hour, minute, 0));
        self.locale(tag).moment(day, time, self::style(style))
    }

    pub fn weekday_text(&self, day: i32, width: i32, tag: &str) -> String {
        let day = Weekday::after_monday(day.into());
        self.locale(tag).weekday(day, self::width(width)).into()
    }

    pub fn month_text(&self, month: i32, width: i32, tag: &str) -> String {
        let month = month.clamp(1, 12) as u8;
        self.locale(tag).month(month, self::width(width)).into()
    }

    #[expect(clippy::too_many_arguments, reason = "two dates have six parts")]
    pub fn ago_text(
        &self,
        seconds: f64,
        year: i32,
        month: i32,
        day: i32,
        now_year: i32,
        now_month: i32,
        now_day: i32,
        width: i32,
        tag: &str,
    ) -> String {
        let (then, now) = (date(year, month, day), date(now_year, now_month, now_day));
        (self.locale(tag)).ago(whole(seconds), then, now, self::width(width))
    }

    #[expect(clippy::too_many_arguments, reason = "two dates have six parts")]
    pub fn days_ago_text(
        &self,
        year: i32,
        month: i32,
        day: i32,
        now_year: i32,
        now_month: i32,
        now_day: i32,
        width: i32,
        tag: &str,
    ) -> String {
        let (then, now) = (date(year, month, day), date(now_year, now_month, now_day));
        self.locale(tag).days_ago(then, now, self::width(width))
    }
}

/// `decimal` of the standard library: a number as decimal text with at most so many digits after the point.
pub fn decimal(value: f64, digits: i32) -> String {
    shorten(&fixed(value, digits.clamp(0, 100) as usize)).into()
}

fn width(number: i32) -> Width {
    match number {
        0 => Width::Long,
        1 => Width::Short,
        _ => Width::Narrow,
    }
}

fn style(number: i32) -> DateStyle {
    let style = usize::try_from(number).ok();
    let style = style.and_then(|style| DateStyle::ALL.get(style));
    style.copied().unwrap_or(DateStyle::Medium)
}

/// A day that nobody has checked. One that is in no month still has names for everything.
fn date(year: i32, month: i32, day: i32) -> Date {
    Date {
        year,
        month: month.clamp(1, 12) as u8,
        day: day.clamp(1, 31) as u8,
    }
}

fn time(hour: i32, minute: i32, second: i32) -> Time {
    Time {
        hour: hour.clamp(0, 23) as u8,
        minute: minute.clamp(0, 59) as u8,
        second: second.clamp(0, 59) as u8,
    }
}

/// Without what is behind the point, and only as large as a number in a browser can be exactly.
fn whole(value: f64) -> i64 {
    const MOST: f64 = 9_007_199_254_740_991.0;
    value.clamp(-MOST, MOST) as i64
}

#[cfg(test)]
mod tests {
    use super::decimal;
    use crate::data;

    #[test]
    fn a_locale_is_the_nearest_one() {
        let languages = data::whole(&["en", "de", "zh-Hant"]);
        let tag = |tag: &str| languages.locale(tag).tag().to_string();
        assert_eq!(tag("de-AT"), "de-AT");
        assert_eq!(tag("de"), "de");
        assert_eq!(tag("zh-TW"), "zh-Hant-TW");
        assert_eq!(tag("fr-CH"), "en-CH");
        assert_eq!(tag("no language"), "en");
        assert_eq!(languages.locale("de-AT").number("1234.5"), "1\u{a0}234,5");
        assert_eq!(languages.locale("de").number("1234.5"), "1.234,5");
        assert_eq!(languages.choose(&["fr-CH", "de-CH"]), "de-CH");
        // Portuguese for somebody in France has the numbers of Portugal and the weeks of France, and so it stays.
        let languages = data::whole(&["pt-PT"]);
        let near = languages.choose(&["fr-FR", "pt"]);
        assert_eq!(near, "pt-PT-u-rg-frzzzz");
        assert_eq!(languages.locale(&near).tag(), near);
    }

    #[test]
    fn it_is_only_made_once() {
        let languages = data::whole(&["en"]);
        let (first, second) = (languages.locale("en"), languages.locale("en-GB"));
        assert!(std::rc::Rc::ptr_eq(&first, &languages.locale("en")));
        for region in ["AU", "CA", "IE", "IN", "NZ", "SG", "ZA"] {
            languages.locale(&["en-", region].concat());
            languages.locale("en-GB");
        }
        assert!(std::rc::Rc::ptr_eq(&second, &languages.locale("en-GB")));
        assert_eq!(languages.ready.borrow().len(), super::READY);
    }

    #[test]
    fn functions_take_plain_numbers() {
        let l = data::whole(&["en", "de", "ar"]);
        assert_eq!(l.date_text(2026, 12, 24, 0, "en"), "12/24/26");
        assert_eq!(l.date_text(2026, 13, 40, 1, "en"), "Dec 31, 2026");
        assert_eq!(
            l.moment_text(2026, 12, 24, 18, 5, 1, "de"),
            "24.12.2026, 18:05"
        );
        assert_eq!(l.duration_text(1.5 * 3.6e6, 2, 1, "en"), "1 hr, 30 min");
        assert_eq!(l.duration_text(f64::NAN, 2, 2, "en"), "0s");
        assert_eq!(
            l.ago_text(-7200.9, 2026, 12, 24, 2026, 12, 24, 0, "en"),
            "2 hours ago"
        );
        assert_eq!(l.list_text(&["A", "B"], true, "de"), "A oder B");
        assert_eq!(l.weekday_text(6, 1, "de"), "So");
        assert_eq!(l.month_text(3, 0, "de"), "März");
        let free = |tag: &str| {
            (0..7)
                .filter(|day| l.locale_is_weekend(*day, tag))
                .collect()
        };
        let days: [Vec<i32>; 2] = ["de", "ar-EG"].map(free);
        assert_eq!(days, [[5, 6], [4, 5]]);
        assert_eq!(
            (
                l.locale_first_weekday("en"),
                l.locale_first_weekday("en-GB")
            ),
            (6, 0)
        );
        assert_eq!(
            [decimal(2.5, 3), decimal(-0.0004, 3), decimal(2.0, 0)],
            ["2.5", "0", "2"]
        );
        assert_eq!(l.unit_text("3", "km", 0, "en"), "3 kilometers");
    }

    #[test]
    fn languages_have_names() {
        let languages = data::whole(&["en", "de", "fr", "zh-Hant"]);
        let name = |tag: &str| languages.name(tag);
        assert_eq!(name("fr"), "Français");
        assert_eq!(name("fr-BE"), "Français (Belgique)");
        assert_eq!(name("fr-BE-u-hc-h12"), "Français (Belgique)");
        assert_eq!(name("zh-Hant-HK"), "繁體中文 (中國香港特別行政區)");
        // There is no name for French in Japan.
        assert_eq!(name("fr-JP"), "Français");
    }

    #[test]
    fn asking_again_gives_the_same() {
        let all: Vec<&str> = data::languages().collect();
        let languages = data::whole(&all);
        for language in &all {
            assert_eq!(languages.choose(&[language]), *language);
            for region in data::regions(language) {
                let tag = languages.choose(&[&[language, "-", region].concat()]);
                assert_eq!(languages.choose(&[&tag]), tag);
            }
        }
        // Nor in a program that hasn't this language.
        let languages = data::whole(&["de", "pt-PT"]);
        for tag in [
            "fr-CH",
            "ja-JP-u-hc-h12",
            "pt-BR",
            "pt-FR",
            "en",
            "pt-PT-u-rg-frzzzz",
            "de-LI-u-fw-sun",
        ] {
            let near = languages.choose(&[tag]);
            assert_eq!(languages.choose(&[&near]), near, "{tag}");
        }
    }
}
