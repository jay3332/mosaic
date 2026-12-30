//! What is around a program: how large its window is, what the person prefers, and what stands in for services.

use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;

use super::Steps;
use crate::answer::Failure;

/// What is around a program on a [`Stage`](super::Stage).
///
/// Whatever isn't said is always the same, so two stages with the same surroundings show the same.
///
/// ```
/// use mosaic_tools::stage::Surroundings;
///
/// let around = Surroundings { dark: true, ..Surroundings::default() };
/// assert_eq!(around.language, "en-US");
/// // As commands and agents write it, where one line can stand for several.
/// let all = Surroundings::read([("size", "390,1280x800"), ("dark", "both")])?;
/// assert_eq!(all.len(), 4);
/// # Ok::<_, mosaic_tools::Failure>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Surroundings {
    /// Properties of the component by name, as `json.decode` reads their types. The others get samples.
    pub props: Vec<(String, Json)>,
    /// How large the window is. Without it, what the window of the app says, or [`Extent::PHONE`] for a component.
    pub size: Option<Extent>,
    /// Device pixels for each px in pictures.
    pub scale: f32,
    /// Dark colors are preferred.
    pub dark: bool,
    /// The name of a theme, in place of that of the app.
    pub theme: Option<String>,
    /// The language of the person, as a tag such as `de-AT`.
    pub language: String,
    /// Whether the layout runs from right to left. Without it, the language of the program decides that is shown.
    pub rtl: Option<bool>,
    /// How much larger the person wants text.
    pub text_scale: f32,
    /// Less motion is preferred.
    pub reduced_motion: bool,
    /// People use fingers, so controls have to be larger, and nothing can hover.
    pub touch: bool,
    /// The program is in a terminal, and has its themes for that. Whoever shows it there also gives it the fonts of `mosaic_tui`, as a
    /// [`Stage`](super::Stage) does. It does so for a program that is only made for terminals in any case.
    pub terminal: bool,
    /// Services by name, each with the implementation that takes its place.
    pub services: Vec<(String, String)>,
    /// What the clocks show at the start.
    pub time: Time,
    /// What is done before anybody looks, as [`Steps`] read it: `hover button "Save"`. Empty for nothing.
    pub after: String,
    /// How that is told to others, if it types a password: with `•••` in its place.
    pub aloud: Option<String>,
}

/// The size of a window in px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    /// From side to side.
    pub width: f32,
    /// From top to bottom. Without it, as high as what is in it.
    pub height: Option<f32>,
}

/// A moment, and how far the clocks there are ahead of UTC.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Time {
    /// Milliseconds since 1970 in UTC.
    pub at: f64,
    /// Milliseconds.
    pub offset: f64,
}

impl Extent {
    /// As wide as a phone, and as high as what is in it.
    pub const PHONE: Self = Self {
        width: 390.0,
        height: None,
    };
    /// A window on a desk.
    pub const DESK: Self = Self {
        width: 1280.0,
        height: Some(800.0),
    };
    /// 80 columns and 24 rows, as terminals have if nobody changes them.
    pub const TERMINAL: Self = Self {
        width: 640.0,
        height: Some(384.0),
    };
}

impl Default for Time {
    /// 15 May 2026, 10:30 in UTC, a Friday.
    fn default() -> Self {
        Self {
            at: 1_778_841_000_000.0,
            offset: 0.0,
        }
    }
}

impl Default for Surroundings {
    fn default() -> Self {
        Self {
            props: Vec::new(),
            size: None,
            scale: 1.0,
            dark: false,
            theme: None,
            language: "en-US".into(),
            rtl: None,
            text_scale: 1.0,
            reduced_motion: false,
            touch: false,
            terminal: false,
            services: Vec::new(),
            time: Time::default(),
            after: String::new(),
            aloud: None,
        }
    }
}

/// Something that can be said about the surroundings, for commands, their help, and the server for agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// `text-scale`
    pub name: &'static str,
    /// What it does, as a sentence without a period.
    pub about: &'static str,
    /// What a value is called, or nothing if there is none to give.
    pub value: Option<&'static str>,
}

