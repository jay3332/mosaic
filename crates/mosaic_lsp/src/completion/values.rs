//! Values, types, arguments and everything else that the checker knows by name.

use std::collections::HashSet;

use mosaic_base::{FileId, Symbol};
use mosaic_check::{Choice, ChoiceKind, DefinitionId, Origin, Parameter, Project, add_import};
use mosaic_ir::{Ty, TyId, TypeTable, ViewKind};
use mosaic_syntax::ast::{Item, ItemKind, Member, MemberKind};
use mosaic_syntax::token::TokenKind;

use super::entry::{Entry, Kind};
use super::imports::{self, Wanted};
use super::place::{Place, Probe};
use super::{List, color_of};
use crate::analysis::Analysis;
use crate::declared::{item_at, name_of};
use crate::facts;
use crate::theme::Look;

/// Types that most declarations are made of.
const USUAL_TYPES: &[&str] = &["string", "int", "bool", "float", "List", "Map"];

/// Components that most views are made of.
const USUAL_VIEWS: &[&str] = &[
    "Text",
    "Row",
    "Column",
    "Button",
    "Icon",
    "Image",
    "TextField",
];

impl List<'_> {
    /// All names that the checker has found for the place.
    pub fn values(&mut self, in_view: bool) {
        let Some(analysis) = self.analysis.clone() else {
            return;
        };
        let here = self.here.clone();
        let choices = &here.choices;
        let look = Look::of(&self.probe.project);
        let before = self.before_dot();
        let owner = self.probe.owner();
        for choice in choices {
            let is_own = owner == Some(choice.name)
                && matches!(
                    choice.kind,
                    ChoiceKind::Property
                        | ChoiceKind::State
                        | ChoiceKind::Computed
                        | ChoiceKind::Const
                );
            if is_own && self.place != &Place::Dot || self.is_wrong(&analysis, choice) {
                continue;
            }
            let kind = Kind::of(choice.kind, choice.origin);
            let mut entry = Entry::new(
                choice.name.as_str(),
                kind,
                self.rank(&analysis, choice, in_view),
            );
            // No view begins with a type, and few components have themselves inside.
            entry.is_unlikely = in_view
                && (matches!(choice.kind, ChoiceKind::Type | ChoiceKind::Trait)
                    || choice.kind == ChoiceKind::Component
                        && choice.origin == Origin::Module
                        && self.is_around(choice.name));
            entry.definition = choice.definition;
            if let Some(ty) = choice
                .ty
                .filter(|ty| *ty != TypeTable::VOID && ViewKind::of(*ty).is_none())
            {
                entry.detail = analysis.show(ty);
            }
            entry.color = match (choice.kind, before) {
                (ChoiceKind::Token, Some(group)) => look.color(group, choice.name),
                (ChoiceKind::Const, _) => choice.definition.and_then(|id| color_of(&analysis, id)),
                _ => None,
            };
            if entry.color.is_some() {
                entry.kind = Kind::Color;
            }
            if choice.kind == ChoiceKind::Fact {
                let name = choice.name.as_str();
                let docs = if before.is_some_and(|of| of == "window") {
                    facts::docs_of_window(name)
                } else {
                    facts::docs(name)
                };
                entry.docs = docs.map(str::to_owned);
            }
            entry.insert = self.call_of(&analysis, choice);
            if let Origin::Importable(module) = choice.origin {
                let path = format!("std.{module}");
                let (text, document) = (self.question.text(), self.question.parsed());
                let own = self.question.file();
                let edit = add_import(text, document, own, &path, choice.name.as_str());
                entry.detail.clone_from(&path);
                entry.import = Some((edit.span, edit.text, path));
            }
            self.entries.push(entry);
        }
        if self.place == &Place::Dot && before.is_some_and(|name| self.is_kernel(name)) {
            let mut entry = Entry::new("over", Kind::Method, 0);
            entry.insert = if self.is_called() { "over" } else { "over($0)" }.to_owned();
            entry.docs = Some(
                "The result for many values: every parameter is a list, or one value used for all."
                    .into(),
            );
            self.entries.push(entry);
        }
    }

    /// Whether a name is that of what the place is in.
    fn is_around(&self, name: Symbol) -> bool {
        let items = &self.probe.parsed().module.items;
        let around = item_at(items, self.probe.name.start).and_then(name_of);
        around.is_some_and(|around| around.name == name)
    }

    /// Whether a name is that of a kernel, here or in a module that is imported.
    fn is_kernel(&self, name: Symbol) -> bool {
        let project = &self.probe.project;
        let mut items = project
            .files()
            .flat_map(|file| &project.parsed(file).module.items);
        items.any(|item| matches!(&item.kind, ItemKind::Kernel(it) if it.name.name == name))
    }

    /// The name before the dot after which something is typed.
    fn before_dot(&self) -> Option<Symbol> {
        let tokens = &self.probe.project.parsed(self.probe.name.file).tokens;
        let at = tokens.partition_point(|token| token.span.start < self.probe.name.start);
        match tokens[..at] {
            [.., name, dot] if dot.kind == TokenKind::Dot && name.kind.is_word() => {
                Some(Symbol::new(self.probe.project.sources().slice(name.span)))
            }
            _ => None,
        }
    }

    /// Whether something that has a name in the place makes no sense there.
    fn is_wrong(&self, analysis: &Analysis, choice: &Choice) -> bool {
        if choice.kind == ChoiceKind::Other {
            // They have a name, but aren't values.
            let item = choice.definition.and_then(|id| item_of(analysis, id));
            if item
                .is_some_and(|item| matches!(item.kind, ItemKind::App(_) | ItemKind::Template(_)))
            {
                return true;
            }
        }
        // `"$name"`: everything else needs braces.
        if self.probe.is_in_text()
            && !matches!(
                choice.kind,
                ChoiceKind::Variable
                    | ChoiceKind::Property
                    | ChoiceKind::State
                    | ChoiceKind::Computed
                    | ChoiceKind::Field
                    | ChoiceKind::Const
                    | ChoiceKind::Fact
            )
        {
            return true;
        }
        let before = self.probe.around.before.map(|token| token.kind);
        match self.place {
            Place::Value if before == Some(TokenKind::Render) => {
                !matches!(choice.kind, ChoiceKind::Component | ChoiceKind::Module)
            }
            Place::Service => !matches!(
                choice.kind,
                ChoiceKind::Service | ChoiceKind::Context | ChoiceKind::Module
            ),
            Place::Implemented => !matches!(
                choice.kind,
                ChoiceKind::Trait | ChoiceKind::Service | ChoiceKind::Module
            ),
            Place::Pattern => !matches!(choice.kind, ChoiceKind::Case { .. }),
            _ => false,
        }
    }

    fn rank(&self, analysis: &Analysis, choice: &Choice, in_view: bool) -> i32 {
        let is_usual = in_view && USUAL_VIEWS.contains(&choice.name.as_str());
        let mut rank = match choice.origin {
            Origin::Member | Origin::Local => 0,
            Origin::Instance => 10,
            Origin::Module => 20,
            Origin::Library => 30,
            // Everybody uses them, so they come with those that are there without an import.
            Origin::Importable(_) if is_usual => 30,
            // After those of the package.
            Origin::Importable(_) => 80,
        };
        // Nothing begins with a group of tokens but a value. Where a token fits, all of them are offered with their groups.
        if choice.kind == ChoiceKind::Group {
            return match self.place {
                Place::Statement { .. } | Place::Member(_) => 40,
                _ => 24,
            };
        }
        // `type Small = int where self < 10`
        if choice.name == "self" && matches!(self.probe.item_around(), Some(ItemKind::Alias(_))) {
            return -100;
        }
        // Only gestures have a use for it, right behind their own events.
        if choice.name == "claim" && matches!(self.probe.item_around(), Some(ItemKind::Gesture(_)))
        {
            return 12;
        }
        if choice.name.as_str().starts_with("Test") && self.probe.is_in_test() {
            rank = rank.min(30) - 30;
        }
        // What somebody has declared says more about the place than what is there everywhere.
        if choice.kind == ChoiceKind::Fact || choice.name == "self" {
            rank += 8;
        }
        let before = self.probe.around.before.map(|token| token.kind);
        if self.place == &Place::Value && before == Some(TokenKind::In) {
            let types = &analysis.checked.program.types;
            let ty = choice.ty.map(|ty| types.get(below(analysis, ty)));
            let is_many = matches!(ty, Some(Ty::List(_) | Ty::Set(_) | Ty::Map(..)));
            return rank + if is_many { -30 } else { 5 };
        }
        if self.is_setting("theme") && self.is_theme(analysis, choice) {
            // An own theme comes before one that is imported from the library for it to extend.
            let file = choice
                .definition
                .map(|id| analysis.definition(id).span.file);
            let is_of_library = file.is_some_and(|file| self.probe.project.is_std(file));
            return rank - 60 + if is_of_library { 5 } else { 0 };
        }
        if matches!(choice.origin, Origin::Library | Origin::Importable(_)) {
            rank -= match self.place {
                Place::Type if USUAL_TYPES.contains(&choice.name.as_str()) => 15,
                _ if is_usual => 2,
                _ => 0,
            };
        }
        if in_view {
            rank += match choice.kind {
                ChoiceKind::Component => -15,
                // A text or a view of its own can stand in a view, but no other type can.
                _ => match choice.ty {
                    Some(TypeTable::STR) => 0,
                    Some(ty) if ViewKind::of(ty).is_some() => 0,
                    _ => 25,
                },
            };
        } else if let Some(wanted) = self.here.wanted.filter(|ty| ViewKind::of(*ty).is_none()) {
            rank += match choice.ty {
                // A struct is made by calling its name. Of others, members can still fit.
                _ if choice.kind == ChoiceKind::Type => {
                    match is_named(analysis, wanted, choice.name) {
                        true => -30,
                        false => 5,
                    }
                }
                Some(ty) if choice.kind != ChoiceKind::Trait && fits(analysis, ty, wanted) => -30,
                Some(_) => 5,
                None => 0,
            };
        }
        rank
    }

    /// Whether the value of this setting of an app is typed.
    pub fn is_setting(&self, name: &str) -> bool {
        self.place == &Place::Value
            && matches!(self.probe.item_around(), Some(ItemKind::App(_)))
            && self.name_before(TokenKind::Eq).as_deref() == Some(name)
    }

    fn is_theme(&self, analysis: &Analysis, choice: &Choice) -> bool {
        let item = choice.definition.and_then(|id| item_of(analysis, id));
        item.is_some_and(|item| matches!(item.kind, ItemKind::Theme(_)))
    }

    /// Whether the argument whose value is typed can also take changes back: its component tells when it changes. `None` if
    /// nothing is known about it.
    pub fn is_bindable(&self) -> Option<bool> {
        let (analysis, call) = (self.analysis.as_ref()?, self.here.call.as_ref()?);
        let name = self.name_before(TokenKind::Colon)?;
        let mut events = call.events.iter().take(call.own_events);
        Some(events.any(|event| match event.name.as_str() {
            "change" => {
                let params = event.definition.and_then(|id| event_params(analysis, id));
                params.is_some_and(|params| params.contains(&name))
            }
            event => event.strip_suffix("_change") == Some(name.as_str()),
        }))
    }

    /// How something is written: with parentheses if it is called.
    fn call_of(&self, analysis: &Analysis, choice: &Choice) -> String {
        let name = choice.name.as_str();
        if self.is_called()
            || matches!(
                self.place,
                Place::Type | Place::Implemented | Place::Service
            )
        {
            return name.to_owned();
        }
        let has_call = |params: Option<bool>| match params {
            Some(false) => format!("{name}()"),
            _ => format!("{name}($0)"),
        };
        match choice.kind {
            ChoiceKind::Case { payload: true } => has_call(None),
            // `inside(v)`
            ChoiceKind::Fact if self.place == &Place::Dot && facts::call(name).is_some() => {
                has_call(None)
            }
            ChoiceKind::Func => {
                // Where a function is expected, it isn't called.
                let wanted = self.here.wanted.map(|ty| below(analysis, ty));
                let wants_func = wanted.is_some_and(|ty| {
                    matches!(analysis.checked.program.types.get(ty), Ty::Func { .. })
                });
                if wants_func
                    && !choice
                        .ty
                        .is_some_and(|ty| Some(below(analysis, ty)) == wanted)
                {
                    return name.to_owned();
                }
                has_call(
                    choice
                        .definition
                        .and_then(|id| takes_something(analysis, id)),
                )
            }
            ChoiceKind::Event => {
                has_call(choice.definition.and_then(|id| event_takes(analysis, id)))
            }
            ChoiceKind::Component => {
                let item = choice.definition.and_then(|id| item_of(analysis, id));
                item.map_or_else(|| has_call(None), |item| component(item, name))
            }
            ChoiceKind::Type if self.place == &Place::Value || self.place == &Place::Argument => {
                let item = choice.definition.and_then(|id| item_of(analysis, id));
                match item.map(|item| &item.kind) {
                    Some(ItemKind::Struct(_)) => has_call(None),
                    _ => name.to_owned(),
                }
            }
            _ => name.to_owned(),
        }
    }

    /// Whether parentheses follow already.
    fn is_called(&self) -> bool {
        is_called(self.probe)
    }

    /// Values of the expected type that can be written at once: its cases and constants, and tokens.
    pub fn ready_values(&mut self) {
        let Some(analysis) = self.analysis.clone() else {
            return;
        };
        if self.probe.is_in_text() {
            return;
        }
        let look = Look::of(&self.probe.project);
        let text = self.question.text();
        let param = self.name_before(TokenKind::Colon);
        let is_many = self.here.implied.len() > 40;
        let here = self.here.clone();
        for choice in &here.implied {
            let name = choice.name.as_str();
            let mut entry = Entry::new(
                format!(".{name}"),
                Kind::of(choice.kind, Origin::Member),
                -10,
            );
            entry.filter = Some(name.to_owned());
            // One of many, such as an icon, is less likely than what has only a few possibilities.
            entry.rank += i32::from(is_many) * 14;
            // Functions that make a value are needed much less often than cases and constants.
            entry.rank += i32::from(choice.kind == ChoiceKind::Func) * 25;
            entry.definition = choice.definition;
            entry.insert = format!(".{}", self.call_of(&analysis, choice));
            entry.color = choice.definition.and_then(|id| color_of(&analysis, id));
            if entry.color.is_some() {
                entry.kind = Kind::Color;
            }
            self.entries.push(entry);
        }
        for (group, choice) in &here.tokens {
            let rank = if goes_with(param.as_deref(), group.as_str()) {
                -14
            } else {
                -4
            };
            // `look` has what other tokens are made from, not what views use.
            let rank = if group.as_str() == "look" { 40 } else { rank };
            let label = format!("{group}.{}", choice.name);
            // Most documents use a few of them again and again.
            let uses = text.matches(&label).take(5).count() as i32;
            let mut entry = Entry::new(label, Kind::Property, rank - uses);
            entry.definition = choice.definition;
            entry.color = look.color(*group, choice.name);
            if entry.color.is_some() {
                entry.kind = Kind::Color;
            } else if let Some(value) = look.value_span(*group, choice.name) {
                let value = self.probe.project.sources().slice(value);
                entry.detail = value
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(40)
                    .collect();
            }
            self.entries.push(entry);
        }
    }

    /// The name before the colon or `=` after which a value is typed.
    fn name_before(&self, sign: TokenKind) -> Option<String> {
        let tokens = &self.probe.project.parsed(self.probe.name.file).tokens;
        let at = tokens.partition_point(|token| token.span.start < self.probe.name.start);
        match tokens[..at] {
            [.., name, last] if last.kind == sign && name.kind.is_word() => {
                Some(self.probe.project.sources().slice(name.span).to_owned())
            }
            _ => None,
        }
    }

    /// Arguments of the call around the place that it doesn't have yet.
    pub fn arguments(&mut self) {
        let (Some(analysis), Some(call)) = (self.analysis.clone(), self.here.call.clone()) else {
            return;
        };
        let is_view = call.gives.is_none();
        let has_value = *self.place == Place::ArgumentName;
        // The first argument of most calls is written without its name.
        let mut rank = if is_view { -20 } else { 45 };
        for (i, param) in call.params.iter().enumerate() {
            if param.is_given || param.name.as_str().is_empty() {
                continue;
            }
            if i == call.own_params {
                rank = 4;
            }
            // Children stand in braces.
            let is_children = is_view && param.name == "children";
            let needed = if param.is_optional || i >= call.own_params {
                0
            } else {
                -15
            };
            let mut entry = self.parameter(&analysis, param, rank + needed);
            entry.rank += i32::from(is_children) * 60;
            if !has_value {
                entry.insert.push_str(": ");
            }
            self.entries.push(entry);
        }
        if has_value {
            return;
        }
        for (i, event) in call.events.iter().enumerate() {
            if event.is_given {
                continue;
            }
            let rank = match (i < call.own_events, event.is_optional) {
                (true, false) => -34,
                (true, true) => -18,
                _ => 8,
            };
            let mut entry = self.event(&analysis, event, rank);
            entry.label = format!("on {}", event.name);
            entry.filter = Some(format!("on {}", event.name));
            entry.insert = format!("on {}", entry.insert);
            self.entries.push(entry);
        }
    }

    fn parameter(&self, analysis: &Analysis, param: &Parameter, rank: i32) -> Entry {
        let mut entry = Entry::new(param.name.as_str(), Kind::Property, rank);
        entry.detail = param.ty.map(|ty| analysis.show(ty)).unwrap_or_default();
        entry.definition = param.definition;
        entry
    }

    fn event(&self, analysis: &Analysis, event: &Parameter, rank: i32) -> Entry {
        let mut entry = Entry::new(event.name.as_str(), Kind::Event, rank);
        entry.definition = event.definition;
        let params = event.definition.and_then(|id| event_params(analysis, id));
        let params = params.unwrap_or_default();
        let names = match params.is_empty() {
            true => String::new(),
            false => format!("({})", params.join(", ")),
        };
        let after = self.probe.around.after.map(|token| token.kind);
        entry.insert = match after {
            Some(TokenKind::FatArrow | TokenKind::LBrace | TokenKind::LParen) => {
                entry.label.clone()
            }
            _ => format!("{}{names} => $0", entry.label),
        };
        entry.detail = names;
        entry
    }

    /// Events that can be handled, after `on`.
    pub fn events(&mut self) {
        let (Some(analysis), Some(call)) = (self.analysis.clone(), self.here.call.clone()) else {
            return;
        };
        for (i, event) in call.events.iter().enumerate() {
            if !event.is_given {
                let rank = i32::from(i >= call.own_events) * 10 - i32::from(!event.is_optional);
                let entry = self.event(&analysis, event, rank);
                self.entries.push(entry);
            }
        }
    }

    /// Properties that a template or rule can set.
    pub fn properties(&mut self, of: Option<Symbol>) {
        let Some(analysis) = self.analysis.clone() else {
            return;
        };
        let (project, file) = (&analysis.project, self.question.file());
        let own = of
            .filter(|name| *name != "View")
            .and_then(|name| component_called(project, file, name));
        let every = component_called(project, file, Symbol::new("View"));
        for (i, item) in [own, every].into_iter().enumerate() {
            for (name, ty, member) in item.into_iter().flat_map(properties_of) {
                if name == "children" {
                    continue;
                }
                let mut entry = Entry::new(name.as_str(), Kind::Property, i as i32 * 10);
                entry.insert = self.with_equals(name.as_str());
                entry.detail = analysis.text(ty).to_owned();
                entry.docs = member.map(|docs| docs.trim().to_owned());
                self.entries.push(entry);
            }
        }
    }

    /// Whether a module that can be seen from here has templates only for the component that is called.
    pub fn has_templates(&self) -> bool {
        let (project, own) = (&self.probe.project, self.question.file());
        let Some(call) = &self.here.call else {
            return false;
        };
        let name = project.sources().slice(call.name);
        let name = name.rsplit('.').next().unwrap_or(name);
        let mut files = project.files();
        files.any(|file| {
            let is_near = file == own || project.is_std(file);
            let mut items = project.parsed(file).module.items.iter();
            is_near
                && items.any(|item| match &item.kind {
                    ItemKind::Template(template) => {
                        (file == own || item.exported)
                            && project.sources().slice(template.target.span) == name
                    }
                    _ => false,
                })
        })
    }

    /// Templates for a component, and gestures if a view can have one there.
    pub fn templates(&mut self, of: Option<Symbol>, is_argument: bool) {
        let project = self.probe.project.clone();
        let own = self.question.file();
        let of = of.or_else(|| {
            let call = self.here.call.as_ref()?;
            let name = project.sources().slice(call.name);
            Some(Symbol::new(name.rsplit('.').next().unwrap_or(name)))
        });
        // The library's templates are known together with the component, if both are in the same module.
        let beside = of.and_then(|of| {
            let component = component_called(&project, own, of)?;
            project.import_path(of.as_str(), component.span.file, own)
        });
        let mut known = std::collections::HashSet::new();
        for file in project
            .files()
            .filter(|file| *file == own || project.is_std(*file))
        {
            for item in &project.parsed(file).module.items {
                if (file == own || item.exported)
                    && let Some(mut entry) = used(&project, item, of, is_argument, 0)
                    && let Some(name) = name_of(item)
                {
                    known.insert(name.name);
                    if project.is_std(file) {
                        let path = project.import_path(name.name.as_str(), file, own);
                        if let Some(path) = path.filter(|path| Some(path) != beside.as_ref()) {
                            entry = self.imported(entry, name.name, path);
                        }
                    }
                    self.entries.push(entry);
                }
            }
        }
        let found = imports::elsewhere(&project, own, "", Wanted::Used, &known);
        let (document, text) = (self.question.parsed(), self.question.text());
        for one in &found {
            let Some(entry) = used(&project, one.item, of, is_argument, 5) else {
                continue;
            };
            let imported = imports::has_imported(document, one.name.name);
            let import = imports::with_import(document, text, one, own).import;
            self.entries.push(Entry {
                import: import.filter(|_| !imported),
                ..entry
            });
        }
    }

    /// An entry with the import that it needs, after those that need none. The same entry if the file has the import.
    fn imported(&self, mut entry: Entry, name: Symbol, path: String) -> Entry {
        let (text, document) = (self.question.text(), self.question.parsed());
        if !imports::has_imported(document, name) {
            let own = self.question.file();
            let edit = add_import(text, document, own, &path, name.as_str());
            entry.rank += 5;
            entry.import = Some((edit.span, edit.text, path));
        }
        entry
    }
}

