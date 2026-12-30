//! What goes in and what comes out.

use std::collections::HashSet;

use mosaic_base::{SourceMap, Span, Symbol};
use mosaic_ir::{CompId, FuncId, Optimize, Program, Scenes};

use crate::code::apart;
use crate::code::given::follow_defaults;
use crate::code::landmark::with_main;
use crate::code::levels::one_for_each_level;
use crate::code::needs::{Need, Needs};
use crate::code::view::outermost;
use crate::code::view::start::Page;
use crate::code::{Facts, Gen, Missing};
use crate::js::Script;
use crate::js::write::{self, Style};
use crate::parts::Parts;
use crate::site::links::Broken;
use crate::site::pages::with_screens;
use crate::stage;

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
    /// A module for pages that somebody else writes, with an element for each of these components. There is no page, and the script is `index.js`.
    Parts(Parts),
}

impl Entry {
    /// The components that somebody outside of the program gives any values, at any time.
    pub(crate) fn open(&self, program: &Program) -> Vec<CompId> {
        match self {
            Self::Parts(_) => outermost(program, self),
            _ => Vec::new(),
        }
    }

    /// The name of the script, without its ending.
    const fn name(&self) -> &'static str {
        match self {
            Self::Parts(_) => "index",
            _ => "app",
        }
    }
}

/// Which works in the background of a page run in web workers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Workers {
    /// None: all run in the page.
    #[default]
    Never,
    /// Those that need nothing of the page and can take a while.
    Long,
    /// Those that need nothing of the page, however short they are. For tests.
    Always,
    /// The same, and each loop is cut into pieces that can be, however short it is.
    Cut,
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
    /// Components tell all that they say about their page where they usually tell its title. Such a script is only for the generator itself, which looks at it to
    /// write the heads of pages.
    pub tells_facts: bool,
    /// The path that the program lives at, such as `/` or `/shop/`.
    pub base_path: String,
    /// Makes a source map too, if the sources are there.
    pub maps: bool,
    /// Which works in the background run in workers. With some, there is a file `work.js`, which has to be beside the script.
    pub workers: Workers,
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
            tells_facts: false,
            base_path: "/".to_owned(),
            maps: true,
            workers: Workers::Never,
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
    /// Why there is a script, if there is one: the places in the program that need it, the nearest first. What the library does for the program comes after
    /// what the program does itself.
    pub needs: Vec<Need>,
    /// Addresses on the pages that lead to nothing. They are looked at only where the first screens are in the pages.
    pub broken: Vec<Broken>,
    /// What it shows in space, if it does. Then the files `scene.wasm` and `soft.wasm` have to be beside the script, which needs [`crate::with_version`].
    pub scenes: Option<Scenes>,
}

impl Output {
    /// The paths of the files with their sizes in bytes.
    pub fn manifest(&self) -> Vec<(&str, usize)> {
        let files = self.files.iter();
        files.map(|file| (&*file.path, file.text.len())).collect()
    }

    /// Puts the styles into the head of the pages, or into a file of their own.
    pub(crate) fn add_styles(&mut self, page: &mut Page, options: &Options) {
        let css = std::mem::take(&mut page.css);
        if options.is_release() && css.len() <= STYLES_INSIDE {
            page.head += &format!("<style>{css}</style>");
        } else {
            page.head += "<link rel=stylesheet href=app.css>";
            self.add("app.css", css);
        }
    }

    pub(crate) fn add(&mut self, path: &str, text: String) {
        let path = path.to_owned();
        self.files.push(File { path, text });
    }

    /// Whether none of the first screens could be in the pages.
    pub(crate) fn is_empty_at_first(&self) -> bool {
        let is_page = |file: &&File| file.path.ends_with("index.html");
        !self.empty.is_empty() && self.empty.len() >= self.files.iter().filter(is_page).count()
    }

    /// Notes that the program shows scenes, if it does.
    fn show_scenes(&mut self, program: &Program, options: &Options) {
        self.scenes = Scenes::of(program);
        if self.scenes.is_some() {
            self.add(stage::CONNECTS, stage::connects(options.is_release()));
        }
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

/// Generates the files for a program, which must be the result of `mono`, and better also of `opt`. With `sources`, it can say
/// where something is, and there is a source map if `options` want one.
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
            at: Span::default(),
        }]);
    }
    if options.prerender && options.entry == Entry::App {
        let mut output = with_screens(program, sources, options)?;
        output.show_scenes(program, options);
        return Ok(output);
    }
    let Made {
        mut script,
        page,
        needs,
    } = script(program, sources, options)?;
    make_small(&mut script, options);
    let mut output = files_of(&script, sources, options);
    output.needs = needs.live;
    if let Some(mut page) = page {
        let start = match options.entry {
            Entry::Tests => TESTS_START,
            _ => START,
        };
        output.add_styles(&mut page, options);
        output.add(
            "index.html",
            page.before_script(&page.title, page.description.as_deref(), "") + start + &page.body,
        );
    }
    output.show_scenes(program, options);
    Ok(output)
}

