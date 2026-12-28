//! What the user has set for the desktop. It comes from the portal, and where there is none from KDE's files or from GNOME's program for settings.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::bus::{Message, Reader};
use crate::event::{Appearance, text_scale};

const APPEARANCE: &str = "org.freedesktop.appearance";
const INTERFACE: &str = "org.gnome.desktop.interface";
const ACCESSIBILITY: &str = "org.gnome.desktop.a11y.interface";
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
const KDE: &str = "org.kde.kdeglobals.KDE";
const KDE_FONTS: &str = "org.kde.kdeglobals.General";

/// What to ask the portal for.
pub(super) const GROUPS: [&str; 7] = [
    APPEARANCE,
    INTERFACE,
    ACCESSIBILITY,
    WINDOWS,
    MOUSE,
    KDE,
    KDE_FONTS,
];

/// The size of KDE's font when nobody has chosen another one, in points.
const KDE_POINTS: f64 = 10.0;

/// A button of a title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TitleButton {
    Minimize,
    Maximize,
    Close,
}

/// What a click on a title bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TitleAction {
    Nothing,
    Maximize,
    Minimize,
    Menu,
}

/// The buttons at both ends of a title bar, from left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TitleButtons {
    pub(super) left: Vec<TitleButton>,
    pub(super) right: Vec<TitleButton>,
}

impl TitleButtons {
    /// GNOME's `close,minimize:maximize`. What isn't a button of ours is left out.
    fn read(layout: &str) -> Self {
        let side = |names: &str| {
            let button = |name: &str| match name.trim() {
                "minimize" => Some(TitleButton::Minimize),
                "maximize" => Some(TitleButton::Maximize),
                "close" => Some(TitleButton::Close),
                _ => None,
            };
            names.split(',').filter_map(button).collect()
        };
        let (left, right) = layout.split_once(':').unwrap_or((layout, ""));
        Self {
            left: side(left),
            right: side(right),
        }
    }
}

/// Preferences for title bars that we draw, and for the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "wayland"), allow(dead_code))]
pub(super) struct Style {
    pub(super) buttons: TitleButtons,
    pub(super) double_click: TitleAction,
    pub(super) middle_click: TitleAction,
    pub(super) right_click: TitleAction,
    /// The longest time between the clicks of a double click, in milliseconds.
    pub(super) double_click_time: u32,
    pub(super) cursor_theme: Option<String>,
    /// In logical pixels.
    pub(super) cursor_size: Option<u32>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            buttons: TitleButtons::read(":minimize,maximize,close"),
            double_click: TitleAction::Maximize,
            middle_click: TitleAction::Nothing,
            right_click: TitleAction::Menu,
            double_click_time: 400,
            cursor_theme: None,
            cursor_size: None,
        }
    }
}

/// Everything that was read. Some things are said in two places, which don't have to agree.
#[derive(Clone, Debug, Default)]
pub(super) struct Settings {
    dark: bool,
    contrast: bool,
    gnome_contrast: bool,
    less_motion: bool,
    gnome_still: bool,
    kde_still: bool,
    accent: Option<[u8; 3]>,
    gnome_accent: Option<[u8; 3]>,
    text: Option<f64>,
    /// X11: GNOME makes the resolution of fonts higher for larger text, which our scale comes from. So everything is larger already.
    is_text_scaled: bool,
    /// GNOME: the middle button doesn't paste.
    pub(super) no_primary: bool,
    pub(super) style: Style,
}

/// The value of a setting.
#[derive(Clone, Copy)]
enum Value<'a> {
    Bool(bool),
    Number(i64),
    Real(f64),
    Text(&'a str),
    /// None when its parts aren't from 0 to 1, which means that nothing is chosen.
    Color(Option<[u8; 3]>),
}

/// What a change is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Changed {
    /// [`Appearance`], which the program hears of.
    pub(super) appearance: bool,
    /// [`Style`].
    pub(super) style: bool,
}

