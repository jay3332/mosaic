//! What goes in and what comes out.

use mosaic_base::{SourceMap, Symbol};
use mosaic_ir::{FuncId, Optimize, Program};

use crate::code::{Facts, Gen, Missing};
use crate::js::Script;
use crate::js::write::{self, Style};

/// What is generated.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Entry {
    /// The program that starts at its `app`.
    #[default]
    App,
    /// Nothing runs by itself: each test is a function, in an exported list `tests` of `[name, steps]`.
    Tests,
    /// A module that exports these functions under these names.
    Functions(Vec<(FuncId, String)>),
}

/// How much of the way things look is given up for smaller output, by `docs/design/web.md`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fidelity {
    /// As the browser likes it, where nobody would notice the difference.
    #[default]
    Normal,
    /// The same picture as everywhere else.
    Exact,
}

/// What somebody wants of the output.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    /// Readable code, and help for whoever writes the program.
    pub is_dev: bool,
    /// What matters more: the size of the output or its speed.
    pub optimize: Optimize,
    /// How exact the picture is. Only [`Fidelity::Normal`] can be generated so far: exact pictures need the canvas of native programs.
    pub fidelity: Fidelity,
    /// Puts what the program shows at first into the HTML. Nothing reads this yet: the script makes the whole page.
    pub prerender: bool,
    /// The path that the program lives at, such as `/` or `/shop/`.
    pub base_path: String,
    /// What is generated.
    pub entry: Entry,
}

impl Options {
    /// For people who write the program.
    pub fn dev(entry: Entry) -> Self {
        Self {
            is_dev: true,
            optimize: Optimize::Balanced,
            fidelity: Fidelity::Normal,
            prerender: false,
            base_path: "/".to_owned(),
            entry,
        }
    }

    /// For people who use it.
    pub fn release(entry: Entry) -> Self {
        Self {
            is_dev: false,
            prerender: true,
            ..Self::dev(entry)
        }
    }

    /// Whether the output is made small.
    pub const fn is_release(&self) -> bool {
        !self.is_dev
    }

    /// Whether speed counts more than size.
    pub fn is_fast(&self) -> bool {
        self.optimize == Optimize::Speed
    }
}

/// A file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct File {
    /// Its path below the base path.
    pub path: String,
    /// What is in it.
    pub text: String,
}

/// Everything that a build gives.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Output {
    /// The files, the first of which is the script.
    pub files: Vec<File>,
    /// Packages and files of others that the script imports, by `import * as x from "source"`. They aren't part of the files. Their versions stand in
    /// the `externs` of the program.
    pub packages: Vec<Symbol>,
}

impl Output {
    /// The paths of the files with their sizes in bytes.
    pub fn manifest(&self) -> Vec<(&str, usize)> {
        let files = self.files.iter();
        files.map(|file| (&*file.path, file.text.len())).collect()
    }

    /// The text of a file.
    pub fn text(&self, path: &str) -> Option<&str> {
        let mut files = self.files.iter();
        files.find(|file| file.path == path).map(|file| &*file.text)
    }
}

/// The address of a file of the program, as pages use it. `#`, `?` and `%` mean something else in addresses.
pub(crate) fn asset_address(path: &str) -> String {
    let path = path.replace('%', "%25").replace('#', "%23");
    format!("assets/{}", path.replace('?', "%3F"))
}

/// Generates the files for a program, which must be the result of `mono`, and better also of `opt`. With `sources`, there is a source map.
///
/// # Errors
/// When the program has something that can't be generated yet.
pub fn generate(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Output, Vec<Missing>> {
    if options.fidelity == Fidelity::Exact {
        return Err(vec![Missing {
            what:
                "exact pictures, which are painted into a canvas by the runtime of native programs"
                    .to_owned(),
            at: mosaic_base::Span::default(),
        }]);
    }
    let facts = Facts::of(program, options);
    let mut g = Gen::new(&facts, options);
    g.sources = sources;
    match &options.entry {
        Entry::App => g.app(),
        Entry::Tests => g.tests(),
        Entry::Functions(wanted) => {
            for (id, name) in wanted {
                let var = g.func_var(*id);
                g.script.exports.push((var, Symbol::new(name)));
            }
        }
    }
    g.finish();
    // Tests show views too, and all of them can run in a browser.
    let is_page = !matches!(options.entry, Entry::Functions(_)) || g.has_views();
    let page = is_page.then(|| g.page());
    let mut output = files(&g.script()?, sources, options);
    if let Some(page) = page {
        for (path, text) in [("app.css", page.css), ("index.html", page.html)] {
            output.files.push(File {
                path: path.to_owned(),
                text,
            });
        }
    }
    Ok(output)
}

fn files(script: &Script, sources: Option<&SourceMap>, options: &Options) -> Output {
    let style = Style {
        is_readable: options.is_dev,
        shortens_properties: options.is_release(),
        maps: sources.is_some(),
    };
    let mut text = write::write(script, style);
    let map = sources.map(|sources| write::source_map(&text, "app.js", sources));
    if map.is_some() && options.is_dev {
        text.code.push_str("//# sourceMappingURL=app.js.map\n");
    }
    let mut files = vec![File {
        path: "app.js".to_owned(),
        text: text.code,
    }];
    files.extend(map.map(|map| File {
        path: "app.js.map".to_owned(),
        text: map,
    }));
    Output {
        files,
        packages: script.imports.iter().map(|(_, source)| *source).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::asset_address;

    #[test]
    fn addresses_of_files() {
        assert_eq!(asset_address("ui/logo.png"), "assets/ui/logo.png");
        assert_eq!(asset_address("100% #1?.png"), "assets/100%25 %231%3F.png");
    }
}
