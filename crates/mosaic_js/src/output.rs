//! What goes in and what comes out.

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span, Symbol};
use mosaic_ir::{FuncId, Optimize, PageFact, Program, Route};

use crate::code::given::follow_defaults;
use crate::code::landmark::with_main;
use crate::code::levels::one_for_each_level;
use crate::code::needs::{self, Need, Needs};
use crate::code::view::start::{Page, written_description};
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
    /// Makes a source map too, if the sources are there.
    pub maps: bool,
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
            maps: true,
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

    /// Whether none of the first screens could be in the pages.
    pub(crate) fn is_empty_at_first(&self) -> bool {
        let is_page = |file: &&File| file.path.ends_with("index.html");
        !self.empty.is_empty() && self.files.iter().filter(is_page).count() <= 1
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
        return with_screens(program, sources, options);
    }
    let Made {
        mut script,
        page,
        needs,
    } = script(program, sources, options)?;
    make_small(&mut script, options);
    let mut output = files(&script, sources, options);
    output.needs = needs.live;
    if let Some(mut page) = page {
        let start = match options.entry {
            Entry::Tests => TESTS_START,
            _ => START,
        };
        output.add_styles(&mut page, options);
        output.add(
            "index.html",
            page.before_script(None, None) + start + &page.body,
        );
    }
    Ok(output)
}

/// Up to how many bytes of styles are in the pages, where nothing has to be waited for. More are worth a file, which browsers keep.
const STYLES_INSIDE: usize = 16 << 10;

/// Loads the program.
const START: &str = "<script type=module src=app.js></script>";
/// Whoever runs the tests chooses one: `program.runTest(program.tests[0][1], program.tests[0][2])`.
const TESTS_START: &str = "<script type=module>import * as program from './app.js'; globalThis.program = program</script>";

/// A program before it is written into files.
struct Made {
    /// It isn't small yet.
    script: Script,
    /// What all pages have.
    page: Option<Page>,
    needs: Needs,
}