impl Settings {
    #[cfg_attr(not(feature = "x11"), allow(dead_code))]
    pub(super) fn new(is_text_scaled: bool) -> Self {
        Self {
            is_text_scaled,
            ..Self::default()
        }
    }

    fn set(&mut self, group: &str, name: &str, value: Value<'_>) {
        use Value::{Bool, Color, Number, Real, Text};
        let style = &mut self.style;
        match (group, name, value) {
            (APPEARANCE, "color-scheme", Number(n)) => self.dark = n == 1,
            (APPEARANCE, "contrast", Number(n)) => self.contrast = n == 1,
            (APPEARANCE, "reduced-motion", Number(n)) => self.less_motion = n == 1,
            (ACCESSIBILITY, "high-contrast", Bool(on)) => self.gnome_contrast = on,
            (INTERFACE, "enable-animations", Bool(on)) => self.gnome_still = !on,
            (KDE, "AnimationDurationFactor", Text(factor)) => self.kde_still = is_zero(factor),
            (APPEARANCE, "accent-color", Color(color)) => self.accent = color,
            (INTERFACE, "accent-color", Text(name)) => self.gnome_accent = named(name),
            // On KDE this comes from GNOME's part of the portal, and isn't what the user sees.
            (INTERFACE, "text-scaling-factor", Real(factor)) => {
                if !self.is_text_scaled && !desktop_is("KDE") {
                    self.text = Some(factor);
                }
            }
            (KDE_FONTS, "font", Text(font)) if desktop_is("KDE") => self.text = font_scale(font),
            (INTERFACE, "gtk-enable-primary-paste", Bool(on)) => self.no_primary = !on,
            (INTERFACE, "cursor-theme", Text(name)) => {
                style.cursor_theme = Some(name.to_owned()).filter(|n| !n.is_empty());
            }
            (INTERFACE, "cursor-size", Number(n)) => {
                style.cursor_size = u32::try_from(n).ok().filter(|n| *n > 0);
            }
            (WINDOWS, "button-layout", Text(layout)) => style.buttons = TitleButtons::read(layout),
            (WINDOWS, "action-double-click-titlebar", Text(what)) => {
                style.double_click = action(what);
            }
            (WINDOWS, "action-middle-click-titlebar", Text(what)) => {
                style.middle_click = action(what);
            }
            (WINDOWS, "action-right-click-titlebar", Text(what)) => {
                style.right_click = action(what);
            }
            (MOUSE, "double-click", Number(n)) => {
                style.double_click_time = n.clamp(1, 5000) as u32;
            }
            _ => {}
        }
    }

    /// Makes changes, and says what they have changed.
    fn change(
        &mut self,
        appearance: &mut Appearance,
        change: impl FnOnce(&mut Self) -> Option<()>,
    ) -> Changed {
        let style = self.style.clone();
        // What was understood counts, also when the end wasn't.
        let _ = change(self);
        let before = appearance.clone();
        appearance.dark = self.dark;
        appearance.high_contrast = self.contrast || self.gnome_contrast;
        appearance.reduced_motion = self.less_motion || self.gnome_still || self.kde_still;
        appearance.accent = self.accent.or(self.gnome_accent);
        appearance.text_scale = self.text.map_or(1.0, |t| text_scale(t as f32));
        Changed {
            appearance: before != *appearance,
            style: self.style != style,
        }
    }

    /// Reads the portal's answer, an `a{sa{sv}}`. Returns what changed, and whether it knows what this desktop looks like.
    pub(super) fn read(
        &mut self,
        answer: &Message,
        appearance: &mut Appearance,
    ) -> (Changed, bool) {
        let mut seen = Vec::new();
        let changed = self.change(appearance, |s| {
            let mut body = answer.body();
            let mut groups = body.array(8)?;
            while groups.more() {
                let group = groups.string()?;
                let mut entries = groups.array(8)?;
                while entries.more() {
                    let name = entries.string()?;
                    let value = value(&mut entries)?;
                    // Several services may have answered, and the one of this desktop comes first. The others only know what nobody has set.
                    if !seen.contains(&(group, name)) {
                        seen.push((group, name));
                        if let Some(value) = value {
                            s.set(group, name, value);
                        }
                    }
                }
            }
            Some(())
        });
        (changed, seen.contains(&(APPEARANCE, "color-scheme")))
    }

