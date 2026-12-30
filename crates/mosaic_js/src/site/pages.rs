//! The pages of an app: one for each place that is known now, with what it shows at first.

use std::collections::HashSet;

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span};
use mosaic_ir::{CompId, PageFact, Program, Route};

use super::head::{self, Said, Where};
use super::{address, files, links};
use crate::code::Missing;
use crate::code::needs::{self, Need};
use crate::code::view::html::{attribute, escaped};
use crate::code::view::start::Page;
use crate::first::{self, Screen, Wait};
use crate::js::Script;
use crate::output::{Made, Options, Output, START, files_of, make_small, script};

/// The page for all places that aren't there, as [`Shown::place`] has it.
pub(crate) const ELSEWHERE: &str = "/404.html";

/// The places of an app, by how their pages can be made.
pub(crate) struct Places<'p> {
    /// What stands before all addresses of the program, without a `/` at the end.
    pub home: String,
    pub site: Option<&'p str>,
    /// Those with a page of their own, `/` first, as in [`Route::places`].
    pub fixed: Vec<&'p str>,
    /// Whether something is shown at `/`. Without a route for it, its page is there for the script only.
    has_home: bool,
    /// Routes for places that only a browser knows.
    pub named: Vec<&'p Route>,
    /// `/*rest`: what the program shows for all other places.
    pub rest: Option<&'p Route>,
    /// The files that the program writes itself.
    pub files: Vec<&'p str>,
    /// The paths of all pages and files as people read them, without a `/` at the end.
    paths: HashSet<String>,
}

impl<'p> Places<'p> {
    fn of(program: &'p Program, options: &Options) -> Self {
        let app = program.app.as_ref();
        let routes = app.map_or(&[][..], |app| &app.routes[..]);
        let (fixed, open): (Vec<&Route>, Vec<&Route>) =
            routes.iter().partition(|route| route.is_fixed());
        let (rest, named): (Vec<&Route>, Vec<&Route>) = open
            .into_iter()
            .partition(|route| route.pattern.starts_with("/*"));
        let shows_home = |route: &Route| {
            address::fits(&route.pattern, "/") || route.places.iter().any(|place| place == "/")
        };
        let has_home = routes.iter().any(shows_home);
        let mut places = vec!["/"];
        let fixed = fixed.into_iter().flat_map(|route| &route.places);
        places.extend(fixed.map(|place| &**place).filter(|place| *place != "/"));
        let files = app.into_iter().flat_map(|app| &app.files);
        let files = files.flat_map(|file| &file.places);
        let files: Vec<&str> = files.map(|place| &**place).collect();
        let mut paths: HashSet<String> = places.iter().map(|place| address::plain(place)).collect();
        paths.extend(files.iter().map(|file| (*file).to_owned()));
        Self {
            home: options.base_path.trim_end_matches('/').to_owned(),
            site: app.and_then(|app| app.site.as_deref()),
            // Without any place that is known, the one page is for all of them.
            has_home: has_home || places.len() == 1,
            fixed: places,
            named,
            rest: rest.first().copied(),
            files,
            paths,
        }
    }

    /// The path that a browser is at when it shows a place.
    fn path(&self, place: &str) -> String {
        format!("{}{}", self.home, address::encoded(&address::shown(place)))
    }

    /// A path of the server as the program has it, with the signs that addresses write in another way.
    pub fn inside(&self, path: &str) -> Option<String> {
        let inside = path.strip_prefix(self.home.as_str());
        let inside = inside.filter(|path| path.is_empty() || path.starts_with('/'));
        address::decoded(inside.unwrap_or(path))
    }

    /// Whether there is a page for an address of the program. What it says behind a `?` is only known in the browser.
    pub fn has_page(&self, address: &str) -> bool {
        let path = address.split('#').next().unwrap_or_default();
        let Some(path) = self.inside(path) else {
            return false;
        };
        self.paths.contains(path.trim_end_matches('/'))
    }