/// A template, if it can be used on a component, or a gesture among the arguments of a view.
fn used(
    project: &Project,
    item: &Item,
    of: Option<Symbol>,
    is_argument: bool,
    rank: i32,
) -> Option<Entry> {
    let template = match &item.kind {
        ItemKind::Template(template) => template,
        ItemKind::Gesture(gesture) if is_argument => {
            let name = gesture.name.name.as_str();
            let mut entry = Entry::new(name, Kind::Event, rank + 5);
            entry.detail = "gesture".into();
            entry.docs = item.docs.as_deref().map(|docs| docs.trim().to_owned());
            // Without something to hear, it does nothing.
            entry.insert = format!("{name}($0)");
            return Some(entry);
        }
        _ => return None,
    };
    let target = project.sources().slice(template.target.span);
    if target != "View" && of.is_some_and(|of| of != target) {
        return None;
    }
    let name = template.name.name.as_str();
    let mut entry = Entry::new(name, Kind::Class, rank + i32::from(target == "View") * 10);
    entry.detail = format!("for {target}");
    entry.docs = item.docs.as_deref().map(|docs| docs.trim().to_owned());
    if template.params.iter().any(|param| param.default.is_none()) {
        entry.insert = format!("{name}($0)");
    }
    Some(entry)
}

