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
            Some(Code {
                name: name.into(),
                is_warning,
            })
        })
        .collect()
}

/// Codes without a program here, and why.
pub const NOT_COVERED: &[(&str, &str)] = &[
    (
        "app.missing",
        "only running or building a package says it; checking a package without an app is fine",
    ),
    (
        "asset.font",
        "it depends on the fonts of the package, and `family` with another name is right with `.native`",
    ),
    (
        "asset.kind",
        "the right program needs a file in its package",
    ),
    ("asset.media", "it needs a damaged file in its package"),
    (
        "asset.model",
        "the right program needs the file of a model in its package",
    ),
    (
        "asset.missing",
        "the right program needs a file in its package",
    ),
    ("export.name", "only building a library says it"),
    ("export.service", "only building a library says it"),
    ("export.type", "only building a library says it"),
    (
        "extern.context",
        "it needs the header of a library and a C compiler",
    ),
    (
        "extern.library",
        "only building for a target looks for the library",
    ),
    (
        "extern.mismatch",
        "it needs the header of a library and a C compiler",
    ),
    ("extern.target", "it depends on the target of the build"),
    (
        "generic.missing",
        "the text of the rule fits everything that `generic.bound` is given for",
    ),
    (
        "kernel.unknown",
        "which questions a solver can't answer depends on the solver",
    ),
    (
        "markdown.html",
        "the right program needs a file in its package",
    ),
    (
        "markdown.unknown",
        "the right program needs a file in its package",
    ),
    (
        "package.changed",
        "it needs a repository of versions and a lock file",
    ),
    ("package.cycle", "it needs packages in several folders"),
    (
        "package.file",
        "it is about `mosaic.toml`, not about a program",
    ),
    ("package.foreign", "it needs packages in several folders"),
    ("package.refused", "it needs a repository of versions"),
    ("package.version", "it needs a repository of versions"),
    (
        "platform.target",
        "it depends on the targets of an app, and only building for one says it",
    ),
    (
        "service.missing",
        "it needs an app; the programs here are started by tests, where the code of a stop says it",
    ),
    ("spec.contradiction", "only the prover says it"),
    ("spec.refuted", "only the prover says it"),
    (
        "spec.unknown",
        "which questions a solver can't answer depends on the solver",
    ),
    ("spec.weakened", "it needs two versions of a program"),
    ("syntax.encoding", "a program is a text here, and not bytes"),
    ("syntax.file_size", "a file of 4 GB is too large for a test"),
    (
        "theme.missing_token",
        "all tokens of the standard groups have values in `Base`, and a new one has a value where it is declared",
    ),
    ("view.duplicate_key", "it is reported while a program runs"),
];