    /// Whether the program shows something at a place with a page of its own.
    pub fn is_there(&self, place: &str) -> bool {
        self.has_home || place != "/"
    }

    fn has_file(&self, place: &str) -> bool {
        self.files.contains(&place)
    }
}

/// A place and what is known about it.
pub(crate) struct Shown<'p> {
    pub place: &'p str,
    pub screen: Result<Screen, Wait>,
    pub said: Said,
    /// The address that the page only sends people to.
    pub goes_to: Option<String>,
}

impl Shown<'_> {
    fn is_still(&self) -> bool {
        let screen = self.screen.as_ref();
        self.goes_to.is_some() || screen.is_ok_and(|screen| screen.still.is_some())
    }
}

/// Finds out what is shown at each place.
struct Looks<'a, 'p> {
    program: &'p Program,
    script: &'a Script,
    /// The style sheet of all pages.
    css: &'a str,
    /// The same program, in which components tell more than their titles. Few say more.
    telling: Option<Script>,
    places: &'a Places<'p>,
}

impl<'a, 'p> Looks<'a, 'p> {
    fn new(
        program: &'p Program,
        made: &'a Made,
        places: &'a Places<'p>,
        options: &Options,
    ) -> Self {
        let mut all = program.comps.iter().flat_map(|comp| &comp.page);
        let has_facts = all.any(|(fact, _)| *fact != PageFact::Title);
        let options = Options {
            tells_facts: true,
            ..options.clone()
        };
        let telling = has_facts.then(|| crate::output::script(program, None, &options));
        Self {
            program,
            script: &made.script,
            css: made.page.as_ref().map_or("", |page| &page.css),
            telling: telling.and_then(Result::ok).map(|made| made.script),
            places,
        }
    }

    fn at(&self, place: &'p str) -> Shown<'p> {
        let mut routes = self
            .program
            .app
            .iter()
            .flat_map(|app| &app.routes)
            .filter(|route| route.is_fixed());
        let route = routes.find(|route| route.places.iter().any(|of| of == place));
        let screen = first::show(self.script, &self.places.path(place), self.css);
        let is_redirect = route.is_some_and(|route| files::only_redirects(self.program, route));
        let goes_to = screen
            .as_ref()
            .ok()
            .and_then(|screen| screen.goes_to.clone());
        // Servers may give the first page for places that only a browser knows.
        let is_shared = place == "/" && !self.places.named.is_empty();
        Shown {
            place,
            said: self.said(route, &self.places.path(place)),
            goes_to: goes_to.filter(|_| is_redirect && !is_shared),
            screen,
        }
    }

    /// What is shown at places for which there is only `/*rest`, if that is always the same.
    fn elsewhere(&self) -> Option<Shown<'p>> {
        let rest = self.places.rest?;
        let path = self.places.path("/-/2/3");
        let screen = first::show(self.script, &path, self.css).ok()?;
        let other = first::show(self.script, &self.places.path("/-/1"), self.css).ok()?;
        (screen == other).then(|| Shown {
            place: ELSEWHERE,
            said: self.said(Some(rest), &path),
            goes_to: (screen.goes_to.clone()).filter(|_| files::only_redirects(self.program, rest)),
            screen: Ok(screen),
        })
    }

    fn said(&self, route: Option<&Route>, path: &str) -> Said {
        let app = self.program.app.as_ref();
        let window = app.and_then(|app| app.windows.first());
        let window = window.map(|window| window.comp);
        let comps: Vec<CompId> = route
            .map(|route| route.comp)
            .into_iter()
            .chain(window)
            .collect();
        let written = Said::written(self.program, &comps);
        let told = self.telling.as_ref();
        let Some(facts) = told.and_then(|script| first::facts(script, path).ok()) else {
            return written;
        };
        let mut said = Said::told(facts);
        said.description = said.description.or(written.description);
        said
    }
}