/// Generates the code of a program, and gives it to `then` before the runtime is in it.
pub(crate) fn generated<T>(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
    then: impl FnOnce(Gen<'_>) -> T,
) -> T {
    let mut program = one_for_each_level(follow_defaults(program));
    if options.entry == Entry::App {
        program = with_main(program);
    }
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
    then(g)
}

fn script(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Made, Vec<Missing>> {
    generated(program, sources, options, |mut g| {
        // Tests show views too, and all of them can run in a browser.
        let is_page = !matches!(options.entry, Entry::Functions(_)) || g.has_views();
        let page = is_page.then(|| g.page());
        let needs = g.needs();
        Ok(Made {
            script: g.linked()?,
            page,
            needs,
        })
    })
}

/// Empties the page before it is shown to somebody for whom it isn't right. `</` would end the script.
fn check(conditions: &[String]) -> String {
    let all = conditions.join("&&").replace("</", "<\\/");
    format!("<script>{all}?document.currentScript.remove():document.body.textContent=''</script>")
}

pub(crate) fn make_small(script: &mut Script, options: &Options) {
    if options.is_release() {
        crate::small::make_small(script);
    }
}

/// What the program says that each of some places is about. A running page has no use for it, so it isn't in the script: this makes another one, in which the
/// descriptions stand where the titles were, and looks at what its first screens say.
fn descriptions(program: &Program, options: &Options, places: &[String]) -> Vec<Option<String>> {
    let says = |fact: &PageFact| *fact == PageFact::Description;
    let mut said = vec![None; places.len()];
    let mut all = program.comps.iter().flat_map(|comp| &comp.page);
    if !all.any(|(fact, _)| says(fact)) {
        return said;
    }
    let mut asked = program.clone();
    for comp in asked.comps.iter_mut() {
        comp.page.retain(|(fact, _)| says(fact));
        for (fact, _) in &mut comp.page {
            *fact = PageFact::Title;
        }
    }
    if let Some(app) = &mut asked.app {
        (app.name, app.title) = (Symbol::new(""), String::new());
        for window in &mut app.windows {
            window.args.retain(|(name, _)| name.as_str() != "title");
        }
    }
    if let Ok(made) = script(&asked, None, options) {
        for (said, place) in said.iter_mut().zip(places) {
            let screen = first::show(&made.script, place).ok();
            *said = screen.and_then(|screen| screen.title);
        }
    }
    said
}

/// Generates an app with what it shows at first in its pages.
fn with_screens(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Output, Vec<Missing>> {
    let Made {
        mut script,
        page,
        needs,
    } = script(program, sources, options)?;
    let mut page = page.expect("an app has pages");
    let routes = program.app.iter().flat_map(|app| &app.routes);
    let (fixed, open): (Vec<&Route>, Vec<&Route>) = routes.partition(|route| route.is_fixed());
    let mut places = vec!["/"];
    let fixed = fixed.into_iter().flat_map(|route| &route.places);
    places.extend(fixed.map(|place| &**place).filter(|place| *place != "/"));
    let own_files = program.app.iter().flat_map(|app| &app.files);
    let own_files: Vec<&str> = own_files
        .flat_map(|file| &file.places)
        .map(|place| &**place)
        .collect();
    let home = options.base_path.trim_end_matches('/');
    let addresses: Vec<String> = (places.iter())
        .map(|place| format!("{home}{place}"))
        .collect();
    let screens: Vec<_> = (addresses.iter())
        .map(|address| first::show(&script, address))
        .collect();
    let descriptions = descriptions(program, options, &addresses);
    let mut empty = Vec::new();
    for (place, screen) in places.iter().zip(&screens) {
        if let Err(wait) = screen {
            empty.push(((*place).to_owned(), wait.what.clone()));
        }
    }
    let stills = screens.iter().flatten().flat_map(|screen| &screen.still);
    let mut lost: Vec<&String> = stills.flat_map(|still| &still.leads_to).collect();
    lost.retain(|address| {
        !has_page(address, home, &places) && !has_page(address, home, &own_files)
    });
    lost.sort_unstable();
    lost.dedup();
    let reasons = |is_site: bool| {
        let mut all = first_needs(&screens, sources);
        all.extend(needs.live.iter().cloned());
        if all.is_empty() && is_site {
            all.extend(needs.stays.iter().cloned());
            all.extend(lost.iter().map(|address| Need {
                what: format!("the link to `{address}`"),
                at: Span::default(),
                why: "leads to no place with a page of its own".to_owned(),
            }));
        }
        if all.is_empty() {
            all.extend(later_needs(&screens, sources));
        }
        all.extend(open.iter().map(|route| Need {
            what: format!("the route `{}`", route.pattern),
            at: Span::default(),
            why: "stands for places that have no page of their own".to_owned(),
        }));
        all
    };
    if empty.len() == places.len() {
        let needs = reasons(false);
        // Then it doesn't need what finds its nodes in a page.
        let options = Options {
            prerender: false,
            ..options.clone()
        };
        let mut output = generate(program, sources, &options)?;
        output.empty = empty;
        output.needs = needs;
        return Ok(output);
    }
    // Then a browser that follows a link shows the same as the program would.
    let is_site = open.is_empty()
        && needs.stays.is_empty()
        && lost.is_empty()
        && (screens.iter())
            .all(|screen| screen.as_ref().is_ok_and(|screen| screen.still.is_some()));
    let mut output = Output {
        empty,
        ..Output::default()
    };
    output.add_styles(&mut page, options);
    let mut has_script = false;
    for ((place, screen), description) in places.iter().zip(&screens).zip(&descriptions) {
        // A server without a file for a place gives the first page.
        let is_shared = *place == "/" && !open.is_empty();
        let screen = screen.as_ref().ok();
        let still = screen.and_then(|screen| screen.still.as_ref());
        let still = still.filter(|still| !is_shared && (is_site || !still.moves));
        let title = screen.and_then(|screen| screen.title.as_deref());
        let description = description.clone().filter(|text| !text.is_empty());
        let description = description.or_else(|| {
            let mut routes = program.app.iter().flat_map(|app| &app.routes);
            let route = routes.find(|route| route.places.iter().any(|of| of == place))?;
            written_description(program, route.comp)
        });
        let mut html = page.before_script(title, description.as_deref());
        if still.is_none() {
            has_script = true;
            html.push_str(START);
        }
        html.push_str(&page.body);
        if let Some(still) = still {
            html.push_str(&still.html);
        } else if let Some(screen) = screen {
            html.push_str(&screen.html);
            let mut conditions = screen.conditions.clone();
            if is_shared {
                let home = Json::Str(format!("{home}/")).to_string();
                conditions.insert(0, format!("location.pathname=={home}"));
            }
            if !conditions.is_empty() {
                html.push_str(&check(&conditions));
            }
        }
        let folder = name_of_folder(place);
        let slash = if folder.is_empty() { "" } else { "/" };
        output.add(&format!("{folder}{slash}index.html"), html);
    }
    if has_script {
        output.needs = reasons(places.len() > 1);
        make_small(&mut script, options);
        let script = files(&script, sources, options);
        output.files.splice(0..0, script.files);
        output.packages = script.packages;
    }
    Ok(output)
}

/// The folder of the page at a place. Some signs of a name stand in [`Route::places`] as they stand in addresses.
fn name_of_folder(place: &str) -> String {
    let name = place.trim_matches('/').replace("%3A", ":");
    name.replace("%2A", "*").replace("%25", "%")
}

/// Whether an address in the program is that of a place that has a page. What it says behind a `?` is only known in the browser.
fn has_page(address: &str, home: &str, places: &[&str]) -> bool {
    let place = address.split('#').next().unwrap_or_default();
    let place = place.strip_prefix(home).unwrap_or(place);
    let plain = |place: &str| place.trim_end_matches('/').to_owned();
    let is_it = |of: &&str| plain(of) == plain(place);
    places.iter().any(is_it)
}

type Screens = [Result<first::Screen, first::Wait>];

/// What first screens ask for that only the browser knows.
fn first_needs(screens: &Screens, sources: Option<&SourceMap>) -> Vec<Need> {
    let asked = screens.iter().flat_map(|screen| match screen {
        Ok(screen) => &screen.about[..],
        Err(wait) => std::slice::from_ref(wait),
    });
    let mut all: Vec<Need> = Vec::new();
    for wait in asked {
        let need = Need {
            what: "the first screen".to_owned(),
            at: needs::nearest(&wait.at, sources),
            why: format!("depends on {}", wait.what),
        };
        if !all.contains(&need) {
            all.push(need);
        }
    }
    all
}

/// What the script waits for after the first screens, by its own words. People see that only if nothing in the program explains it.
fn later_needs(screens: &Screens, sources: Option<&SourceMap>) -> Vec<Need> {
    let waits = screens.iter().flatten().flat_map(|screen| &screen.waits);
    let mut all: Vec<Need> = Vec::new();
    for wait in waits {
        let need = Need {
            what: wait.what.clone(),
            at: needs::nearest(&wait.at, sources),
            why: String::new(),
        };
        if !all.contains(&need) {
            all.push(need);
        }
    }
    all
}

/// The script as it is written, with what a source map needs if there will be one.
fn written(script: &Script, options: &Options, maps: bool) -> write::Text {
    let style = Style {
        is_readable: options.is_dev,
        shortens_properties: options.is_release(),
        maps,
    };
    write::write(script, style)
}

/// The script as it is in a file without a source map.
pub(crate) fn text_of(script: &Script, options: &Options) -> String {
    written(script, options, false).code
}

fn files(script: &Script, sources: Option<&SourceMap>, options: &Options) -> Output {
    let sources = sources.filter(|_| options.maps);
    let mut text = written(script, options, sources.is_some());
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
