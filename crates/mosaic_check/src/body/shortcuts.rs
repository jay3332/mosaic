//! Shortcuts that are written as a text, such as `"⌘S"` and `"Ctrl+Shift+Z"`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId};
use mosaic_syntax::ast::{self, StrPart};

use super::Body;
use super::infer::Given;

/// What a shortcut is written like.
const KINDS: &str = "`Shortcut(\"s\")` is shown as ⌘S or Ctrl+S, `Shortcut.types(\"n\")` is a letter alone, and `Shortcut.key(.f5)` a key with a name";

/// Keys that have a name, as people and systems write them.
const NAMED: &[(&str, &str)] = &[
    ("enter", "enter"),
    ("return", "enter"),
    ("↩", "enter"),
    ("↵", "enter"),
    ("⏎", "enter"),
    ("⌤", "enter"),
    ("tab", "tab"),
    ("⇥", "tab"),
    ("space", "space"),
    ("␣", "space"),
    ("esc", "escape"),
    ("escape", "escape"),
    ("⎋", "escape"),
    ("backspace", "backspace"),
    ("⌫", "backspace"),
    ("del", "delete"),
    ("delete", "delete"),
    ("⌦", "delete"),
    ("up", "up"),
    ("↑", "up"),
    ("down", "down"),
    ("↓", "down"),
    ("left", "left"),
    ("←", "left"),
    ("right", "right"),
    ("→", "right"),
    ("home", "home"),
    ("↖", "home"),
    ("end", "end"),
    ("↘", "end"),
    ("pageup", "page_up"),
    ("page up", "page_up"),
    ("pgup", "page_up"),
    ("⇞", "page_up"),
    ("pagedown", "page_down"),
    ("page down", "page_down"),
    ("pgdn", "page_down"),
    ("⇟", "page_down"),
    ("ins", "insert"),
    ("insert", "insert"),
];

/// Which modifier a word or a sign stands for.
#[derive(Clone, Copy)]
enum Held {
    Command,
    Shift,
    Alt,
}

const HELD: &[(&str, Held)] = &[
    ("⌘", Held::Command),
    ("cmd", Held::Command),
    ("command", Held::Command),
    ("ctrl", Held::Command),
    ("control", Held::Command),
    ("⇧", Held::Shift),
    ("shift", Held::Shift),
    ("⌥", Held::Alt),
    ("alt", Held::Alt),
    ("option", Held::Alt),
];

/// What a text says about a shortcut.
#[derive(Debug, Default, PartialEq)]
struct Said {
    command: bool,
    shift: bool,
    alt: bool,
    /// The name of a key, or what it types.
    key: String,
    is_named: bool,
}

impl Said {
    /// Reads all of a text, or nothing.
    fn read(text: &str) -> Option<Said> {
        let mut said = Said::default();
        let mut rest = text.trim();
        // The signs of Apple stand side by side, and words have a `+` between them.
        while let Some((held, after)) = held_at(rest) {
            let of = match held {
                Held::Command => &mut said.command,
                Held::Shift => &mut said.shift,
                Held::Alt => &mut said.alt,
            };
            if std::mem::replace(of, true) {
                return None;
            }
            rest = after;
        }
        let lower = rest.to_lowercase();
        if let Some(name) = named_key(rest) {
            said.key = name;
            said.is_named = true;
        } else if is_one(&lower) && !HELD.iter().any(|(word, _)| *word == lower) {
            said.key = lower;
        } else {
            return None;
        }
        Some(said)
    }

    /// How it is written in Mosaic.
    fn written(&self) -> String {
        let mut more = String::new();
        let mut add = |is_on: bool, name: &str| {
            if is_on {
                more += &format!(", {name}: true");
            }
        };
        if self.is_named {
            add(self.command, "command");
            add(self.shift, "shift");
            add(self.alt, "alt");
            return format!("Shortcut.key(.{}{more})", self.key);
        }
        add(self.shift, "shift");
        add(self.alt, "alt");
        let key = match self.key.as_str() {
            "\"" => "\\\"",
            "\\" => "\\\\",
            "$" => "\\$",
            key => key,
        };
        match (self.command, more.is_empty()) {
            (true, _) => format!("Shortcut(\"{key}\"{more})"),
            (false, true) => format!("Shortcut.types(\"{key}\")"),
            (false, false) => format!("Shortcut(\"{key}\", command: false{more})"),
        }
    }
}

/// What a key is called here that has a name, for `Enter`, `ArrowUp`, `F5` and `↵`.
pub(super) fn named_key(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let word = match lower.as_str() {
        " " | "spacebar" => "space",
        other => other.strip_prefix("arrow").map_or(other, str::trim_start),
    };
    if let Some((_, name)) = NAMED.iter().find(|(known, _)| *known == word) {
        return Some((*name).to_owned());
    }
    let is_function = lower.strip_prefix('f').is_some_and(|number| {
        matches!(number.parse::<u8>(), Ok(1..=12)) && !number.starts_with(['0', '+'])
    });
    is_function.then_some(lower)
}

