//! How text for people looks: colors, and how much fits in a line.

use std::borrow::Cow;
use std::env;
use std::io::IsTerminal;

#[cfg(any(unix, windows))]
use terminal_size::terminal_size_of;
use unicode_width::UnicodeWidthChar;

/// In a browser there are no terminals.
#[cfg(not(any(unix, windows)))]
fn terminal_size_of<T>(_: T) -> Option<(terminal_size::Width, terminal_size::Height)> {
    None
}

/// When to use colors.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Color {
    /// On terminals that want them.
    #[default]
    Auto,
    /// Always.
    Always,
    /// Never.
    Never,
}

/// How to write text for people. The default has no colors and no limit, as files, pipes and agents want it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    /// Whether there are colors.
    pub color: bool,
    /// Columns of the terminal, if it is one.
    pub width: Option<usize>,
}

impl Style {
    /// The style for standard output.
    pub fn for_stdout(color: Color) -> Self {
        let output = std::io::stdout();
        let is_terminal = output.is_terminal();
        let size = is_terminal.then(|| terminal_size_of(output));
        Self::of(color, is_terminal, size.flatten(), &|name| {
            env::var(name).ok()
        })
    }

    /// The style for standard error.
    pub fn for_stderr(color: Color) -> Self {
        let output = std::io::stderr();
        let is_terminal = output.is_terminal();
        let size = is_terminal.then(|| terminal_size_of(output));
        Self::of(color, is_terminal, size.flatten(), &|name| {
            env::var(name).ok()
        })
    }

    fn of(
        color: Color,
        is_terminal: bool,
        size: Option<(terminal_size::Width, terminal_size::Height)>,
        variable: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        let is_set = |name: &str| variable(name).is_some_and(|value| !value.is_empty());
        let forced = ["CLICOLOR_FORCE", "FORCE_COLOR"]
            .into_iter()
            .any(|name| variable(name).is_some_and(|v| !v.is_empty() && v != "0"));
        let color = match color {
            Color::Always => true,
            Color::Never => false,
            // See https://no-color.org.
            Color::Auto if is_set("NO_COLOR") => false,
            Color::Auto if forced => true,
            Color::Auto => is_terminal && understands_colors(variable),
        };
        // A width of 0 is what some programs say that only pretend to be terminals.
        let width = size
            .map(|(width, _)| usize::from(width.0))
            .filter(|w| *w > 0);
        Self { color, width }
    }