const fn setting(name: &'static str, value: Option<&'static str>, about: &'static str) -> Setting {
    Setting { name, about, value }
}

impl Setting {
    /// Values for properties.
    pub const PROPS: Self = setting(
        "props",
        Some("json"),
        "Values for properties: '{\"count\": 3}', or a list of them for one of each. The others get samples",
    );
    /// One size or several.
    pub const SIZE: Self = setting(
        "size",
        Some("size"),
        "Width and height in px: `390x844`, `390` for as high as needed, `390,1280x800` for both",
    );
    /// Dark colors.
    pub const DARK: Self = setting(
        "dark",
        None,
        "With dark colors. `both` is once with light ones and once with dark ones",
    );
    /// Another theme.
    pub const THEME: Self = setting(
        "theme",
        Some("name"),
        "A theme in place of that of the app, several with commas",
    );
    /// More pixels.
    pub const SCALE: Self = setting("scale", Some("number"), "Pixels for each px, such as 2");
    /// The language.
    pub const LOCALE: Self = setting(
        "locale",
        Some("language"),
        "The language of the person: `de`, `pt-BR`, several with commas",
    );
    /// The direction.
    pub const RTL: Self = setting(
        "rtl",
        None,
        "From right to left, also in a program that has no such language",
    );
    /// The size of text.
    pub const TEXT_SCALE: Self = setting(
        "text-scale",
        Some("number"),
        "Larger text: `1.5`, or `1,1.5` for both",
    );
    /// Less motion.
    pub const REDUCED_MOTION: Self =
        setting("reduced-motion", None, "As for people who want less motion");
    /// Fingers.
    pub const TOUCH: Self = setting(
        "touch",
        None,
        "For fingers, which need larger controls and can't hover",
    );
    /// Cells.
    pub const TERMINAL: Self = setting(
        "terminal",
        None,
        "In the cells of a terminal, each 8 by 16 px. A program that is only made for one always is",
    );
    /// Stand-ins for services.
    pub const WITH: Self = setting(
        "with",
        Some("service=name"),
        "What takes the place of a service: `http=FakeHttp`, several with commas",
    );
    /// The time.
    pub const TIME: Self = setting(
        "time",
        Some("time"),
        "What the clocks show: `2026-05-15T10:30`",
    );

    /// States that something can be in.
    pub const AFTER: Self = setting(
        "after",
        Some("actions"),
        "What to do first, as in `mosaic try`: `hover button \"Save\"`. Several times for one of each, and `''` for nothing",
    );

    /// All of them, in the order of the help.
    pub const ALL: [Self; 14] = [
        Self::PROPS,
        Self::SIZE,
        Self::DARK,
        Self::THEME,
        Self::SCALE,
        Self::LOCALE,
        Self::RTL,
        Self::TEXT_SCALE,
        Self::REDUCED_MOTION,
        Self::TOUCH,
        Self::TERMINAL,
        Self::WITH,
        Self::TIME,
        Self::AFTER,
    ];
}

