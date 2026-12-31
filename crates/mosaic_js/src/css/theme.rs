//! Themes: which of them a page can show, and the values of tokens in each.

use std::collections::BTreeSet;

use mosaic_ir::style::Constant;
use mosaic_ir::{Expr, Program, ThemeId, TokenId};

use super::Options;
use super::value::boolean;
use super::when::{Fact, When};

/// The theme of a part of a page, or of all of it: the one that it has in the light, and the one in the dark. If something around it follows the page, it
/// does so too, and these are two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pair {
    /// While the page is light.
    pub light: ThemeId,
    /// While the page is dark.
    pub dark: ThemeId,
}

impl From<ThemeId> for Pair {
    fn from(theme: ThemeId) -> Self {
        Self {
            light: theme,
            dark: theme,
        }
    }
}

impl Pair {
    /// Whether it is another theme in the dark.
    pub fn follows(self) -> bool {
        self.light != self.dark
    }

    /// The value of `data-theme`.
    pub fn name(self, program: &Program) -> String {
        let [light, dark] = [self.light, self.dark].map(|id| program.themes[id].name);
        match self.follows() {
            true => format!("{light}-{dark}"),
            false => light.to_string(),
        }
    }
}

/// A theme in the place where it is used.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mode {
    pub theme: ThemeId,
    pub place: Place,
    pub is_dark: bool,
    /// For a part, all that it has.
    pub part: Pair,
    /// It is there for people who want more contrast, in the place of the one of these that isn't.
    pub has_contrast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// On the page, unless something else is said.
    Page,
    /// On the page, when it is dark.
    Dark,
    /// In a part of the page, or on all of it when the program says so.
    Part,
    /// The same, when the page is dark, for a part that has another one then. It comes right behind that one.
    PartInDark,
}

impl Place {
    pub const fn is_part(self) -> bool {
        matches!(self, Self::Part | Self::PartInDark)
    }
}

/// The themes of a page, the usual one first.
#[derive(Debug)]
pub(crate) struct Themes<'p> {
    program: &'p Program,
    pub modes: Vec<Mode>,
    /// The parts that can be in each part, as [`Options::inside`].
    inside: BTreeSet<(Pair, Pair)>,
    /// The program can choose between light and dark.
    sets_dark: bool,
    /// Something always says whether the page is dark, and it needn't be what the device says.
    is_part: bool,
}

impl<'p> Themes<'p> {
    /// The themes of the options are those that the program sets for a view, or by itself for the page.
    pub fn new(program: &'p Program, options: &Options<'_>) -> Self {
        let dark_token = named_token(program, "look.dark");
        let is_dark = |id: ThemeId| {
            let value = dark_token.and_then(|token| program.themes[id].values.get(token));
            value.is_some_and(boolean)
        };
        let (light, dark) = match &program.app {
            Some(app) => (Some(app.theme), Some(app.dark_theme)),
            None if program.themes.is_empty() => (None, None),
            None => (Some(program.usual.light), Some(program.usual.dark)),
        };
        let mode = |theme, place| Mode {
            theme,
            place,
            is_dark: is_dark(theme) || place == Place::Dark && dark_token.is_none(),
            part: theme.into(),
            has_contrast: false,
        };
        let mut modes: Vec<Mode> = light.map(|id| mode(id, Place::Page)).into_iter().collect();
        modes.extend(
            dark.filter(|id| light != Some(*id))
                .map(|id| mode(id, Place::Dark)),
        );
        for &part in &options.themes {
            if modes
                .iter()
                .any(|m| m.place == Place::Part && m.part == part)
            {
                continue;
            }
            modes.push(Mode {
                part,
                ..mode(part.light, Place::Part)
            });
            if part.follows() {
                modes.push(Mode {
                    part,
                    ..mode(part.dark, Place::PartInDark)
                });
            }
        }
        let more = modes.iter().filter_map(|mode| {
            Some(Mode {
                theme: program.with_contrast(mode.theme)?,
                has_contrast: true,
                ..mode.clone()
            })
        });
        let more: Vec<Mode> = more.collect();
        modes.extend(more);
        Self {
            program,
            modes,
            inside: options.inside.clone(),
            sets_dark: options.sets_dark,
            is_part: options.is_part,
        }
    }

    /// Whether the page has colors of its own for people who want more contrast.
    pub fn has_contrast(&self) -> bool {
        self.modes.iter().any(|mode| mode.has_contrast)
    }

