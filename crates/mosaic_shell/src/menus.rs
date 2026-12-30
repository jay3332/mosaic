//! Menus of a program for the bar at the top of the screen, which only macOS has.

/// What [`Shell::set_menus`](crate::Shell::set_menus) shows, one after the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    /// A menu begins, in the one around it if there is one.
    Begin(String),
    /// It ends.
    End,
    /// A line between two groups.
    Line,
    /// Something to choose.
    Item(MenuItem),
    /// The same, for the settings of the program. It stands in the menu with the name of the program, wherever it is in the list.
    Settings(MenuItem),
}

/// Something that can be chosen in a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    /// What [`Notice::Menu`](crate::Notice::Menu) says.
    pub number: u32,
    /// What it does.
    pub title: String,
    /// It can be chosen now.
    pub enabled: bool,
    /// Something is in front of what it belongs to, such as a dialog, so it can't be chosen in any case.
    pub behind: bool,
    /// The keys that are shown beside it.
    pub keys: Option<MenuKeys>,
}

/// Keys that choose something in a menu. The program hears them as all others, and not the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuKeys {
    /// Command is held.
    pub command: bool,
    /// Shift is held.
    pub shift: bool,
    /// Option is held.
    pub alt: bool,
    /// A small letter, a sign, or the name of a key that types nothing, such as `f5`.
    pub key: String,
}

impl MenuEntry {
    /// Reads menus that are written with a line for each entry, and a tab between its parts:
    ///
    /// - `menu` and its title, and `end`,
    /// - `line`,
    /// - `item` or `settings`, its number, `on` or `off`, its keys, and its title. The keys are `c`, `s` and `a` for Command, Shift and Option,
    ///   then a space and the key. Nothing stands there if it has none.
    ///
    /// What isn't one of these is left out. `behind` is about all of them.
    pub fn read(text: &str, behind: bool) -> Vec<Self> {
        let entries = text.lines();
        entries
            .filter_map(|line| Self::read_line(line, behind))
            .collect()
    }

    fn read_line(line: &str, behind: bool) -> Option<Self> {
        let mut parts = line.split('\t');
        let kind = parts.next()?;
        match kind {
            "menu" => Some(Self::Begin(parts.next()?.to_owned())),
            "end" => Some(Self::End),
            "line" => Some(Self::Line),
            "item" | "settings" => {
                let item = MenuItem {
                    number: parts.next()?.parse().ok()?,
                    enabled: parts.next()? == "on",
                    behind,
                    keys: MenuKeys::read(parts.next()?),
                    title: parts.next()?.to_owned(),
                };
                Some(if kind == "item" {
                    Self::Item(item)
                } else {
                    Self::Settings(item)
                })
            }
            _ => None,
        }
    }
}

impl MenuKeys {
    fn read(text: &str) -> Option<Self> {
        let (held, key) = text.split_once(' ')?;
        (!key.is_empty()).then(|| Self {
            command: held.contains('c'),
            shift: held.contains('s'),
            alt: held.contains('a'),
            key: key.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_menus() {
        let text = "menu\tFile\nitem\t0\ton\tcs n\tNew note\nline\nitem\t1\toff\t\tDelete\nend\nsettings\t2\ton\tc ,\tSettings…\nodd\nitem\tx";
        let item = |number, title: &str, enabled, keys| MenuItem {
            number,
            title: title.to_owned(),
            enabled,
            behind: true,
            keys,
        };
        let keys = |shift, key: &str| MenuKeys {
            command: true,
            shift,
            alt: false,
            key: key.to_owned(),
        };
        let wanted = [
            MenuEntry::Begin("File".to_owned()),
            MenuEntry::Item(item(0, "New note", true, Some(keys(true, "n")))),
            MenuEntry::Line,
            MenuEntry::Item(item(1, "Delete", false, None)),
            MenuEntry::End,
            MenuEntry::Settings(item(2, "Settings…", true, Some(keys(false, ",")))),
        ];
        assert_eq!(MenuEntry::read(text, true), wanted);
    }
}
