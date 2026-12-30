//! Pages of documentation as text and as JSON.

use std::collections::BTreeMap;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::library::{Home, homes};

use crate::answer::Answer;
use crate::declarations::{Declaration, Kind, PartKind, first_sentence};
use crate::outline::head;
use crate::style::{Style, printable, prose, table};

use super::modules::Which;
use super::{Entry, Example, Library, Page, Topic, bare};

/// An answer from the documentation.
#[derive(Clone, Debug)]
pub struct Docs<'a> {
    library: &'a Library<'a>,
    view: View,
}

#[derive(Clone, Debug)]
enum View {
    /// Everything by name.
    Overview,
    /// Every token of every theme.
    Tokens,
    /// The public modules of the library, or one of them.
    Modules(Which),
    Found {
        question: String,
        /// What is shown completely.
        shown: Vec<Topic>,
        /// What gets one line.
        others: Vec<Topic>,
        /// How many of those there are in all.
        found: usize,
    },
}

/// The page with what every thing in space takes, as `View` has it for all other views.
pub(super) const THINGS: &str = "ScenePart";

/// How many results a search shows.
const RESULTS: usize = 10;

impl<'a> Docs<'a> {
    pub(super) fn overview(library: &'a Library<'a>) -> Self {
        let view = View::Overview;
        Self { library, view }
    }

    pub(super) fn tokens(library: &'a Library<'a>) -> Self {
        let view = View::Tokens;
        Self { library, view }
    }

    pub(super) fn modules(library: &'a Library<'a>, which: Which) -> Self {
        let view = View::Modules(which);
        Self { library, view }
    }

    /// `named` has what the question names, and `found` what it could mean.
    pub(super) fn found(
        library: &'a Library<'a>,
        question: &str,
        named: Vec<Topic>,
        mut found: Vec<Topic>,
    ) -> Self {
        let is_whole = |topic: &Topic| !matches!(topic, Topic::Part { .. });
        let is_for_tests = |topic: &Topic| {
            let page = library.page(*topic);
            page.is_some_and(|page| library.is_for_tests(page))
        };
        let mut shown = named;
        let mut others = Vec::new();
        // Whoever asks for a `title` means that of a page, and not what a test sees of it, if there is something else at all.
        let is_only_in_tests = |topic: &Topic| !is_whole(topic) && is_for_tests(topic);
        if !question.contains('.')
            && shown.iter().all(is_only_in_tests)
            && found.first().is_some_and(|topic| !is_for_tests(topic))
        {
            found.append(&mut shown);
        }
        if let Some(first) = shown.first().copied() {
            let is_built_in = library.is_built_in(first);
            let is_shown = |topic: &Topic| {
                *topic == first || is_whole(topic) || !is_built_in && !is_for_tests(topic)
            };
            // Many containers have a `gap`, and many types something with the name of an argument. The first one shows what it
            // is, and the others get a line.
            (shown, others) = shown.into_iter().partition(is_shown);
            if shown.len() > 3 && !shown.iter().any(is_whole) {
                others.splice(..0, shown.drain(..));
            }
        }
        let same_name = others.len();
        for topic in found {
            let is_known = |known: &Topic| library.says_same(*known, topic);
            if !shown.contains(&topic.whole()) && !shown.iter().chain(&others).any(is_known) {
                others.push(topic);
            }
        }
        let found = others.len();
        let most = match shown.is_empty() {
            true => RESULTS,
            false => RESULTS / 2,
        };
        // Many things with the name leave some room for what it means elsewhere.
        others.truncate(most.max(same_name + 3));
        Self {
            library,
            view: View::Found {
                question: question.to_owned(),
                shown,
                others,
                found,
            },
        }
    }

    /// The topics that are shown, first those with everything about them.
    pub fn topics(&self) -> Vec<Topic> {
        match &self.view {
            View::Found { shown, others, .. } => shown.iter().chain(others).copied().collect(),
            _ => Vec::new(),
        }
    }

