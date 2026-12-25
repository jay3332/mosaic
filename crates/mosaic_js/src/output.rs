//! What goes in and what comes out.

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Symbol};
use mosaic_ir::{FuncId, Optimize, Program};

use crate::code::given::follow_defaults;
use crate::code::view::start::Page;
use crate::code::{Facts, Gen, Missing};
use crate::first;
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
    /// The page can give its state to a changed one, for `mosaic run`.
    pub keeps_state: bool,
    /// What matters more: the size of the output or its speed.
    pub optimize: Optimize,
    /// How exact the picture is. Only [`Fidelity::Normal`] can be generated so far: exact pictures need the canvas of native programs.
    pub fidelity: Fidelity,
    /// Puts what the program shows at first into the HTML, if that doesn't depend on the visitor. Then each route without parameters has a page of its own.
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
            keeps_state: false,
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
    /// The files. The script is the first one, if there is any.
    pub files: Vec<File>,
    /// Packages and files of others that the script imports, by `import * as x from "source"`. They aren't part of the files. Their versions stand in
    /// the `externs` of the program.
    pub packages: Vec<Symbol>,
    /// Places whose first screen isn't in the HTML, although it was wanted, and what the program asks for before it: `/`, "`localStorage`".
    pub empty: Vec<(String, String)>,
}

impl Output {
    /// The paths of the files with their sizes in bytes.
    pub fn manifest(&self) -> Vec<(&str, usize)> {
        let files = self.files.iter();
        files.map(|file| (&*file.path, file.text.len())).collect()
    }

    /// Puts the styles into the head of the pages, or into a file of their own.
    fn add_styles(&mut self, page: &mut Page, options: &Options) {
        let css = std::mem::take(&mut page.css);
        if options.is_release() && css.len() <= STYLES_INSIDE {
            page.head += &format!("<style>{css}</style>");
        } else {
            page.head += "<link rel=stylesheet href=app.css>";
            self.add("app.css", css);
        }
    }

    fn add(&mut self, path: &str, text: String) {
        let path = path.to_owned();
        self.files.push(File { path, text });
    }

    /// The text of a file.
    pub fn text(&self, path: &str) -> Option<&str> {
        let mut files = self.files.iter();
        files.find(|file| file.path == path).map(|file| &*file.text)
    }
}

/// The address of a file of the program, as pages use it. `#`, `?` and `%` mean something else in addresses.
pub fn asset_address(path: &str) -> String {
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
    if options.prerender && options.entry == Entry::App {
        return with_screens(program, sources, options);
    }
    let (mut script, page) = script(program, sources, options)?;
    make_small(&mut script, options);
    let mut output = files(&script, sources, options);
    if let Some(mut page) = page {
        let start = match options.entry {
            Entry::Tests => TESTS_START,
            _ => START,
        };
        output.add_styles(&mut page, options);
        output.add("index.html", page.before_script(None) + start + &page.body);
    }
    Ok(output)
}

/// Up to how many bytes of styles are in the pages, where nothing has to be waited for. More are worth a file, which browsers keep.
const STYLES_INSIDE: usize = 16 << 10;

/// Loads the program.
const START: &str = "<script type=module src=app.js></script>";
/// Whoever runs the tests chooses one: `program.runTest(program.tests[0][1], program.tests[0][2])`.
const TESTS_START: &str = "<script type=module>import * as program from './app.js'; globalThis.program = program</script>";

/// The script, which isn't small yet, and what all pages have.
fn script(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<(Script, Option<Page>), Vec<Missing>> {
    let program = follow_defaults(program);
    let facts = Facts::of(&program, options);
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
    Ok((g.linked()?, page))
}

/// Empties the page before it is shown to somebody for whom it isn't right. `</` would end the script.
fn check(conditions: &[String]) -> String {
    let all = conditions.join("&&").replace("</", "<\\/");
    format!("<script>{all}?document.currentScript.remove():document.body.textContent=''</script>")
}

fn make_small(script: &mut Script, options: &Options) {
    if options.is_release() {
        crate::small::make_small(script);
    }
}

/// Generates an app with what it shows at first in its pages.
fn with_screens(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Output, Vec<Missing>> {
    let (mut script, page) = script(program, sources, options)?;
    let mut page = page.expect("an app has pages");
    let routes = program.app.iter().flat_map(|app| &app.routes);
    let has_names = |route: &str| route.contains(['*', ':']);
    let (open, fixed): (Vec<&str>, Vec<&str>) = routes
        .map(|(route, _)| &**route)
        .partition(|route| has_names(route));
    let mut places = vec!["/"];
    places.extend(fixed.into_iter().filter(|route| *route != "/"));
    let home = options.base_path.trim_end_matches('/');
    let screens: Vec<_> = (places.iter())
        .map(|place| first::show(&script, &format!("{home}{place}")))
        .collect();
    let mut empty = Vec::new();
    for (place, screen) in places.iter().zip(&screens) {
        if let Err(what) = screen {
            empty.push(((*place).to_owned(), what.clone()));
        }
    }
    if empty.len() == places.len() {
        // Then it doesn't need what finds its nodes in a page.
        let options = Options {
            prerender: false,
            ..options.clone()
        };
        let mut output = generate(program, sources, &options)?;
        output.empty = empty;
        return Ok(output);
    }
    let mut output = Output {
        empty,
        ..Output::default()
    };
    output.add_styles(&mut page, options);
    let mut needs_script = false;
    for (place, screen) in places.into_iter().zip(screens) {
        // A server without a file for a place gives the first page.
        let is_shared = place == "/" && !open.is_empty();
        let title = screen
            .as_ref()
            .ok()
            .and_then(|screen| screen.title.as_deref());
        let mut html = page.before_script(title);
        let needs = is_shared || screen.as_ref().map_or(true, |screen| screen.needs_script);
        needs_script |= needs;
        if needs {
            html.push_str(START);
        }
        html.push_str(&page.body);
        if let Ok(screen) = screen {
            html.push_str(&screen.html);
            let mut conditions = screen.conditions;
            if is_shared {
                let home = Json::Str(format!("{home}/")).to_string();
                conditions.insert(0, format!("location.pathname=={home}"));
            }
            if !conditions.is_empty() {
                html.push_str(&check(&conditions));
            }
        }
        let folder = place.trim_matches('/');
        let slash = if folder.is_empty() { "" } else { "/" };
        output.add(&format!("{folder}{slash}index.html"), html);
    }
    if needs_script {
        make_small(&mut script, options);
        let script = files(&script, sources, options);
        output.files.splice(0..0, script.files);
        output.packages = script.packages;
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
        empty: Vec::new(),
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
