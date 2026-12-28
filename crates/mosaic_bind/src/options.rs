//! What somebody wants to know of a library, and what they know better than it says.

use std::path::PathBuf;

use mosaic_base::diagnostic::closest;

use crate::docs::Docs;
use crate::problem::Problem;

/// Which things of a library are wanted, by their foreign names, and promises about them.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    /// Only these, and the types that they need. Without any, everything that the library declares itself.
    pub only: Vec<Pattern>,
    /// Not these.
    pub without: Vec<Pattern>,
    /// Functions that get `pure`. This is a promise that no header makes: for the same arguments the result is the same,
    /// and nothing else can be observed.
    pub pure: Vec<Pattern>,
    /// Services that functions get in `needs`, such as `sqlite3_open*` and `files`.
    pub needs: Vec<(Pattern, String)>,
    /// How much documentation is taken over.
    pub docs: Docs,
}

impl Wanted {
    /// Whether something with this foreign name is wanted.
    pub fn wants(&self, name: &str) -> bool {
        let is_in = |all: &[Pattern]| all.iter().any(|pattern| pattern.matches(name));
        (self.only.is_empty() || is_in(&self.only)) && !is_in(&self.without)
    }

    /// Whether somebody promises that a function is `pure`.
    pub fn is_pure(&self, name: &str) -> bool {
        self.pure.iter().any(|pattern| pattern.matches(name))
    }

    /// The services that somebody wants in the `needs` of a function, each once.
    pub fn needs(&self, name: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (pattern, service) in &self.needs {
            if pattern.matches(name) && !out.contains(service) {
                out.push(service.clone());
            }
        }
        out
    }

    /// A warning for each pattern that is for none of the names that the library has.
    pub fn unknown<'a>(&self, names: impl Iterator<Item = &'a str> + Clone) -> Vec<Problem> {
        let needs = self.needs.iter().map(|(pattern, _)| pattern);
        let all = self
            .only
            .iter()
            .chain(&self.without)
            .chain(&self.pure)
            .chain(needs);
        let mut out = Vec::new();
        for pattern in all {
            if names.clone().any(|name| pattern.matches(name)) {
                continue;
            }
            let problem = Problem::new(format!("the library has nothing called `{}`", pattern.0));
            let similar =
                (!pattern.0.contains(['*', '?'])).then(|| closest(&pattern.0, names.clone()));
            out.push(match similar.flatten() {
                Some(name) => problem.hint(format!("Is it `{name}`?")),
                None => problem,
            });
        }
        out
    }
}

/// A foreign name, in which `*` stands for any characters and `?` for one. A method is `Map.setZoom`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pattern(pub String);

impl Pattern {
    /// The patterns in a list with commas or spaces between them.
    pub fn list(text: &str) -> Vec<Self> {
        let parts = text.split([',', ' ']).filter(|part| !part.is_empty());
        parts.map(|part| Self(part.to_owned())).collect()
    }

    /// Whether a name has this form.
    pub fn matches(&self, name: &str) -> bool {
        let (pattern, name): (Vec<char>, Vec<char>) =
            (self.0.chars().collect(), name.chars().collect());
        let (mut p, mut n) = (0, 0);
        // Where the last `*` was, and how much it stands for so far.
        let mut star: Option<(usize, usize)> = None;
        while n < name.len() {
            match pattern.get(p) {
                Some('*') => {
                    star = Some((p, n));
                    p += 1;
                }
                Some(c) if *c == '?' || *c == name[n] => {
                    p += 1;
                    n += 1;
                }
                _ => match &mut star {
                    Some((at, end)) => {
                        *end += 1;
                        (p, n) = (*at + 1, *end);
                    }
                    None => return false,
                },
            }
        }
        pattern[p..].iter().all(|c| *c == '*')
    }
}

/// How a C header is read.
#[derive(Clone, Debug, Default)]
pub struct COptions {
    /// What is wanted.
    pub wanted: Wanted,
    /// Native libraries that the program links, for `link "…"`.
    pub link: Vec<String>,
    /// Folders with headers.
    pub include: Vec<PathBuf>,
    /// Macros that are defined before the header is read: `NAME` or `NAME=value`.
    pub defines: Vec<String>,
    /// The C compiler and the arguments that always come first. Without it, what `MOSAIC_CC` or `CC` name, and then the
    /// ones that systems have.
    pub compiler: Vec<String>,
    /// The target, as compilers name it: `aarch64-linux-gnu`. Without it, this system. Sizes of types depend on it.
    pub target: Option<String>,
    /// Functions that close handles, for where the header leaves a choice: the type in C and the function, such as
    /// `sqlite3` and `sqlite3_close_v2`. An empty function means none.
    pub close: Vec<(String, String)>,
    /// The folder that a header with `./` is relative to. Without it, the current one.
    pub folder: PathBuf,
}

/// How a package from npm is read.
#[derive(Clone, Debug, Default)]
pub struct JsOptions {
    /// What is wanted.
    pub wanted: Wanted,
    /// The folder of the project. The package is looked for in its `node_modules`, and in those of the folders above it.
    pub project: PathBuf,
    /// What the declarations call the library, if not by its name: a file of the project is relative to the module that has them.
    pub called: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        for (pattern, name, wanted) in [
            ("sqlite3_open", "sqlite3_open", true),
            ("sqlite3_open", "sqlite3_open_v2", false),
            ("sqlite3_*", "sqlite3_open", true),
            ("*_open*", "sqlite3_open_v2", true),
            ("*a*b", "xaxbxab", true),
            ("*a*b", "xaxbxabc", false),
            ("a?c", "abc", true),
            ("a?c", "ac", false),
            ("*", "", true),
            ("", "", true),
            ("", "a", false),
            ("**", "ä", true),
        ] {
            assert_eq!(
                Pattern(pattern.into()).matches(name),
                wanted,
                "{pattern} {name}"
            );
        }
        assert_eq!(Pattern::list("a, b*,,c d").len(), 4);
    }

    #[test]
    fn wanted() {
        let wanted = Wanted {
            only: Pattern::list("open*,close,read"),
            without: Pattern::list("open_old"),
            pure: Pattern::list("crc"),
            needs: vec![
                (Pattern("open*".into()), "files".into()),
                (Pattern("open".into()), "files".into()),
            ],
            docs: Docs::None,
        };
        assert!(
            wanted.wants("open")
                && wanted.wants("open2")
                && !wanted.wants("open_old")
                && !wanted.wants("x")
        );
        assert!(wanted.is_pure("crc") && !wanted.is_pure("open"));
        assert_eq!(wanted.needs("open"), ["files"]);
        assert!(Wanted::default().wants("anything"));
        let warnings = wanted.unknown(["open", "open_old", "closed", "crc"].into_iter());
        let shown: Vec<String> = warnings.iter().map(ToString::to_string).collect();
        let wanted = [
            "the library has nothing called `close`\n  Is it `closed`?",
            "the library has nothing called `read`",
        ];
        assert_eq!(shown, wanted);
    }
}