    /// The mode in whose place another one is for people who want more contrast.
    pub fn without_contrast(&self, mode: &Mode) -> Option<usize> {
        let count = self.modes.len() / 2;
        let at = self.modes.iter().position(|other| other == mode)?;
        mode.has_contrast.then(|| at - count)
    }

    /// Whether the page has a dark form.
    pub fn has_dark(&self) -> bool {
        self.modes.iter().any(|mode| mode.place == Place::Dark)
    }

    /// Whether the program can choose the dark form.
    pub const fn sets_dark(&self) -> bool {
        self.sets_dark
    }

    /// The value of a token.
    pub fn value(&self, mode: &Mode, token: TokenId) -> Option<&'p Expr> {
        self.program.themes[mode.theme].values.get(token)
    }

    /// The values of a token, one for each mode.
    pub fn values(&self, token: TokenId) -> Vec<Expr> {
        let values = self.modes.iter().filter_map(|mode| self.value(mode, token));
        values.cloned().collect()
    }

    /// The value of a token that has the same in every mode.
    pub fn constant(&self, token: TokenId) -> Option<Constant> {
        let mut values = self
            .modes
            .iter()
            .map(|mode| Constant::new(self.value(mode, token)?));
        let first = values.next()??;
        values.all(|v| v.as_ref() == Some(&first)).then_some(first)
    }

    /// The selector for a part.
    pub fn attribute(&self, part: Pair) -> String {
        format!("[data-theme={}]", part.name(self.program))
    }

    /// When a view is in a part, and in none that is in that one.
    fn in_part(&self, part: Pair) -> When {
        let mut when = When::fact(Fact::Around(self.attribute(part)));
        // shortcut: for two parts that can both be in the other one, it only asks whether they are anywhere around.
        let inner = self.inside.iter().filter(|(outer, inner)| {
            *outer == part && inner != outer && !self.inside.contains(&(*inner, *outer))
        });
        for (_, inner) in inner {
            when = when.and(&When::fact(Fact::Around(self.attribute(*inner))).not());
        }
        when
    }

    /// When a mode is in use, for the views in it.
    pub fn when(&self, mode: &Mode) -> When {
        if self.has_contrast() {
            let more = When::fact(Fact::MoreContrast);
            let more = if mode.has_contrast { more } else { more.not() };
            return self.in_contrast(mode).and(&more);
        }
        self.in_contrast(mode)
    }

    /// The same without a word about contrast.
    fn in_contrast(&self, mode: &Mode) -> When {
        if mode.place.is_part() {
            let when = self.in_part(mode.part);
            return match (mode.part.follows(), mode.place) {
                (false, _) => when,
                (true, Place::PartInDark) => when.and(&self.dark_page()),
                (true, _) => when.and(&self.dark_page().not()),
            };
        }
        let mut when = match (self.has_dark(), mode.place) {
            (false, _) => When::always(),
            (true, Place::Dark) => self.dark_page(),
            (true, _) => self.dark_page().not(),
        };
        let parts = self.modes.iter().filter(|m| !m.has_contrast);
        for part in parts.filter(|m| m.place == Place::Part) {
            when = when.and(&When::fact(Fact::Around(self.attribute(part.part))).not());
        }
        when
    }

    fn dark_page(&self) -> When {
        let device = When::fact(Fact::DarkDevice);
        let says = |dark: &str| When::fact(Fact::Page(format!("[data-dark=\"{dark}\"]")));
        if self.is_part {
            return says("1");
        }
        if !self.sets_dark {
            return device;
        }
        device.and(&says("0").not()).or(says("1"))
    }

    /// When the theme in use is a dark one.
    pub fn dark(&self) -> When {
        let mut when = When::never();
        let (mut all, mut none) = (true, true);
        for mode in self.modes.iter().filter(|mode| !mode.has_contrast) {
            if mode.is_dark {
                when = when.or(self.in_contrast(mode));
            }
            all &= mode.is_dark;
            none &= !mode.is_dark;
        }
        match (none, all) {
            (true, _) => When::never(),
            (_, true) => When::always(),
            _ => when,
        }
    }
}

/// The token with this name.
pub(crate) fn named_token(program: &Program, name: &str) -> Option<TokenId> {
    let mut tokens = program.tokens.iter_enumerated();
    tokens
        .find(|(_, token)| token.name.as_str() == name)
        .map(|(id, _)| id)
}