/// The modifier at the start of a text, and what comes after it.
fn held_at(text: &str) -> Option<(Held, &str)> {
    HELD.iter().find_map(|(word, held)| {
        let start = text.get(..word.len())?;
        if !start.eq_ignore_ascii_case(word) {
            return None;
        }
        let after = &text[word.len()..];
        let is_sign = !word.is_ascii();
        let plus = after.trim_start().strip_prefix('+').map(str::trim_start);
        let after = match plus {
            // `⌘+` is the key with the plus.
            Some("") if is_sign => after,
            Some(after) => after,
            None if is_sign => after,
            None => return None,
        };
        (!after.is_empty()).then_some((*held, after))
    })
}

/// Whether a text is what one key types without Shift: a small letter, a digit or a sign.
fn is_one(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    chars.next().is_none() && !first.is_whitespace() && !first.is_uppercase()
}

impl<'a> Body<'_, 'a> {
    /// Whether a type is the `Shortcut` of the library.
    pub(super) fn is_shortcut(&self, ty: TyId) -> bool {
        let shortcut = self.c.lang.structs.get(&Symbol::new("Shortcut"));
        matches!(self.c.kind(ty), Ty::Struct(id, _) if shortcut == Some(id))
    }

    /// Says what belongs in the place of a text, as in `keys: "⌘S"`.
    pub(super) fn with_shortcut(&self, diagnostic: Diagnostic, span: Span) -> Diagnostic {
        let diagnostic = diagnostic.note(KINDS);
        let text = self.c.text(span);
        let written = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        match written.and_then(Said::read) {
            Some(said) => {
                let new = said.written();
                diagnostic.fix(FixStatus::Certain, format!("write `{new}`"), span, new)
            }
            None => diagnostic.note("any other text at the end of a `MenuItem` is its `detail`"),
        }
    }

    /// Looks at the text in `Shortcut("s")` and `Shortcut.types("n")`, which has to be what one key types.
    pub(super) fn shortcut_given(&mut self, ty: TyId, given: Given<'a>) {
        if !self.is_shortcut(ty) {
            return;
        }
        let written = given.args.iter().enumerate().find_map(|(i, arg)| {
            let ast::ArgKind::Value { name, value, .. } = &arg.kind else {
                return None;
            };
            let is_text = name.map_or(i == 0, |name| name.name == "text");
            match &value.kind {
                ast::ExprKind::Str(parts) if is_text => Some((&parts[..], value.span)),
                _ => None,
            }
        });
        let (text, span) = match written {
            Some(([], span)) => ("", span),
            Some(([StrPart::Text(text)], span)) => (&text[..], span),
            _ => return,
        };
        if is_one(text) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "shortcut.text",
            span,
            "a shortcut has one small letter, digit or sign",
        );
        match Said::read(text) {
            Some(mut said) if given.args.len() == 1 => {
                let is_plain = !said.command && !said.shift && !said.alt && !said.is_named;
                // `Shortcut("S")` has the shortcut key, as `Shortcut("s")` has.
                said.command |= is_plain && !self.c.text(given.name).ends_with("types");
                let new = said.written();
                let title = format!("write `{new}`");
                diagnostic = diagnostic.fix(FixStatus::Certain, title, given.span, new);
            }
            _ => {
                diagnostic = diagnostic.note(KINDS);
            }
        }
        self.report(diagnostic);
    }
}

#[cfg(test)]
mod tests {
    use super::Said;

    #[test]
    fn texts_are_read_as_people_write_them() {
        let all = [
            ("⌘S", "Shortcut(\"s\")"),
            ("Ctrl+S", "Shortcut(\"s\")"),
            ("ctrl + s", "Shortcut(\"s\")"),
            ("Cmd+Shift+Z", "Shortcut(\"z\", shift: true)"),
            ("⇧⌘Z", "Shortcut(\"z\", shift: true)"),
            ("⌥⇧⌘S", "Shortcut(\"s\", shift: true, alt: true)"),
            ("Alt+N", "Shortcut(\"n\", command: false, alt: true)"),
            ("N", "Shortcut.types(\"n\")"),
            ("?", "Shortcut.types(\"?\")"),
            ("+", "Shortcut.types(\"+\")"),
            ("Ctrl++", "Shortcut(\"+\")"),
            ("⌘+", "Shortcut(\"+\")"),
            ("Ctrl+$", "Shortcut(\"\\$\")"),
            ("F5", "Shortcut.key(.f5)"),
            ("F", "Shortcut.types(\"f\")"),
            ("Shift+F10", "Shortcut.key(.f10, shift: true)"),
            ("⌘↵", "Shortcut.key(.enter, command: true)"),
            ("Shift+↑", "Shortcut.key(.up, shift: true)"),
            ("Del", "Shortcut.key(.delete)"),
            ("Space", "Shortcut.key(.space)"),
            ("Ctrl+Page Up", "Shortcut.key(.page_up, command: true)"),
        ];
        for (text, written) in all {
            let said = Said::read(text).map(|said| said.written());
            assert_eq!(said.as_deref(), Some(written), "{text}");
        }
        for text in [
            "",
            "Ctrl",
            "⌘",
            "Ctrl+Click",
            "⌘K ⌘S",
            "F13",
            "F05",
            "12",
            "Ctrl+Ctrl+S",
            "Win+E",
            "Shift+",
            "^S",
        ] {
            assert_eq!(Said::read(text), None, "{text}");
        }
    }
}