fn is_called(probe: &Probe) -> bool {
    let after = probe
        .around
        .after
        .filter(|token| token.span.start == probe.name.end);
    after.is_some_and(|token| matches!(token.kind, TokenKind::LParen | TokenKind::Lt))
}

/// How an item of another module is written in a place.
pub fn call_of_item(item: &Item, name: &str, probe: &Probe, place: &Place) -> String {
    let is_value = matches!(
        place,
        Place::Value | Place::Argument | Place::Statement { .. } | Place::Member(_)
    );
    if is_called(probe) || !is_value {
        return name.to_owned();
    }
    match &item.kind {
        ItemKind::Func(func) if func.params.is_empty() => format!("{name}()"),
        ItemKind::Func(_) | ItemKind::Kernel(_) | ItemKind::Struct(_) => format!("{name}($0)"),
        ItemKind::Component(_)
        | ItemKind::Layout(_)
        | ItemKind::Draw(_)
        | ItemKind::Platform(_) => component(item, name),
        _ => name.to_owned(),
    }
}

/// How a component is used: with parentheses, or with braces if all that it needs is children.
fn component(item: &Item, name: &str) -> String {
    let ItemKind::Component(it) = &item.kind else {
        return match &item.kind {
            // Containers of their own always have children.
            ItemKind::Layout(_) => format!("{name} {{\n  $0\n}}"),
            _ => format!("{name}($0)"),
        };
    };
    let mut has_children = false;
    let mut is_needy = false;
    let mut has_any = false;
    for member in &it.members {
        match &member.kind {
            MemberKind::Property(param) if param.name.name == "children" => has_children = true,
            MemberKind::Property(param) => {
                has_any = true;
                is_needy |= param.default.is_none();
            }
            MemberKind::Event { optional, .. } => {
                has_any = true;
                is_needy |= !optional;
            }
            _ => {}
        }
    }
    match (has_children, is_needy, has_any) {
        (true, false, _) => format!("{name} {{\n  $0\n}}"),
        (false, false, false) => format!("{name}()"),
        _ => format!("{name}($0)"),
    }
}

