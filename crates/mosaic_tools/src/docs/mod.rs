//! Documentation of the standard library and of the package that is open, from the `///` lines in the source, and of the
//! language itself, from `language.md`.

mod examples;
mod language;
mod modules;
mod show;
#[cfg(test)]
mod tests;
mod words;

use mosaic_base::diagnostic::closest;
use mosaic_base::{FileId, SourceMap};
use mosaic_check::library::name_in;
use mosaic_check::{Project, Reach, reach};

use crate::answer::Failure;
use crate::declarations::{Declaration, Kind, Part, PartKind, declarations, first_sentence};
use crate::search::{Index, has_word_of, words};
use crate::workspace::Workspace;

pub use examples::Example;
pub use language::{Entry, entry_of};
pub use show::Docs;

/// Functions that stand beside a service, mostly because its own ones have no type parameters: the name, the service, and the function that is
/// shown behind it.
const BESIDE: [(&str, &str, &str); 5] = [
    ("save", "storage", "get"),
    ("load", "storage", "get"),
    ("download", "http", "lines"),
    ("upload", "http", "lines"),
    ("subscribe", "http", "lines"),
];

/// Everything that is documented.
#[derive(Debug)]
pub struct Library<'a> {
    project: &'a Project,
    /// What is built into the language.
    pub language: &'static [Entry],
    /// The names, those of the package that is open first.
    pub pages: Vec<Page>,
    /// What each number in the index is.
    topics: Vec<Topic>,
    index: Index,
}

/// Everything with one name: a type with all functions that are added to it, or a template for several components.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// The name, as it is written where it is used.
    pub name: String,
    /// The package that it is from. `None` is the standard library.
    pub package: Option<String>,
    /// The module of the library that has to be imported for it: `scene3d`.
    pub import: Option<&'static str>,
    /// Whether each target implements it: `Row`, `Text`, `Layer`, and `View` for what all views take.
    pub is_built_in: bool,
    /// What has this name.
    pub declarations: Vec<Declaration>,
}

/// Something that can be looked up.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Topic {
    /// The number of something in the language.
    Language(usize),
    /// The number of a page.
    Page(usize),
    /// One function, token or constant.
    Part {
        /// The number of the page.
        page: usize,
        /// Which declaration on the page.
        declaration: usize,
        /// Which part of the declaration.
        part: usize,
    },
}

impl Topic {
    /// The page that a part is on, and everything else as it is.
    fn whole(self) -> Self {
        match self {
            Self::Part { page, .. } => Self::Page(page),
            whole => whole,
        }
    }
}

impl<'a> Library<'a> {
    /// The standard library alone.
    pub fn new(project: &'a Project) -> Self {
        Self::collect(project, &|_| None)
    }

    /// The package that is open, what it uses, and the standard library.
    pub fn of(workspace: &'a Workspace) -> Self {
        Self::collect(workspace.project(), &|file| {
            let packages = workspace.loaded().packages.iter();
            let mut packages = packages.enumerate();
            let place = workspace.place(file)?;
            packages.find_map(|(i, package)| {
                let is_own = workspace.is_in(package, place);
                is_own.then(|| (i == 0, package.name.clone()))
            })
        })
    }

    /// The contexts and services that something around a component has to provide. Nothing for the library, which has a value for everything, and
    /// while there are mistakes in what the component uses.
    fn needs(&self, page: &Page, declaration: &Declaration) -> Vec<String> {
        let could_need = |page: &Page| {
            let mut declarations = page.declarations.iter();
            page.package.is_some()
                && declarations.any(|d| matches!(d.kind, Kind::Context | Kind::Service))
        };
        // Most packages have none of their own, and then there is nothing to check.
        if declaration.kind != Kind::Component
            || page.package.is_none()
            || !self.pages.iter().any(could_need)
        {
            return Vec::new();
        }
        let checked = mosaic_check::check_shown(self.project, &[], declaration.file);
        if checked.diagnostics.iter().any(|d| d.is_error()) {
            return Vec::new();
        }
        let mut comps = checked.program.comps.iter_enumerated();
        let comp = comps.find(|(_, comp)| {
            let (whole, span) = (declaration.whole, comp.span);
            span.file == whole.file && whole.start <= span.start && span.end <= whole.end
        });
        let needs = comp.map(|(id, _)| mosaic_check::needed_around(&checked.program, id));
        let needs = needs.unwrap_or_default();
        needs.iter().map(|name| name.to_string()).collect()
    }

