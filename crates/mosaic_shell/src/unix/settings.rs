//! What the user has set for the desktop. It comes from the portal, and where there is none from KDE's files or from GNOME's program for settings.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::bus::{Message, Reader};
use crate::event::Appearance;

const APPEARANCE: &str = "org.freedesktop.appearance";
const INTERFACE: &str = "org.gnome.desktop.interface";
const ACCESSIBILITY: &str = "org.gnome.desktop.a11y.interface";
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
const KDE: &str = "org.kde.kdeglobals.KDE";

/// What to ask the portal for.
pub(super) const GROUPS: [&str; 6] = [APPEARANCE, INTERFACE, ACCESSIBILITY, WINDOWS, MOUSE, KDE];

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
    pub(super) style: Style,
}

/// The value of a setting.
#[derive(Clone, Copy)]
enum Value<'a> {
    Bool(bool),
    Number(i64),
    Text(&'a str),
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
    fn set(&mut self, group: &str, name: &str, value: Value<'_>) {
        use Value::{Bool, Number, Text};
        let style = &mut self.style;
        match (group, name, value) {
            (APPEARANCE, "color-scheme", Number(n)) => self.dark = n == 1,
            (APPEARANCE, "contrast", Number(n)) => self.contrast = n == 1,
            (APPEARANCE, "reduced-motion", Number(n)) => self.less_motion = n == 1,
            (ACCESSIBILITY, "high-contrast", Bool(on)) => self.gnome_contrast = on,
            (INTERFACE, "enable-animations", Bool(on)) => self.gnome_still = !on,
            (KDE, "AnimationDurationFactor", Text(factor)) => self.kde_still = is_zero(factor),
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
        let before = (
            appearance.dark,
            appearance.high_contrast,
            appearance.reduced_motion,
        );
        let now = (
            self.dark,
            self.contrast || self.gnome_contrast,
            self.less_motion || self.gnome_still || self.kde_still,
        );
        (
            appearance.dark,
            appearance.high_contrast,
            appearance.reduced_motion,
        ) = now;
        Changed {
            appearance: before != now,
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
                    _ => {}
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
            let back = find("Colors:Window", "BackgroundNormal").and_then(brightness);
            s.dark = back.is_some_and(|b| b < 192);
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
        "s" => Some(Value::Text(from.string()?)),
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

/// Reading any number with a point would make a program for Wayland alone 17 kB larger.
fn is_zero(number: &str) -> bool {
    number.contains('0') && number.trim().bytes().all(|b| b"0.".contains(&b))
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

/// How bright `red,green,blue` is, from 0 to 255.
fn brightness(color: &str) -> Option<u32> {
    let mut parts = color.split(',').map(|c| c.trim().parse::<u8>().ok());
    let mut next = || Some(u32::from(parts.next()??));
    let (r, g, b) = (next()?, next()?, next()?);
    Some((r * 11 + g * 16 + b * 5) / 32)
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
                    org.gnome.desktop.a11y.interface high-contrast true\n\
                    org.gnome.desktop.wm.preferences action-double-click-titlebar 'minimize'\n\
                    org.gnome.desktop.wm.preferences action-right-click-titlebar 'lower'\n\
                    org.gnome.desktop.peripherals.mouse double-click 250\n\nnonsense\n";
        let changed = settings.read_gnome(text, &mut look);
        assert!(changed.appearance && changed.style);
        assert!(look.dark && look.high_contrast && !look.reduced_motion);
        let style = &settings.style;
        assert_eq!(style.cursor_size, Some(48));
        assert_eq!(style.cursor_theme.as_deref(), Some("Two words"));
        assert_eq!(style.double_click, TitleAction::Minimize);
        assert_eq!(style.right_click, TitleAction::Nothing);
        assert_eq!(style.double_click_time, 250);
        assert_eq!(settings.read_gnome(text, &mut look), Changed::default());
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
        let own_colors = "[Colors:Window][Inactive]\nBackgroundNormal=0,0,0\n\n\
                          [Colors:Window]\nBackgroundNormal=239,240,241\n";
        std::fs::write(&own, own_colors).unwrap();
        assert!(settings.read_kde(&files, &mut look).appearance);
        assert!(!look.dark && !look.reduced_motion);
        // Names in there may be older than UTF-8.
        let old = b"[Colors:Window]\nBackgroundNormal=250,250,250\n[General]\nName=Gr\xfc\xdfe\n";
        std::fs::write(&own, old).unwrap();
        settings.read_kde(&files, &mut look);
        assert!(!look.dark);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn colors_of_kde() {
        assert_eq!(brightness("255, 255,255"), Some(255));
        assert_eq!(brightness("42,46,50,128"), Some(45));
        for wrong in ["", "1,2", "a,b,c", "-1,0,0", "4000000000,4000000000,0"] {
            assert_eq!(brightness(wrong), None, "{wrong}");
        }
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