fn item_of(analysis: &Analysis, id: DefinitionId) -> Option<&Item> {
    let span = analysis.definition(id).span;
    let items = &analysis.project.parsed(span.file).module.items;
    item_at(items, span.start)
}

/// Whether a function has parameters.
fn takes_something(analysis: &Analysis, id: DefinitionId) -> Option<bool> {
    let program = &analysis.checked.program;
    let mosaic_check::Meaning::Func(func) = analysis.definition(id).meaning else {
        return None;
    };
    let func = &program.funcs[func];
    let from = func.captures as usize;
    let params = func.locals.raw.get(from..from + func.params as usize)?;
    Some(params.iter().any(|param| param.name != "self"))
}

/// The names of the parameters of an event.
fn event_params(analysis: &Analysis, id: DefinitionId) -> Option<Vec<String>> {
    let span = analysis.definition(id).span;
    let members = match &item_of(analysis, id)?.kind {
        ItemKind::Component(it) => &it.members,
        ItemKind::Platform(it) => &it.members,
        ItemKind::Gesture(it) => &it.members,
        _ => return None,
    };
    members.iter().find_map(|member| match &member.kind {
        MemberKind::Event { name, params, .. } if name.span == span => Some(
            params
                .iter()
                .map(|param| param.name.name.to_string())
                .collect(),
        ),
        _ => None,
    })
}