    fn paint(self, codes: &str, text: &str) -> String {
        if self.color && !text.is_empty() {
            format!("\x1b[{codes}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    /// For headings and what matters most.
    pub fn bold(self, text: &str) -> String {
        self.paint("1", text)
    }
    /// For what frames the rest.
    pub fn dim(self, text: &str) -> String {
        self.paint("2", text)
    }
    /// For errors.
    pub fn error(self, text: &str) -> String {
        self.paint("1;31", text)
    }
    /// For warnings.
    pub fn warning(self, text: &str) -> String {
        self.paint("1;33", text)
    }
    /// For what explains something.
    pub fn info(self, text: &str) -> String {
        self.paint("36", text)
    }
    /// For success, and what is added.
    pub fn good(self, text: &str) -> String {
        self.paint("32", text)
    }
    /// For what is taken away.
    pub fn bad(self, text: &str) -> String {
        self.paint("31", text)
    }
    /// For names that can be typed: commands, options, components.
    pub fn name(self, text: &str) -> String {
        self.paint("1;36", text)
    }

    /// A line that stays one for programs that read it, and breaks between words in a terminal that is too narrow for it.
    /// `used` is what the line has already.
    pub fn fitting(self, text: &str, used: usize) -> String {
        match self.width {
            Some(room) if used + width(text) > room => self.wrap(text, used, 4),
            _ => text.to_owned(),
        }
    }

    /// Breaks a paragraph into lines that fit in the terminal, or in 100 columns, all but the first with `indent` spaces
    /// in front. `used` is what the first line has already.
    pub fn wrap(self, text: &str, used: usize, indent: usize) -> String {
        let room = self
            .width
            .unwrap_or(LINE)
            .clamp(40.min(indent + NARROW), LINE.max(indent + 20));
        let mut out = String::with_capacity(text.len());
        let mut at = used;
        let mut first = true;
        for word in text.split_whitespace() {
            let width = width(word);
            if !first && at + 1 + width > room {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', indent));
                at = indent;
            } else if !first {
                out.push(' ');
                at += 1;
            }
            out.push_str(word);
            at += width;
            first = false;
        }
        out
    }
}

/// A sentence with `code` in it: on terminals with colors, the code gets one.
pub fn prose(text: &str, style: Style) -> String {
    let text = printable(text);
    if !style.color {
        return text.into_owned();
    }
    let mut out = String::with_capacity(text.len());
    for (i, part) in text.split('`').enumerate() {
        // Each word is painted alone, because lines are broken between them.
        if i % 2 == 0 {
            out.push_str(part);
        } else {
            let words = part.split(' ').map(|word| style.info(word));
            out.push_str(&words.collect::<Vec<_>>().join(" "));
        }
    }
    out
}

/// Two columns: something, and what it is. `indent` is the space in front of both. Where there is no room for a second column,
/// it stands below the first.
pub fn table(rows: &[(String, String)], style: Style, indent: usize) -> String {
    // Something long gets a line of its own, so that it doesn't push all the others away.
    let widths = rows.iter().map(|(name, _)| width(name));
    let column = widths.filter(|width| *width <= COLUMN).max();
    let column = column.unwrap_or(COLUMN);
    let mut out = String::new();
    if style.width.unwrap_or(LINE) < indent + column + 2 + NARROW * 2 {
        for (name, text) in rows {
            if !name.is_empty() {
                out.extend(std::iter::repeat_n(' ', indent));
                out.push_str(name);
                out.push('\n');
            }
            if !text.is_empty() {
                let at = indent + 2;
                out.extend(std::iter::repeat_n(' ', at));
                out.push_str(&style.wrap(text, at, at));
                out.push('\n');
            }
        }
        return out;
    }
    for (name, text) in rows {
        out.extend(std::iter::repeat_n(' ', indent));
        out.push_str(name);
        if !text.is_empty() {
            let at = indent + column + 2;
            let used = width(name);
            if used > column {
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', at));
            } else {
                out.extend(std::iter::repeat_n(' ', column - used + 2));
            }
            out.push_str(&style.wrap(text, at, at));
        }
        out.push('\n');
    }
    out
}

/// How wide the first column of a [`table`] is at most.
const COLUMN: usize = 34;

/// How wide paragraphs are at most.
const LINE: usize = 100;

/// How wide they are at least, however little room there is.
const NARROW: usize = 16;

/// Whether a terminal shows colors when it is sent the usual codes.
fn understands_colors(variable: &dyn Fn(&str) -> Option<String>) -> bool {
    match variable("TERM").as_deref() {
        Some("dumb") => false,
        Some(_) => true,
        // The old console of Windows prints the codes. The programs that don't, say who they are.
        None => {
            !cfg!(windows)
                || ["WT_SESSION", "ANSICON", "ConEmuANSI", "TERM_PROGRAM"]
                    .into_iter()
                    .any(|name| variable(name).is_some_and(|value| value != "OFF"))
        }
    }
}

/// How many columns a text takes in a terminal. Codes for colors take none.
pub fn width(text: &str) -> usize {
    let mut width = 0;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            chars.by_ref().find(|c| *c == 'm');
        } else {
            width += char_width(c);
        }
    }
    width
}

/// The beginning of a text without codes for colors that fits in so many columns, with `…` where something is missing.
pub fn cut(text: &str, room: usize) -> Cow<'_, str> {
    if width(text) <= room {
        return Cow::Borrowed(text);
    }
    let mut out = String::new();
    let mut left = room.saturating_sub(1);
    for c in text.chars() {
        let width = char_width(c);
        if width > left {
            break;
        }
        left -= width;
        out.push(c);
    }
    if room > 0 {
        out.push('…');
    }
    Cow::Owned(out)
}

/// Columns and lines of the terminal behind standard error, if lines can be written there again. The logs of machines that build keep
/// everything that was ever written, so it isn't for them.
pub fn room() -> Option<(usize, usize)> {
    let output = std::io::stderr();
    let variable = |name: &str| env::var(name).ok();
    if !output.is_terminal() || !can_go_back(&variable) {
        return None;
    }
    let (columns, lines) = terminal_size_of(output)?;
    Some((columns.0.into(), lines.0.into())).filter(|(columns, lines)| *columns > 0 && *lines > 0)
}

fn can_go_back(variable: &dyn Fn(&str) -> Option<String>) -> bool {
    let is_machine = variable("CI").is_some_and(|value| !value.is_empty() && value != "false");
    !is_machine && understands_colors(variable)
}