impl Surroundings {
    /// Reads [`Setting`]s with their values, which are empty for those that take none. Where there are several of something, such as
    /// `390,1280` for the size, `both` for `dark` or `[{…}, {…}]` for properties, there is one for each combination. Sizes change with
    /// each, and light and dark only after everything else. `after` has commas of its own, and is given several times instead.
    pub fn read<'a>(
        given: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Vec<Self>, Failure> {
        let mut one = Self::default();
        let (mut sizes, mut texts, mut languages) = (vec![None], vec![1.0], Vec::new());
        let (mut themes, mut props, mut darks) = (vec![None], vec![Vec::new()], vec![false]);
        let mut afters = Vec::new();
        for (name, value) in given {
            let several = || value.split(',').map(str::trim);
            match name {
                "props" => props = read_props(value)?,
                "size" => sizes = each(several(), |size| extent(size).map(Some))?,
                "dark" => {
                    darks = match value {
                        "" | "true" => vec![true],
                        "both" => vec![false, true],
                        _ => return Err(wrong(name, value, "It takes nothing, or `both`.")),
                    }
                }
                "theme" => themes = several().map(|theme| Some(theme.to_owned())).collect(),
                "scale" => one.scale = number(name, value, 0.25, 8.0)?,
                "locale" => languages = each(several(), language)?,
                "rtl" => one.rtl = Some(true),
                "text-scale" => texts = each(several(), |text| number(name, text, 0.5, 4.0))?,
                "reduced-motion" => one.reduced_motion = true,
                "touch" => one.touch = true,
                "terminal" => one.terminal = true,
                "with" => one.services = services(value)?,
                "time" => one.time = time(value)?,
                "after" => afters.push(Steps::read(value)?.to_string()),
                _ => {
                    let known = Setting::ALL.map(|setting| setting.name);
                    let mut failure =
                        Failure::usage(format!("nothing around a program is called `{name}`"));
                    if let Some(near) = closest(name, known) {
                        failure = failure.hint(format!("`{near}` is."));
                    }
                    return Err(failure);
                }
            }
        }
        if languages.is_empty() {
            languages.push(one.language.clone());
        }
        if afters.is_empty() {
            afters.push(String::new());
        }
        for size in sizes.iter().flatten() {
            let longest = size.width.max(size.height.unwrap_or(0.0));
            if longest * one.scale > super::MOST {
                let text = format!("`{size}` with `scale` {} is too large", one.scale);
                let hint = format!("A window has at most {} pixels on each side.", super::MOST);
                return Err(Failure::usage(text).hint(hint));
            }
        }
        let count = [
            sizes.len(),
            texts.len(),
            languages.len(),
            themes.len(),
            props.len(),
            darks.len(),
            afters.len(),
        ];
        let count = count
            .iter()
            .fold(1, |all: usize, one| all.saturating_mul(*one));
        if count > MANY {
            let failure = Failure::usage(format!("{count} combinations are too many"));
            return Err(failure.hint(format!("There can be {MANY} at once.")));
        }
        let mut all = vec![one];
        multiply(&mut all, &darks, |one, dark| one.dark = *dark);
        multiply(&mut all, &props, |one, props| one.props.clone_from(props));
        multiply(&mut all, &themes, |one, theme| one.theme.clone_from(theme));
        multiply(&mut all, &languages, |one, language| {
            one.language.clone_from(language);
        });
        multiply(&mut all, &texts, |one, scale| one.text_scale = *scale);
        multiply(&mut all, &afters, |one, after| one.after.clone_from(after));
        multiply(&mut all, &sizes, |one, size| one.size = *size);
        Ok(all)
    }

    /// The properties of each that aren't the same for all of these, for a label: `count: 3, name: "Ana"`.
    pub(crate) fn different_props<'a>(all: impl Iterator<Item = &'a Self> + Clone) -> Vec<String> {
        let get = |one: &'a Self, name: &str| {
            let found = one.props.iter().find(|(known, _)| known == name);
            found.map(|(_, value)| value)
        };
        let mut names: Vec<&str> = Vec::new();
        for (name, _) in all.clone().flat_map(|one| &one.props) {
            let mut values = all.clone().map(|one| get(one, name));
            let first = values.next().flatten();
            if !names.contains(&name.as_str()) && values.any(|value| value != first) {
                names.push(name);
            }
        }
        let label = |one: &'a Self| {
            let fields = names.iter().filter_map(|name| {
                let value = shortened(&get(one, name)?.to_string());
                Some(format!("{name}: {value}"))
            });
            fields.collect::<Vec<_>>().join(", ")
        };
        all.map(label).collect()
    }

    /// What is different from [`Surroundings::default`], in a few words, for a label: `390x844, dark, de`. Empty if nothing is.
    pub fn describe(&self) -> String {
        let usual = Self::default();
        let mut parts = Vec::new();
        parts.extend(self.size.map(|size| size.to_string()));
        parts.extend(self.dark.then(|| "dark".to_owned()));
        parts.extend(self.theme.clone());
        if self.language != usual.language {
            parts.push(self.language.clone());
        }
        parts.extend((self.rtl == Some(true)).then(|| "from right to left".to_owned()));
        if self.text_scale != 1.0 {
            parts.push(format!("text {}x", self.text_scale));
        }
        parts.extend(self.reduced_motion.then(|| "reduced motion".to_owned()));
        parts.extend(self.touch.then(|| "touch".to_owned()));
        parts.extend(self.terminal.then(|| "terminal".to_owned()));
        parts.extend(
            self.services
                .iter()
                .map(|(service, by)| format!("{service}={by}")),
        );
        parts.extend(self.described_after());
        parts.join(", ")
    }

    /// `after hover button "Save"`, if there is something to do first.
    pub(crate) fn described_after(&self) -> Option<String> {
        let is_there = !self.after.is_empty();
        let after = self.aloud.as_ref().unwrap_or(&self.after);
        is_there.then(|| format!("after {}", shortened(after)))
    }
}