    /// `package_of` tells for files that aren't in the standard library whether they are in the package that is open, and the
    /// name of their package.
    fn collect(
        project: &'a Project,
        package_of: &dyn Fn(FileId) -> Option<(bool, String)>,
    ) -> Self {
        let mut library = Self {
            project,
            language: &language::ENTRIES,
            pages: Vec::new(),
            topics: Vec::new(),
            index: Index::default(),
        };
        let mut files: Vec<_> = project
            .files()
            .map(|file| (package_of(file), file))
            .collect();
        // Their own things come first, then what others made, then the library.
        files.sort_by_key(|(package, file)| match package {
            Some((is_open, _)) => (!is_open as u8, *file),
            None => (2, *file),
        });
        for (package, file) in files {
            let path = &project.sources().file(file).path;
            // There are thousands of icons. `mosaic icons` finds them.
            if package.is_none() && path.starts_with("std/icons/") {
                continue;
            }
            let name_in_std = match package {
                None => path.trim_start_matches("std/").trim_end_matches(".mos"),
                Some(_) => "",
            };
            let name_in_std = name_in_std.replace('/', ".");
            let import = match reach(&name_in_std) {
                Reach::Everywhere => None,
                Reach::Import(name) => Some(name),
                // The members of `asset` have pages, though they are in a module that nobody can import.
                Reach::Inside if prefix(path).is_some() => None,
                Reach::Inside => continue,
            };
            let is_open = package.as_ref().is_some_and(|(is_open, _)| *is_open);
            let module = &project.parsed(file).module;
            let all = declarations(project.sources(), file, module);
            // What is added to a type that nobody else sees.
            let hidden: Vec<_> = all
                .iter()
                .filter(|found| !found.exported && !is_open && found.kind != Kind::Extend)
                .map(|found| found.name.clone())
                .collect();
            for mut found in all {
                if package.is_none() && path == "std/core/services.mos" {
                    let beside = BESIDE.iter().find(|(name, ..)| *name == found.name);
                    if let Some((_, service, before)) = beside {
                        library.add_to_service(service, before, found);
                        continue;
                    }
                }
                if !found.exported && !is_open || found.kind == Kind::App {
                    continue;
                }
                if found.kind == Kind::Extend && hidden.contains(&found.name) {
                    continue;
                }
                if !is_open && found.parts.iter().any(|part| part.is_private) {
                    found.parts.retain(|part| !part.is_private);
                    if found.kind == Kind::Extend && found.parts.is_empty() {
                        continue;
                    }
                }
                // Only themes of files with the small prelude extend it.
                if package.is_none() && found.name == "Plain" && !project.has_small_prelude() {
                    continue;
                }
                if package.is_none() && path == "std/core/binary.mos" {
                    // Nobody else calls the functions of `Binary`, or can write them for a type.
                    match found.kind {
                        Kind::Extend => continue,
                        Kind::Trait => found.parts.clear(),
                        _ => {}
                    }
                }
                if package.is_none() {
                    // A mark for those who work on the library.
                    if let Some(docs) = found
                        .docs
                        .strip_suffix("(abi)")
                        .or(found.docs.strip_suffix("abi"))
                    {
                        found.docs = docs.trim_end().to_owned();
                    }
                    if let Some(before) = import.or(prefix(path))
                        && found.kind == Kind::Func
                    {
                        let name = format!("{before}.{}", found.name);
                        found.head = found.head.replacen(&found.name, &name, 1);
                        found.name = name;
                    }
                }
                let is_built_in = package.is_none() && path == "std/ui/views.mos";
                let package = package.as_ref().map(|(_, name)| name.as_str());
                library.add(found, package, import, is_built_in);
            }
        }
        library.describe();
        library
    }