    /// One line about a topic: how it is declared, and its first sentence.
    fn line(&self, topic: Topic, style: Style) -> (String, String) {
        let full = self.library.full_name(topic);
        let is_full = full != self.library.name(topic);
        let name = style.name(&full);
        let Some(page) = self.library.page(topic) else {
            let entry = self.library.entry(topic);
            let (kind, docs) = entry.map_or(("", ""), |entry| (entry.kind, entry.docs));
            let docs = prose(&first_sentence(docs), style);
            return (format!("{name} {}", style.dim(kind)), docs);
        };
        let (kind, docs) = match self.library.part(topic) {
            // Not everything is described, and then its type says the most.
            Some((_, part)) if part.docs.is_empty() => {
                (part.kind.name(), format!("`{}`", part.text))
            }
            Some((_, part)) => (part.kind.name(), first_sentence(&part.docs)),
            None => {
                let docs = page.declarations.iter().map(|d| first_sentence(&d.docs));
                let docs = docs.into_iter().find(|docs| !docs.is_empty());
                (kind_of(page), docs.unwrap_or_default())
            }
        };
        let kind = style.dim(kind);
        let package = match page.origin().filter(|_| !is_full) {
            Some(package) => style.dim(&format!(" in {package}")),
            None => String::new(),
        };
        (format!("{name} {kind}{package}"), prose(&docs, style))
    }

    fn overview_text(&self, style: Style) -> String {
        let mut out = String::new();
        for (heading, names) in self.areas() {
            out.push_str(&style.bold(&heading));
            out.push_str("\n  ");
            out.push_str(&style.wrap(&names.join(", "), 2, 2));
            out.push('\n');
        }
        out.push_str(&format!(
            "\n{} shows one of them, {} finds what is about something, {} lists the tokens of the theme, {} finds icons\n",
            style.name("mosaic docs Button"),
            style.name("mosaic docs pick a date"),
            style.name("mosaic docs tokens"),
            style.name("mosaic icons <words>"),
        ));
        out
    }

    /// The names in the language and in each file, with what the file is about.
    fn areas(&self) -> Vec<(String, Vec<String>)> {
        let mut areas: Vec<(String, Vec<String>)> = vec![
            ("Words of the language".into(), Vec::new()),
            ("Types that are built into it".into(), Vec::new()),
            ("What every value or view has".into(), Vec::new()),
        ];
        for entry in self.library.language {
            let area = match entry.kind {
                "word" => 0,
                "type" | "trait" => 1,
                _ => 2,
            };
            areas[area]
                .1
                .extend(entry.names.iter().map(|name| (*name).to_owned()));
        }
        for page in &self.library.pages {
            let file = page.declarations[0].file;
            let about = self.library.project.parsed(file).module.docs.as_deref();
            let about = first_sentence(about.unwrap_or_default());
            let about = about.trim_end_matches('.').to_owned();
            let path = &self.library.sources().file(file).path;
            let about = match (&page.package, about.is_empty()) {
                (_, true) => path.clone(),
                (None, _) => about,
                (Some(package), _) => format!("{package}: {about}"),
            };
            // Of two with one name, that of a module says so.
            let name = match page.import {
                Some(_) => self.library.question(page),
                None => page.name.clone(),
            };
            match areas.iter_mut().find(|(known, _)| *known == about) {
                Some((_, names)) => names.push(name),
                None => areas.push((about, vec![name])),
            }
        }
        areas
    }

