//! What can stand at the cursor, the likeliest first.

mod entry;
pub(crate) mod imports;
mod next;
mod place;
mod values;
pub mod words;

use std::collections::HashSet;
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, Symbol, obj};
use mosaic_check::{DefinitionId, Here, Origin, Project, add_import};
use mosaic_syntax::ast::{ArgKind, ItemKind};
use mosaic_syntax::token::TokenKind;

use crate::analysis::Analysis;
use crate::fuzzy;
use crate::hover;
use crate::pictures;
use crate::protocol::{Problem, markdown};
use crate::question::Question;
use crate::theme::Look;
use crate::walk::ContainsSpan;
use entry::{Entry, Kind};
use imports::Wanted;
use place::{Fixed, Inside, Place, Probe};

/// The longest list. More letters find the rest.
const MOST: usize = 250;

/// What was offered last, to tell more about what somebody looks at.
#[derive(Default)]
pub struct Offered {
    number: u64,
    known: Option<Known>,
}

/// What checking has found out about a place. Only the word there is another one after the next letter, so this is still right.
#[derive(Clone)]
struct Known {
    /// The files with a name in the place of the word.
    project: Arc<Project>,
    /// That name.
    name: Span,
    here: Arc<Here>,
    analysis: Arc<Analysis>,
}

impl Offered {
    /// Answers `completionItem/resolve`.
    pub fn resolve(&self, item: &Json) -> Json {
        let mut item = item.clone();
        let data = item.get("data").and_then(Json::as_arr).unwrap_or_default();
        let numbers: Vec<i64> = data.iter().filter_map(Json::as_i64).collect();
        let docs = match (numbers.as_slice(), &self.known) {
            ([number, id], Some(Known { analysis, .. })) if *number == self.number as i64 => {
                let id = u32::try_from(*id).ok().map(DefinitionId);
                let id = id.filter(|id| (id.0 as usize) < analysis.index().definitions.len());
                id.map(|id| hover::about(analysis, id, None))
            }
            _ => None,
        };
        if let (Some(docs), Json::Obj(fields)) = (docs, &mut item) {
            fields.push(("documentation".into(), markdown(docs)));
        }
        item
    }
}

/// Answers `textDocument/completion`. Also gives what is needed to tell more about it. `number` tells apart what was offered when.
pub fn reply(question: &Question, before: &Offered) -> Result<(Json, Offered), Problem> {
    let mut offered = Offered {
        number: before.number + 1,
        known: None,
    };
    let empty = obj! { "isIncomplete" => false, "items" => Json::Arr(Vec::new()) };
    let offset = question.offset()?;
    let known = before.known.as_ref();
    let known = known.map(|known| (&known.project, known.name));
    let Some(probe) = Probe::new(question, offset, known) else {
        return Ok((empty, offered));
    };
    let place = probe.place();
    let trigger = question.params.at("context.triggerCharacter");
    let trigger = trigger.and_then(Json::as_str);
    if !is_asked(&place, &probe, trigger) {
        return Ok((empty, offered));
    }
    let mut list = List {
        question,
        probe: &probe,
        place: &place,
        here: Arc::default(),
        analysis: None,
        entries: Vec::new(),
        is_cut: false,
    };
    let needs_checking = !matches!(
        place,
        Place::Item { .. }
            | Place::ImportPath(_)
            | Place::ImportName(_)
            | Place::Group
            | Place::Token(_)
            | Place::Fixed(_)
            | Place::Phase
            | Place::Varied(_)
            | Place::Nothing
            | Place::Next(_)
            | Place::Clause
            | Place::Arm
    );
    if needs_checking {
        let is_this = |known: &&Known| Arc::ptr_eq(&known.project, &probe.project);
        let known = match before.known.as_ref().filter(is_this) {
            Some(known) => known.clone(),
            None => {
                let looked = Analysis::here(probe.project.clone(), probe.name, question.stop);
                let (analysis, here) = looked.ok_or(Problem::Canceled)?;
                Known {
                    project: probe.project.clone(),
                    name: probe.name,
                    here: Arc::new(here),
                    analysis: Arc::new(analysis),
                }
            }
        };
        list.here = known.here.clone();
        list.analysis = Some(known.analysis.clone());
        offered.known = Some(known);
        // A space or colon alone asks for something only where few things fit.
        let is_open = matches!(place, Place::Value | Place::Argument);
        if matches!(trigger, Some(" " | ":" | "(" | "," | "{")) && is_open && !list.is_narrow() {
            return Ok((empty, offered));
        }
    }
    list.fill();
    question.go_on()?;
    Ok((list.json(offered.number), offered))
}