    /// Reads the news about one setting.
    pub(super) fn follow(&mut self, news: &Message, appearance: &mut Appearance) -> Changed {
        self.change(appearance, |s| {
            let mut body = news.body();
            let (group, name) = (body.string()?, body.string()?);
            if let Some(value) = value(&mut body)? {
                s.set(group, name, value);
            }
            Some(())
        })
    }

    /// Reads what [`gnome`] has found.
    pub(super) fn read_gnome(&mut self, found: &str, appearance: &mut Appearance) -> Changed {
        self.change(appearance, |s| {
            for line in found.lines() {
                let mut words = line.splitn(3, ' ');
                let (Some(group), Some(name), Some(value)) =
                    (words.next(), words.next(), words.next())
                else {
                    continue;
                };
                let text = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\''));
                // Numbers have a type in front of them when it isn't the usual one.
                let number = value.rsplit(' ').next().and_then(|n| n.parse().ok());
                match (value, text, number) {
                    ("true", ..) => s.set(group, name, Value::Bool(true)),
                    ("false", ..) => s.set(group, name, Value::Bool(false)),
                    (_, Some(scheme), _) if (group, name) == (INTERFACE, "color-scheme") => {
                        s.dark = scheme == "prefer-dark";
                    }
                    (_, Some(text), _) => s.set(group, name, Value::Text(text)),
                    (.., Some(number)) => s.set(group, name, Value::Number(number)),
                    _ => {
                        if let Some(real) = decimal(value) {
                            s.set(group, name, Value::Real(real));
                        }
                    }
                }
            }
            Some(())
        })
    }

    /// Reads KDE's files, the most important one first.
    pub(super) fn read_kde(&mut self, files: &[PathBuf], appearance: &mut Appearance) -> Changed {
        let read = |f: &PathBuf| Some(String::from_utf8_lossy(&std::fs::read(f).ok()?).into());
        let files: Vec<String> = files.iter().filter_map(read).collect();
        let find = |group, name| files.iter().find_map(|f| entry(f, group, name));
        self.change(appearance, |s| {
            // As KDE's portal decides it.
            let back = find("Colors:Window", "BackgroundNormal").and_then(color);
            s.dark = back.is_some_and(|b| brightness(b) < 192);
            s.accent = find("Colors:Selection", "BackgroundNormal").and_then(color);
            s.text = find("General", "font").and_then(font_scale);
            s.kde_still = find("KDE", "AnimationDurationFactor").is_some_and(is_zero);
            Some(())
        })
    }
}

/// Reads a variant. None inside when it is of a kind that we don't use.
fn value<'a>(from: &mut Reader<'a>) -> Option<Option<Value<'a>>> {
    let signature = from.signature()?;
    // An older method wraps the value twice.
    let signature = if signature == "v" {
        from.signature()?
    } else {
        signature
    };
    Some(match signature {
        "b" => Some(Value::Bool(from.bool()?)),
        "u" => Some(Value::Number(from.u32()?.into())),
        "i" => Some(Value::Number((from.u32()? as i32).into())),
        "d" => Some(Value::Real(from.f64()?)),
        "s" => Some(Value::Text(from.string()?)),
        "(ddd)" => {
            let parts = [from.f64()?, from.f64()?, from.f64()?];
            let is_color = parts.iter().all(|p| (0.0..=1.0).contains(p));
            let color = parts.map(|p| (p * 255.0).round() as u8);
            Some(Value::Color(is_color.then_some(color)))
        }
        _ => {
            from.skip(signature)?;
            None
        }
    })
}