    /// The themes with their tokens. Those of the library that only change `Base` are left out.
    fn themes(&self) -> Vec<&'a Declaration> {
        let mut themes = Vec::new();
        for page in &self.library.pages {
            let is_theme = |d: &&Declaration| d.kind == Kind::Theme;
            let found = page.declarations.iter().filter(is_theme);
            let has_own = |theme: &&Declaration| theme.of.as_deref().is_none_or(|of| of == "Plain");
            themes.extend(found.filter(|theme| page.package.is_some() || has_own(theme)));
        }
        themes
    }

    fn tokens_text(&self, style: Style) -> String {
        let mut out = String::new();
        for theme in self.themes() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&head(theme, style));
            out.push('\n');
            let rows: Vec<_> = theme
                .parts
                .iter()
                .map(|part| (part.text.clone(), prose(&first_sentence(&part.docs), style)))
                .collect();
            out.push_str(&table(&rows, style, 2));
        }
        out.push_str(&format!(
            "\nthose of Base come with {}, and with everything else of std.ui\n{} shows how one is made\n",
            style.name("import std.ui.{Base}"),
            style.name("mosaic docs color.accent")
        ));
        out
    }

    /// All about something in the language.
    fn entry_text(&self, entry: &Entry, style: Style) -> String {
        let mut out = format!(
            "{} {}\n",
            style.name(&entry.names.join(", ")),
            style.dim("built into the language")
        );
        paragraphs(entry.docs, 0, style, &mut out);
        if let Some(example) = entry.example {
            quote("for example", example, style, &mut out);
        }
        out
    }

    /// All about a topic. `quoted` has the examples so far, and `None` if there are enough.
    fn page_text(&self, topic: Topic, quoted: Option<&mut Vec<Example>>, style: Style) -> String {
        let mut out = String::new();
        let Some(page) = self.library.page(topic) else {
            let entry = self.library.entry(topic);
            return entry.map_or(out, |entry| self.entry_text(entry, style));
        };
        match self.library.part(topic) {
            Some((declaration, part)) => {
                let owner = match part.kind {
                    PartKind::Token => format!("in theme {}", page.name),
                    _ => format!("in {}", declaration.head),
                };
                out.push_str(&format!(
                    "{} {}\n",
                    style.name(&part.text),
                    style.dim(&owner)
                ));
                paragraphs(&part.docs, 0, style, &mut out);
                if part.kind == PartKind::Token {
                    self.versions(&part.name, style, &mut out);
                }
            }
            None => {
                if let Some(how) = self.how_to_reach(page) {
                    out.push_str(&format!("{}\n\n", style.dim(&how)));
                }
                let mut is_first = true;
                for declaration in &page.declarations {
                    if declaration.parts.is_empty() && declaration.kind == Kind::Extend {
                        continue;
                    }
                    if !is_first {
                        out.push('\n');
                    }
                    is_first = false;
                    self.declaration_text(page, declaration, style, &mut out);
                }
                self.templates(page, style, &mut out);
            }
        }
        let docs = match self.library.part(topic) {
            Some((_, part)) => &part.docs,
            None => &page.declarations[0].docs,
        };
        // Whoever described it has often given one already.
        if let Some(quoted) = quoted
            && !docs.contains(FENCE)
            && let Some(example) = self.library.example(topic)
            && !quoted.contains(&example)
        {
            let place = match &example.place {
                Some((path, line)) => format!("{path}:{line}"),
                None => "for example".into(),
            };
            quote(&place, &example.text, style, &mut out);
            quoted.push(example);
        }
        out
    }

    /// How a file gets to know something of the library.
    fn how_to_reach(&self, page: &Page) -> Option<String> {
        if page.package.is_some() {
            return None;
        }
        // Functions of some modules are shown with the module in front: `json.encode`.
        let (before, name) = page.name.rsplit_once('.').unwrap_or(("", &page.name));
        if before == "asset" {
            return Some("known without an import".to_owned());
        }
        let is_added = page.declarations.iter().all(|d| d.kind == Kind::Extend);
        if let Some(import) = page.import.as_deref().filter(|_| is_added) {
            return Some(format!("import std.{}", bare(import)));
        }
        let homes = self.homes(page, name);
        if homes
            .iter()
            .any(|home| matches!(home, Home::Module(of) if *of == before))
        {
            return Some(format!("import std.{before}"));
        }
        let ways = homes.iter().map(|home| match home {
            Home::Prelude => "known without an import".to_owned(),
            Home::Behind => format!("known after `consume {name}`"),
            Home::Module(module) => format!("import std.{module}.{{{name}}}"),
        });
        let ways: Vec<String> = ways.collect();
        (!ways.is_empty()).then(|| ways.join(", or "))
    }

    /// Where a file finds what a page is about, and not something else with its name.
    fn homes(&self, page: &Page, name: &str) -> Vec<Home> {
        let declared = page.declarations.iter().filter(|d| d.kind != Kind::Extend);
        let project = self.library.project;
        let mut found: Vec<Home> = declared
            .filter_map(|d| project.home(name, d.file))
            .collect();
        found.dedup();
        match found.is_empty() {
            true => homes(name),
            false => found,
        }
    }

    /// How to ask for one of several things with the same name that are all shown.
    fn one_of_them(&self, shown: &[Topic], style: Style) -> Option<String> {
        if shown.len() < 2 {
            return None;
        }
        let full = shown.iter().map(|topic| self.library.full_name(*topic));
        let ways: Vec<_> = full
            .zip(shown)
            .filter(|(full, topic)| *full != self.library.name(**topic))
            .map(|(full, _)| style.name(&format!("mosaic docs {full}")))
            .collect();
        match &ways[..] {
            [] => None,
            [one] => Some(format!("{one} shows only that one")),
            [before @ .., last] => Some(format!(
                "{} and {last} show one of them each",
                before.join(", ")
            )),
        }
    }

    fn declaration_text(&self, page: &Page, d: &Declaration, style: Style, out: &mut String) {
        out.push_str(&head(d, style));
        if let Some(package) = page.origin() {
            out.push_str(&style.dim(&format!(" in {package}")));
        }
        out.push('\n');
        paragraphs(&d.docs, 0, style, out);
        let needs = self.library.needs(page, d);
        if !needs.is_empty() {
            let needs: Vec<_> = needs.iter().map(|name| style.name(name)).collect();
            out.push_str(&format!(
                "needs {}, which something around it has to provide\n",
                needs.join(" and ")
            ));
        }
        if d.kind == Kind::Theme {
            out.push_str(&format!(
                "{} lists its tokens\n",
                style.name("mosaic docs tokens")
            ));
            return;
        }
        let mut rows = Vec::new();
        let mut is_after_code = d.docs.ends_with(FENCE);
        for part in &d.parts {
            let (docs, code) = match page.is_view() {
                // There are over a hundred.
                true => (first_sentence(&part.docs), ""),
                false => {
                    let code = part.docs.find(FENCE).unwrap_or(part.docs.len());
                    let (docs, code) = part.docs.split_at(code);
                    (one_line(docs), code)
                }
            };
            if is_after_code {
                out.push('\n');
            }
            is_after_code = !code.is_empty();
            rows.push((part.text.clone(), prose(&docs, style)));
            if is_after_code {
                // It is a block under the row, and the next ones begin anew.
                out.push_str(&table(&rows, style, 2));
                rows.clear();
                paragraphs(code, 4, style, out);
            }
        }
        out.push_str(&table(&rows, style, 2));
        if page.is_view() {
            let more = style.name("mosaic docs width");
            out.push_str(&format!("  and all about one of them: {more}\n"));
        } else if d.kind == Kind::Component && d.name != THINGS {
            // Of what has to be imported, only things in space are built in.
            let whole = self.library.sources().slice(d.whole);
            let (of, name) = match page.import.is_some() && whole.contains("intrinsic component") {
                true => ("things in space", THINGS),
                false => ("views", "View"),
            };
            let more = style.name(&format!("mosaic docs {name}"));
            out.push_str(&format!("  and everything that all {of} take: {more}\n"));
            if page.package.is_some() && self.may_have_things() {
                let more = style.name(&format!("mosaic docs {THINGS}"));
                out.push_str(&format!("  or, if it is a thing in space: {more}\n"));
            }
        }
    }

    /// Whether components of packages can be things in space. Which ones are, their root views say, and nothing here follows those.
    fn may_have_things(&self) -> bool {
        let pages = self.library.pages.iter();
        let own = pages.filter(|page| page.package.is_some());
        own.flat_map(|page| &page.declarations).any(|d| {
            let file = self.library.sources().file(d.file);
            file.text.contains("import std.scene3d")
        })
    }

    /// What can be written after `use` in a component.
    fn templates(&self, page: &Page, style: Style, out: &mut String) {
        let mut rows = Vec::new();
        for other in &self.library.pages {
            // A package that has a `Button` of its own means that one.
            let same = self.library.pages.iter().filter(|p| p.name == page.name);
            let mut packages = same.map(|page| &page.package);
            if page.package != other.package && packages.any(|package| *package == other.package) {
                continue;
            }
            for template in &other.declarations {
                if template.kind == Kind::Template && template.of.as_deref() == Some(&page.name) {
                    let name = format!("use {}", style.name(&template.name));
                    rows.push((name, prose(&first_sentence(&template.docs), style)));
                }
            }
        }
        if !rows.is_empty() {
            out.push('\n');
            out.push_str(&table(&rows, style, 2));
        }
    }

    /// How a token is made, in every theme that has it.
    fn versions(&self, token: &str, style: Style, out: &mut String) {
        for page in &self.library.pages {
            for theme in page.declarations.iter().filter(|d| d.kind == Kind::Theme) {
                let part = theme.parts.iter().find(|part| part.name == token);
                let Some(value) = part.and_then(|part| part.value) else {
                    continue;
                };
                let text = &self.library.sources().file(theme.file).text;
                let value = &text[value.start as usize..value.end as usize];
                let value = one_line(value);
                out.push_str(&format!(
                    "  {} {value}\n",
                    style.dim(&format!("{}:", theme.name))
                ));
            }
        }
    }

    fn topic_json(&self, topic: Topic, is_whole: bool) -> Json {
        let library = self.library;
        let name = library.name(topic);
        let Some(page) = library.page(topic) else {
            return entry_json(library.entry(topic), is_whole);
        };
        let full = library.full_name(topic);
        let is_shared = full != name;
        let mut fields: Vec<(String, Json)> = vec![("name".into(), name.into())];
        let mut add = |key: &str, value: Json| fields.push((key.into(), value));
        // Something else has the same name, and this question finds only this one.
        if is_shared {
            add("ask", full.into());
        }
        if let Some(package) = &page.package {
            add("package", package.as_str().into());
        }
        if let Some(import) = &page.import {
            add("import", import.as_str().into());
        }
        match library.part(topic) {
            Some((declaration, part)) => {
                add("kind", part.kind.name().into());
                add("in", declaration.head.as_str().into());
                add("signature", part.text.as_str().into());
                if !part.docs.is_empty() {
                    add("docs", part.docs.as_str().into());
                }
            }
            None if is_whole => {
                let declarations = page.declarations.iter().map(|d| d.json(library.sources()));
                add("kind", kind_of(page).into());
                add("declarations", Json::Arr(declarations.collect()));
                let needs = page.declarations.iter().map(|d| library.needs(page, d));
                let needs: Vec<Json> = needs.flatten().map(Json::from).collect();
                if !needs.is_empty() {
                    add("needs", Json::Arr(needs));
                }
            }
            None => {
                let first = &page.declarations[0];
                add("kind", kind_of(page).into());
                add("signature", first.head.as_str().into());
                let docs = page.declarations.iter().map(|d| first_sentence(&d.docs));
                if let Some(docs) = docs.into_iter().find(|docs| !docs.is_empty()) {
                    add("docs", docs.into());
                }
            }
        }
        if is_whole && let Some(example) = library.example(topic) {
            add(
                "example",
                match example.place {
                    Some((path, line)) => {
                        obj! { "file" => path, "line" => line, "text" => example.text }
                    }
                    None => obj! { "text" => example.text },
                },
            );
        }
        Json::Obj(fields)
    }
}

