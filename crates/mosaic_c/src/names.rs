//! Names in the C text. They say where something comes from, and are the same in every run.

use crate::maps::HashMap;

/// Words that a name in C can't be, or shouldn't, because headers of the core use them.
const TAKEN: &[&str] = &[
    "asm", "auto", "bool", "break", "case", "char", "const", "continue", "default", "do", "double",
    "else", "enum", "extern", "false", "far", "float", "for", "goto", "if", "inline", "int",
    "long", "main", "max", "memcmp", "memcpy", "memset", "min", "near", "offsetof", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "strlen", "struct", "switch",
    "task", "true", "typedef", "typeof", "union", "unsigned", "void", "volatile", "wchar_t",
    "while",
];

/// Longer names are cut, and end with a number that is made of the whole name.
const LONGEST: usize = 72;

/// `text` with only letters, digits and `_`.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            c if c.is_ascii_alphanumeric() => out.push(c),
            '?' => out.push_str("_opt"),
            '>' | ')' | ']' => {}
            _ if out.ends_with('_') => {}
            _ => out.push('_'),
        }
    }
    while out.ends_with('_') && out.len() > 1 {
        out.pop();
    }
    if out.len() > LONGEST {
        out.truncate(LONGEST - 9);
        out.push_str(&format!("_{:08x}", hash(text) as u32));
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

/// The name of a field, a part of a tuple, or a case in a `union`.
pub fn member(text: &str) -> String {
    let mut name = plain(text);
    if TAKEN.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// The name of a type, which also begins with a capital letter where that in the program doesn't, as for a service: no variable does.
pub fn type_name(text: &str) -> String {
    let mut name = plain(text);
    match name.as_bytes()[0] {
        b'A'..=b'Z' => {}
        b'a'..=b'z' => name[..1].make_ascii_uppercase(),
        _ => name.insert(0, 'T'),
    }
    name
}

/// The name of a local variable. No type, function or temporary is called like it.
pub fn local(text: &str) -> String {
    let mut name = plain(text);
    let upper = name.starts_with(|c: char| c.is_ascii_uppercase());
    let ours = ["f_", "s_", "mos_", "k_", "c_"]
        .iter()
        .any(|p| name.starts_with(p))
        || matches!(name.as_str(), "f" | "c" | "self_");
    let temporary = name
        .strip_prefix('t')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    if upper || ours || temporary || is_inner_frame(&name) || TAKEN.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// The name of the pointer to a frame, by how many others are around it. The parser doesn't take more levels than there are names.
pub fn frame(depth: usize) -> &'static str {
    static NAMES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        let first = ["self".to_owned(), "b".to_owned()];
        first
            .into_iter()
            .chain((2..=FRAMES).map(|n| format!("b{n}")))
            .collect()
    });
    &NAMES[depth.min(FRAMES)]
}

/// How deep the views of a component can be nested.
const FRAMES: usize = 512;

/// Whether a name is one of a frame that is so far inside that it isn't reserved where the others are.
fn is_inner_frame(name: &str) -> bool {
    let number = name
        .strip_prefix('b')
        .and_then(|rest| rest.parse::<usize>().ok());
    number.is_some_and(|n| n > 7)
}

/// The name of a parameter that gives a property to the functions that make a component. These have parameters of their own.
pub fn property(text: &str) -> String {
    let mut name = local(text);
    let ours = [
        "b", "before", "cx", "dress", "given", "of", "on", "out", "parent", "pos", "self", "up",
        "v",
    ];
    if ours.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// FNV-1a, for names that have to be the same in every run.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Gives every global name once.
#[derive(Clone, Default)]
pub struct Names {
    used: HashMap<String, u32>,
}

impl Names {
    /// `wanted`, or that with a number behind it.
    pub fn unique(&mut self, wanted: String) -> String {
        let Some(count) = self.used.get_mut(&wanted) else {
            self.used.insert(wanted.clone(), 1);
            return wanted;
        };
        *count += 1;
        let next = format!("{wanted}_{count}");
        self.unique(next)
    }
    /// Makes sure that nothing gets this name.
    pub fn reserve(&mut self, name: &str) {
        self.used.entry(name.to_owned()).or_insert(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_type_is_called_like_a_variable() {
        for text in ["board", "Board", "é_x", "été", "7", "clock.wall"] {
            assert_ne!(type_name(text), local(text), "{text}");
        }
        assert_eq!(type_name("board"), "Board");
    }

    #[test]
    fn names_are_legal_and_different() {
        assert_eq!(plain("Pair<int, string>"), "Pair_int_string");
        assert_eq!(plain("List<int>.map"), "List_int_map");
        assert_eq!(plain("é"), "_");
        assert_eq!(plain("3d"), "_3d");
        assert_eq!(member("default"), "default_");
        assert_eq!(local("t12"), "t12_");
        assert_eq!(local("text"), "text");
        assert_eq!(local("List"), "List_");
        let long = "x".repeat(200);
        assert_eq!(plain(&long).len(), LONGEST);
        assert_ne!(plain(&long), plain(&"x".repeat(201)));
        let mut names = Names::default();
        let given: Vec<_> = ["a", "a_2", "a", "a"]
            .map(|n| names.unique(n.into()))
            .into();
        assert_eq!(given, ["a", "a_2", "a_2_2", "a_3"]);
    }
}
