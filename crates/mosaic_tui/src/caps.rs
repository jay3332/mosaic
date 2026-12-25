//! What a terminal can do: guessed from the environment, then asked.

use crate::color::{Depth, is_dark};
use crate::input::Reply;

/// How a terminal shows pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Graphics {
    /// Not at all, or only in ways that don't go with text. Two colors per cell have to do.
    #[default]
    None,
    /// The protocol of Kitty, with characters that stand for parts of a picture.
    Kitty,
    /// The protocol of iTerm2.
    Iterm,
    /// Sixel.
    Sixel,
}

/// What a terminal can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    /// Colors.
    pub colors: Depth,
    /// Its own color for letters, `0xRRGGBBff`.
    pub foreground: u32,
    /// Its own color behind them.
    pub background: u32,
    /// Shows several changes at once (mode 2026).
    pub synchronizes: bool,
    /// Takes everything that a person sees as one character as one (mode 2027, or by itself).
    pub joins: bool,
    /// Can be told to do so.
    pub can_join: bool,
    /// Tells when its colors change (mode 2031).
    pub tells_colors: bool,
    /// The protocol of Kitty for keys.
    pub modern_keys: bool,
    /// Tells where the mouse is in pixels (mode 1016), which are `cell` of these per cell.
    pub fine_mouse: bool,
    /// Pixels of a cell, if known.
    pub cell: Option<(u32, u32)>,
    /// Pictures.
    pub graphics: Graphics,
    /// Fills what it erases with the color that is on.
    pub erases_in_color: bool,
    /// Scrolls parts of rows, too (mode 69).
    pub margins: bool,
    /// Repeats a character when told how often.
    pub repeats: bool,
    /// Has only the characters of old PCs.
    pub is_basic: bool,
    /// Understands questions and drops those that it doesn't know, instead of showing them.
    pub can_be_asked: bool,
    /// Tells its colors, although it shows other questions.
    pub has_colors: bool,
    /// Keeps strings to itself that it doesn't know (DCS). GNU Screen passes them on without what makes them strings.
    pub takes_strings: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            colors: Depth::True,
            foreground: 0xe4e4_e7ff,
            background: 0x0000_00ff,
            synchronizes: false,
            joins: false,
            can_join: false,
            tells_colors: false,
            modern_keys: false,
            fine_mouse: false,
            cell: None,
            graphics: Graphics::None,
            erases_in_color: true,
            margins: false,
            repeats: false,
            is_basic: false,
            can_be_asked: true,
            has_colors: false,
            takes_strings: true,
        }
    }
}

/// Parts of `TERM` or `TERM_PROGRAM` of terminals with all colors that don't always say so.
const TRUE_COLORS: [&str; 16] = [
    "kitty",
    "alacritty",
    "wezterm",
    "ghostty",
    "foot",
    "contour",
    "rio",
    "iterm",
    "vscode",
    "hyper",
    "mintty",
    "tabby",
    "warp",
    "zed",
    "konsole",
    "direct",
];

impl Capabilities {
    /// What the environment tells. `var` returns environment variables.
    ///
    /// Returns nothing if it is no place for a program that moves the cursor: `TERM=dumb`, or none at all.
    pub fn guess(var: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let get = |name| var(name).unwrap_or_default();
        let term = get("TERM").to_ascii_lowercase();
        let program = get("TERM_PROGRAM").to_ascii_lowercase();
        let is_windows = cfg!(windows);
        if term == "dumb" || term.is_empty() && !is_windows {
            return None;
        }
        let mut out = Self::default();
        let is_multiplexer = term.starts_with("screen") || term.starts_with("tmux");
        let is_tmux = !get("TMUX").is_empty() || term.starts_with("tmux");
        let color = get("COLORTERM").to_ascii_lowercase();
        let has_true = color == "truecolor"
            || color == "24bit"
            || !get("WT_SESSION").is_empty()
            // Within another program, the name is that of what is around it.
            || !is_multiplexer && TRUE_COLORS.iter().any(|t| term.contains(t) || program.contains(t));
        let is_apple = program == "apple_terminal";
        // That of macOS has them since version 26, and says so in `COLORTERM`. Before, they came out wrong.
        let version = get("TERM_PROGRAM_VERSION");
        let version = version.split('.').next().and_then(|n| n.parse().ok());
        let is_old_apple = is_apple && version.is_none_or(|n: u32| n < 465);
        out.colors = if has_true && !is_old_apple {
            Depth::True
        } else if term.contains("256") || is_multiplexer || is_apple {
            Depth::Indexed
        } else if term == "vt100" || term == "vt220" || term.contains("mono") {
            Depth::None
        } else if is_windows {
            Depth::True
        } else {
            Depth::Ansi
        };
        if !get("NO_COLOR").is_empty() {
            out.colors = Depth::None;
        }
        out.is_basic = term == "linux" || term.starts_with("vt");
        out.can_be_asked = !out.is_basic && !is_apple;
        out.has_colors = is_apple;
        out.takes_strings = is_tmux || !term.starts_with("screen");
        out.erases_in_color = !is_apple && (is_tmux || !term.starts_with("screen"));
        // Only a number of the 16: the last one is what is behind.
        let behind = get("COLORFGBG");
        let behind = behind.rsplit(';').next().and_then(|n| n.parse().ok());
        if let Some(7 | 9..=15) = behind {
            (out.foreground, out.background) = (0x1818_1bff, 0xffff_ffff);
        }
        Some(out)
    }

    /// Whether what is behind letters is dark.
    pub fn is_dark(&self) -> bool {
        is_dark(self.background)
    }

