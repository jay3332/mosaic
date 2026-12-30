//! `route "/notes/:id" => Note(id: route.id)`

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::opt::evaluate::{Evaluator, Outcome};
use mosaic_ir::{
    BlockId, Code, CompId, Const, Expr, ExprKind, GlobalId, OwnFile, Program, Route, View,
};
use mosaic_syntax::ast::{self, StrPart};

use super::constants::{Constant, Goal};
use crate::body::{Found, Shows};
use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::hash::{Map, Set};

/// A part of a pattern, between two `/`.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Part<'p> {
    /// `notes`
    Fixed(&'p str),
    /// `:id`
    Name(&'p str),
    /// `*rest`
    Rest(&'p str),
}

/// The address of a route as it is written.
#[derive(Clone)]
pub(crate) struct Address<'p> {
    pieces: Vec<Piece<'p>>,
    /// All of it, with `$` for each value.
    shape: String,
}

#[derive(Clone)]
enum Piece<'p> {
    Text(&'p str),
    /// Something that is only known when the constants are.
    Value,
}

impl<'p> Address<'p> {
    /// Reads an address, or says what is wrong with it. `None` if there is none, which was reported.
    pub fn new(pattern: &'p ast::Expr) -> Result<Option<Self>, Box<Diagnostic>> {
        let ast::ExprKind::Str(parts) = &pattern.kind else {
            return Ok(None);
        };
        let pieces = parts.iter().map(|part| match part {
            StrPart::Text(text) => Piece::Text(text),
            StrPart::Expr(_) => Piece::Value,
        });
        let pieces: Vec<Piece<'p>> = pieces.collect();
        let text = pieces.iter().map(|piece| match piece {
            Piece::Text(text) => *text,
            Piece::Value => "$",
        });
        let mut shape: String = text.collect();
        // A value at the start has the `/` in it.
        if let Some(Piece::Value) = pieces.first() {
            shape.insert(0, '/');
        }
        let address = Self { pieces, shape };
        let checked = parts_of(&address.shape, pattern.span).map(drop);
        match checked {
            Ok(()) => Ok(Some(address)),
            Err(mut wrong) => {
                if address.has_values() {
                    // They would have the `$` in them.
                    wrong.fixes.clear();
                }
                Err(wrong)
            }
        }
    }

    pub fn has_values(&self) -> bool {
        self.pieces.iter().any(|p| matches!(p, Piece::Value))
    }

    /// The names after `:` and `*`.
    pub fn names(&self) -> Vec<Symbol> {
        let parts = split(&self.shape);
        parts
            .iter()
            .filter_map(Part::name)
            .map(Symbol::new)
            .collect()
    }

    /// The address with these values in it.
    fn with(&self, values: &[String]) -> Result<Place, String> {
        let mut values = values.iter();
        let mut place = Place::default();
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => {
                    place.shown.push_str(text);
                    place.pattern.push_str(text);
                }
                Piece::Value => place.add_value(values.next().map_or("", |v| v)),
            }
        }
        match place.problem() {
            Some(why) => Err(format!(
                "{:?} can't be the address of a page, because {why}",
                place.shown
            )),
            None => Ok(place),
        }
    }
}

/// An address that is known.
#[derive(Clone, Debug, Default)]
pub(super) struct Place {
    /// For people, and as the name of a file.
    shown: String,
    /// The same for [`mosaic_ir::Route::places`].
    pattern: String,
}

impl Place {
    /// Adds a text that has no signs with a meaning in it.
    fn add_value(&mut self, value: &str) {
        self.shown.push_str(value);
        for sign in value.chars() {
            let is_first = self.pattern.ends_with('/');
            match sign {
                '%' => self.pattern.push_str("%25"),
                ':' if is_first => self.pattern.push_str("%3A"),
                '*' if is_first => self.pattern.push_str("%2A"),
                sign => self.pattern.push(sign),
            }
        }
    }

