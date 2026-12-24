//! Words for messages.

use std::fmt::Display;

use mosaic_base::Span;

/// Whether a place is a part of another.
pub(crate) fn is_inside(inner: Span, outer: Span) -> bool {
    inner.file == outer.file && outer.start <= inner.start && inner.end <= outer.end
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
    let found = crate::suggest::similar(name, known)?;
    // Almost any two names of one or two letters are close.
    (name.len() > 2 || found.eq_ignore_ascii_case(name)).then_some(found)
}