/// Up to how many bytes of styles are in the pages, where nothing has to be waited for. More are worth a file, which browsers keep.
const STYLES_INSIDE: usize = 16 << 10;

/// Loads the program.
pub(crate) const START: &str = "<script type=module src=app.js></script>";
/// Whoever runs the tests chooses one: `program.runTest(program.tests[0][1], program.tests[0][2])`.
const TESTS_START: &str = "<script type=module>import * as program from './app.js'; globalThis.program = program</script>";

/// A program before it is written into files.
pub(crate) struct Made {
    /// It isn't small yet.
    pub script: Script,
    /// What all pages have.
    pub page: Option<Page>,
    pub needs: Needs,
}

/// Generates the code of a program, and gives it to `then` before the runtime is in it.
pub(crate) fn generated<T>(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
    stays: &HashSet<FuncId>,
    then: impl FnOnce(Gen<'_>) -> T,
) -> T {
    let mut program = one_for_each_level(follow_defaults(program, &options.entry.open(program)));
    if options.entry == Entry::App {
        program = with_main(program);
    }
    program = apart::cut(program, options);
    if mosaic_ir::entries::are_put(&program) {
        mosaic_ir::entries::take(program.to_mut());
    }
    let facts = Facts::of(&program, options);
    let mut g = Gen::new(&facts, options);
    g.sources = sources;
    g.stays.clone_from(stays);
    match &options.entry {
        Entry::App => g.app(),
        Entry::Tests => g.tests(),
        Entry::Parts(parts) => g.elements(parts),
        Entry::Functions(wanted) => {
            for (id, name) in wanted {
                let var = g.func_var(*id);
                g.script.exports.push((var, Symbol::new(name)));
            }
        }
    }
    g.finish();
    then(g)
}

pub(crate) fn script(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Made, Vec<Missing>> {
    let mut stays = HashSet::new();
    loop {
        let (made, unfit) = script_without(program, sources, options, &stays)?;
        if unfit.is_empty() {
            return Ok(made);
        }
        stays.extend(unfit);
    }
}

/// `stays` are works that can't run in a worker. Gives also those that turn out to be such ones too.
fn script_without(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
    stays: &HashSet<FuncId>,
) -> Result<(Made, Vec<FuncId>), Vec<Missing>> {
    generated(program, sources, options, stays, |mut g| {
        // Tests show views too, and all of them can run in a browser.
        let is_page = match options.entry {
            Entry::App | Entry::Tests => true,
            Entry::Functions(_) => g.has_views(),
            Entry::Parts(_) => false,
        };
        let page = is_page.then(|| g.page());
        let needs = g.needs();
        let (script, unfit) = g.linked_or_unfit()?;
        let made = Made {
            script,
            page,
            needs,
        };
        Ok((made, unfit))
    })
}

pub(crate) fn make_small(script: &mut Script, options: &Options) {
    if options.is_release() {
        crate::small::make_small(script);
    }
}

/// How a script is written, with what a source map needs if there will be one.
const fn style(options: &Options, maps: bool) -> Style {
    Style {
        is_readable: options.is_dev,
        shortens_properties: options.is_release(),
        maps,
    }
}

/// The script as it is in a file without a source map.
pub(crate) fn text_of(script: &Script, options: &Options) -> String {
    write::write(script, style(options, false)).code
}

/// The files of a script that somebody else has put together: `app.js`, and `work.js` if works of it run in workers.
pub fn files_of_script(script: &Script, options: &Options) -> Vec<File> {
    files_of(script, None, options).files
}

/// The files of a script that is finished.
pub(crate) fn files_of(script: &Script, sources: Option<&SourceMap>, options: &Options) -> Output {
    let sources = sources.filter(|_| options.maps);
    let (mut text, worker) = write::write_both(script, style(options, sources.is_some()));
    let mut worker = worker.map(|worker| worker.code);
    if let Some(worker) = &mut worker {
        apart::finished(&mut text.code, worker);
    }
    let map = sources.map(|sources| {
        let name = format!("{}.js", options.entry.name());
        write::source_map(&text, &name, sources)
    });
    if map.is_some() && options.is_dev {
        let name = options.entry.name();
        text.code
            .push_str(&format!("//# sourceMappingURL={name}.js.map\n"));
    }
    let mut files = vec![File {
        path: format!("{}.js", options.entry.name()),
        text: text.code,
    }];
    files.extend(map.map(|map| File {
        path: format!("{}.js.map", options.entry.name()),
        text: map,
    }));
    files.extend(worker.map(|text| File {
        path: apart::WORKER.to_owned(),
        text,
    }));
    Output {
        files,
        packages: script.imports.iter().map(|(_, source)| *source).collect(),
        ..Output::default()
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