    /// Adds a function that is called like one of a service, in front of the one with the name `before`.
    fn add_to_service(&mut self, service: &str, before: &str, found: Declaration) {
        let mut pages = self.pages.iter_mut();
        let page = pages.find(|page| page.package.is_none() && page.name == service);
        let Some(page) = page else {
            return;
        };
        let parts = &mut page.declarations[0].parts;
        let next = parts.iter().position(|part| part.name == before);
        let at = next.unwrap_or(parts.len());
        let text = found.head.split(" needs {").next().unwrap_or_default();
        parts.insert(
            at,
            Part {
                kind: PartKind::Func,
                text: text.to_owned(),
                name: found.name,
                docs: found.docs,
                span: found.span,
                value: None,
                is_private: false,
            },
        );
    }

    fn add(
        &mut self,
        found: Declaration,
        package: Option<&str>,
        import: Option<&'static str>,
        is_built_in: bool,
    ) {
        let same = self.pages.iter_mut().find(|page| {
            page.name == found.name && page.package.as_deref() == package && page.import == import
        });
        match same {
            Some(page) => page.declarations.push(found),
            None => self.pages.push(Page {
                name: found.name.clone(),
                package: package.map(str::to_owned),
                import,
                is_built_in,
                declarations: vec![found],
            }),
        }
    }

    /// Fills the index.
    fn describe(&mut self) {
        for (i, entry) in self.language.iter().enumerate() {
            let number = self.topics.len();
            self.topics.push(Topic::Language(i));
            let index = &mut self.index;
            for name in &entry.names {
                index.add_name(number, name, 8.0);
                index.add(number, words::for_name(name), 4.0);
            }
            index.add(number, &first_sentence(entry.docs), 2.0);
            index.add(number, entry.docs, 1.0);
        }
        for (p, page) in self.pages.iter().enumerate() {
            let number = self.topics.len();
            self.topics.push(Topic::Page(p));
            // What people make is what others look for; types come with it.
            let importance = match page.declarations[0].kind {
                Kind::Component | Kind::Service | Kind::Func | Kind::Gesture | Kind::Theme => 1.0,
                Kind::Template => 0.8,
                _ => 0.7,
            };
            let reach = if self.is_for_tests(page) { 0.5 } else { 1.0 };
            let importance = importance * reach;
            let index = &mut self.index;
            index.add_name(number, &page.name, 10.0 * importance);
            // `text field` is found by `textfield`, too.
            index.add(number, &page.name.to_lowercase(), 10.0 * importance);
            if page.package.is_none() {
                index.add(number, words::for_name(&page.name), 6.0 * importance);
            }
            for (d, declaration) in page.declarations.iter().enumerate() {
                index.add(number, &first_sentence(&declaration.docs), 4.0 * importance);
                index.add(number, &declaration.docs, 2.0 * importance);
                if let Some(of) = &declaration.of {
                    index.add(number, of, 2.0 * importance);
                }
                for (i, part) in declaration.parts.iter().enumerate() {
                    index.add(number, &part.name, 1.5 * importance);
                    // A hundred arguments or tokens have a word for every question, but `View`, `ScenePart` and `Base` answer none of
                    // them.
                    let is_for_all =
                        page.is_view() || page.import.is_some() && page.name == show::THINGS;
                    if !is_for_all && part.kind != PartKind::Token {
                        index.add(number, &part.docs, importance);
                    }
                    if !stands_alone(page, part) {
                        continue;
                    }
                    let number = self.topics.len();
                    self.topics.push(Topic::Part {
                        page: p,
                        declaration: d,
                        part: i,
                    });
                    let full = part_name(page, part);
                    // `pad` and `gap` are asked for by themselves, and `web view` means something else.
                    if page.is_built_in {
                        index.add_name(number, &part.name, 9.0);
                    } else {
                        index.add_name(number, &part.name, 8.0 * reach);
                        index.add(number, &full.to_lowercase(), 4.0 * reach);
                    }
                    index.add(number, &first_sentence(&part.docs), 4.0 * reach);
                    index.add(number, &part.docs, 2.0 * reach);
                    if page.package.is_none() {
                        index.add(number, words::for_name(&full), 6.0 * reach);
                        // Who wants to sort an array looks for `List.sorted`.
                        if !page.is_built_in {
                            index.add(number, words::for_name(&page.name), 2.0 * reach);
                        }
                    }
                }
            }
        }
    }

