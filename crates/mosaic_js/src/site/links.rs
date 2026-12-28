//! Whether the links on the pages lead to something.

use std::collections::{BTreeMap, HashMap};

use mosaic_base::diagnostic::closest;
use mosaic_base::{SourceMap, Span, Symbol};
use mosaic_ir::visit::Visitor;
use mosaic_ir::visit::read as walk;
use mosaic_ir::{Const, Expr, ExprKind, Program, Route};

use super::address;
use super::pages::{ELSEWHERE, Places, Shown};
use crate::code::needs::nearest;

/// An address on some pages that leads to nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Broken {
    /// The address as the program has it.
    pub address: String,
    /// The program has the page, but nothing on it has the `id` behind the `#`.
    pub is_part: bool,
    /// Where the program has the address, or the component whose page has it.
    pub at: Span,
    /// The places whose pages have it.
    pub pages: Vec<String>,
    /// An address that leads to something and is much like it.
    pub near: Option<String>,
}

/// The pages by their paths, as [`address::plain`] has them.
type ByPath<'a> = HashMap<String, &'a Shown<'a>>;

/// Looks at every address on the pages, and on `elsewhere`, the page for all places that aren't there.
pub(crate) fn broken(
    program: &Program,
    sources: Option<&SourceMap>,
    places: &Places<'_>,
    pages: &[Shown<'_>],
    elsewhere: Option<&Shown<'_>>,
) -> Vec<Broken> {
    // A program that has only `/*rest` decides itself what is there.
    let mut routes = program.app.iter().flat_map(|app| &app.routes);
    if routes.all(|route| route.pattern.starts_with("/*")) {
        return Vec::new();
    }
    // Without a route for it, there is only an empty page at `/`.
    let there = pages.iter().filter(|page| places.is_there(page.place));
    let by_path = there.map(|page| (address::plain(page.place), page));
    let by_path: ByPath<'_> = by_path.collect();
    let mut wrong: BTreeMap<(String, bool), Vec<String>> = BTreeMap::new();
    for page in pages.iter().chain(elsewhere) {
        let Ok(screen) = &page.screen else {
            continue;
        };
        // What a page shows that sends people on is what is there.
        let links = match &page.goes_to {
            Some(to) => std::slice::from_ref(to),
            None => &screen.links[..],
        };
        for link in links {
            let found = match link.strip_prefix('#') {
                // On this page.
                Some(part) => lacks(page, part).then(|| (link.to_string(), true)),
                None => leads_nowhere(link, places, &by_path),
            };
            let Some((own, is_part)) = found else {
                continue;
            };
            let on = wrong.entry((own, is_part)).or_default();
            if on.last().is_none_or(|last| last != page.place) {
                on.push(page.place.to_owned());
            }
        }
    }
    let found = wrong.into_iter().map(|((address, is_part), on)| Broken {
        at: place_of(program, sources, places.site, &address, &on),
        near: similar(&address, is_part, places, pages, &on),
        address,
        is_part,
        pages: on,
    });
    found.collect()
}

/// The address as the program has it, if it leads to nothing, and whether only its part behind the `#` is wrong. One that leads out of the program isn't looked
/// at.
fn leads_nowhere(link: &str, places: &Places<'_>, pages: &ByPath<'_>) -> Option<(String, bool)> {
    let is_end = |rest: &str| rest.is_empty() || rest.starts_with(['/', '?', '#']);
    let from_site = places.site.and_then(|site| link.strip_prefix(site));
    let own = match from_site.filter(|rest| is_end(rest)) {
        Some(rest) => rest,
        None => link
            .strip_prefix(&*places.home)
            .filter(|_| link.starts_with('/'))?,
    };
    // Pictures and other files of the program.
    if !is_end(own) || own.starts_with("/assets/") {
        return None;
    }
    let (way, part) = own.split_once('#').unwrap_or((own, ""));
    let way = way.split('?').next().unwrap_or(way);
    let nowhere = |is_part| Some((own.to_owned(), is_part));
    let Some(path) = address::decoded(way) else {
        return nowhere(false);
    };
    let path = path.trim_end_matches('/');
    let Some(page) = pages.get(path) else {
        let is_named = places.named.iter().any(|route| {
            let path = if path.is_empty() { "/" } else { path };
            address::fits(&route.pattern, path)
        });
        return if is_named || places.files.contains(&path) {
            None
        } else {
            nowhere(false)
        };
    };
    if lacks(page, part) {
        nowhere(true)
    } else {
        None
    }
}

/// Whether it is certain that no view on the page has the `id` that stands behind the `#` of an address.
fn lacks(page: &Shown<'_>, part: &str) -> bool {
    let Ok(screen) = &page.screen else {
        return false;
    };
    // Browsers take the name along to where a redirect leads, and something that only they add could have it.
    if page.goes_to.is_some() || screen.still.is_none() {
        return false;
    }
    let part = address::decoded(part).unwrap_or_else(|| part.to_owned());
    !part.is_empty() && part != "top" && !screen.parts.contains(&part)
}

fn similar(
    address: &str,
    is_part: bool,
    places: &Places<'_>,
    pages: &[Shown<'_>],
    on: &[String],
) -> Option<String> {
    let shown = |page: &Shown<'_>| address::shown(page.place);
    if is_part {
        let (way, part) = address.split_once('#')?;
        let path = way.split('?').next().unwrap_or(way).trim_end_matches('/');
        let page = pages.iter().find(|page| match way.is_empty() {
            true => on.first().is_some_and(|on| on == page.place),
            false => shown(page).trim_end_matches('/') == path,
        })?;
        let parts = page.screen.as_ref().ok()?.parts.iter().map(|part| &**part);
        return closest(part, parts).map(|part| format!("{way}#{part}"));
    }
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let (way, rest) = address.split_at(end);
    let all: Vec<String> = pages.iter().map(shown).collect();
    let all = all.iter().map(|place| &**place);
    let near = closest(way, all.chain(places.files.iter().copied()))?;
    Some(format!("{near}{rest}"))
}

/// Where the program has an address, with the site in front or without, or else a text such as `"/menu/$name"` that can become it, or the route whose page
/// has it.
fn place_of(
    program: &Program,
    sources: Option<&SourceMap>,
    site: Option<&str>,
    address: &str,
    on: &[String],
) -> Span {
    struct Find {
        /// The ways to write it.
        texts: Vec<Symbol>,
        found: Vec<Span>,
        /// Texts with values in them that begin and end like the address.
        alike: Vec<Span>,
    }
    fn is_like(parts: &[Expr], address: &str) -> bool {
        let text = |part: Option<&Expr>| match part.map(|part| &part.kind) {
            Some(ExprKind::Const(Const::Str(text))) => *text,
            _ => Symbol::EMPTY,
        };
        let (start, end) = (text(parts.first()), text(parts.last()));
        start.as_str().len() > 1
            && address.starts_with(start.as_str())
            && address.ends_with(end.as_str())
    }
    impl Visitor for Find {
        fn expr(&mut self, e: &Expr) {
            if matches!(&e.kind, ExprKind::Const(Const::Str(text)) if self.texts.contains(text)) {
                self.found.push(e.span);
            }
            if let ExprKind::Concat(parts) = &e.kind
                && self.texts.iter().any(|text| is_like(parts, text.as_str()))
            {
                self.alike.push(e.span);
            }
            walk::walk_expr(self, e);
        }
    }
    let mut find = Find {
        texts: std::iter::once(Symbol::new(address))
            .chain(site.map(|site| Symbol::new(&format!("{site}{address}"))))
            .collect(),
        found: Vec::new(),
        alike: Vec::new(),
    };
    walk::walk_program(&mut find, program);
    let routes = program.app.iter().flat_map(|app| &app.routes);
    let written: Vec<Span> = routes.map(|route| program.comps[route.comp].span).collect();
    // The address of a route looks the same and is no link.
    find.alike.retain(|at| !written.contains(at));
    if find.found.is_empty() {
        find.found = find.alike;
    }
    let mut routes = program.app.iter().flat_map(|app| &app.routes);
    let is_on = |route: &Route, place: &String| {
        route.places.contains(place) || place == ELSEWHERE && route.pattern.starts_with("/*")
    };
    let route = routes.find(|route| on.iter().any(|place| is_on(route, place)));
    let windows = program.app.iter().flat_map(|app| &app.windows);
    let comps = route.map(|route| route.comp).into_iter();
    let comps = comps.chain(windows.map(|window| window.comp));
    find.found
        .extend(comps.map(|comp| program.comps[comp].span));
    nearest(&find.found, sources)
}