    /// Why nobody could open it.
    fn problem(&self) -> Option<String> {
        let text = self.shown.as_str();
        let Some(rest) = text.strip_prefix('/') else {
            return Some("it doesn't begin with `/`".to_owned());
        };
        for sign in text.chars() {
            match sign {
                '?' => return Some("a `?` begins a query there".to_owned()),
                '#' => return Some("a `#` begins the name of a part of the page there".to_owned()),
                '\\' => return Some("browsers read a `\\` as `/`".to_owned()),
                sign if sign.is_control() => {
                    return Some(format!("it has the sign {sign:?} in it"));
                }
                _ => {}
            }
        }
        if rest.is_empty() {
            return None;
        }
        let mut parts = rest.split('/');
        match parts.find(|part| matches!(*part, "" | "." | "..")) {
            Some("") if rest.ends_with('/') => {
                Some("nothing stands behind the last `/`".to_owned())
            }
            Some("") => Some("nothing stands between two `/`".to_owned()),
            Some(part) => Some(format!("`{part}` stands for a folder there")),
            None => None,
        }
    }

    /// Whether it is `/*rest`.
    pub fn is_for_all(&self) -> bool {
        matches!(split(&self.pattern)[..], [Part::Rest(_)])
    }

    /// The address, if it has no names in it.
    pub fn whole(&self) -> Option<&str> {
        let is_fixed = split(&self.pattern)
            .iter()
            .all(|part| part.name().is_none());
        is_fixed.then_some(&*self.shown)
    }

    /// What is the same for two addresses that lead to one place. Names count as any others in their place.
    fn key(&self) -> String {
        let parts = split(&self.pattern).into_iter().map(|part| match part {
            Part::Fixed(text) => format!("/{text}"),
            Part::Name(_) => "/:".to_owned(),
            Part::Rest(_) => "/*".to_owned(),
        });
        parts.collect()
    }
}

/// Where an address was seen first: the route by its number, and the item.
#[derive(Clone, Copy)]
struct SeenAt {
    route: usize,
    item: usize,
}

impl<'a> Checker<'a> {
    /// Makes the routes of an app. Those in a `for` get their places from [`Self::finish_routes`].
    pub(super) fn routes(&mut self, module: ModuleId, app: &'a ast::App) -> Vec<Route> {
        let (found, effects) = self.routes_of(app.name.name, module, &app.routes);
        self.apps.constants.push(Constant {
            effects,
            what: "a route",
            code: "route.constant",
            goal: Goal::Nowhere,
        });
        self.unreachable_routes(&found);
        let mut routes = Vec::with_capacity(found.len());
        for route in &found {
            let (Shows::View(comp, items), Some(address)) = (route.shows, &route.address) else {
                continue;
            };
            for noted in &self.comps[comp].codes {
                self.apps.constants.push(Constant {
                    effects: noted.effects.clone(),
                    what: "a route",
                    code: "const.not_pure",
                    goal: Goal::Nowhere,
                });
            }
            let pattern = self.text(route.span).trim_matches('"').to_owned();
            routes.push(Route {
                pattern,
                places: match route.values {
                    None => vec![address.shape.clone()],
                    Some(_) => Vec::new(),
                },
                comp,
                is_many: route.is_many,
                items,
            });
        }
        self.apps.routes = found;
        routes
    }