    /// The texts of all files.
    pub fn sources(&self) -> &'a SourceMap {
        self.project.sources()
    }

    /// Finds things by their name: `Button`, `text field`, `List.sorted`, `sorted`, `color.accent`, `draw`, `markdown.File`.
    pub fn named(&self, name: &str) -> Vec<Topic> {
        let placed = self.named_in_place(name);
        if !placed.is_empty() {
            return placed;
        }
        let language = self.language.iter().enumerate();
        let language = language
            .flat_map(|(i, entry)| entry.names.iter().map(move |n| (*n, Topic::Language(i))));
        let pages = self.pages.iter().enumerate();
        let pages = pages.map(|(i, page)| (page.name.as_str(), Topic::Page(i)));
        let mut whole: Vec<_> = language.chain(pages).collect();
        whole.retain(|(known, _)| same(known, name));
        // `Menu` and `menu` can be two things, but `.with` and `with` are asked for in the same way.
        let is_exact = |known: &str| known.trim_start_matches('.') == name.trim_start_matches('.');
        if whole.iter().any(|(known, _)| is_exact(known)) {
            whole.retain(|(known, _)| is_exact(known));
        }
        let mut whole: Vec<_> = whole.into_iter().map(|(_, topic)| topic).collect();
        // `align` is an argument, and then the type of its values. `text` is a component before anything else.
        let is_value = |topic: &Topic| {
            let page = self.page(*topic).filter(|page| page.package.is_none());
            page.is_some_and(|page| !page.is_component() && page.name != name)
        };
        if !whole.iter().all(is_value) {
            return whole;
        }
        let mut found = Vec::new();
        // `Hidden` would be a component, and is not the argument `hidden`.
        let is_type = name.starts_with(char::is_uppercase);
        for (p, page) in self.pages.iter().enumerate() {
            for (d, declaration) in page.declarations.iter().enumerate() {
                for (i, part) in declaration.parts.iter().enumerate() {
                    let full = part_name(page, part);
                    let is_whole =
                        same(&full, name) || same(&format!("{}.{}", page.name, part.name), name);
                    let is_enough = stands_alone(page, part) && !(is_type && page.is_built_in);
                    if is_whole || is_enough && same(&part.name, name) {
                        found.push((
                            is_whole,
                            Topic::Part {
                                page: p,
                                declaration: d,
                                part: i,
                            },
                        ));
                    }
                }
            }
        }
        if found.iter().any(|(is_whole, _)| *is_whole) {
            found.retain(|(is_whole, _)| *is_whole);
        }
        if !whole.is_empty() {
            found.retain(|(_, topic)| self.is_built_in(*topic));
        }
        // `width` is an argument of every view before it is something of one type in the library, and what tests see of a view
        // comes last.
        found.sort_by_key(|(_, topic)| match self.page(*topic) {
            Some(page) if page.package.is_none() && !page.is_view() => match page.is_built_in {
                true => 1,
                false => 2 + u8::from(self.is_for_tests(page)),
            },
            _ => 0,
        });
        let mut found: Vec<_> = found.into_iter().map(|(_, topic)| topic).collect();
        // Several themes can have a token. All of their values are shown with it.
        let is_token = |topic: &Topic| {
            let part = self.part(*topic);
            part.is_some_and(|(_, part)| part.kind == PartKind::Token)
        };
        if found.iter().all(is_token) {
            found.sort_by_key(|topic| self.part(*topic).is_none_or(|(_, p)| p.docs.is_empty()));
            found.truncate(1);
        }
        found.append(&mut whole);
        found
    }

    /// What has a name in the module or package that stands in front of it: `markdown.File`, `std.time.Date`.
    fn named_in_place(&self, question: &str) -> Vec<Topic> {
        let Some((place, name)) = bare(question).rsplit_once('.') else {
            return Vec::new();
        };
        let pages = self.pages.iter().enumerate();
        let pages = pages.filter(|(_, page)| {
            let own = self.place(page);
            own.is_some_and(|(of, own)| of == place && own == name)
        });
        pages.map(|(i, _)| Topic::Page(i)).collect()
    }

    /// The module or package of a page, without `std`, and the name that it has there. Nothing for what stands in the prelude, and for what is
    /// only added to a type of others.
    fn place<'p>(&self, page: &'p Page) -> Option<(String, &'p str)> {
        if let Some(package) = &page.package {
            return Some((package.clone(), &page.name));
        }
        // Functions of some modules have the module in their name.
        if let Some((module, name)) = page.name.rsplit_once('.') {
            return Some((bare(module).to_owned(), name));
        }
        let declared = page.declarations.iter().find(|d| d.kind != Kind::Extend);
        let path = declared.and_then(|d| self.project.import_path(&page.name, d.file, d.file));
        let module = match page.import {
            Some(import) => bare(import).to_owned(),
            None => bare(&path?).to_owned(),
        };
        let name = match self.project.has_small_prelude() {
            true => name_in(&module, &page.name),
            false => &page.name,
        };
        Some((module, name))
    }

    /// What to ask for to get this page alone: its name, or `markdown.File` if something else has the same one.
    pub fn question(&self, page: &Page) -> String {
        let mut same = self.pages.iter().filter(|other| other.name == page.name);
        match self.place(page) {
            Some((place, name)) if same.nth(1).is_some() => format!("{place}.{name}"),
            _ => page.name.clone(),
        }
    }

    /// The name of a topic, which nothing else has if it is a whole page.
    fn full_name(&self, topic: Topic) -> String {
        match topic {
            Topic::Page(page) => self.question(&self.pages[page]),
            _ => self.name(topic),
        }
    }

    /// Whether a page is about something that only tests use.
    fn is_for_tests(&self, page: &Page) -> bool {
        let file = page.declarations[0].file;
        self.sources().file(file).path == "std/core/test.mos"
    }

    /// Whether two topics are the same by their name or, as the children of several containers, the same description.
    fn says_same(&self, a: Topic, b: Topic) -> bool {
        let package = |topic| self.page(topic).and_then(|page| page.package.as_ref());
        let has_same_docs = || {
            let (a, b) = (self.part(a)?.1, self.part(b)?.1);
            Some(!a.docs.is_empty() && (&a.name, &a.docs) == (&b.name, &b.docs))
        };
        package(a) == package(b)
            && (self.full_name(a) == self.full_name(b) || has_same_docs() == Some(true))
    }

    /// Whether a topic is an argument or an event of a view that each target implements.
    pub fn is_built_in(&self, topic: Topic) -> bool {
        let page = self.page(topic).filter(|_| topic != topic.whole());
        page.is_some_and(|page| page.is_built_in)
    }

    /// Finds things by words that describe them, the best first.
    pub fn search(&self, question: &str) -> Vec<Topic> {
        let hits = self.index.search(question);
        let best = hits.first().map_or(0.0, |hit| hit.score);
        // What has all the words is meant, unless they stand somewhere in a text and something else says much more.
        let complete = hits.iter().find(|hit| hit.complete);
        let enough = complete.map_or(0.0, |hit| hit.score * 2.0);
        let good = hits
            .iter()
            .filter(|hit| hit.score > best * 0.2 && (hit.complete || hit.score > enough));
        let mut found: Vec<_> = good.map(|hit| self.topics[hit.thing]).collect();
        // A page stands for all of its functions, unless one of them says something about the question itself.
        let pages: Vec<_> = found.iter().copied().filter(|t| *t == t.whole()).collect();
        found.retain(|topic| {
            let Some((_, part)) = self.part(*topic) else {
                return true;
            };
            let others = words::for_name(&self.name(*topic));
            !pages.contains(&topic.whole())
                || [part.name.as_str(), part.docs.as_str(), others]
                    .iter()
                    .any(|text| has_word_of(text, question))
        });
        found
    }

    /// What a name means that other toolkits have: `useState`, `justify-content`, `v-if`, `@Binding`, `Expanded`. A plain
    /// word such as `toggle` is searched for instead, and `set_state` can only be a name in Mosaic.
    fn known_elsewhere(&self, name: &str) -> Vec<Topic> {
        let parts = words(name);
        let is_word = parts.len() < 2 && name.starts_with(char::is_lowercase);
        if is_word || name.contains(|c: char| c.is_whitespace() || c == '_') {
            return Vec::new();
        }
        let name = parts.concat();
        let known = words::WORDS.iter();
        let known = known.filter(|(_, others)| others.split(' ').any(|other| other == name));
        let mut known: Vec<_> = known.flat_map(|(ours, _)| self.named(ours)).collect();
        // The `justify` of a `Row` is asked for more often than that of a `Column`.
        if known.iter().all(|topic| self.is_built_in(*topic)) {
            known.sort_by_key(|topic| self.topics.iter().position(|other| other == topic));
        }
        known
    }

    /// What somebody asks for who says what it is: `type Words`, `component Button`, `func save`.
    fn named_with_kind(&self, question: &str) -> Vec<Topic> {
        let Some((kind, name)) = question.split_once(' ') else {
            return Vec::new();
        };
        let mut named = self.named(name);
        named.retain(|topic| {
            let is = match self.part(*topic) {
                Some((_, part)) => part.kind.name(),
                None => match (self.entry(*topic), self.page(*topic)) {
                    (Some(entry), _) => entry.kind,
                    (None, page) => page.map_or("", show::kind_of),
                },
            };
            is == kind || kind == "type" && ["struct", "enum", "trait"].contains(&is)
        });
        named
    }

    /// What a topic of the language is.
    pub fn entry(&self, topic: Topic) -> Option<&'static Entry> {
        match topic {
            Topic::Language(entry) => Some(&self.language[entry]),
            _ => None,
        }
    }

    /// The page of a topic, unless it is one of the language.
    pub fn page(&self, topic: Topic) -> Option<&Page> {
        match topic {
            Topic::Language(_) => None,
            Topic::Page(page) | Topic::Part { page, .. } => Some(&self.pages[page]),
        }
    }

    /// Whether a page has nothing but what is added to a type from elsewhere.
    fn is_only_extended(&self, topic: Topic) -> bool {
        self.page(topic).is_some_and(|page| {
            let mut kinds = page.declarations.iter().map(|d| d.kind);
            kinds.all(|kind| kind == Kind::Extend)
        })
    }

    /// The declaration and the part of a topic, unless it is a whole page.
    pub fn part(&self, topic: Topic) -> Option<(&Declaration, &Part)> {
        match topic {
            Topic::Language(_) | Topic::Page(_) => None,
            Topic::Part {
                page,
                declaration,
                part,
            } => {
                let declaration = &self.pages[page].declarations[declaration];
                Some((declaration, &declaration.parts[part]))
            }
        }
    }

    /// The full name of a topic: `Button`, `List.sorted`, `color.accent`, `draw`.
    pub fn name(&self, topic: Topic) -> String {
        match topic {
            Topic::Language(entry) => self.language[entry].names[0].to_owned(),
            Topic::Page(page) => self.pages[page].name.clone(),
            Topic::Part {
                page,
                declaration,
                part,
            } => {
                let page = &self.pages[page];
                part_name(page, &page.declarations[declaration].parts[part])
            }
        }
    }

    /// What `mosaic docs` answers: an overview without a question, all about something if the question is its name, and what
    /// fits best otherwise.
    pub fn answer(&self, question: &str) -> Result<Docs<'_>, Failure> {
        let question = question.trim();
        if question.is_empty() {
            return Ok(Docs::overview(self));
        }
        if let Some(which) = self.module_named(question) {
            return Ok(Docs::modules(self, which));
        }
        let mut named = self.named(question);
        let mut question = question;
        if named.is_empty() {
            named = self.named_with_kind(question);
            if let Some((_, name)) = question.split_once(' ').filter(|_| !named.is_empty()) {
                question = name;
            }
        }
        let mut known = self.known_elsewhere(question);
        // `Toggle` is a component elsewhere, and only looks like the function `Set.toggle`. `@State` is the word of the
        // language, but `@Environment` has nothing to do with the type.
        let is_ours = |topic: &Topic| match question.starts_with('@') {
            true => matches!(topic, Topic::Language(_)),
            false => *topic == topic.whole(),
        };
        if !known.is_empty() && !named.iter().any(is_ours) {
            // `justify-content` is the `justify` of several containers.
            if known.len() == 1 || known.iter().all(|topic| self.is_built_in(*topic)) {
                return Ok(Docs::found(self, question, known, named));
            }
            known.extend(named);
            return Ok(Docs::found(self, question, Vec::new(), known));
        }
        if named.is_empty() && ["token", "tokens"].contains(&question.to_lowercase().as_str()) {
            return Ok(Docs::tokens(self));
        }
        let found = self.search(question);
        if named.is_empty()
            && let Some(sound) = sound_in(question)
            && !found
                .iter()
                .any(|topic| self.name(*topic).to_lowercase().contains(&sound))
        {
            return Err(Failure::usage("there is nothing for sounds yet")
                .hint("On the web, a function in JavaScript can play one: `mosaic docs extern`."));
        }
        if named.is_empty() && found.is_empty() {
            let failure = Failure::usage(format!("nothing is documented about `{question}`"));
            let language = self.language.iter().flat_map(|entry| &entry.names);
            let mut names: Vec<String> = language.map(|name| (*name).to_owned()).collect();
            names.extend(self.topics.iter().map(|topic| self.name(*topic)));
            return Err(match closest(question, names.iter().map(String::as_str)) {
                Some(name) => failure.hint(format!("Is it `mosaic docs {name}`?")),
                None => failure.hint(
                    "Describe what it does in other words, or run `mosaic docs` for a list of everything.",
                ),
            });
        }
        Ok(Docs::found(self, question, named, found))
    }
}