impl std::fmt::Display for Extent {
    /// `390x844`, or `390` without a height.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.height {
            Some(height) => write!(f, "{}x{height}", self.width),
            None => write!(f, "{}", self.width),
        }
    }
}

/// A value for a label, which has little room.
fn shortened(value: &str) -> String {
    const MOST: usize = 60;
    match value.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value.to_owned(),
    }
}

fn wrong(name: &str, value: &str, hint: &str) -> Failure {
    Failure::usage(format!("`{name}` can't be `{value}`")).hint(hint)
}

/// The most combinations at once.
const MANY: usize = 200;

/// Makes several of each: one for each of the values.
fn multiply<T>(all: &mut Vec<Surroundings>, values: &[T], set: impl Fn(&mut Surroundings, &T)) {
    let with = |one: &Surroundings, value: &T| {
        let mut one = one.clone();
        set(&mut one, value);
        one
    };
    let more = all
        .iter()
        .flat_map(|one| values.iter().map(|value| with(one, value)));
    *all = more.collect();
}

fn each<'a, T>(
    texts: impl Iterator<Item = &'a str>,
    read: impl Fn(&str) -> Result<T, Failure>,
) -> Result<Vec<T>, Failure> {
    texts.map(read).collect()
}

/// An object, or a list of them. Commands put a comma between objects if the option is there several times.
fn read_props(value: &str) -> Result<Vec<Vec<(String, Json)>>, Failure> {
    let hint =
        "Write a JSON object with the names of properties: '{\"count\": 3}', or a list of them.";
    let json = Json::parse(value).or_else(|error| {
        let list = format!("[{value}]");
        let failure = |_| Failure::usage(format!("`props` isn't JSON: {error}")).hint(hint);
        Json::parse(&list).map_err(failure)
    })?;
    let all = match json {
        Json::Arr(all) => all,
        one => vec![one],
    };
    let fields = all.into_iter().map(|one| match one {
        Json::Obj(fields) => Some(fields),
        _ => None,
    });
    let all: Option<Vec<_>> = fields.collect();
    all.filter(|all| !all.is_empty())
        .ok_or_else(|| wrong("props", value, hint))
}

fn extent(value: &str) -> Result<Extent, Failure> {
    // Larger ones need more memory for a picture than a mistake in typing should.
    let side = |text: &str| {
        let side: f32 = text.parse().ok()?;
        (1.0..=super::MOST).contains(&side).then_some(side)
    };
    let found = match value.replace("px", "").split_once(['x', 'X', '×']) {
        Some((width, height)) => side(width).zip(side(height)).map(|(width, height)| Extent {
            width,
            height: Some(height),
        }),
        None => side(value.trim_end_matches("px")).map(|width| Extent {
            width,
            height: None,
        }),
    };
    found.ok_or_else(|| {
        wrong(
            "size",
            value,
            &format!(
                "Write the width and the height in px, such as `390x844`, or only the width. Each is from 1 to {}.",
                super::MOST
            ),
        )
    })
}