/// Whether something is offered after a character that an editor asks for by itself.
fn is_asked(place: &Place, probe: &Probe, trigger: Option<&str>) -> bool {
    match trigger {
        None | Some("." | "$") => true,
        Some("{") => matches!(place, Place::ImportName(_)),
        Some("(") => matches!(place, Place::Argument),
        Some(",") => matches!(place, Place::Argument | Place::ImportName(_)),
        Some(":") => matches!(place, Place::Value | Place::Type),
        Some(" ") => {
            let before = probe.around.before.map(|token| token.kind);
            match place {
                Place::Event
                | Place::Phase
                | Place::Set { .. }
                | Place::Template { .. }
                | Place::ImportPath(_)
                | Place::ImportName(_)
                | Place::Service
                | Place::Implemented => true,
                Place::Argument => before == Some(TokenKind::Comma),
                Place::Value => matches!(
                    before,
                    Some(TokenKind::Colon | TokenKind::Eq | TokenKind::EqEq | TokenKind::NotEq)
                ),
                Place::Type => before == Some(TokenKind::Colon),
                _ => false,
            }
        }
        Some(_) => true,
    }
}

/// The list while it is being made.
struct List<'a> {
    question: &'a Question<'a>,
    probe: &'a Probe,
    place: &'a Place,
    here: Arc<Here>,
    analysis: Option<Arc<Analysis>>,
    entries: Vec<Entry>,
    /// There is more than the list has.
    is_cut: bool,
}