    /// Takes in an answer. Whether it changed something.
    pub fn learn(&mut self, reply: &Reply) -> bool {
        let before = self.clone();
        match reply {
            Reply::Mode(mode, state) => {
                let has = matches!(state, 1..=3);
                match mode {
                    2026 => self.synchronizes = has,
                    2027 => {
                        self.can_join = has;
                        self.joins |= has;
                    }
                    2031 => self.tells_colors = has,
                    1016 => self.fine_mouse = has,
                    69 => self.margins = has,
                    _ => {}
                }
            }
            Reply::Keyboard(_) => self.modern_keys = true,
            Reply::Color(10, color) => self.foreground = *color,
            Reply::Color(_, color) => self.background = *color,
            Reply::Cell(width, height) if *width > 0 && *height > 0 => {
                self.cell = Some((*width, *height));
            }
            // It understood the color that was only in question. Someone who wants none still gets none.
            Reply::Style(style) if self.colors != Depth::None => {
                let digits = |c: char| c.is_ascii_digit();
                let numbers: Vec<&str> = style.split(|c| !digits(c)).collect();
                if numbers.windows(3).any(|w| w == ["17", "34", "51"]) {
                    self.colors = Depth::True;
                }
            }
            Reply::Name(name) => self.meet(&name.to_ascii_lowercase()),
            Reply::Attributes(all) if self.graphics == Graphics::None && all.contains(&4) => {
                self.graphics = Graphics::Sixel;
            }
            _ => {}
        }
        *self != before
    }

    /// Takes in its name. Whether it has pictures can be asked, but not whether they go with text.
    fn meet(&mut self, name: &str) {
        let is = |start: &str| name.starts_with(start);
        if is("kitty") || is("ghostty") {
            self.graphics = Graphics::Kitty;
        } else if is("iterm2") || is("wezterm") {
            self.graphics = Graphics::Iterm;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(vars: &[(&str, &str)]) -> Option<Capabilities> {
        Capabilities::guess(|name| {
            let found = vars.iter().find(|(n, _)| *n == name)?;
            Some(found.1.to_string())
        })
    }

    #[test]
    fn colors() {
        let depth = |vars: &[(&str, &str)]| guess(vars).map(|c| c.colors);
        let term = |term| ("TERM", term);
        assert_eq!(depth(&[term("dumb")]), None);
        assert_eq!(depth(&[term("xterm")]), Some(Depth::Ansi));
        assert_eq!(depth(&[term("linux")]), Some(Depth::Ansi));
        assert_eq!(depth(&[term("xterm-256color")]), Some(Depth::Indexed));
        assert_eq!(depth(&[term("xterm-kitty")]), Some(Depth::True));
        assert_eq!(depth(&[term("vt100")]), Some(Depth::None));
        let all = ("COLORTERM", "truecolor");
        assert_eq!(depth(&[term("xterm-256color"), all]), Some(Depth::True));
        assert_eq!(
            depth(&[term("tmux-256color"), ("TERM_PROGRAM", "tmux")]),
            Some(Depth::Indexed)
        );
        let none = ("NO_COLOR", "1");
        assert_eq!(depth(&[term("xterm-kitty"), all, none]), Some(Depth::None));
        assert_eq!(
            depth(&[term("xterm-kitty"), ("NO_COLOR", "")]),
            Some(Depth::True)
        );
        let apple = ("TERM_PROGRAM", "Apple_Terminal");
        assert_eq!(
            depth(&[term("xterm-256color"), apple]),
            Some(Depth::Indexed)
        );
        let of = |version| ("TERM_PROGRAM_VERSION", version);
        assert_eq!(
            depth(&[term("xterm-256color"), apple, all, of("455.1")]),
            Some(Depth::Indexed)
        );
        assert_eq!(
            depth(&[term("xterm-256color"), apple, all, of("466")]),
            Some(Depth::True)
        );
    }

    /// GNU Screen shows strings that it doesn't know as letters, but tmux calls itself the same.
    #[test]
    fn strings_go_to_those_that_take_them() {
        let takes = |vars: &[(&str, &str)]| guess(vars).unwrap().takes_strings;
        assert!(takes(&[("TERM", "xterm-256color")]));
        assert!(takes(&[("TERM", "tmux-256color")]));
        assert!(!takes(&[("TERM", "screen.xterm-256color")]));
        assert!(takes(&[
            ("TERM", "screen"),
            ("TMUX", "/tmp/tmux-0/default,1,0")
        ]));
    }

    #[test]
    fn learns() {
        let mut c = guess(&[("TERM", "xterm-256color"), ("COLORFGBG", "0;15")]).unwrap();
        assert!(!c.is_dark());
        assert!(c.learn(&Reply::Color(11, 0x1010_10ff)));
        assert!(c.is_dark());
        assert!(!c.learn(&Reply::Mode(2026, 0)));
        assert!(c.learn(&Reply::Mode(2026, 2)));
        assert!(c.learn(&Reply::Style("0;48:2::17:34:51m".into())));
        assert_eq!(c.colors, Depth::True);
        assert!(c.learn(&Reply::Attributes(vec![62, 4, 22])));
        assert_eq!(c.graphics, Graphics::Sixel);
        c.learn(&Reply::Name("kitty(0.35.2)".into()));
        assert_eq!(c.graphics, Graphics::Kitty);
        // Someone who doesn't want colors doesn't get them because there are some.
        c.colors = Depth::None;
        assert!(!c.learn(&Reply::Style("48;2;17;34;51m".into())));
    }
}