/// How many columns a character takes.
pub(crate) fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

/// Whether a character would do something to a terminal other than appear in it, or change the order of what is around it
/// so that code reads differently from what it is.
pub(crate) fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{61c}')
}

/// A text without characters that a terminal would obey, such as escapes in the source of a program.
pub fn printable(text: &str) -> Cow<'_, str> {
    if text.chars().any(is_unsafe) {
        let shown = text
            .chars()
            .map(|c| if is_unsafe(c) { '\u{fffd}' } else { c });
        Cow::Owned(shown.collect())
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(setting: Color, is_terminal: bool, variables: &[(&str, &str)]) -> bool {
        let get = |name: &str| {
            let found = variables.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| (*value).to_owned())
        };
        Style::of(setting, is_terminal, None, &get).color
    }

    #[test]
    fn colors_only_where_they_are_wanted() {
        let term = ("TERM", "xterm-256color");
        assert!(color(Color::Auto, true, &[term]));
        assert!(!color(Color::Auto, false, &[term]));
        assert!(!color(Color::Auto, true, &[("TERM", "dumb")]));
        assert!(!color(Color::Auto, true, &[term, ("NO_COLOR", "1")]));
        assert!(color(Color::Auto, true, &[term, ("NO_COLOR", "")]));
        assert!(color(Color::Auto, false, &[("CLICOLOR_FORCE", "1")]));
        assert!(!color(Color::Auto, false, &[("FORCE_COLOR", "0")]));
        assert!(!color(Color::Never, true, &[term, ("FORCE_COLOR", "1")]));
        assert!(color(Color::Always, false, &[("NO_COLOR", "1")]));
    }

    #[test]
    fn lines_are_written_again_only_where_somebody_looks() {
        let can = |variables: &[(&str, &str)]| {
            can_go_back(&|name| {
                let found = variables.iter().find(|(key, _)| *key == name);
                found.map(|(_, value)| (*value).to_owned())
            })
        };
        let term = ("TERM", "xterm-256color");
        assert!(can(&[term]) && can(&[term, ("NO_COLOR", "1")]));
        assert!(!can(&[("TERM", "dumb")]) && !can(&[term, ("CI", "true")]));
    }

    #[test]
    fn texts_are_cut() {
        assert_eq!(cut("abcdef", 6), "abcdef");
        assert_eq!(cut("abcdef", 5), "abcd…");
        assert_eq!(cut("abcdef", 0), "");
        // Half of a wide letter can't be shown.
        assert_eq!(cut("大大大", 4), "大…");
    }

    #[test]
    fn paragraphs_are_broken_between_words() {
        let style = Style {
            color: false,
            width: Some(40),
        };
        let text = "one two three four five six seven eight nine ten eleven twelve";
        assert_eq!(
            style.wrap(text, 4, 4),
            "one two three four five six seven\n    eight nine ten eleven twelve"
        );
        assert_eq!(style.wrap("", 0, 2), "");
        let long = "a".repeat(300);
        assert_eq!(style.wrap(&long, 0, 2), long);
    }

    #[test]
    fn tables() {
        let row = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let long = "a name that is longer than any column";
        let rows = [
            row("a", "first"),
            row("bcd", "second"),
            row(long, "third"),
            row("e", ""),
        ];
        assert_eq!(
            table(&rows, Style::default(), 2),
            format!("  a    first\n  bcd  second\n  {long}\n       third\n  e\n")
        );
        // The second column would be narrower than a sentence can be read in.
        let narrow = Style {
            color: false,
            width: Some(20),
        };
        let rows = [
            row("--color", "When to use colors on a terminal"),
            row("", "mosaic check"),
        ];
        assert_eq!(
            table(&rows, narrow, 2),
            "  --color\n    When to use\n    colors on a\n    terminal\n    mosaic check\n"
        );
    }

    #[test]
    fn escapes_never_reach_the_terminal() {
        assert_eq!(printable("a\x1b[31mb\u{202e}c"), "a\u{fffd}[31mb\u{fffd}c");
        assert!(matches!(printable("größer 大"), Cow::Borrowed(_)));
        assert_eq!(width("größer 大"), 9);
        let style = Style {
            color: true,
            width: None,
        };
        assert_eq!(width(&prose("a `b c` d", style)), 7);
        assert_eq!(prose("a `b c` d", Style::default()), "a `b c` d");
    }
}