/// The path of a module of the library without `std`, which not every one has.
fn bare(module: &str) -> &str {
    module.strip_prefix("std.").unwrap_or(module)
}

/// The word of a question that asks for sounds.
fn sound_in(question: &str) -> Option<String> {
    let sounds = ["sound", "sounds", "audio", "music", "mp3", "wav"];
    let mut words = question.split_whitespace().map(str::to_lowercase);
    words.find(|word| sounds.contains(&&**word))
}

/// What the name of a function begins with if it is only found through something else.
fn prefix(path: &str) -> Option<&'static str> {
    match path {
        "std/core/json.mos" => Some("json"),
        "std/core/url.mos" => Some("url"),
        "std/core/asset.mos" => Some("asset"),
        _ => None,
    }
}

impl Page {
    /// What has to be imported for it.
    fn origin(&self) -> Option<&str> {
        self.package.as_deref().or(self.import)
    }

    /// Whether it has the arguments and events of every view.
    fn is_view(&self) -> bool {
        self.is_built_in && self.name == "View"
    }

    fn is_component(&self) -> bool {
        self.declarations[0].kind == Kind::Component
    }
}

/// Whether somebody would look for a part without knowing what it belongs to.
fn stands_alone(page: &Page, part: &Part) -> bool {
    match part.kind {
        PartKind::Func
        | PartKind::Computed
        | PartKind::Const
        | PartKind::Type
        | PartKind::State
        | PartKind::Token => true,
        PartKind::Property | PartKind::Event => page.is_built_in,
        _ => false,
    }
}

/// `List.sorted`, but `color.accent`: tokens are used without the name of the theme.
fn part_name(page: &Page, part: &Part) -> String {
    if part.kind == PartKind::Token {
        part.name.clone()
    } else {
        format!("{}.{}", page.name, part.name)
    }
}

/// Whether two names are the same, except for capital letters and what is between words.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || {
        let (a, b) = (words(a), words(b));
        !a.is_empty() && a.concat() == b.concat()
    }
}