fn event_takes(analysis: &Analysis, id: DefinitionId) -> Option<bool> {
    event_params(analysis, id).map(|params| !params.is_empty())
}

/// The component that a name means in a file: its own, one that it imports, or one of the library. If it is none of
/// them, any with this name, which the file may import next.
pub fn component_called(project: &Project, own: FileId, name: Symbol) -> Option<&Item> {
    let mut imported = HashSet::new();
    for item in &project.parsed(own).module.items {
        if let ItemKind::Import(import) = &item.kind
            && import.names.iter().flatten().any(|it| it.name.name == name)
        {
            let path: Vec<&str> = import.path.iter().map(|part| part.name.as_str()).collect();
            imported.insert(path.join("."));
        }
    }
    let nearness = |file: FileId| {
        let is_imported = || {
            let path = project.path_from(file, own);
            path.is_some_and(|path| imported.contains(&path))
        };
        match () {
            () if file == own => 0,
            () if !imported.is_empty() && is_imported() => 1,
            () if project.is_std(file) => 2,
            () => 3,
        }
    };
    let found = project.files().filter_map(|file| {
        let mut items = project.parsed(file).module.items.iter();
        let item = items.find(|item| {
            let is_component = matches!(
                item.kind,
                ItemKind::Component(_)
                    | ItemKind::Layout(_)
                    | ItemKind::Draw(_)
                    | ItemKind::Platform(_)
            );
            is_component && name_of(item).is_some_and(|own| own.name == name)
        })?;
        Some((nearness(file), item))
    });
    found
        .min_by_key(|(nearness, _)| *nearness)
        .map(|(_, item)| item)
}

