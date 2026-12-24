//! Strings and characters. Positions count Unicode scalar values.

/// `string.count`
pub fn count(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().count()
    }
}

/// The byte where the character at `position` starts, or the end of the text.
fn byte_at(text: &str, position: usize) -> usize {
    if text.is_ascii() {
        return position.min(text.len());
    }
    text.char_indices()
        .nth(position)
        .map_or(text.len(), |(byte, _)| byte)
}

/// `string.slice`: characters from `start` up to but not including `end`. Positions outside the text are moved to its ends;
/// nothing when `end` is not after `start`.
pub fn slice(text: &str, start: i32, end: i32) -> &str {
    let start = start.max(0) as usize;
    let end = end.max(0) as usize;
    if end <= start {
        return "";
    }
    let from = byte_at(text, start);
    let rest = &text[from..];
    &rest[..byte_at(rest, end - start)]
}

/// `string.index_of`: position of the first `part` at or after `from`. A negative `from` is 0. An empty `part` is found at `from`,
/// unless that is after the end.
pub fn index_of(text: &str, part: &str, from: i32) -> Option<usize> {
    let from = from.max(0) as usize;
    let byte = byte_at(text, from);
    if byte == text.len() && from > count(text) {
        return None;
    }
    let found = text[byte..].find(part)?;
    Some(from + count(&text[byte..byte + found]))
}

/// `string.upper`: full Unicode upper case, the same in every language: `ß` gives `SS`.
pub fn upper(text: &str) -> String {
    text.to_uppercase()
}
/// `string.lower`: full Unicode lower case, the same in every language. `Σ` at the end of a word gives `ς`.
pub fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// `string.replace`: every `part`, from the start and without overlaps, replaced by `with`. An empty `part` changes nothing.
pub fn replace(text: &str, part: &str, with: &str) -> String {
    if part.is_empty() {
        text.into()
    } else {
        text.replace(part, with)
    }
}

/// `string.split`: the pieces between separators, one more than there are separators. An empty separator gives every
/// character, and nothing for an empty text.
pub fn split(text: &str, separator: &str) -> Vec<String> {
    if separator.is_empty() {
        text.chars().map(String::from).collect()
    } else {
        text.split(separator).map(String::from).collect()
    }
}

/// `string.trim`: without what [`is_space`] accepts at both ends.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `list.join`
pub fn join<'a>(parts: impl IntoIterator<Item = &'a str>, separator: &str) -> String {
    let mut out = String::new();
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            out.push_str(separator);
        }
        out.push_str(part);
    }
    out
}

/// `char.is_space`: characters with the Unicode property `White_Space`: U+0009 to U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A,
/// U+2028, U+2029, U+202F, U+205F and U+3000.
pub const fn is_space(c: char) -> bool {
    c.is_whitespace()
}

/// `char.is_letter`: characters with the Unicode property `Alphabetic`.
pub fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_characters() {
        let text = "aé👩b";
        assert_eq!(count(text), 4);
        assert_eq!(slice(text, 1, 3), "é👩");
        assert_eq!(slice(text, -5, 1), "a");
        assert_eq!(slice(text, 2, i32::MAX), "👩b");
        assert_eq!(slice(text, 3, 2), "");
        assert_eq!(slice(text, 9, 12), "");
        assert_eq!(slice("hello", 1, 3), "el");
        assert_eq!(index_of(text, "b", 0), Some(3));
        assert_eq!(index_of(text, "a", 1), None);
        assert_eq!(index_of(text, "", 4), Some(4));
        assert_eq!(index_of(text, "", 5), None);
        assert_eq!(index_of("aXbX", "X", 2), Some(3));
        assert_eq!(index_of("aXbX", "X", -2), Some(1));
        assert_eq!(index_of("ab", "b", i32::MAX), None);
    }

    #[test]
    fn pieces() {
        assert_eq!(split("a,b,,c", ","), ["a", "b", "", "c"]);
        assert_eq!(split("", ","), [""]);
        assert_eq!(split("é!", ""), ["é", "!"]);
        assert!(split("", "").is_empty());
        assert_eq!(replace("aaa", "aa", "b"), "ba");
        assert_eq!(replace("ab", "", "x"), "ab");
        assert_eq!(join(["a", "b"], ", "), "a, b");
        assert_eq!(join([], ", "), "");
        assert_eq!(trim("\u{a0}\t x y \n"), "x y");
        assert_eq!(trim("\u{feff}x"), "\u{feff}x");
    }

    #[test]
    fn case() {
        assert_eq!(upper("straße"), "STRASSE");
        assert_eq!(lower("ΑΣ"), "ας");
        assert!(is_letter('é') && is_letter('語') && !is_letter('1'));
    }

    /// Slicing against the obvious definition on characters.
    #[test]
    fn slices_against_vectors() {
        let texts = ["", "abc", "日本語 text", "a👩‍👩‍👧é"];
        for text in texts {
            let chars: Vec<char> = text.chars().collect();
            for start in -2..8 {
                for end in -2..12 {
                    let clamp = |p: i32| (p.max(0) as usize).min(chars.len());
                    let want: String = chars
                        .get(clamp(start)..clamp(end))
                        .unwrap_or_default()
                        .iter()
                        .collect();
                    assert_eq!(slice(text, start, end), want);
                }
            }
        }
    }
}
