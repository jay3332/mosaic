//! Which codes there are, and which of them can't be tried here.

/// A code of the specification.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Code {
    /// The code.
    pub name: String,
    /// Whether it is a warning.
    pub is_warning: bool,
}

/// The codes that a chapter of the specification declares, in its Typst source.
pub fn codes_of(chapter: &str) -> Vec<Code> {
    (chapter.split("#error-rule(\"").skip(1))
        .filter_map(|rest| {
            let (name, rest) = rest.split_once('"')?;
            let is_warning = rest.split(")[").next()?.contains("\"warning\"");
            Some(Code { name: name.into(), is_warning })
        })
        .collect()
}

/// Codes without a program here, and why.
pub const NOT_COVERED: &[(&str, &str)] = &[
];