/// The properties of a component with their types and documentation.
pub fn properties_of(item: &Item) -> Vec<(Symbol, mosaic_base::Span, Option<&str>)> {
    let of_member = |member: &'_ Member| match &member.kind {
        MemberKind::Property(param) => Some((param.name.name, param.ty.as_ref()?.span)),
        _ => None,
    };
    match &item.kind {
        ItemKind::Component(it) => it
            .members
            .iter()
            .filter_map(|member| {
                let (name, ty) = of_member(member)?;
                Some((name, ty, member.docs.as_deref()))
            })
            .collect(),
        ItemKind::Layout(it) | ItemKind::Draw(it) => {
            let params = it.params.iter();
            let params =
                params.filter_map(|param| Some((param.name.name, param.ty.as_ref()?.span, None)));
            params.collect()
        }
        _ => Vec::new(),
    }
}

/// A type without `?` around it.
fn below(analysis: &Analysis, ty: TyId) -> TyId {
    match analysis.checked.program.types.get(ty) {
        Ty::Optional(ty) => below(analysis, *ty),
        _ => ty,
    }
}

/// Whether a value of a type can stand where another one is expected.
fn fits(analysis: &Analysis, ty: TyId, wanted: TyId) -> bool {
    if ty == wanted {
        return true;
    }
    let types = &analysis.checked.program.types;
    match (types.get(ty), types.get(wanted)) {
        (_, Ty::Optional(wanted)) => fits(analysis, ty, *wanted),
        // A list of type parameters that nothing says anything about yet.
        (Ty::List(a), Ty::List(b)) | (Ty::Set(a), Ty::Set(b)) => fits(analysis, *a, *b),
        (Ty::Struct(a, _), Ty::Struct(b, _)) => a == b,
        (Ty::Enum(a, _), Ty::Enum(b, _)) => a == b,
        // The same for every part.
        (Ty::Enum(motion, _), Ty::Struct(motions, _)) => {
            let program = &analysis.checked.program;
            program.enums[*motion].name == "Motion" && program.structs[*motions].name == "Motions"
        }
        (Ty::Param(..), _) => false,
        (_, Ty::Param(..)) => true,
        _ => false,
    }
}

/// Whether tokens of a group are what an argument usually has.
fn goes_with(argument: Option<&str>, group: &str) -> bool {
    let Some(argument) = argument else {
        return false;
    };
    match group {
        "space" => {
            argument.contains("gap") || argument.contains("pad") || argument.contains("offset")
        }
        "radius" => argument.contains("radius"),
        "color" => true,
        "font" => argument.contains("font"),
        "shadow" => argument.contains("shadow"),
        "motion" => {
            argument.contains("motion") || argument.contains("enter") || argument.contains("exit")
        }
        "control" => argument.contains("height") || argument.contains("size"),
        _ => argument == group,
    }
}

/// Whether a type is a struct with this name.
fn is_named(analysis: &Analysis, ty: TyId, name: Symbol) -> bool {
    let program = &analysis.checked.program;
    match program.types.get(below(analysis, ty)) {
        Ty::Struct(id, _) => program.structs[*id].name == name,
        _ => false,
    }
}