fn number(name: &str, value: &str, least: f32, most: f32) -> Result<f32, Failure> {
    let number = value.parse().ok().filter(|n| (least..=most).contains(n));
    number.ok_or_else(|| {
        wrong(
            name,
            value,
            &format!("Give a number from {least} to {most}."),
        )
    })
}

fn language(value: &str) -> Result<String, Failure> {
    let mut parts = value.split(['-', '_']);
    let is_language =
        |part: &str| (2..=3).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphabetic());
    let is_part = |part: &str| {
        (1..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric())
    };
    if parts.next().is_some_and(is_language) && parts.all(is_part) {
        Ok(value.replace('_', "-"))
    } else {
        Err(wrong(
            "locale",
            value,
            "Write a tag such as `de`, `pt-BR` or `ar`.",
        ))
    }
}

fn services(value: &str) -> Result<Vec<(String, String)>, Failure> {
    let pairs = value.split(',').map(|pair| {
        let (service, by) = pair.split_once('=')?;
        let (service, by) = (service.trim(), by.trim().trim_end_matches("()"));
        (!service.is_empty() && !by.is_empty()).then(|| (service.to_owned(), by.to_owned()))
    });
    pairs.collect::<Option<_>>().ok_or_else(|| {
        let hint =
            "Write the name of a service and that of an implementation, such as `http=FakeHttp`.";
        wrong("with", value, hint)
    })
}

/// `2026-05-15`, `2026-05-15T10:30`, `2026-05-15T10:30:20+02:00`
fn time(value: &str) -> Result<Time, Failure> {
    read_time(value).ok_or_else(|| {
        let hint = "Write a day and a time, such as `2026-05-15T10:30`, with `+02:00` behind it for another zone than UTC.";
        wrong("time", value, hint)
    })
}