    /// Warns about routes that no place gets to, as far as the addresses are written out.
    fn unreachable_routes(&mut self, found: &[Found<'a>]) {
        let mut above: Vec<(Vec<Part<'_>>, Span)> = Vec::new();
        for route in found {
            let Some(address) = &route.address else {
                continue;
            };
            // A file is there at its address, whatever the router shows for such a place.
            if let Shows::File(_) = route.shows {
                continue;
            }
            let parts = split(&address.shape);
            let starts_with_value = matches!(address.pieces.first(), Some(Piece::Value));
            let mut covering = above.iter();
            let covering = covering.find(|(other, _)| {
                // A value can have more than one part.
                match address.has_values() {
                    true => {
                        matches!(other[..], [Part::Rest(_)])
                            || !starts_with_value && covers_start(other, &parts)
                    }
                    false => covers(other, &parts),
                }
            });
            if let Some((_, first)) = covering {
                self.no_place_gets_to(route.span, *first);
            }
            if !address.has_values() {
                above.push((parts, route.span));
            }
        }
    }

    /// The same for routes with values in their addresses, once these are known: an earlier route with a name in it can fit all of them.
    fn unreachable_items(&mut self, found: &[Found<'a>], all: &[Vec<Place>]) {
        for (number, places) in all.iter().enumerate() {
            let route = &found[number];
            let has_values = route.address.as_ref().is_some_and(Address::has_values);
            if !has_values || places.is_empty() || matches!(route.shows, Shows::File(_)) {
                continue;
            }
            let covering = (0..number).find(|earlier| {
                let [general] = &all[*earlier][..] else {
                    return false;
                };
                // Two that are the same are reported as such.
                let general_parts = split(&general.pattern);
                general.whole().is_none()
                    && places
                        .iter()
                        .all(|place| covers(&general_parts, &split(&place.pattern)))
            });
            // What stands before the values can have been enough to say it.
            let is_told =
                |told: &Diagnostic| told.code == "route.unreachable" && told.span == route.span;
            if let Some(earlier) = covering
                && !self.diagnostics.iter().any(is_told)
            {
                self.no_place_gets_to(route.span, found[earlier].span);
            }
        }
    }

    /// `first` is the route above that is shown instead.
    fn no_place_gets_to(&mut self, route: Span, first: Span) {
        let text = self.text(route);
        self.report(
            Diagnostic::warning(
                "route.unreachable",
                route,
                format!("no place gets to {text}"),
            )
            .label(first, "this route fits every place that it would fit")
            .note("the first route that fits is shown, so put special ones above general ones"),
        );
    }

    /// Works out the addresses of the routes that have values in them, and compares all of them.
    pub fn finish_routes(&mut self) {
        let found = std::mem::take(&mut self.apps.routes);
        let wanted: Vec<GlobalId> = found.iter().filter_map(|route| route.values).collect();
        let mut values = self.values_of(&wanted).into_iter();
        // A mistake elsewhere can be the reason why something has no value.
        let is_wrong = self.diagnostics.iter().any(Diagnostic::is_error);
        let mut all: Vec<Vec<Place>> = Vec::with_capacity(found.len());
        for route in &found {
            let mut items = vec![Vec::new()];
            if route.is_many || route.address.as_ref().is_some_and(Address::has_values) {
                // Without a constant, what is wrong was reported.
                items.clear();
            }
            if route.values.is_some() {
                let (outcome, value) = values.next().unwrap_or((Outcome::Unknown, None));
                items = value.as_ref().and_then(texts_in).unwrap_or_default();
                let text = self.text(route.span);
                match outcome {
                    Outcome::Done if value.is_some() => {}
                    Outcome::Stops(places, why) => {
                        let what = format!("the address {text}");
                        self.report(self.cannot_compute(&what, route.span, &places, &why));
                    }
                    _ if is_wrong => {}
                    _ => self.report(
                        Diagnostic::error(
                            "route.constant",
                            route.span,
                            format!("the addresses {text} can't be worked out while compiling"),
                        )
                        .note("every page of a `for` has to be known when the program is built"),
                    ),
                }
            }
            all.push(self.places(route, &items));
        }
        self.stopping_files(&found);
        self.same_addresses(&found, &all);
        self.unreachable_items(&found, &all);
        self.circles_of_redirects(&found, &all);
        self.links_to_places(&all);
        self.put_places(&found, all);
    }

    /// Reports files whose content can't be computed. One that needs much work is no mistake: the build takes its time for it.
    fn stopping_files(&mut self, found: &[Found<'a>]) {
        let contents = found.iter().filter_map(|route| match route.shows {
            Shows::File(content) => Some((content, route.span)),
            _ => None,
        });
        let contents: Vec<(GlobalId, Span)> = contents.collect();
        if contents.is_empty() {
            return;
        }
        let mut evaluator = self.evaluator();
        let outcomes = evaluator.globals(contents.iter().map(|(id, _)| *id));
        drop(evaluator);
        self.close_files();
        for (content, address) in contents {
            let outcome = outcomes.iter().find(|(id, _)| *id == content);
            if let Some((_, Outcome::Stops(places, why))) = outcome {
                let what = format!("the file {}", self.text(address));
                let span = self.program.globals[content].span;
                self.report(self.cannot_compute(&what, span, places, why));
            }
        }
    }

    /// Reports places that lead to each other without an end, as far as they are written out.
    fn circles_of_redirects(&mut self, found: &[Found<'a>], all: &[Vec<Place>]) {
        let mut leads: Map<String, (String, Span)> = Map::default();
        for (route, places) in found.iter().zip(all) {
            if let (Shows::View(comp, None), [place]) = (route.shows, &places[..])
                && let Some(to) = self.redirect(comp)
            {
                let to = path_of(&to).to_owned();
                leads.entry(place.shown.clone()).or_insert((to, route.span));
            }
        }
        let mut told: Set<String> = Set::default();
        for places in all {
            let [start] = &places[..] else {
                continue;
            };
            let mut way = vec![start.shown.clone()];
            let mut span = None;
            while let Some((to, at)) = leads.get(way.last().expect("it has a start")) {
                span = span.or(Some(*at));
                if way.contains(to) {
                    break;
                }
                way.push(to.clone());
            }
            let last = way.last().and_then(|last| leads.get(last));
            // Only from a place in the circle, and once for all of it.
            let is_circle = last.is_some_and(|(to, _)| *to == start.shown);
            let (true, Some(span)) = (is_circle, span) else {
                continue;
            };
            if told.contains(&start.shown) {
                continue;
            }
            told.extend(way.iter().cloned());
            let steps = way.iter().zip(way.iter().cycle().skip(1));
            let steps: Vec<String> = steps
                .map(|(from, to)| format!("`{from}` leads to `{to}`"))
                .collect();
            let message = format!("nobody gets anywhere from here: {}", steps.join(", and "));
            self.report(Diagnostic::error("route.circle", span, message));
        }
    }

    /// Where a route leads that shows only a `Redirect` with a place that is written out.
    fn redirect(&self, comp: CompId) -> Option<String> {
        let [View::Comp(shown)] = &self.program.comps[comp].blocks[BlockId(0)].views[..] else {
            return None;
        };
        let of = &self.program.comps[shown.comp];
        if of.name != "Redirect" || !self.modules[self.comps[shown.comp].module].is_std {
            return None;
        }
        let (_, to) = shown.props.first()?;
        match &to.expr.kind {
            ExprKind::Const(Const::Str(to)) => Some(to.to_string()),
            _ => None,
        }
    }

    /// The addresses of a route. What is wrong with one is reported once.
    fn places(&mut self, route: &Found<'a>, items: &[Vec<String>]) -> Vec<Place> {
        let Some(address) = &route.address else {
            return Vec::new();
        };
        let mut places = Vec::with_capacity(items.len());
        let mut wrong = None;
        for values in items {
            match address.with(values) {
                Ok(place) => places.push(place),
                Err(why) => wrong = wrong.or(Some(why)),
            }
        }
        if let Some(why) = wrong {
            self.report(
                Diagnostic::error("route.address", route.span, why)
                    .note("`url.slug(…)` makes a part of an address out of any text"),
            );
            places.clear();
        }
        places
    }

    /// Reports addresses that lead to more than one page or file.
    fn same_addresses(&mut self, found: &[Found<'a>], all: &[Vec<Place>]) {
        let mut seen: Map<String, SeenAt> = Map::default();
        let mut lower: Map<String, SeenAt> = Map::default();
        let mut files: Map<String, usize> = Map::default();
        // One message for each route is enough.
        let mut told = vec![false; found.len()];
        for (number, places) in all.iter().enumerate() {
            let route = &found[number];
            for (item, place) in places.iter().enumerate() {
                let at = SeenAt {
                    route: number,
                    item,
                };
                let key = place.key();
                if let Shows::File(_) = route.shows {
                    files.insert(place.shown.clone(), number);
                }
                let small = key.to_lowercase();
                let first = seen.get(&key).copied();
                let other = lower.get(&small).copied();
                seen.entry(key).or_insert(at);
                lower.entry(small).or_insert(at);
                let Some(earlier) = first.or(other).filter(|_| !told[number]) else {
                    continue;
                };
                let is_written = !route.is_many && !found[earlier.route].is_many;
                let is_file = |route: &Found<'_>| matches!(route.shows, Shows::File(_));
                let files = (is_file(&found[earlier.route]), is_file(route));
                if is_written && (files == (false, false) || first.is_none()) {
                    // Both stand there, and `route.unreachable` was said if they are the same.
                    continue;
                }
                told[number] = true;
                let shown = &place.shown;
                let before = &all[earlier.route][earlier.item].shown;
                let two = match files {
                    (true, true) => "two files",
                    (false, false) => "two pages",
                    _ => "a page and a file",
                };
                let mut message = match first {
                    Some(_) => format!("{two} have the address `{shown}`"),
                    None => format!("`{before}` and `{shown}` are one file on many systems"),
                };
                if earlier.route == number {
                    message += &format!(": the items {} and {}", earlier.item, item);
                }
                let mut diagnostic = Diagnostic::error("route.duplicate", route.span, message);
                if earlier.route != number {
                    let span = found[earlier.route].span;
                    diagnostic = diagnostic.label(span, "the first one is here");
                }
                self.report(diagnostic.note("put something into the address in which they differ"));
            }
        }
        self.files_as_folders(found, all, &files);
    }

    /// A file can't have the address of a folder in which others are.
    fn files_as_folders(
        &mut self,
        found: &[Found<'a>],
        all: &[Vec<Place>],
        files: &Map<String, usize>,
    ) {
        if files.is_empty() {
            return;
        }
        for (route, places) in found.iter().zip(all) {
            for place in places {
                let mut folders = place.shown.match_indices('/').skip(1);
                let above = folders.find_map(|(at, _)| {
                    let folder = &place.shown[..at];
                    files.get(folder).map(|file| (folder, *file))
                });
                if let Some((folder, file)) = above {
                    let message = format!(
                        "`{folder}` is a file, so nothing can be inside of it at `{}`",
                        place.shown
                    );
                    self.report(
                        Diagnostic::error("route.duplicate", route.span, message)
                            .label(found[file].span, "the file is here"),
                    );
                    break;
                }
            }
        }
    }

    /// Puts what was worked out into the app.
    fn put_places(&mut self, found: &[Found<'a>], all: Vec<Vec<Place>>) {
        let mut files = Vec::new();
        let Some(app) = &mut self.program.app else {
            return;
        };
        let mut routes = app.routes.iter_mut();
        for (route, places) in found.iter().zip(all) {
            match route.shows {
                Shows::View(..) if route.address.is_some() => {
                    if let Some(into) = routes.next() {
                        into.places = places.into_iter().map(|place| place.pattern).collect();
                    }
                }
                Shows::File(content) => files.push(OwnFile {
                    places: places.into_iter().map(|place| place.shown).collect(),
                    content,
                    is_list: route.is_many,
                    span: route.span,
                }),
                _ => {}
            }
        }
        app.files = files;
    }

    /// Evaluates constants that no code of the program names.
    fn values_of(&mut self, wanted: &[GlobalId]) -> Vec<(Outcome, Option<Expr>)> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let code = |program: &Program, id: GlobalId| {
            let global = &program.globals[id];
            Code::constant(Expr::new(ExprKind::Global(id), global.ty, global.span))
        };
        let mut evaluator = self.evaluator();
        let values = wanted
            .iter()
            .map(|id| evaluator.code(&code(&self.program, *id)));
        let mut values: Vec<_> = values.collect();
        drop(evaluator);
        self.close_files();
        if !values
            .iter()
            .any(|(outcome, _)| *outcome == Outcome::Generic)
        {
            return values;
        }
        // They call functions of traits, which are known when all type arguments are put in.
        let Ok(program) = self.specialized() else {
            return values;
        };
        let mut evaluator = Evaluator::new(&program, crate::consts::STEPS);
        for (id, value) in wanted.iter().zip(&mut values) {
            let old = &self.program.globals[*id];
            let mut globals = program.globals.iter_enumerated();
            let same = globals.find(|(_, new)| new.name == old.name && new.span == old.span);
            if let Some((new, _)) = same {
                *value = evaluator.code(&code(&program, new));
            }
        }
        values
    }
}

/// The texts in a list of lists.
fn texts_in(value: &Expr) -> Option<Vec<Vec<String>>> {
    let items = |e: &Expr| match &e.kind {
        ExprKind::List(items) => Some(items.clone()),
        _ => None,
    };
    let text = |e: &Expr| match &e.kind {
        ExprKind::Const(Const::Str(text)) => Some(text.to_string()),
        _ => None,
    };
    let texts = |e: &Expr| -> Option<Vec<String>> { items(e)?.iter().map(text).collect() };
    items(value)?.iter().map(texts).collect()
}

/// Splits a pattern that is right.
fn split(pattern: &str) -> Vec<Part<'_>> {
    let parts = pattern.split('/').filter(|part| !part.is_empty());
    parts.map(part).collect()
}

/// The path of an address that begins with `/`, as routes have it: without what stands behind a `?` or a `#`, and without a `/` at the end. Any other
/// address stays as it is.
fn path_of(address: &str) -> &str {
    if !address.starts_with('/') {
        return address;
    }
    let end = address.find(['?', '#']).unwrap_or(address.len());
    match address[..end].trim_end_matches('/') {
        "" => "/",
        path => path,
    }
}

/// Whether a path without `%` leads to a place.
pub(super) fn fits(place: &Place, path: &str) -> bool {
    let path = path.trim_end_matches('/');
    if place.whole().is_some() {
        return place.shown.trim_end_matches('/') == path;
    }
    let wanted = split(&place.pattern);
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let has_rest = matches!(wanted.last(), Some(Part::Rest(_)));
    let count = wanted.len() - usize::from(has_rest);
    let is_long_enough = match has_rest {
        true => parts.len() >= count,
        false => parts.len() == count,
    };
    let mut pairs = wanted[..count].iter().zip(&parts);
    is_long_enough
        && pairs.all(|(wanted, part)| match wanted {
            Part::Fixed(text) => text == part || text.contains('%'),
            _ => !part.is_empty(),
        })
}

/// Whether a pattern that ends with `*rest` fits everything that begins as another one does.
fn covers_start(general: &[Part<'_>], special: &[Part<'_>]) -> bool {
    let is_rest = matches!(general.last(), Some(Part::Rest(_)));
    is_rest && covers(general, special)
}

impl<'p> Part<'p> {
    fn name(&self) -> Option<&'p str> {
        match self {
            Self::Fixed(_) => None,
            Self::Name(name) | Self::Rest(name) => Some(name),
        }
    }
}

/// Reads one part, whatever is wrong with it.
fn part(text: &str) -> Part<'_> {
    if let Some(name) = text.strip_prefix(':') {
        Part::Name(name)
    } else if let Some(name) = text.strip_prefix('*') {
        Part::Rest(name)
    } else {
        Part::Fixed(text)
    }
}

/// Splits a pattern at its `/`, or says what is wrong with it.
fn parts_of(text: &str, span: Span) -> Result<Vec<Part<'_>>, Box<Diagnostic>> {
    let wrong = |message: String| Diagnostic::error("route.pattern", span, message);
    let fixed = |message: String, better: String| {
        let is_right = !better.is_empty() && is_fine(&better);
        let diagnostic = wrong(message);
        let literal = format!("{better:?}");
        Err(Box::new(match is_right {
            true => diagnostic.fix(
                FixStatus::Likely,
                format!("write `{better}`"),
                span,
                literal,
            ),
            false => diagnostic,
        }))
    };
    if text == "/" {
        return Ok(Vec::new());
    }
    if matches!(text, "*" | "**") {
        let message = "a pattern starts with `/`, and what `*` takes needs a name".to_owned();
        return fixed(message, "/*rest".to_owned());
    }
    let Some(rest) = text.strip_prefix('/') else {
        let better = format!("/{}", text.trim_end_matches('/'));
        return fixed("the pattern of a route starts with `/`".to_owned(), better);
    };
    if let Some(sign) = text.chars().find(|c| matches!(c, '?' | '#' | '%')) {
        let better = match sign {
            '%' => String::new(),
            _ => text[..text.find(sign).unwrap_or(0)].to_owned(),
        };
        let message = match sign {
            '%' => "a pattern has signs as people read them, and no `%` codes".to_owned(),
            _ => format!("a pattern ends before the `{sign}` of an address"),
        };
        return fixed(message, better);
    }
    let split: Vec<&str> = rest.split('/').collect();
    if split.contains(&"") {
        let parts: Vec<&str> = split.iter().copied().filter(|p| !p.is_empty()).collect();
        let better = format!("/{}", parts.join("/"));
        let message = match split.iter().position(|p| p.is_empty()) {
            Some(at) if at == split.len() - 1 => "a pattern doesn't end with `/`",
            _ => "there is nothing between two `/` of the pattern",
        };
        return fixed(message.to_owned(), better);
    }
    let mut parts: Vec<Part<'_>> = Vec::with_capacity(split.len());
    for (i, text) in split.iter().enumerate() {
        let part = part(text);
        let name = part.name().unwrap_or("");
        let inside = &text[usize::from(part.name().is_some())..];
        if matches!(*text, "*" | "**") {
            let message = "what `*` takes needs a name, as in `*rest`".to_owned();
            return fixed(message, format!("/{}", with_part(&split, i, "*rest")));
        }
        if let Some(at) = inside.find([':', '*']) {
            let (before, sign) = inside.split_at(at);
            let message = format!(
                "`{}` stands at the start of a part, for the whole of it, and not inside `{text}`",
                &sign[..1]
            );
            let better = match part {
                Part::Fixed(_) => format!("/{}", with_part(&split, i, &format!("{before}/{sign}"))),
                _ => String::new(),
            };
            return fixed(message, better);
        }
        if part.name().is_some() {
            if !is_name(name) {
                return Err(Box::new(wrong(format!(
                    "`{text}` has no name that code could use: letters, digits and `_`, with a lower-case letter first"
                ))));
            }
            if parts.iter().any(|p| p.name() == Some(name)) {
                return Err(Box::new(wrong(format!(
                    "the pattern has the name `{name}` twice"
                ))));
            }
        }
        if matches!(part, Part::Rest(_)) && i + 1 != split.len() {
            return Err(Box::new(wrong(format!(
                "`{text}` takes everything that follows, so it can only be the last part"
            ))));
        }
        parts.push(part);
    }
    Ok(parts)
}

fn is_fine(pattern: &str) -> bool {
    parts_of(pattern, Span::default()).is_ok()
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The parts of a pattern with another one at a place.
fn with_part(parts: &[&str], at: usize, new: &str) -> String {
    let mut parts = parts.to_vec();
    parts[at] = new;
    parts.join("/")
}

/// Whether a pattern matches every place that another one matches.
fn covers(general: &[Part<'_>], special: &[Part<'_>]) -> bool {
    match (general, special) {
        ([Part::Rest(_)], _) => true,
        ([], []) => true,
        ([], _) | (_, []) => false,
        // It stands for any number of parts.
        (_, [Part::Rest(_)]) => false,
        ([Part::Name(_), general @ ..], [_, special @ ..]) => covers(general, special),
        ([Part::Fixed(a), general @ ..], [Part::Fixed(b), special @ ..]) => {
            a == b && covers(general, special)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_pattern_covers() {
        let covered = |general, special| covers(&split(general), &split(special));
        assert!(covered("/", "/"));
        assert!(covered("/:id", "/home"));
        assert!(covered("/:id", "/:other"));
        assert!(covered("/*rest", "/"));
        assert!(covered("/*rest", "/a/:b"));
        assert!(covered("/a/*rest", "/a"));
        assert!(covered("/a/*rest", "/a/*more"));
        assert!(!covered("/:id", "/"));
        assert!(!covered("/:id", "/a/b"));
        assert!(!covered("/home", "/:id"));
        assert!(!covered("/a/*rest", "/b/c"));
        assert!(!covered("/:id", "/*rest"));
        assert!(!covered("/home", "/Home"));
    }

    #[test]
    fn paths_of_addresses() {
        for (address, path) in [
            ("/", "/"),
            ("/?a=1", "/"),
            ("/a/", "/a"),
            ("/a/b?c=/d#e", "/a/b"),
            ("/a/#e", "/a"),
            ("https://a.example/", "https://a.example/"),
        ] {
            assert_eq!(path_of(address), path);
        }
    }

    #[test]
    fn addresses_with_values() {
        let with = |value: &str| {
            let address = Address {
                pieces: vec![Piece::Text("/a/"), Piece::Value, Piece::Text("/:id")],
                shape: "/a/$/:id".to_owned(),
            };
            let place = address.with(&[value.to_owned()])?;
            Ok::<_, String>((place.shown, place.pattern))
        };
        let both = |shown: &str, pattern: &str| Ok((shown.to_owned(), pattern.to_owned()));
        assert_eq!(with("b"), both("/a/b/:id", "/a/b/:id"));
        assert_eq!(with("b/c"), both("/a/b/c/:id", "/a/b/c/:id"));
        assert_eq!(with(":b"), both("/a/:b/:id", "/a/%3Ab/:id"));
        assert_eq!(with("100%"), both("/a/100%/:id", "/a/100%25/:id"));
        for wrong in ["", "b?", "b#c", "..", "b//c", "\\", "b\n"] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn what_a_pattern_can_be() {
        for right in [
            "/", "/a", "/a/:b", "/:a/:b", "/a/*rest", "/*rest", "/Größe", "/a.b",
        ] {
            assert!(is_fine(right), "{right}");
        }
        for wrong in [
            "", "a", "//", "/a/", "/a//b", "/a?b", "/a#b", "/a%20b", "/a:b", "/a*", "/*a/b",
            "/:a/:a", "/:", "/*", "/:a:b", "/:1",
        ] {
            assert!(!is_fine(wrong), "{wrong}");
        }
    }
}