/// Generates an app with what it shows at first in its pages.
pub(crate) fn with_screens(
    program: &Program,
    sources: Option<&SourceMap>,
    options: &Options,
) -> Result<Output, Vec<Missing>> {
    let mut made = script(program, sources, options)?;
    let places = Places::of(program, options);
    let look = |made: &Made| {
        let looks = Looks::new(program, made, &places, options);
        let pages: Vec<Shown<'_>> = places.fixed.iter().map(|place| looks.at(place)).collect();
        (pages, looks.elsewhere())
    };
    let (mut pages, mut elsewhere) = look(&made);
    let count = |pages: &[Shown<'_>]| pages.iter().filter(|page| page.screen.is_ok()).count();
    let mut leaves_out = false;
    if (pages.iter()).any(|page| page.screen.as_ref().is_err_and(first::can_be_left_out)) {
        // Only such a program has what fills it in.
        let options = Options {
            leaves_out: true,
            ..options.clone()
        };
        let other = script(program, sources, &options)?;
        let (more, rest) = look(&other);
        leaves_out = count(&more) > count(&pages);
        if leaves_out {
            (made, pages, elsewhere) = (other, more, rest);
        } else {
            // What it needs besides is the reason then.
            for (page, other) in pages.iter_mut().zip(more) {
                if page.screen.is_err() && other.screen.is_err() {
                    page.screen = other.screen;
                }
            }
        }
    }
    let has_screens = count(&pages) > 0;
    let elsewhere = elsewhere.filter(|_| has_screens);
    let mut open = places.named.clone();
    if elsewhere.is_none() {
        open.extend(places.rest);
    }
    let lost = lost(pages.iter().chain(&elsewhere), &places);
    // Then a browser that follows a link shows the same as the program would.
    let is_site = open.is_empty()
        && made.needs.stays.is_empty()
        && lost.is_empty()
        && pages.iter().chain(&elsewhere).all(Shown::is_still);
    // What only leads on is a page without a script, so it isn't the reason for one.
    let routes = program.app.iter().flat_map(|app| &app.routes);
    let redirects = routes.filter_map(|route| files::way_to_redirect(program, route));
    let redirects: Vec<Span> = redirects.flatten().collect();
    made.needs
        .live
        .retain(|need| !redirects.contains(&need.at) || need.at == Span::default());
    let needs = reasons(&pages, sources, &made, &open, &lost);
    if !has_screens {
        // Then it doesn't need what finds its nodes in a page.
        let options = Options {
            prerender: false,
            ..options.clone()
        };
        made = script(program, sources, &options)?;
    }
    let mut page = made.page.take().expect("an app has pages");
    let mut output = Output {
        broken: links::broken(program, sources, &places, &pages, elsewhere.as_ref()),
        leaves_out,
        ..Output::default()
    };
    for shown in &pages {
        if let Err(wait) = &shown.screen {
            let empty = (shown.place.to_owned(), wait.what.clone());
            output.empty.push(empty);
        }
    }
    output.add_styles(&mut page, options);
    let write = Write {
        page: &page,
        places: &places,
        is_site,
        is_shared: !open.is_empty() || places.rest.is_some() && !is_site,
    };
    for shown in &pages {
        let folder = address::shown(shown.place);
        let folder = folder.trim_matches('/');
        let slash = if folder.is_empty() { "" } else { "/" };
        output.add(
            &format!("{folder}{slash}index.html"),
            write.page(shown, &pages),
        );
    }
    let has_routes = program.app.iter().any(|app| !app.routes.is_empty());
    if has_routes && !places.has_file(ELSEWHERE) {
        // Where a server gives this page for all places without a file, the program can still show those that it knows.
        let elsewhere = elsewhere.as_ref().filter(|_| places.named.is_empty());
        let html = write.for_others(elsewhere, open.is_empty(), &pages);
        output.add("404.html", html);
    }
    for (path, text) in files::about_the_site(&places, &pages) {
        if !places.has_file(&format!("/{path}")) {
            output.add(&path, text);
        }
    }
    if output.files.iter().any(|file| file.text.contains(START)) {
        output.needs = needs;
        make_small(&mut made.script, options);
        let script = files_of(&made.script, sources, options);
        output.files.splice(0..0, script.files);
        output.packages = script.packages;
    }
    Ok(output)
}

/// Writes the HTML of pages.
struct Write<'a, 'p> {
    page: &'a Page,
    places: &'a Places<'p>,
    /// No page has a script.
    is_site: bool,
    /// The first page may be shown at other places too: servers give it for places without a file.
    is_shared: bool,
}

impl Write<'_, '_> {
    fn page(&self, shown: &Shown<'_>, all: &[Shown<'_>]) -> String {
        if let Some(to) = &shown.goes_to {
            return self.redirect(to, all);
        }
        let own = address::of_page(shown.place);
        let screen = shown.screen.as_ref().ok();
        let is_shared = self.is_shared && shown.place == "/";
        let only_at = is_shared.then(|| format!("{}/", self.places.home));
        let is_there = self.places.is_there(shown.place);
        let mut head = self.head(shown, is_there.then_some(own.as_str()));
        if !is_there && !is_shared && shown.said.is_listed {
            head.push_str(head::NOT_LISTED);
        }
        head + &self.body(screen, only_at.as_deref())
    }

    /// The page for all places without a file.
    fn for_others(
        &self,
        elsewhere: Option<&Shown<'_>>,
        is_known: bool,
        all: &[Shown<'_>],
    ) -> String {
        if let Some(shown) = elsewhere {
            if let Some(to) = &shown.goes_to {
                return self.redirect(to, all);
            }
            let mut head = self.head(shown, None);
            if shown.said.is_listed {
                head.push_str(head::NOT_LISTED);
            }
            return head + &self.body(shown.screen.as_ref().ok(), None);
        }
        if !is_known {
            return self.page.before_script(&self.page.title, None, "") + START + &self.page.body;
        }
        // The program has nothing to say about them. A number needs no translation.
        let mut link = String::new();
        attribute(&mut link, "href", &format!("{}/", self.places.home));
        let title = escaped(&self.page.title, false);
        let home = match self.places.is_there("/") {
            true => format!("<a{link}>{title}</a>"),
            false => title,
        };
        let body =
            format!("<main style=\"padding:2rem;text-align:center\"><h1>404</h1>{home}</main>");
        let head = self.page.before_script("404", None, head::NOT_LISTED);
        [head.as_str(), &self.page.body, &body].concat()
    }

    fn at<'b>(&'b self, page: Option<&'b str>) -> Where<'b> {
        Where {
            site: self.places.site,
            home: &self.places.home,
            page,
        }
    }

    fn title<'b>(&'b self, screen: Option<&'b Screen>) -> &'b str {
        let title = screen.and_then(|screen| screen.title.as_deref());
        title.unwrap_or(&self.page.title)
    }

    fn head(&self, shown: &Shown<'_>, own: Option<&str>) -> String {
        let title = self.title(shown.screen.as_ref().ok());
        let tags = head::tags(&shown.said, title, self.at(own));
        let description = shown.said.description.as_deref();
        self.page.before_script(title, description, &tags)
    }

    /// What stands behind the head: what is shown at first, and what loads the program if anything can happen after that. With `only_at`, it is right at
    /// that path only.
    fn body(&self, screen: Option<&Screen>, only_at: Option<&str>) -> String {
        let still = screen.and_then(|screen| screen.still.as_ref());
        let still = still.filter(|still| only_at.is_none() && (self.is_site || !still.moves));
        if let Some(still) = still {
            return [self.page.body.as_str(), &still.html].concat();
        }
        let mut html = [START, &self.page.body].concat();
        let Some(screen) = screen else {
            return html;
        };
        html.push_str(&screen.html);
        let mut conditions = screen.conditions.clone();
        if let Some(path) = only_at {
            let path = Json::from(path).to_string();
            conditions.insert(0, format!("location.pathname=={path}"));
        }
        if !conditions.is_empty() {
            html.push_str(&check(&conditions));
        }
        html
    }

    /// A page that sends people to another one. Search engines take the address of that.
    fn redirect(&self, to: &str, all: &[Shown<'_>]) -> String {
        let path = to.split(['?', '#']).next().unwrap_or_default();
        let inside = self.places.inside(path);
        let path = inside.as_deref().map(|path| path.trim_end_matches('/'));
        let is_it = |page: &&Shown<'_>| Some(&*address::plain(page.place)) == path;
        let found = all.iter().find(is_it);
        let title = self.title(found.and_then(|page| page.screen.as_ref().ok()));
        let mut tags = head::NOT_LISTED.to_owned();
        if let Some(found) = found
            && let Some(address) = self.at(Some(&address::of_page(found.place))).canonical()
        {
            head::link_to_itself(&mut tags, &address);
        }
        files::sends_to(&mut tags, to);
        let head = self.page.before_script(title, None, &tags);
        [head.as_str(), &self.page.body, &files::link(to, title)].concat()
    }
}

/// Empties the page before it is shown to somebody for whom it isn't right. `</` would end the script.
fn check(conditions: &[String]) -> String {
    let all = conditions.join("&&").replace("</", "<\\/");
    format!("<script>{all}?document.currentScript.remove():document.body.textContent=''</script>")
}

/// Links on pages without a script that lead to no page.
fn lost<'a>(pages: impl Iterator<Item = &'a Shown<'a>>, places: &Places<'_>) -> Vec<String> {
    let stills = pages.filter_map(|page| page.screen.as_ref().ok()?.still.as_ref());
    let mut lost: Vec<String> = stills.flat_map(|still| still.leads_to.clone()).collect();
    lost.retain(|address| !places.has_page(address));
    lost.sort_unstable();
    lost.dedup();
    lost
}

/// Why the program needs a script, the nearest reasons first.
fn reasons(
    pages: &[Shown<'_>],
    sources: Option<&SourceMap>,
    made: &Made,
    open: &[&Route],
    lost: &[String],
) -> Vec<Need> {
    let pages: Vec<&Shown<'_>> = (pages.iter())
        .filter(|page| page.goes_to.is_none())
        .collect();
    let mut all = first_needs(&pages, sources);
    all.extend(made.needs.live.iter().cloned());
    let has_screens = pages.iter().any(|page| page.screen.is_ok());
    if all.is_empty() && has_screens && pages.len() > 1 {
        all.extend(made.needs.stays.iter().cloned());
        all.extend(lost.iter().map(|address| Need {
            what: format!("the link to `{address}`"),
            at: Span::default(),
            why: "leads to no place with a page of its own".to_owned(),
        }));
    }
    if all.is_empty() {
        all.extend(later_needs(&pages, sources));
    }
    all.extend(open.iter().map(|route| Need {
        what: format!("the route `{}`", route.pattern),
        at: Span::default(),
        why: "stands for places that have no page of their own".to_owned(),
    }));
    all
}

/// What first screens ask for that only the browser knows.
fn first_needs(pages: &[&Shown<'_>], sources: Option<&SourceMap>) -> Vec<Need> {
    let asked = pages.iter().flat_map(|page| match &page.screen {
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
fn later_needs(pages: &[&Shown<'_>], sources: Option<&SourceMap>) -> Vec<Need> {
    let screens = pages.iter().filter_map(|page| page.screen.as_ref().ok());
    let mut all: Vec<Need> = Vec::new();
    for wait in screens.flat_map(|screen| &screen.waits) {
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