impl List<'_> {
    /// Whether what is expected leaves only a few possibilities.
    fn is_narrow(&self) -> bool {
        match self.place {
            Place::Argument => self.here.call.is_some(),
            _ => {
                let is_bool = self.wanted_text().is_some_and(|ty| ty == "bool");
                is_bool || !self.here.implied.is_empty() || !self.here.tokens.is_empty()
            }
        }
    }

    /// Whether the call around the place makes a view. If nothing is known about it, it could.
    fn is_in_view_call(&self) -> bool {
        self.here
            .call
            .as_ref()
            .is_none_or(|call| call.gives.is_none())
    }

    /// The expected type as it is written.
    fn wanted_text(&self) -> Option<String> {
        let analysis = self.analysis.as_ref()?;
        self.here.wanted.map(|ty| analysis.show(ty))
    }

    fn fill(&mut self) {
        let own = self.question.file();
        let project = self.probe.project.clone();
        match self.place {
            Place::ImportPath(before) => self.entries.extend(imports::paths(&project, own, before)),
            Place::ImportName(path) => {
                self.entries
                    .extend(imports::names(&project, own, path, self.probe.name));
            }
            Place::Statement { in_view } => {
                self.words();
                self.values(*in_view);
                self.elsewhere(if *in_view {
                    Wanted::View
                } else {
                    Wanted::Value
                });
            }
            Place::Member(Inside::Component) => {
                self.words();
                self.values(true);
                self.elsewhere(Wanted::View);
            }
            Place::Member(Inside::App) => {
                self.words();
                self.settings();
            }
            Place::Member(Inside::Theme) => {
                self.words();
                self.groups();
            }
            Place::Item { .. }
            | Place::Member(_)
            | Place::Arm
            | Place::Clause
            | Place::Next(_)
            | Place::Nothing => self.words(),
            // Nothing else can stand there.
            Place::Value if self.is_setting("text_scale") => {
                for (scale, kind) in [("1", Kind::Value), ("system.text_scale", Kind::Property)] {
                    let mut entry = Entry::new(scale, kind, -50);
                    entry.detail = "float".to_owned();
                    entry.docs = words::about_setting("text_scale", false).map(str::to_owned);
                    self.entries.push(entry);
                }
            }
            Place::Value => {
                self.words();
                self.ready_values();
                self.values(false);
                self.elsewhere(Wanted::Value);
            }
            Place::Argument => {
                self.arguments();
                self.words();
                self.ready_values();
                self.values(false);
                self.elsewhere(Wanted::Value);
            }
            Place::ArgumentName => self.arguments(),
            Place::Dot => self.values(false),
            Place::Pattern => self.values(false),
            Place::Type => {
                self.values(false);
                self.elsewhere(Wanted::Type);
            }
            Place::Implemented => {
                self.values(false);
                self.elsewhere(Wanted::Trait);
            }
            Place::Service => {
                self.values(false);
                self.elsewhere(Wanted::Service);
            }
            Place::Event => self.events(),
            Place::Set { of } => self.properties(*of),
            Place::Template { of, is_argument } => self.templates(*of, *is_argument),
            Place::Phase => self.phases(),
            Place::Varied(before) => self.varied(before),
            Place::Group => self.groups(),
            Place::Token(group) => self.tokens(*group),
            Place::Fixed(of) => self.fixed(*of),
        }
    }

    /// Words of the language. Those that begin what usually stands in a place come first there.
    fn words(&mut self) {
        if self.probe.is_in_text() {
            return;
        }
        let wanted = self.wanted_text().unwrap_or_default();
        let is_bindable = self.is_bindable();
        let is_start = matches!(
            self.place,
            Place::Item { .. } | Place::Member(_) | Place::Arm | Place::Clause | Place::Next(_)
        );
        for (i, word) in words::words(self.place, self.probe).into_iter().enumerate() {
            let is_value = words::is_value_of(word, &wanted);
            let is_of_view = matches!(word.text, "on" | "use" | "when");
            if is_of_view && self.place == &Place::Argument && !self.is_in_view_call() {
                continue;
            }
            let rank = match (is_value, is_start) {
                // Behind variables of the function that fit, before those of the component.
                (true, _) => -21,
                (_, true) => i as i32,
                // Looks are chosen more often than what they set, so they come before what can be left out.
                _ if word.text == "use" && self.has_templates() => -21,
                // It is what the property is for, and where that isn't so, it is a mistake.
                _ if word.text == "bind" => match is_bindable {
                    Some(true) => -40,
                    Some(false) => continue,
                    None => 23,
                },
                // After the arguments of the component itself, before those that every view has.
                _ if is_of_view => 3,
                // After variables, but before all that the module has, or the library.
                _ if matches!(self.place, Place::Statement { .. }) => 11,
                _ => 23,
            };
            // Where a type is expected that has other values, these can't be meant.
            let is_wrong =
                !is_value && !wanted.is_empty() && matches!(word.text, "true" | "false" | "none");
            if is_wrong {
                continue;
            }
            let mut entry = Entry::new(word.text, Kind::Keyword, rank);
            entry.insert = word.insert.to_owned();
            entry.detail = word.about.to_owned();
            let document = self.question.parsed();
            let lacking = words::types_of(word).iter().copied();
            let lacking =
                lacking.filter(|name| !imports::has_imported(document, Symbol::new(name)));
            let lacking = lacking.collect::<Vec<_>>().join(", ");
            if !lacking.is_empty() {
                let (text, file) = (self.question.text(), self.question.file());
                let edit = add_import(text, document, file, "std.drawing", &lacking);
                entry.import = Some((edit.span, edit.text, "std.drawing".to_owned()));
            }
            self.entries.push(entry);
        }
    }

    /// Settings of an app that aren't there yet.
    fn settings(&mut self) {
        let items = &self.question.parsed().module.items;
        let at = self.probe.word.start;
        let settings = items.iter().find_map(|item| match &item.kind {
            ItemKind::App(app) if item.span.touches(at) => Some(app.settings.as_slice()),
            _ => None,
        });
        for (i, (name, ty)) in words::SETTINGS.iter().enumerate() {
            if !words::is_given(settings.unwrap_or_default(), name) {
                let mut entry = Entry::new(*name, Kind::Property, i as i32 - 20);
                entry.insert = self.with_equals(name);
                entry.detail = (*ty).to_owned();
                entry.docs = words::about_setting(name, false).map(str::to_owned);
                self.entries.push(entry);
            }
        }
    }

    /// The phases of the gesture around the place.
    fn phases(&mut self) {
        let Some(ItemKind::Gesture(gesture)) = self.probe.item_around() else {
            return;
        };
        for (i, phase) in gesture.phases.iter().enumerate() {
            let mut entry = Entry::new(phase.name.name.as_str(), Kind::EnumMember, i as i32);
            // The one that the handler is in is there already.
            let is_around = phase.handlers.iter();
            let mut is_around = is_around.map(|handler| handler.span);
            let name = self.probe.name;
            let is_around = is_around.any(|span| span.contains_span(name));
            entry.rank += i32::from(is_around) * 100;
            self.entries.push(entry);
        }
    }

    /// What an `explore` can change, after `theme.`, `theme.color.` or `self.`
    fn varied(&mut self, before: &[Symbol]) {
        let names: Vec<&str> = before.iter().map(|name| name.as_str()).collect();
        let project = self.probe.project.clone();
        match names[..] {
            ["self"] => {
                self.explored_properties(0);
                for name in ["width", "height"] {
                    let mut entry = Entry::new(name, Kind::Property, -1);
                    entry.detail = "px".into();
                    self.entries.push(entry);
                }
            }
            ["theme"] => {
                let look = Look::of(&project);
                let mut groups = Vec::new();
                for (group, _) in look.tokens() {
                    if !groups.contains(&group) {
                        groups.push(group);
                    }
                }
                let entries = groups.iter().enumerate();
                let entries =
                    entries.map(|(i, name)| Entry::new(name.as_str(), Kind::Module, i as i32));
                self.entries.extend(entries);
            }
            ["theme", _] => {
                let group = before[1];
                let count = self.entries.len();
                self.tokens(group);
                for entry in &mut self.entries[count..] {
                    entry.insert = entry.label.clone();
                }
            }
            _ => {}
        }
    }

    /// The properties of the component that an `explore` is about.
    fn explored_properties(&mut self, rank: i32) {
        let Some(ItemKind::Explore(explore)) = self.probe.item_around() else {
            return;
        };
        let Some(name) = explore.target.parts.last() else {
            return;
        };
        let project = self.probe.project.clone();
        let own = self.question.file();
        let Some(item) = values::component_called(&project, own, name.name) else {
            return;
        };
        for (i, (name, ty, docs)) in values::properties_of(item).into_iter().enumerate() {
            let ty = project.sources().slice(ty);
            // Nobody can write a list of views to try.
            if name == "children" {
                continue;
            }
            let mut entry = Entry::new(name.as_str(), Kind::Property, rank + i as i32);
            entry.detail = ty.to_owned();
            entry.docs = docs.map(|docs| docs.trim().to_owned());
            self.entries.push(entry);
        }
    }

    /// Names that only mean something here, without those that are there already.
    fn fixed(&mut self, of: Fixed) {
        if of == Fixed::Dimension {
            self.explored_properties(-100);
        }
        let name = self.probe.name;
        let items = &self.probe.project.parsed(name.file).module.items;
        let app = items.iter().find_map(|item| match &item.kind {
            ItemKind::App(app) if item.span.touches(name.start) => Some(app),
            _ => None,
        });
        let given: Vec<Symbol> = match (of, app) {
            (Fixed::Target, Some(app)) => app.targets.iter().map(|target| target.name).collect(),
            (Fixed::WindowArgument, Some(app)) => {
                let mut windows = app.windows.iter().rev();
                let window = windows.find(|window| window.name.span.start <= name.start);
                let args = window.iter().flat_map(|window| &window.args);
                let names = args.filter_map(|arg| match &arg.kind {
                    ArgKind::Value { name, .. } => *name,
                    _ => None,
                });
                names.map(|name| name.name).collect()
            }
            _ => Vec::new(),
        };
        let around = &self.probe.around;
        let is_dot = |token: Option<mosaic_syntax::token::Token>| {
            token.is_some_and(|token| token.kind == TokenKind::Dot)
        };
        for (i, (name, about)) in words::fixed(of).iter().enumerate() {
            // `self.memory` after `self.` is `memory`, and `self` before `.memory`.
            let name = &match name.split_once('.') {
                Some((_, name)) if is_dot(around.before) => name,
                Some((start, _)) if is_dot(around.after) => start,
                _ => *name,
            };
            if self.entries.iter().any(|entry| entry.label == **name) {
                continue;
            }
            if given.iter().any(|given| given.as_str() == *name) {
                continue;
            }
            let kind = match of {
                Fixed::Target
                | Fixed::Measure
                | Fixed::Version
                | Fixed::Platform
                | Fixed::Proof => Kind::EnumMember,
                Fixed::Profile => Kind::EnumMember,
                Fixed::WindowArgument | Fixed::Dimension | Fixed::Budget | Fixed::Speedup => {
                    Kind::Property
                }
            };
            let mut entry = Entry::new(*name, kind, i as i32);
            let has_colon = self.probe.around.after.map(|t| t.kind) == Some(TokenKind::Colon);
            if of == Fixed::WindowArgument {
                entry.docs = words::about_setting(name, true).map(str::to_owned);
                if !has_colon {
                    entry.insert = format!("{name}: ");
                }
            }
            if *name == "sampled" {
                entry.insert = "sampled($0)".into();
            }
            entry.detail = (*about).to_owned();
            self.entries.push(entry);
        }
    }

    /// `name = `, unless there is a `=` already.
    fn with_equals(&self, name: &str) -> String {
        match self.probe.around.after.map(|token| token.kind) {
            Some(TokenKind::Eq | TokenKind::Colon) => name.to_owned(),
            _ => format!("{name} = "),
        }
    }

    /// Groups of tokens.
    fn groups(&mut self) {
        let project = self.probe.project.clone();
        let look = Look::of(&project);
        let mut groups: Vec<(Symbol, u32)> = Vec::new();
        for (group, _) in look.tokens() {
            match groups.iter_mut().find(|(known, _)| *known == group) {
                Some((_, count)) => *count += 1,
                None => groups.push((group, 1)),
            }
        }
        for (i, (group, count)) in groups.into_iter().enumerate() {
            let mut entry = Entry::new(group.as_str(), Kind::Module, i as i32 - 20);
            entry.insert = format!("{group} {{\n  $0\n}}");
            entry.detail = format!("{count} tokens");
            self.entries.push(entry);
        }
    }

    /// Tokens of a group, with the values that they have.
    fn tokens(&mut self, group: Symbol) {
        let project = self.probe.project.clone();
        let look = Look::of(&project);
        for (i, (_, name)) in look.tokens().filter(|(of, _)| *of == group).enumerate() {
            let mut entry = Entry::new(name.as_str(), Kind::Property, i as i32);
            entry.insert = self.with_equals(name.as_str());
            entry.color = look.color(group, name);
            if entry.color.is_some() {
                entry.kind = Kind::Color;
            }
            if let Some(value) = look.value_span(group, name) {
                let value = project.sources().slice(value);
                let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
                entry.detail = line.chars().take(40).collect();
            }
            self.entries.push(entry);
        }
    }

    /// Names from other modules, with their import.
    fn elsewhere(&mut self, wanted: Wanted) {
        // There can be thousands. A first letter is little to ask for.
        if self.probe.typed.is_empty() {
            self.is_cut = true;
            return;
        }
        if self.probe.is_in_text() {
            return;
        }
        let choices = self.here.choices.iter();
        let choices = choices.filter(|choice| !matches!(choice.origin, Origin::Importable(_)));
        let mut known: HashSet<Symbol> = choices.map(|choice| choice.name).collect();
        let project = self.probe.project.clone();
        let own = self.question.file();
        let here = self.entries.iter().filter(|entry| entry.import.is_none());
        known.extend(here.map(|entry| Symbol::new(&entry.label)));
        let found = imports::elsewhere(&project, own, &self.probe.typed, wanted, &known);
        let (document, text) = (self.question.parsed(), self.question.text());
        for one in &found {
            let mut entry = imports::with_import(document, text, one, own);
            entry.rank -= i32::from(wanted == Wanted::View && entry.kind == Kind::Class) * 10;
            let is_type = matches!(entry.kind, Kind::Struct | Kind::Enum | Kind::Interface);
            entry.is_unlikely = wanted == Wanted::View && is_type;
            entry.insert =
                values::call_of_item(one.item, one.name.name.as_str(), self.probe, self.place);
            self.entries.push(entry);
        }
    }

    /// The list for the client, sorted and as long as is useful.
    fn json(mut self, number: u64) -> Json {
        let typed = self.probe.typed.as_str();
        let mut found: Vec<((u8, i32, i32), Entry)> = Vec::new();
        for entry in std::mem::take(&mut self.entries) {
            let Some(score) = fuzzy::score(typed, entry.searched()) else {
                continue;
            };
            // The typed word itself comes first. What begins with it comes before what begins with its other case, and that before
            // what only has its letters. Types and components have an upper-case letter, so this says a lot.
            let far = match entry.searched() {
                name if name == typed => 0,
                name if name.starts_with(typed) => 1,
                _ if score >= 500 => 2,
                _ => 3,
            };
            let far = far + u8::from(entry.is_unlikely) * 4;
            let quality = if typed.is_empty() { 0 } else { -score };
            found.push(((far, entry.rank, quality), entry));
        }
        found.sort_by_key(|(key, _)| *key);
        // The first of several with one name is the one that the name means.
        let mut seen = HashSet::new();
        found.retain(|(_, entry)| {
            let is_import = entry.import.is_some();
            let path = entry.import.as_ref().map(|(_, _, path)| path.clone());
            seen.insert((entry.label.clone(), is_import, path))
        });
        let is_incomplete = self.is_cut || found.len() > MOST;
        found.truncate(MOST);
        let file = self.question.source();
        let word = self.probe.word;
        let typed = Span::new(word.file, word.start, word.start + typed.len() as u32);
        let data = |id: DefinitionId| Json::Arr(vec![(number as i64).into(), id.0.into()]);
        let client = self.question.client;
        let items = found
            .into_iter()
            .enumerate()
            .map(|(i, (_, entry))| entry.json(client, file, word, typed, i, data));
        obj! { "isIncomplete" => is_incomplete, "items" => Json::Arr(items.collect()) }
    }
}

/// The color that a constant has, if it is one.
fn color_of(analysis: &Analysis, id: DefinitionId) -> Option<u32> {
    let value = hover::value_of(analysis, analysis.definition(id).span)?;
    pictures::color_of(value)
}