/// GNOME's names for what a click does. A window can't ask for everything: `lower` and shading do nothing.
fn action(name: &str) -> TitleAction {
    match name {
        "minimize" => TitleAction::Minimize,
        "menu" => TitleAction::Menu,
        name if name.starts_with("toggle-maximize") => TitleAction::Maximize,
        _ => TitleAction::Nothing,
    }
}

/// Reads a number such as `1.25`. What the library has for all numbers with a point would make a program for Wayland alone 17 kB larger.
fn decimal(number: &str) -> Option<f64> {
    let number = number.trim();
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(part) {
        return None;
    }
    // Nobody can see the difference that more of them make.
    let part = &part[..part.len().min(6)];
    let parts = part.parse::<u32>().unwrap_or(0);
    Some(f64::from(whole.parse::<u32>().ok()?) + f64::from(parts) / 10_f64.powi(part.len() as i32))
}

fn is_zero(number: &str) -> bool {
    decimal(number) == Some(0.0)
}

/// How much larger than usual KDE's font is. It begins with its name and its size: `Noto Sans,10,-1,5,50,0,0,0,0,0`.
fn font_scale(font: &str) -> Option<f64> {
    let points = decimal(font.split(',').nth(1)?)?;
    (points > 0.0).then_some(points / KDE_POINTS)
}

/// The colors behind GNOME's names, as in its library libadwaita.
fn named(color: &str) -> Option<[u8; 3]> {
    Some(match color {
        "blue" => [0x35, 0x84, 0xe4],
        "teal" => [0x21, 0x90, 0xa4],
        "green" => [0x3a, 0x94, 0x4a],
        "yellow" => [0xc8, 0x88, 0x00],
        "orange" => [0xed, 0x5b, 0x00],
        "red" => [0xe6, 0x2d, 0x42],
        "pink" => [0xd5, 0x61, 0x99],
        "purple" => [0x91, 0x41, 0xac],
        "slate" => [0x6f, 0x83, 0x96],
        _ => return None,
    })
}

/// The value of `name` in `[group]`.
fn entry<'a>(file: &'a str, group: &str, name: &str) -> Option<&'a str> {
    let mut lines = file.lines().map(str::trim);
    lines.find(|l| {
        l.strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
            .is_some_and(|l| l == group)
    })?;
    let pairs = lines
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='));
    pairs
        .filter(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim())
        .last()
}