fn read_time(value: &str) -> Option<Time> {
    let (date, time) = value.split_once(['T', ' ']).unwrap_or((value, "00:00"));
    let numbers = |text: &str, by: char| {
        let is_number = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
        let parts = text
            .split(by)
            .map(|part| part.parse::<i64>().ok().filter(|_| is_number(part)));
        parts.collect::<Option<Vec<_>>>()
    };
    let (time, offset) = match time.strip_suffix('Z') {
        Some(time) => (time, 0),
        None => match time.rfind(['+', '-']) {
            None => (time, 0),
            Some(at) => {
                let &[hours, minutes] = &numbers(&time[at + 1..], ':')?[..] else {
                    return None;
                };
                let sign = if time[at..].starts_with('-') { -1 } else { 1 };
                (&time[..at], sign * (hours * 60 + minutes) * 60_000)
            }
        },
    };
    let &[year, month, day] = &numbers(date, '-')?[..] else {
        return None;
    };
    let (hour, minute, second) = match numbers(time, ':')?[..] {
        [hour, minute] => (hour, minute, 0),
        [hour, minute, second] => (hour, minute, second),
        _ => return None,
    };
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + i64::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let is_real = (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !is_real {
        return None;
    }
    // Years that begin in March have the odd day at their end.
    let years = if month > 2 { year } else { year - 1 };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = years * 365 + years / 4 - years / 100 + years / 400 + day_of_year - 719_468;
    let at = (((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 - offset;
    Some(Time {
        at: at as f64,
        offset: offset as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, value: &str) -> Result<Surroundings, String> {
        Surroundings::read([(name, value)])
            .map(|mut all| all.remove(0))
            .map_err(|failure| failure.message)
    }

    #[test]
    fn times() {
        assert_eq!(read_time("2026-05-15T10:30Z"), Some(Time::default()));
        assert_eq!(read_time("1970-01-01").map(|time| time.at), Some(0.0));
        assert_eq!(
            read_time("2000-02-29T00:00:01").map(|time| time.at),
            Some(951_782_401_000.0)
        );
        let there = read_time("2026-05-15T12:30+02:00").unwrap();
        assert_eq!((there.at, there.offset), (Time::default().at, 7_200_000.0));
        let there = read_time("2026-05-15T05:00-05:30").unwrap();
        assert_eq!(
            (there.at, there.offset),
            (Time::default().at, -19_800_000.0)
        );
        for wrong in [
            "",
            "today",
            "2026-02-29",
            "2026-13-01",
            "2026-05-15T24:00",
            "2026-05-15T10",
            "2026-5-",
            "+1-1-1",
        ] {
            assert_eq!(read_time(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn sizes() {
        let size = |text| read("size", text).map(|around| around.size.unwrap().to_string());
        assert_eq!(size("390x844").as_deref(), Ok("390x844"));
        assert_eq!(size("390").as_deref(), Ok("390"));
        assert_eq!(size("390px").as_deref(), Ok("390"));
        for wrong in ["", "0x10", "390x", "x", "1e9", "NaN", "-1x5", "390x844x2"] {
            assert_eq!(size(wrong), Err(format!("`size` can't be `{wrong}`")));
        }
    }

    #[test]
    fn one_line_can_stand_for_several() {
        let all = Surroundings::read([("dark", "both"), ("size", "390, 1280x800"), ("touch", "")])
            .unwrap();
        let all: Vec<_> = all.iter().map(Surroundings::describe).collect();
        assert_eq!(
            all,
            [
                "390, touch",
                "1280x800, touch",
                "390, dark, touch",
                "1280x800, dark, touch"
            ]
        );
    }

    #[test]
    fn every_combination_of_several() {
        let given = [
            ("props", "{\"count\": 1},{\"count\": 2}"),
            ("theme", "Sea, Wood"),
            ("locale", "de,ar"),
            ("text-scale", "1,1.5"),
            ("size", "390"),
        ];
        let all = Surroundings::read(given).unwrap();
        assert_eq!(all.len(), 16);
        let texts: Vec<_> = all.iter().map(Surroundings::describe).collect();
        assert_eq!(texts[1], "390, Sea, de, text 1.5x");
        assert_eq!(texts[2], "390, Sea, ar");
        assert_eq!(texts[4], "390, Wood, de");
        let props = Surroundings::different_props(all.iter());
        assert_eq!([&props[7][..], &props[8]], ["count: 1", "count: 2"]);
        let list = read("props", "[{\"count\": 1}]").unwrap();
        assert_eq!(list.props, all[0].props);
        let many = "1,".repeat(300) + "1";
        assert!(read("text-scale", &many).is_err());
    }

    #[test]
    fn languages_and_directions() {
        // A program has one if it has the language.
        assert_eq!(read("locale", "ar").unwrap().rtl, None);
        assert_eq!(read("rtl", "").unwrap().rtl, Some(true));
        assert!(read("locale", "german").is_err());
    }

    #[test]
    fn stand_ins() {
        let around = read("with", "http=FakeHttp(), payments=Bank").unwrap();
        let expected = [("http", "FakeHttp"), ("payments", "Bank")];
        assert_eq!(
            around.services,
            expected.map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        assert!(read("with", "FakeHttp").is_err());
    }

    #[test]
    fn mistakes_say_what_to_write() {
        let failure = Surroundings::read([("them", "x")]).unwrap_err();
        assert_eq!(failure.hints, ["`theme` is."]);
        let failure = Surroundings::read([("props", "{count: 3}")]).unwrap_err();
        assert!(
            failure.message.starts_with("`props` isn't JSON"),
            "{failure:?}"
        );
        assert!(read("props", "[1]").is_err());
        assert!(read("props", "[]").is_err());
        assert!(read("scale", "0").is_err());
        assert!(read("text-scale", "2").is_ok());
        let large = [("size", "9000x100"), ("scale", "2")];
        assert!(Surroundings::read(large).is_err());
    }
}
