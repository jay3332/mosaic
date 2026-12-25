//! What a terminal is asked, and the modes that it is put into for a program.

use crate::app::Options;
use crate::caps::Capabilities;

/// Asks what it can do. The last answer is that to a question which every terminal answers.
///
/// With `probe` it is also tried out how it measures and repeats letters. That needs a second line which may be
/// overwritten: in the first one the answers would look like keys.
pub(crate) fn questions(capabilities: &Capabilities, probe: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    if !capabilities.can_be_asked {
        out.extend_from_slice(COLORS);
        out.extend_from_slice(ATTRIBUTES);
        return out;
    }
    for mode in ["2026", "2027", "2031", "1016", "69"] {
        out.extend_from_slice(b"\x1b[?");
        out.extend_from_slice(mode.as_bytes());
        out.extend_from_slice(b"$p");
    }
    out.extend_from_slice(b"\x1b[?u\x1b[>0q\x1b[16t");
    out.extend_from_slice(COLORS);
    // A color that needs all of them, and what became of it.
    if capabilities.takes_strings {
        out.extend_from_slice(b"\x1b[48;2;17;34;51m\x1bP$qm\x1b\\\x1b[m");
    }
    if probe {
        // Hidden, and gone before anyone could see it.
        out.extend_from_slice(b"\x1b[8m\x1b[2H");
        // Tmux only repeats letters of ASCII.
        out.extend_from_slice("─".as_bytes());
        out.extend_from_slice(b"\x1b[3b\x1b[6n\r\x1b[K");
        out.extend_from_slice("\u{1F469}\u{200D}\u{1F680}".as_bytes());
        out.extend_from_slice(b"\x1b[6n\x1b[m\r\x1b[K\x1b[H");
    }
    out.extend_from_slice(ATTRIBUTES);
    out
}

/// The question that every terminal answers.
pub(crate) const ATTRIBUTES: &[u8] = b"\x1b[c";

/// Asks for the colors.
pub(crate) const COLORS: &[u8] = b"\x1b]10;?\x1b\\\x1b]11;?\x1b\\";

/// Asks whether it has seen everything that was sent before.
pub(crate) const READY: &[u8] = b"\x1b[5n";

/// Asks for the clipboard.
pub(crate) const CLIPBOARD: &[u8] = b"\x1b]52;c;?\x1b\\";

/// Turns modes on and off again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Modes {
    pub on: Vec<u8>,
    pub off: Vec<u8>,
    /// Each of them.
    all: Vec<(&'static str, &'static str)>,
}

impl Modes {
    /// The place that the program paints to. The other modes come after it.
    pub fn place(capabilities: &Capabilities, options: &Options) -> Self {
        let mut out = Self::default();
        // Letters that go over the edge would move everything.
        out.pair("\x1b[?7l", "\x1b[?7h");
        if options.full_screen {
            out.pair("\x1b[?1049h", "\x1b[?1049l");
        }
        if !options.title.is_empty() && !capabilities.is_basic {
            out.pair("\x1b[22;2t", "\x1b[23;2t");
            out.on.extend_from_slice(&title(&options.title));
        }
        // Whatever it was doing ends here.
        out.off.splice(0..0, *b"\x1b[m\x1b[?25h");
        out
    }

