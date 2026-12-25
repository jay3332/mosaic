//! How the names of a program are written in JSON.

use std::borrow::Cow;

/// `Names` of the module `json`, in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub enum JsonNames {
    /// As in the program.
    #[default]
    Same,
    /// `tagList`
    Camel,
    /// `tag-list`
    Kebab,
    /// `TagList`
    Pascal,
}

impl JsonNames {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Same, Self::Camel, Self::Kebab, Self::Pascal];
}

/// A name of a field or a case as it stands in JSON.
///
/// A `_` counts if it is behind a character that is no `_`, and before a letter from a to z or a digit. It becomes a `-`, or goes and makes
/// the letter behind it an upper case one. So `_id` and `name_` keep theirs, and no name depends on the version of Unicode.
pub fn json_name(name: &str, names: JsonNames) -> Cow<'_, str> {
    if names == JsonNames::Same {
        return name.into();
    }
    let mut out = String::with_capacity(name.len());
    let mut before = '_';
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let counts = c == '_' && before != '_';
        let next = chars.peek().copied().filter(char::is_ascii_alphanumeric);
        match next {
            Some(_) if counts && names == JsonNames::Kebab => out.push('-'),
            Some(next) if counts => {
                chars.next();
                out.push(next.to_ascii_uppercase());
                before = next;
                continue;
            }
            _ if out.is_empty() && names == JsonNames::Pascal => out.push(c.to_ascii_uppercase()),
            _ => out.push(c),
        }
        before = c;
    }
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_all_kinds() {
        for (name, camel, kebab, pascal) in [
            ("title", "title", "title", "Title"),
            ("tag_list", "tagList", "tag-list", "TagList"),
            ("a_b_c", "aBC", "a-b-c", "ABC"),
            ("line_2_end", "line2End", "line-2-end", "Line2End"),
            ("_id", "_id", "_id", "_id"),
            ("_own_id", "_ownId", "_own-id", "_ownId"),
            ("name_", "name_", "name_", "Name_"),
            ("a__b", "a__b", "a__b", "A__b"),
            ("tagList", "tagList", "tagList", "TagList"),
            ("größe_ä", "größe_ä", "größe_ä", "Größe_ä"),
            ("ä_b", "äB", "ä-b", "äB"),
            ("0", "0", "0", "0"),
        ] {
            let all = JsonNames::ALL.map(|names| json_name(name, names));
            assert_eq!(all, [name, camel, kebab, pascal]);
        }
    }
}