/// Something in the language, for programs.
fn entry_json(entry: Option<&Entry>, is_whole: bool) -> Json {
    let Some(entry) = entry else {
        return Json::Null;
    };
    let docs = if is_whole {
        entry.docs.to_owned()
    } else {
        first_sentence(entry.docs)
    };
    let names = entry.names.iter().map(|name| (*name).into());
    let mut answer = obj! {
        "name" => entry.names[0],
        "names" => Json::Arr(names.collect()),
        "kind" => entry.kind,
        "docs" => docs,
    };
    if is_whole
        && let Some(example) = entry.example
        && let Json::Obj(fields) = &mut answer
    {
        fields.push(("example".into(), obj! { "text" => example }));
    }
    answer
}

/// An example, under the place that it is from.
fn quote(place: &str, text: &str, style: Style, out: &mut String) {
    out.push_str(&format!("\n{}\n", style.dim(place)));
    code(text, 2, out);
}

/// Lines of a program, as they are.
fn code(text: &str, indent: usize, out: &mut String) {
    for line in text.lines() {
        out.push_str(format!("{:indent$}{}", "", printable(line)).trim_end());
        out.push('\n');
    }
}

/// A text without its line breaks, for places that have a single paragraph.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a page is about: the first thing with the name that isn't only an addition to a type.
pub(super) fn kind_of(page: &Page) -> &'static str {
    let kinds = page.declarations.iter().map(|d| d.kind);
    match kinds.into_iter().find(|kind| *kind != Kind::Extend) {
        Some(kind) => kind.name(),
        None => Kind::Type.name(),
    }
}