    /// The modes that depend on what it can do.
    pub fn new(capabilities: &Capabilities, options: &Options) -> Self {
        let mut out = Self::default();
        out.pair("\x1b[?2004h", "\x1b[?2004l");
        if !capabilities.is_basic {
            out.pair("\x1b[?1004h", "\x1b[?1004l");
            out.pair("\x1b[5 q", "\x1b[0 q");
        }
        if options.full_screen && options.mouse {
            // The old ones first, for terminals that don't know the newer ones.
            out.pair(
                "\x1b[?1000h\x1b[?1002h\x1b[?1003h",
                "\x1b[?1003l\x1b[?1002l\x1b[?1000l",
            );
            out.pair("\x1b[?1006h", "\x1b[?1006l");
            if capabilities.fine_mouse && capabilities.cell.is_some() {
                out.pair("\x1b[?1016h", "\x1b[?1016l");
            }
        }
        if capabilities.modern_keys {
            // Escape can be told from other keys, keys that are held are marked, and shortcuts work in all layouts.
            out.pair("\x1b[>7u", "\x1b[<u");
        } else if capabilities.can_be_asked {
            out.pair("\x1b[>4;1m", "\x1b[>4m");
        }
        if capabilities.can_join {
            out.pair("\x1b[?2027h", "\x1b[?2027l");
        }
        if capabilities.tells_colors {
            out.pair("\x1b[?2031h", "\x1b[?2031l");
        }
        if capabilities.synchronizes {
            // If the program ends in the middle of an update.
            out.pair("", "\x1b[?2026l");
        }
        out
    }

    /// What has to be sent if others are wanted instead: only the difference.
    pub fn change_to(&self, others: &Self) -> Vec<u8> {
        let only = |a: &Self, b: &Self| {
            let all = a.all.iter().filter(|mode| !b.all.contains(mode));
            all.copied().collect::<Vec<_>>()
        };
        let off = only(self, others).into_iter().rev().map(|(_, off)| off);
        let on = only(others, self).into_iter().map(|(on, _)| on);
        off.chain(on).collect::<String>().into_bytes()
    }

    /// The last that is turned on is the first to be turned off.
    fn pair(&mut self, on: &'static str, off: &'static str) {
        self.all.push((on, off));
        self.on.extend_from_slice(on.as_bytes());
        self.off.splice(0..0, off.bytes());
    }
}

/// Changes the title of the window.
pub(crate) fn title(title: &str) -> Vec<u8> {
    let mut out = b"\x1b]2;".to_vec();
    out.extend(
        title
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .bytes(),
    );
    out.extend_from_slice(b"\x1b\\");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything that is turned on is turned off again, in the opposite order.
    #[test]
    fn ends_what_it_starts() {
        let capabilities = Capabilities {
            modern_keys: true,
            can_join: true,
            fine_mouse: true,
            tells_colors: true,
            cell: Some((8, 16)),
            ..Capabilities::default()
        };
        let options = Options {
            title: "A\x07B".into(),
            ..Options::default()
        };
        let modes = |bytes: &[u8], end: char| -> Vec<String> {
            let text = String::from_utf8(bytes.to_vec()).unwrap();
            let all = text.split("\x1b[?").skip(1);
            all.filter_map(|part| {
                let (number, _) = part.split_once(end)?;
                number
                    .bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| number.to_owned())
            })
            .collect()
        };
        for all in [
            Modes::new(&capabilities, &options),
            Modes::place(&capabilities, &options),
        ] {
            let mut off = modes(&all.off, 'l');
            off.extend(modes(&all.on, 'l'));
            let mut on = modes(&all.on, 'h');
            on.extend(modes(&all.off, 'h').into_iter().filter(|m| m != "25"));
            on.sort();
            off.sort();
            assert_eq!(on, off);
        }
        // Only what is different is sent when more is known.
        let (few, many) = (Capabilities::default(), &capabilities);
        let (few, many) = (Modes::new(&few, &options), Modes::new(many, &options));
        let change = |from: &Modes, to: &Modes| String::from_utf8(from.change_to(to)).unwrap();
        assert_eq!(
            change(&few, &many),
            "\x1b[>4m\x1b[?1016h\x1b[>7u\x1b[?2027h\x1b[?2031h"
        );
        assert_eq!(
            change(&many, &few),
            "\x1b[?2031l\x1b[?2027l\x1b[<u\x1b[?1016l\x1b[>4;1m"
        );
        assert!(change(&few, &few).is_empty());
        let place = String::from_utf8(Modes::place(&capabilities, &options).on).unwrap();
        assert!(place.contains("\x1b]2;AB\x1b\\"));
    }
}