/// Reads `red,green,blue`.
fn color(text: &str) -> Option<[u8; 3]> {
    let mut parts = text.split(',').map(|c| c.trim().parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// How bright a color is, from 0 to 255.
fn brightness(color: [u8; 3]) -> u32 {
    let [r, g, b] = color.map(u32::from);
    (r * 11 + g * 16 + b * 5) / 32
}

/// Where KDE's files are when this is its desktop: the user's, then what the chosen theme and the system say.
pub(super) fn kde_files() -> Option<Vec<PathBuf>> {
    if !desktop_is("KDE") {
        return None;
    }
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let user = folder("XDG_CONFIG_HOME").map(PathBuf::from);
    let user = user.or_else(|| Some(Path::new(&folder("HOME")?).join(".config")));
    let system = folder("XDG_CONFIG_DIRS").unwrap_or_else(|| "/etc/xdg".into());
    let system = std::env::split_paths(&system).collect::<Vec<_>>();
    let theme = user.iter().map(|u| u.join("kdedefaults"));
    let folders = user.iter().cloned().chain(theme).chain(system);
    Some(folders.map(|f| f.join("kdeglobals")).collect())
}

/// Whether GNOME's settings are those of this desktop.
pub(super) fn is_gnome() -> bool {
    desktop_is("GNOME") || desktop_is("Unity")
}

pub(super) fn desktop_is(name: &str) -> bool {
    let current = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    current.split(':').any(|d| d == name)
}

/// Asks GNOME's program for everything that we use. This takes some time.
pub(super) fn gnome(has_bus: bool) -> String {
    let mut found = String::new();
    for group in [INTERFACE, ACCESSIBILITY, WINDOWS, MOUSE] {
        let mut command = Command::new("gsettings");
        command.args(["list-recursively", group]);
        command.stdin(Stdio::null()).stderr(Stdio::null());
        if !has_bus {
            // Else it starts one, which would stay in the background. It can read without.
            command.env("DBUS_SESSION_BUS_ADDRESS", "disabled:");
        }
        // Older versions of GNOME don't have all of these groups.
        if let Ok(output) = command.output() {
            found.push_str(&String::from_utf8_lossy(&output.stdout));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_where_the_desktop_has_them() {
        use TitleButton::*;
        let read = TitleButtons::read;
        let gnome = read("appmenu:close");
        assert_eq!((&*gnome.left, &*gnome.right), (&[][..], &[Close][..]));
        let ubuntu = read(":minimize,maximize,close");
        assert_eq!(ubuntu.right, [Minimize, Maximize, Close]);
        let mac = read("close,minimize,maximize:");
        assert_eq!(mac.left, [Close, Minimize, Maximize]);
        assert!(mac.right.is_empty());
        assert_eq!(read("close").left, [Close]);
        assert!(read("").left.is_empty());
    }

    #[test]
    fn settings_of_gnome_without_a_portal() {
        let mut settings = Settings::default();
        let mut look = Appearance::default();
        let text = "org.gnome.desktop.interface color-scheme 'prefer-dark'\n\
                    org.gnome.desktop.interface cursor-size 48\n\
                    org.gnome.desktop.interface cursor-theme 'Two words'\n\
                    org.gnome.desktop.interface scaling-factor uint32 0\n\
                    org.gnome.desktop.interface avatar-directories @as []\n\
                    org.gnome.desktop.interface accent-color 'purple'\n\
                    org.gnome.desktop.interface text-scaling-factor 1.3300000000000001\n\
                    org.gnome.desktop.a11y.interface high-contrast true\n\
                    org.gnome.desktop.wm.preferences action-double-click-titlebar 'minimize'\n\
                    org.gnome.desktop.wm.preferences action-right-click-titlebar 'lower'\n\
                    org.gnome.desktop.peripherals.mouse double-click 250\n\nnonsense\n";
        let changed = settings.read_gnome(text, &mut look);
        assert!(changed.appearance && changed.style);
        assert!(look.dark && look.high_contrast && !look.reduced_motion);
        assert_eq!(look.accent, Some([0x91, 0x41, 0xac]));
        assert_eq!(look.text_scale, 1.33);
        let style = &settings.style;
        assert_eq!(style.cursor_size, Some(48));
        assert_eq!(style.cursor_theme.as_deref(), Some("Two words"));
        assert_eq!(style.double_click, TitleAction::Minimize);
        assert_eq!(style.right_click, TitleAction::Nothing);
        assert_eq!(style.double_click_time, 250);
        assert_eq!(settings.read_gnome(text, &mut look), Changed::default());
        // In X11 the display is as much larger already.
        look = Appearance::default();
        Settings::new(true).read_gnome(text, &mut look);
        assert_eq!(look.text_scale, 1.0);
    }

    #[test]
    fn settings_in_the_files_of_kde() {
        let folder = std::env::temp_dir().join(format!("mosaic-kde-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (own, theme) = (folder.join("own"), folder.join("theme"));
        let files = [own.clone(), folder.join("missing"), theme.clone()];
        let mut settings = Settings::default();
        let mut look = Appearance::default();
        assert_eq!(settings.read_kde(&files, &mut look), Changed::default());
        std::fs::write(&theme, "[Colors:Window]\nBackgroundNormal=42,46,50\n").unwrap();
        std::fs::write(&own, "[KDE]\nAnimationDurationFactor=0\n[KDE Other]\n").unwrap();
        assert!(settings.read_kde(&files, &mut look).appearance);
        assert!(look.dark && look.reduced_motion);
        assert_eq!((look.accent, look.text_scale), (None, 1.0));
        let own_colors = "[Colors:Window][Inactive]\nBackgroundNormal=0,0,0\n\n\
                          [Colors:Window]\nBackgroundNormal=239,240,241\n\
                          [Colors:Selection]\nBackgroundNormal=61,174,233\n\
                          [General]\nfont=Noto Sans,12.5,-1,5,50,0,0,0,0,0\n";
        std::fs::write(&own, own_colors).unwrap();
        assert!(settings.read_kde(&files, &mut look).appearance);
        assert!(!look.dark && !look.reduced_motion);
        assert_eq!(look.accent, Some([61, 174, 233]));
        assert_eq!(look.text_scale, 1.25);
        // Names in there may be older than UTF-8.
        let old = b"[Colors:Window]\nBackgroundNormal=250,250,250\n[General]\nName=Gr\xfc\xdfe\n";
        std::fs::write(&own, old).unwrap();
        settings.read_kde(&files, &mut look);
        assert!(!look.dark);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn colors_of_kde() {
        assert_eq!(color("255, 255,255").map(brightness), Some(255));
        assert_eq!(color("42,46,50,128"), Some([42, 46, 50]));
        assert_eq!(brightness([42, 46, 50]), 45);
        for wrong in ["", "1,2", "a,b,c", "-1,0,0", "256,0,0"] {
            assert_eq!(color(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn numbers_with_a_point() {
        assert_eq!(decimal("1.25"), Some(1.25));
        assert_eq!(decimal(" 10 "), Some(10.0));
        assert_eq!(decimal("0.333333333333333333"), Some(0.333_333));
        for wrong in [
            "",
            ".",
            ".5",
            "-1",
            "1,5",
            "1.x",
            "nan",
            "1.ä",
            "99999999999",
        ] {
            assert_eq!(decimal(wrong), None, "{wrong}");
        }
        for wrong in ["", "Noto Sans", "Noto Sans,-1,16", "Noto Sans,0"] {
            assert_eq!(font_scale(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_color_that_is_none_means_that_nothing_is_chosen() {
        let mut settings = Settings::default();
        let mut look = Appearance::default();
        let mut set = |group, name, value| {
            settings.change(&mut look, |s| {
                s.set(group, name, value);
                Some(())
            });
            look.accent
        };
        let red = Some([255, 0, 0]);
        assert_eq!(set(APPEARANCE, "accent-color", Value::Color(red)), red);
        // GNOME's portal says it in both ways.
        assert_eq!(set(INTERFACE, "accent-color", Value::Text("slate")), red);
        let slate = Some([0x6f, 0x83, 0x96]);
        assert_eq!(set(APPEARANCE, "accent-color", Value::Color(None)), slate);
        assert_eq!(set(INTERFACE, "accent-color", Value::Text("new")), None);
    }

    #[test]
    fn two_places_may_say_that_things_should_not_move() {
        let mut settings = Settings::default();
        let mut look = Appearance::default();
        let mut set = |group, name, value| {
            settings.change(&mut look, |s| {
                s.set(group, name, value);
                Some(())
            });
            look.reduced_motion
        };
        assert!(set(INTERFACE, "enable-animations", Value::Bool(false)));
        // The common setting doesn't know of GNOME's.
        assert!(set(APPEARANCE, "reduced-motion", Value::Number(0)));
        assert!(!set(INTERFACE, "enable-animations", Value::Bool(true)));
        assert!(set(KDE, "AnimationDurationFactor", Value::Text("0")));
        assert!(!set(KDE, "AnimationDurationFactor", Value::Text("0.5")));
        assert!(set(KDE, "AnimationDurationFactor", Value::Text(" 0.00")));
        for other in ["", ".", "1.0", "-1", "nonsense"] {
            assert!(!set(KDE, "AnimationDurationFactor", Value::Text(other)));
        }
    }
}