/// What stands around blocks of code in documentation.
const FENCE: &str = "```";

/// Documentation as it stands in the source, with paragraphs that fit into the terminal, and with blocks of code between empty
/// lines.
fn paragraphs(docs: &str, indent: usize, style: Style, out: &mut String) {
    let mut is_after_code = false;
    for (i, part) in docs.split(FENCE).enumerate() {
        if i % 2 == 1 {
            // The first line has only the name of the language.
            let text = part.split_once('\n').map_or(part, |(_, text)| text);
            out.push('\n');
            code(text.trim_end(), indent + 2, out);
            is_after_code = true;
            continue;
        }
        let mut paragraph = String::new();
        for line in part.lines().map(str::trim).chain([""]) {
            if (line.is_empty() || line.starts_with("- ")) && !paragraph.is_empty() {
                if std::mem::take(&mut is_after_code) {
                    out.push('\n');
                }
                out.push_str(&" ".repeat(indent));
                out.push_str(&style.wrap(&prose(&paragraph, style), indent, indent));
                out.push('\n');
                paragraph.clear();
            }
            if !line.is_empty() {
                paragraph.push_str(line);
                paragraph.push(' ');
            }
        }
    }
}

impl Answer for Docs<'_> {
    fn text(&self, style: Style) -> String {
        let (question, shown, others, found) = match &self.view {
            View::Overview => return self.overview_text(style),
            View::Tokens => return self.tokens_text(style),
            View::Modules(which) => return self.library.modules_text(*which, style),
            View::Found {
                question,
                shown,
                others,
                found,
            } => (question, shown, others, *found),
        };
        let mut out = String::new();
        let mut quoted = Vec::new();
        let has_language = shown
            .iter()
            .any(|topic| matches!(topic, Topic::Language(_)));
        for (i, topic) in shown.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            // `Ratio` is explained with an example, so what is added to it doesn't need another one.
            let is_enough = has_language && self.library.is_only_extended(*topic);
            let quoted = (!is_enough).then_some(&mut quoted);
            out.push_str(&self.page_text(*topic, quoted, style));
        }
        if let Some(ways) = self.one_of_them(shown, style) {
            out.push_str(&format!("\n{ways}\n"));
        }
        let rows: Vec<_> = others
            .iter()
            .map(|topic| self.line(*topic, style))
            .collect();
        if !rows.is_empty() {
            if !shown.is_empty() {
                out.push_str(&format!("\n{}\n", style.dim("see also")));
            }
            out.push_str(&table(&rows, style, 2));
        }
        if shown.is_empty() {
            let first = others.first().map(|topic| self.library.full_name(*topic));
            let first = style.name(&format!("mosaic docs {}", first.unwrap_or_default()));
            let more = match found.saturating_sub(others.len()) {
                0 => String::new(),
                n => format!(", and {n} more fit `{question}`"),
            };
            out.push_str(&format!("\n{first} shows all of it{more}\n"));
        }
        out
    }

    fn json(&self) -> Json {
        match &self.view {
            View::Overview => {
                let language = (0..self.library.language.len()).map(Topic::Language);
                let pages = (0..self.library.pages.len()).map(Topic::Page);
                let found = language.chain(pages);
                let found = found.map(|topic| self.topic_json(topic, false));
                obj! { "ok" => true, "found" => Json::Arr(found.collect()) }
            }
            View::Modules(which) => self.library.modules_json(*which),
            View::Tokens => {
                let sources = self.library.sources();
                let mut themes = BTreeMap::new();
                for theme in self.themes() {
                    themes.insert(theme.name.clone(), theme.json(sources));
                }
                obj! { "ok" => true, "themes" => Json::Arr(themes.into_values().collect()) }
            }
            View::Found {
                question,
                shown,
                others,
                found,
            } => {
                let shown = shown.iter().map(|topic| self.topic_json(*topic, true));
                let lines = others.iter().map(|topic| self.topic_json(*topic, false));
                obj! {
                    "ok" => true,
                    "question" => question.as_str(),
                    "shown" => Json::Arr(shown.collect()),
                    "found" => Json::Arr(lines.collect()),
                    "omitted" => found - others.len(),
                }
            }
        }
    }
}
