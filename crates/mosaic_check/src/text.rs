//! Words for messages.

use std::fmt::Display;

use mosaic_base::{SourceMap, Span};

/// Whether a place is a part of another.
pub(crate) fn is_inside(inner: Span, outer: Span) -> bool {
    inner.file == outer.file && outer.start <= inner.start && inner.end <= outer.end
}

/// All that is written for a value, to replace it. The place of a member begins with its own name, as `small` in `control.small`.
pub(crate) fn whole_value(sources: &SourceMap, value: Span) -> Span {
    let text = &sources.file(value.file).text;
    let mut start = value.start as usize;
    while let Some(before) = text[..start].strip_suffix('.') {
        let outer = before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
        if outer.len() == before.len() {
            // `.white`, but nothing after a call.
            if before.ends_with(|c: char| c.is_whitespace() || "([{,:=".contains(c)) {
                start = before.len();
            }
            break;
        }
        start = outer.len();
    }
    Span::new(value.file, start as u32, value.end)
}

/// `` `a`, `b` and `c` ``
pub(crate) fn list_of_names<T: Display>(names: impl Iterator<Item = T>) -> String {
    let names: Vec<String> = names.map(|n| format!("`{n}`")).collect();
    match &names[..] {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// A text that holds only a value, whose source is given: `"$name"` or `"${a + b}"`.
pub(crate) fn in_text(value: &str) -> String {
    let is_name = value.chars().all(|c| c.is_alphanumeric() || c == '_')
        && value.starts_with(|c: char| c.is_lowercase());
    match is_name {
        true => format!("\"${value}\""),
        false => format!("\"${{{value}}}\""),
    }
}

/// A text that holds only a `char`, whose source is given: `"a"` for `'a'`, and `"$c"` for `c`.
pub(crate) fn char_as_text(value: &str) -> String {
    let literal = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\''));
    match literal {
        Some("\"") => "\"\\\"\"".into(),
        Some("$") => "\"\\$\"".into(),
        Some("\\'") => "\"'\"".into(),
        Some(other) => format!("\"{other}\""),
        None => in_text(value),
    }
}

/// `'0'` for `"0"`, if there is one character in the quotes.
pub(crate) fn text_as_char(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut chars = inner.chars();
    let one = match (chars.next()?, chars.next(), chars.next()) {
        ('\'', None, _) => "\\'",
        ('\\', Some('"' | '$'), None) => &inner[1..],
        ('\\', Some('n' | 't' | 'r' | '\\'), None) => inner,
        ('$' | '\\', ..) | (_, Some(_), _) => return None,
        (_, None, _) => inner,
    };
    Some(format!("'{one}'"))
}

/// `1 argument`, `2 arguments`
pub(crate) fn count_of(count: usize, word: &str) -> String {
    match count {
        0 => format!("no {word}s"),
        1 => format!("1 {word}"),
        _ => format!("{count} {word}s"),
    }
}

/// The known name that is most likely meant.
pub(crate) fn similar<'n>(name: &str, known: impl IntoIterator<Item = &'n str>) -> Option<&'n str> {
    // Types and components start with an upper-case letter, and nothing else does.
    let is_upper = |name: &str| name.starts_with(|c: char| c.is_ascii_uppercase());
    let known = known.into_iter();
    let known = known.filter(|n| is_upper(n) == is_upper(name) || n.eq_ignore_ascii_case(name));
    let found = crate::suggest::similar(name, known)?;
    // Almost any two names of one or two letters are close.
    (name.len() > 2 || found.eq_ignore_ascii_case(name)).then_some(found)
}

/// Whether a name occurs in a text.
pub(crate) fn has_word(text: &str, word: &str) -> bool {
    words(text, word).next().is_some()
}

/// Where a name occurs in a text.
pub(crate) fn words(text: &str, word: &str) -> impl Iterator<Item = usize> {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let found = text.match_indices(word).map(|(at, _)| at);
    found.filter(move |at| {
        !text[..*at].ends_with(is_part) && !text[at + word.len()..].starts_with(is_part)
    })
}
