//! Members of values and types, and what can be done with something that has a name.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Arm, CellId, Const, Conversion, EnumId, Expr, ExprKind, FuncId, Iter, KernelId, Pattern,
    PatternVar, RefinedId, ServiceId, StructId, TraitId, Ty, TyId, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident};
use mosaic_syntax::token::TokenKind;

use super::Body;
use super::names::Prefix;
use super::target::known_types;
use crate::checker::{Mention, ServiceMember};
use crate::decl::{Def, MemberKind, OtherId, Sig};
use crate::effects::EffectKind;
use crate::members::{Candidate, TypeOrName};
use crate::suggest::TIME;
use crate::syms::sym;
use crate::text::{is_inside, similar};

/// A fact that there is of all windows together, too: whether it is so for any of them. Services know that.
fn of_every_window(fact: &str) -> bool {
    matches!(
        fact,
        "window.visible" | "window.active" | "window.full_screen"
    )
}

/// What can stand before the parentheses of a call, or be used without them.
#[derive(Debug)]
pub(super) enum Target<'a> {
    /// A value.
    Value(Expr),
    Func {
        func: FuncId,
        /// Type arguments that are known from the type it is a member of.
        known: Vec<Option<TyId>>,
        /// `self`, for a function of values.
        this: Option<Box<Expr>>,
    },
    /// Functions of the same name, which the arguments tell apart.
    Several {
        funcs: Vec<(FuncId, Vec<Option<TyId>>)>,
        this: Option<Box<Expr>>,
        /// What it is called on, and which of the functions change that.
        object: Option<Object<'a>>,
        mutating: Vec<FuncId>,
    },
    Mutating {
        func: FuncId,
        known: Vec<Option<TyId>>,
        this: Box<Expr>,
        object: Object<'a>,
    },
    /// A function of a trait, for a type whose own function isn't known here.
    Trait {
        of: TraitId,
        args: Vec<TyId>,
        method: u32,
        on: TyId,
        this: Option<Box<Expr>>,
    },
    /// `value.with`
    With(StructId, TyId, Box<Expr>),
    /// A case with a payload.
    Case(EnumId, u32, Vec<Option<TyId>>),
    /// A type.
    Type(TypeOrName),
    /// `Percent.from`
    From(RefinedId),
    /// `Percent.clamp`
    Clamp(RefinedId),
    /// An event of the component around the code.
    Event(u32, Arc<Sig>),
    /// A function of a service.
    Service(ServiceId, u32),
    /// `x.reload` of an `async computed`.
    Reload(CellId),
    /// `v.inside`, `s.reaches`: what a `spec` can ask about something and something else.
    Relation(Box<Expr>, Ident),
    /// `f.over` of a kernel, with `f` as a value.
    Over(KernelId, Box<Expr>),
    /// Something of components, views or tests.
    Other(OtherId),
    NotAValue(Def),
    /// Reported.
    Error,
}

/// What a mutating function is called on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Object<'a> {
    Written(&'a ast::Expr),
    /// `self`, which isn't written.
    SelfValue,
}

/// For whoever gives a name to what is saved.
const SAVE_AS: &str = "`files.save_as(\"notes.txt\", text.to_bytes())` lets a person choose where it is saved, and `files.write(path, text)` writes into the folder of the app";
/// What stands for opening a file, or going through its lines.
const PARTS: &str = "nothing has to be opened: `await files.read_part(path, from: at, to: at + 4mb, whole_lines: true)?` gives whole lines, and the next part begins at `at + 1b * part.count`";
const ENTRIES: &str = "`entries` gives a `File` for each, with its `name`, `path` and `is_folder`";
/// For whoever looks for a function that sets it.
const TITLE: &str =
    "a component says the title of its window with `page(title: …)`, and it follows the state";

impl<'a> Body<'_, 'a> {
    /// A module or a member of the component can have the name of a group of tokens, as `code` has. Then what stands behind the point says which of them is
    /// meant.
    fn module_or_group(
        &mut self,
        prefix: Option<Prefix>,
        object: &ast::Expr,
        name: Symbol,
    ) -> Option<Prefix> {
        let ast::ExprKind::Name(group) = &object.kind else {
            return prefix;
        };
        let here = self.env.module;
        let is_token = self.c.known_token(here, *group, name).is_some();
        let of = Ident {
            name: *group,
            span: object.span,
        };
        match prefix {
            None if is_token && self.names_token(of, name) => Some(Prefix::Group(*group)),
            // `space.lg` in a file that doesn't know this group is a token all the same.
            None if !self.is_known(*group) && self.c.is_of_base(*group, None) => {
                Some(Prefix::Group(*group))
            }
            Some(Prefix::Group(_)) if !is_token => {
                let inside = self.c.lookup(here, *group);
                match inside.and_then(|entry| entry.def.inside()) {
                    Some(inside) if self.c.names_in(inside).contains_key(&name) => {
                        Some(Prefix::Module(inside))
                    }
                    _ => prefix,
                }
            }
            Some(Prefix::Module(inside))
                if is_token
                    && self.c.knows_group(here, *group)
                    && !self.c.names_in(inside).contains_key(&name) =>
            {
                Some(Prefix::Group(*group))
            }
            // `http.HttpError` beside `consume http`, after `import std.http`.
            Some(Prefix::Service(id))
                if self.c.is_strict() && !self.c.services[id].members.contains_key(&name) =>
            {
                let own = self.c.lookup_own(here, *group);
                let inside = own.and_then(|entry| entry.def.inside());
                let inside = inside.filter(|of| self.c.names_in(*of).contains_key(&name));
                inside.map(Prefix::Module).or(prefix)
            }
            _ => prefix,
        }
    }

    /// What `object.name` stands for.
    pub(super) fn member(
        &mut self,
        e: &'a ast::Expr,
        object: &'a ast::Expr,
        name: Ident,
    ) -> Target<'a> {
        if let Some(value) = self.found_in_chain(e) {
            return self.value_member(value, object, name);
        }
        if let Some(fact) = self.window_fact(object, name) {
            let whole = object.span.to(name.span);
            if self.has_facts() || of_every_window(fact) && self.is_in_service() {
                return Target::Value(self.fact(fact, whole));
            }
            self.fact_elsewhere(whole);
            return Target::Error;
        }
        if let Some(target) = self.route_value(object, name) {
            return target;
        }
        if let Some(target) = self.speedup(object, name) {
            return target;
        }
        if let Some(of) = self.type_with_taken_name(object, name) {
            return self.type_member(of, name);
        }
        let prefix = self.prefix(object);
        match self.module_or_group(prefix, object, name.name) {
            Some(Prefix::Module(module)) => {
                return match self.c.module_item(module, name, self.env.module) {
                    Some(entry) => self.entry(entry, name),
                    None => Target::Error,
                };
            }
            Some(Prefix::Type(of)) => return self.type_member(of, name),
            Some(Prefix::Service(id)) => return self.service_member(id, object.span, name),
            Some(Prefix::Group(name_of)) => {
                let group = Ident {
                    name: name_of,
                    span: object.span,
                };
                return self.token(group, name);
            }
            Some(Prefix::Window) => {
                self.window_here(name.span);
                let fact = match name.name.as_str() {
                    "width" => "window.width",
                    "height" => "window.height",
                    "visible" => "window.visible",
                    "active" => "window.active",
                    "full_screen" => "window.full_screen",
                    _ => {
                        self.report(Diagnostic::error(
                            "type.unknown_member",
                            name.span,
                            format!(
                                "`window` has `width`, `height`, `visible`, `active` and `full_screen`, and no `{}`",
                                name.name
                            ),
                        ));
                        return Target::Error;
                    }
                };
                let whole = object.span.to(name.span);
                return Target::Value(self.fact(fact, whole));
            }
            Some(Prefix::Other(id)) => return self.component_member(id, name),
            Some(Prefix::Instance) => {
                self.instance_here(name.span);
                return match self.instance_name(name.name) {
                    Some(member) => self.instance_member(&member, name.span),
                    None => {
                        if let Some(i) = self.consumed(name.name) {
                            return self.consumed_value(i, name);
                        }
                        if self.knows_views()
                            && let Some(fact) = self.fact_of_self(object.span, name)
                        {
                            return fact;
                        }
                        let fact = match name.name.as_str() {
                            "width" => Some("self.width"),
                            "height" => Some("self.height"),
                            "hovered" => Some("self.hovered"),
                            "pressed" => Some("self.pressed"),
                            "focused" => Some("self.focused"),
                            _ => None,
                        };
                        let is_size = matches!(name.name.as_str(), "width" | "height");
                        if !is_size && fact.is_some() && self.is_template() {
                            // The view that a template is for is all that there is of `self`.
                            self.unknown_of_instance(name);
                            return Target::Error;
                        }
                        if let Some(fact) = fact.filter(|_| self.has_facts()) {
                            let whole = object.span.to(name.span);
                            // The pointer and the focus reach things too.
                            let missing = self.without_facts();
                            let missing =
                                missing.filter(|(_, kind)| is_size || *kind == ViewKind::Flat);
                            if let Some((of, kind)) = missing {
                                self.no_own_fact(of, kind, fact, whole);
                                return Target::Error;
                            }
                            return Target::Value(self.fact(fact, whole));
                        }
                        if let Some(wrong) = self.fact_of_self(object.span, name) {
                            return wrong;
                        }
                        self.unknown_of_instance(name);
                        Target::Error
                    }
                };
            }
            Some(Prefix::Error) => return Target::Error,
            None => {}
        }
        let value = self.object(object);
        let is_mode = matches!(name.name.as_str(), "dark" | "light");
        if is_mode && let Some(form) = self.c.theme_turned(&value, name.name == "dark", name.span) {
            return Target::Value(form);
        }
        let member = self.value_member(value, object, name);
        if let ast::ExprKind::Name(group) = object.kind {
            self.tokens_beside(name.span, group);
            self.token_meant(group, name);
        }
        member
    }

    /// Adds to an error about `color.accnt` which token may be meant, if `color` is a member with the name of a group.
    fn token_meant(&mut self, group: Symbol, name: Ident) {
        let is_new = self
            .c
            .diagnostics
            .last()
            .is_some_and(|d| d.code == "type.unknown_member" && d.span == name.span);
        if !is_new
            || !self.c.knows_group(self.env.module, group)
            || self.member_here(group).is_none()
        {
            return;
        }
        if let Some(better) = (self.c).token_like(self.env.module, group, name.name.as_str())
            && let Some(error) = self.c.diagnostics.pop()
        {
            let title = format!("use the token `{group}.{better}`");
            self.c
                .diagnostics
                .push(error.fix(FixStatus::Likely, title, name.span, better));
        }
    }

    /// `Button.name`: a component has nothing but the type of its events.
    fn component_member(&mut self, id: crate::decl::OtherId, name: Ident) -> Target<'a> {
        if self.c.is_event_type(id, name.name)
            && let Some(events) = self.c.event_enum(id)
        {
            let ty = TypeOrName::Name(crate::decl::TypeDef::Enum(events));
            return Target::Type(ty);
        }
        if name.name != Symbol::EMPTY {
            let what = self.c.what(Def::Other(id));
            let of = &self.c.index.definitions[self.c.others[id].def].name;
            let mut diagnostic = Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!("`{of}` is {what}, and has nothing named `{}`", name.name),
            );
            if self.c.others[id].is_view() {
                diagnostic = diagnostic.note(
                    "what a component does is seen where it is used: its properties are arguments, and `on name => …` handles its events",
                );
            }
            self.report(diagnostic);
        }
        Target::Error
    }

    fn unknown_of_instance(&mut self, name: Ident) {
        let Some(comp) = self.comp() else {
            return;
        };
        let before = Span::new(
            name.span.file,
            name.span.start.saturating_sub("self.".len() as u32),
            name.span.start,
        );
        if self.c.text(before) == "self." && self.report_interaction(name, Some(before)) {
            return;
        }
        let instance = &self.c.comps[comp];
        let mut diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("`{}` has no member `{}`", instance.name, name.name),
        );
        let mut names: Vec<&str> = instance.members.keys().map(|n| n.as_str()).collect();
        match self.without_facts() {
            _ if !self.has_facts() => {}
            None => names.extend(["width", "height", "hovered", "pressed", "focused"]),
            Some((_, ViewKind::Thing)) => names.extend(["hovered", "pressed", "focused"]),
            Some((_, ViewKind::Flat)) => {}
        }
        names.sort_unstable();
        if let Some(better) = similar(name.name.as_str(), names) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        }
        self.report(diagnostic);
    }

    fn service_member(&mut self, id: ServiceId, at: Span, name: Ident) -> Target<'a> {
        if self.role == Some(crate::comps::CodeRole::Default) {
            self.not_in_default(self.c.program.services[id].name, "the service", at);
            return Target::Error;
        }
        self.uses_service(id);
        self.service_members_here(name.span, id);
        if let Some((declared, home)) = self.c.private_of_service(id, name.name)
            && home != self.env.module
        {
            let of = self.c.program.services[id].name;
            let diagnostic = self.c.private_member(name, of.as_str(), declared, home);
            self.report(diagnostic);
            return Target::Error;
        }
        // A test sees all of what stands in for the service.
        let is_known = self.c.services[id].members.contains_key(&name.name)
            || self.c.beside_service(id, name.name).is_some();
        let stand_in = self.is_stood_in_by(id);
        if let Some(comp) = stand_in
            && !is_known
            && self.c.comps[comp].members.contains_key(&name.name)
            && let Some(value) = self.stand_in(id, at)
        {
            return self.member_of_service(value, comp, name);
        }
        let service = &self.c.services[id];
        match service.members.get(&name.name).copied() {
            Some(ServiceMember::Method(method)) => {
                let func = self.c.program.services[id].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                Target::Service(id, method)
            }
            Some(ServiceMember::Cell(cell)) => {
                if let Some(def) = self.c.service_cells.get(&(id, name.name)) {
                    self.c.index.refer(name.span, *def);
                }
                self.effect(EffectKind::Read(name.name), name.span);
                let ty = self.c.service_cell_type(id, cell, name.span);
                // An instance follows the cells of a service like its own.
                let kind = match self.comp() {
                    Some(comp) => {
                        let own = self.c.service_cell(comp, id, cell);
                        self.track_service_cell(
                            own,
                            Expr::new(ExprKind::ServiceCell(id, cell), ty, name.span),
                        );
                        ExprKind::Cell(own)
                    }
                    None => {
                        self.c.uses_service(id);
                        ExprKind::ServiceCell(id, cell)
                    }
                };
                Target::Value(Expr::new(kind, ty, name.span))
            }
            None if let Some(func) = self.c.beside_service(id, name.name) => {
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                Target::Func {
                    func,
                    known: Vec::new(),
                    this: None,
                }
            }
            None => {
                let own = service.place.module == self.env.module;
                let names = service
                    .members
                    .keys()
                    .filter(|name| own || self.c.private_of_service(id, **name).is_none());
                let mut names: Vec<&str> = names.map(|n| n.as_str()).collect();
                let beside = [
                    "download",
                    "load",
                    "parse",
                    "save",
                    "show",
                    "subscribe",
                    "upload",
                ];
                let is_there = |name: &&str| self.c.beside_service(id, Symbol::new(name)).is_some();
                names.extend(beside.into_iter().filter(is_there));
                if let Some(comp) = stand_in {
                    names.extend(self.c.comps[comp].members.keys().map(|n| n.as_str()));
                }
                names.sort_unstable();
                names.dedup();
                let service = self.c.program.services[id].name;
                let mut diagnostic = Diagnostic::error(
                    "type.unknown_member",
                    name.span,
                    format!("the service `{service}` has no member `{}`", name.name),
                );
                let word = name.name.as_str();
                let elsewhere = match (service.as_str(), word) {
                    ("router", "go" | "goto" | "go_to" | "navigate" | "open" | "to") => {
                        Some("push")
                    }
                    ("router", "pop" | "go_back" | "goBack") => Some("back"),
                    ("focus", "set" | "request" | "focus") => Some("to"),
                    ("clock", "wait" | "delay") => Some("sleep"),
                    ("files", "load") => Some("read"),
                    ("files", "save") => Some("write"),
                    ("files", "lines" | "read_lines" | "open" | "stream") => Some("read_part"),
                    ("files", "list" | "read_dir" | "list_dir" | "ls") => Some("entries"),
                    ("files", "stat" | "info" | "exists" | "size") => Some("entry"),
                    ("files", "rename") => Some("move"),
                    ("files", "mkdir" | "create_folder") => Some("make_folder"),
                    ("files", "delete") => Some("remove"),
                    ("files", "watch") => Some("changed"),
                    ("random", "next" | "random") => Some("float"),
                    _ => None,
                };
                let better = elsewhere.filter(|better| names.contains(better));
                if service == "files" {
                    diagnostic = match better {
                        Some("read_part") => diagnostic.note(PARTS),
                        Some("entries") => diagnostic.note(ENTRIES),
                        _ => diagnostic,
                    };
                }
                let is_title = matches!(word, "set_title" | "setTitle" | "title" | "name");
                if service == "window" && is_title {
                    diagnostic = diagnostic.note(TITLE);
                } else if (service.as_str(), word) == ("files", "save")
                    && self.is_given_a_name(name.span)
                {
                    // `files.save(text, name: "notes.txt")`: what is written into a path has no name.
                    diagnostic = diagnostic.note(SAVE_AS);
                } else if better == Some("read_part") {
                    // It takes more than a path, and the note says what.
                } else if let Some(better) = better.or_else(|| similar(word, names.iter().copied()))
                {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        name.span,
                        better,
                    );
                } else if service == "clock" && self.test.is_some() {
                    diagnostic = diagnostic.note(TIME);
                } else if !names.is_empty() {
                    let list = crate::text::list_of_names(names.iter());
                    diagnostic = diagnostic.note(format!("it has {list}"));
                }
                self.report(diagnostic);
                Target::Error
            }
        }
    }

    /// Whether the call behind the name of a function has an argument `name: …` on the same line.
    fn is_given_a_name(&self, function: Span) -> bool {
        let text = &self.c.project.sources.file(function.file).text;
        let line = text[function.end as usize..].lines().next();
        line.is_some_and(|line| line.starts_with('(') && line.contains("name: "))
    }

    /// `window.width`, `window.height`, `window.visible`, `window.active` and `window.full_screen`, where `window` has no other meaning than the service.
    fn window_fact(&mut self, object: &ast::Expr, name: Ident) -> Option<&'static str> {
        let ast::ExprKind::Name(window) = object.kind else {
            return None;
        };
        let fact = match name.name.as_str() {
            "width" => "window.width",
            "height" => "window.height",
            "visible" => "window.visible",
            "active" => "window.active",
            "full_screen" => "window.full_screen",
            _ => return None,
        };
        (window == "window" && self.stands_for_service(window)).then_some(fact)
    }

    /// Reports a fact that only what is shown knows.
    pub(super) fn fact_elsewhere(&mut self, span: Span) {
        let text = self.c.text(span);
        self.report(
            Diagnostic::error(
                "name.unknown",
                span,
                if of_every_window(text) {
                    format!("`{text}` is only known in components and services")
                } else {
                    format!("`{text}` is only known in components")
                },
            )
            .note(if self.is_constant && text == "dark" {
                "constants are evaluated while compiling; an `app` has a `theme`, and a `dark_theme` for a system that is dark"
            } else if self.is_constant {
                "constants are evaluated while compiling"
            } else {
                "a function gets it as an argument, from the component that calls it"
            }),
        );
    }

    /// A member of a value.
    pub(super) fn value_member(
        &mut self,
        value: Expr,
        object: &'a ast::Expr,
        name: Ident,
    ) -> Target<'a> {
        self.members_here(name.span, &value);
        if let ExprKind::Cell(cell) = value.kind
            && let Some(target) = self.load_member(cell, name)
        {
            return target;
        }
        if let Some(target) = self.over_of(&value, name) {
            return target;
        }
        if value.ty == TypeTable::ERROR || name.name == Symbol::EMPTY {
            // `print("done")` has no value to go on with.
            let last = self.c.diagnostics.last();
            if last.is_some_and(|d| d.code == "type.void" && d.span == object.span)
                && let Some(void) = self.c.diagnostics.pop()
                && !self.is_line_of_its_own(name)
            {
                self.report(void);
            }
            return Target::Error;
        }
        if value.ty == TypeTable::NEVER {
            return Target::Value(value);
        }
        if name.name.as_str().starts_with(|c: char| c.is_ascii_digit()) {
            return self.tuple_part(value, name);
        }
        if let Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_) = self.c.kind(value.ty) {
            return self.fact_of(value, name);
        }
        if let Ty::Service(_, comp) = *self.c.kind(value.ty) {
            return self.member_of_service(value, comp, name);
        }
        let found = self.c.value_members(value.ty, name.name, &self.env);
        if found.is_empty() {
            if self.is_entry(&value)
                && let below = self.c.below_optionals(value.ty)
                && let Some(first) = self.c.value_members(below, name.name, &self.env).first()
                && (self.assigning.is_some_and(|a| is_inside(name.span, a))
                    || self.c.changes_value(first))
            {
                self.change_in_entry(value.span, name.span);
                return Target::Error;
            }
            if let Some(loaded) = self.loaded_type(value.ty) {
                self.member_of_loaded(loaded, value.ty, object.span, name);
                return Target::Error;
            }
            if self.is_line_of_its_own(name) || self.report_box(object, value.ty, name) {
                return Target::Error;
            }
            if self.lacks_call(value.ty, object.span, name) {
                return Target::Error;
            }
            let needs_value =
                self.needs_value.file == name.span.file && self.needs_value.end == name.span.end;
            self.c
                .unknown_member(value.ty, name, true, object.span, needs_value, &self.env);
            self.with_other_words(object.span, value.ty, name);
            self.unfound = Some((object, value.ty, name));
            return Target::Error;
        }
        self.candidates(value, Object::Written(object), found, name)
    }

    /// Reports a line that begins with `.ball(size)` and is meant as a case of the result, but goes on with the line above.
    fn is_line_of_its_own(&mut self, name: Ident) -> bool {
        let file = name.span.file;
        let Some(frame) = self.frames.last() else {
            return false;
        };
        let (&super::Ret::Known(ret), last) = (&frame.ret, frame.last) else {
            return false;
        };
        let start = {
            let text = &self.c.project.sources.file(file).text;
            let before = text[..name.span.start as usize].trim_end();
            let Some(above) = before.strip_suffix('.') else {
                return false;
            };
            let line = above.rfind('\n').map_or(0, |i| i + 1);
            if !above[line..].trim().is_empty() {
                return false;
            }
            above.len() as u32
        };
        let Some((id, _)) = self.enum_case(ret, name.name) else {
            return false;
        };
        let dot = Span::new(file, start, start);
        // What is in braces inside of the last statement may have others behind it.
        let is_last = last.is_some_and(|last| {
            let rest = Span::new(file, name.span.end, last.end.max(name.span.end));
            let mut depth = 0;
            is_inside(name.span, last)
                && mosaic_syntax::lex(file, self.c.text(rest))
                    .tokens
                    .iter()
                    .all(|t| {
                        match t.kind {
                            TokenKind::LBrace => depth += 1,
                            TokenKind::RBrace => depth -= 1,
                            _ => {}
                        }
                        depth >= 0
                    })
        });
        let of = self.c.program.enums[id].name;
        let status = match is_last {
            true => FixStatus::Certain,
            false => FixStatus::Likely,
        };
        let shown = format!("return .{}", name.name);
        self.report(
            Diagnostic::error(
                "type.unknown_member",
                name.span,
                "a line that begins with a dot goes on with the line above",
            )
            .note(format!(
                "`{}` is a case of `{of}`, so it needs something in front of it",
                name.name
            ))
            .fix(status, format!("write `{shown}`"), dot, "return "),
        );
        self.frame().goes_on = Some(name.span);
        true
    }

    /// `names.count`, where `names` is still loading or may have failed.
    fn member_of_loaded(&mut self, loaded: TyId, ty: TyId, object: Span, name: Ident) {
        let (whole, part) = (self.show(ty), self.show(loaded));
        if !self.is_load(ty)
            && let Some(diagnostic) = self.c.case_of_result(&whole, name)
        {
            self.report(diagnostic);
            return;
        }
        let is_there = !self
            .c
            .value_members(loaded, name.name, &self.env)
            .is_empty();
        let message = if is_there {
            format!(
                "a `{whole}` has no `{}`, only the `{part}` in it has one",
                name.name
            )
        } else {
            format!("`{whole}` has no member `{}`", name.name)
        };
        let mut diagnostic = Diagnostic::error("type.unknown_member", name.span, message)
            .note(self.how_to_read(ty, object));
        // What it gives can be `none`, so it only fits where the code says what happens then.
        if is_there && self.is_before_default(name.span) {
            diagnostic = self.with_value(diagnostic, ty, object);
        }
        self.report(diagnostic);
    }

    /// Whether `??` follows on a member, or on the call of it.
    fn is_before_default(&self, member: Span) -> bool {
        let text = &self.c.project.sources.file(member.file).text;
        let mut rest = text[member.end as usize..].trim_start();
        if rest.starts_with('(') {
            let mut depth = 0;
            let end = rest.find(|c| {
                depth += i32::from(c == '(') - i32::from(c == ')');
                depth == 0
            });
            rest = end.map_or("", |end| rest[end + 1..].trim_start());
        }
        rest.starts_with("??")
    }

    fn tuple_part(&mut self, value: Expr, name: Ident) -> Target<'a> {
        let value = self.without_refinement(value);
        let shown = self.show(value.ty);
        let Ty::Tuple(parts) = self.c.kind(value.ty).clone() else {
            self.report(Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!(
                    "`.{}` is a part of a tuple, and this is a `{shown}`",
                    name.name
                ),
            ));
            return Target::Error;
        };
        let index = name.name.as_str().parse::<usize>().ok();
        let Some((index, ty)) = index.and_then(|i| Some((i, *parts.get(i)?))) else {
            self.report(
                Diagnostic::error(
                    "type.tuple_index",
                    name.span,
                    format!("`{shown}` has no part `.{}`", name.name),
                )
                .note(format!(
                    "parts are counted from 0, so the last one is `.{}`",
                    parts.len().saturating_sub(1)
                )),
            );
            return Target::Error;
        };
        let span = value.span.to(name.span);
        Target::Value(Expr::new(
            ExprKind::Field(Box::new(value), index as u32),
            ty,
            span,
        ))
    }

    /// Goes from a value of a refinement type to the type that has the member, or from a ratio to its number.
    pub(super) fn up_to(&mut self, mut value: Expr, on: TyId) -> Expr {
        while value.ty != on {
            let span = value.span;
            let (how, to) = match self.c.kind(value.ty) {
                Ty::Refined(id) => (Conversion::Refine, self.c.program.refined[*id].base),
                _ if value.ty == TypeTable::RATIO => (Conversion::Retag, TypeTable::FLOAT),
                _ => return self.with_items_up_to(value, on),
            };
            value = Expr::new(ExprKind::Convert(how, Box::new(value)), to, span);
        }
        value
    }

    /// `{ var all: List<int> = []; for one in percents { all.push(one) }; all }`
    fn with_items_up_to(&mut self, value: Expr, on: TyId) -> Expr {
        let (&Ty::List(from), &Ty::List(to)) = (self.c.kind(value.ty), self.c.kind(on)) else {
            return value;
        };
        let is_refined = matches!(self.c.kind(from), Ty::Refined(_));
        if !is_refined || self.c.underlying(from) != self.c.underlying(to) {
            return value;
        }
        let span = value.span;
        let item = self.temporary(from, span);
        let one = Expr::new(ExprKind::Local(item), from, span);
        let one = self.up_to(one, to);
        let pattern = Pattern::Bind(PatternVar::Local(item));
        self.list_from((pattern, Iter::Value(value)), one, span)
            .unwrap_or_else(|| self.error(span))
    }

    /// The value without its refinement types.
    pub(super) fn without_refinement(&mut self, value: Expr) -> Expr {
        let base = self.c.underlying(value.ty);
        self.up_to(value, base)
    }

    /// What was found under a name, for a value.
    pub(super) fn candidates(
        &mut self,
        value: Expr,
        object: Object<'a>,
        found: Vec<Candidate>,
        name: Ident,
    ) -> Target<'a> {
        if found.len() > 1 {
            return self.several(Some((value, object)), &found, name);
        }
        let Some(one) = found.into_iter().next() else {
            return Target::Error;
        };
        let span = value.span.to(name.span);
        match one {
            Candidate::Member { id, args, on } => {
                let member = self.c.members[id];
                self.c.index.refer(name.span, member.def);
                let value = self.up_to(value, on);
                match member.kind {
                    MemberKind::Field(index) => {
                        let ty = match self.c.kind(on).clone() {
                            Ty::Struct(id, args) => {
                                let ty = self.c.program.structs[id].fields[index as usize].ty;
                                self.c.subst(ty, &args, None)
                            }
                            _ => TypeTable::ERROR,
                        };
                        Target::Value(Expr::new(ExprKind::Field(Box::new(value), index), ty, span))
                    }
                    MemberKind::Computed(func) => {
                        let args = known_types(&args);
                        let ret = self.c.program.funcs[func].ret;
                        let ty = self.c.subst(ret, &args, None);
                        self.c.no_painter_from_computed(name.span, ret, &args);
                        self.effect(EffectKind::Call(func), name.span);
                        self.mention(Mention::Func(func), name.span);
                        Target::Value(Expr::new(ExprKind::Call(func, args, vec![value]), ty, span))
                    }
                    MemberKind::Func(func) => Target::Func {
                        func,
                        known: args,
                        this: Some(Box::new(value)),
                    },
                    MemberKind::Mutating(func) => Target::Mutating {
                        func,
                        known: args,
                        this: Box::new(value),
                        object,
                    },
                    _ => Target::Error,
                }
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                let value = self.up_to(value, on);
                if self.c.program.funcs[func].inout_self {
                    return Target::Mutating {
                        func,
                        known: args.into_iter().map(Some).collect(),
                        this: Box::new(value),
                        object,
                    };
                }
                Target::Trait {
                    of,
                    args,
                    method,
                    on,
                    this: Some(Box::new(value)),
                }
            }
            Candidate::With(id, on) => {
                let value = self.up_to(value, on);
                Target::With(id, on, Box::new(value))
            }
            Candidate::CaseName(id, on) => {
                let value = self.up_to(value, on);
                let cases = self.c.program.enums[id].cases.iter().enumerate();
                let arms = cases.map(|(i, case)| Arm {
                    pattern: Pattern::Variant(i as u32, Vec::new()),
                    guard: None,
                    body: Expr::new(ExprKind::Const(Const::Str(case.name)), TypeTable::STR, span),
                });
                let arms = arms.collect();
                Target::Value(Expr::new(
                    ExprKind::Match(Box::new(value), arms),
                    TypeTable::STR,
                    span,
                ))
            }
            Candidate::AllCases(_) => Target::Error,
        }
    }

    /// Several functions with the same name.
    fn several(
        &mut self,
        value: Option<(Expr, Object<'a>)>,
        found: &[Candidate],
        name: Ident,
    ) -> Target<'a> {
        let is_function = |candidate: &Candidate| match candidate {
            Candidate::Member { id, .. } => matches!(
                self.c.members[*id].kind,
                MemberKind::Func(_) | MemberKind::Mutating(_) | MemberKind::Static(_)
            ),
            _ => true,
        };
        if !found.iter().all(is_function) {
            // Only functions can share a name. The declarations have been reported.
            return Target::Error;
        }
        let mut funcs = Vec::new();
        let mut mutating = Vec::new();
        let mut on = None;
        let mut traits = Vec::new();
        for candidate in found {
            match candidate {
                Candidate::Member { id, args, on: ty } => {
                    let kind = self.c.members[*id].kind;
                    if let MemberKind::Mutating(func) = kind {
                        mutating.push(func);
                    }
                    if let Some(func) = kind.func() {
                        funcs.push((func, args.clone()));
                        on = Some(*ty);
                    }
                }
                Candidate::Trait { of, args, .. } => {
                    traits.push(self.c.show_trait(*of, args));
                }
                _ => {}
            }
        }
        if !traits.is_empty() {
            self.report(
                Diagnostic::error(
                    "trait.overlap",
                    name.span,
                    format!(
                        "`{}` could be the function of {}",
                        name.name,
                        crate::text::list_of_names(traits.iter())
                    ),
                )
                .note("only one of the traits in a bound can have a function with this name"),
            );
            return Target::Error;
        }
        let (value, object) = value.unzip();
        let this = match (value, on) {
            (Some(value), Some(on)) => Some(Box::new(self.up_to(value, on))),
            (value, _) => value.map(Box::new),
        };
        Target::Several {
            funcs,
            this,
            object,
            mutating,
        }
    }

    /// `Type.name`
    pub(super) fn type_member(&mut self, of: TypeOrName, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        self.type_members_here(name.span, of);
        if let TypeOrName::Type(ty) = of
            && let Ty::Refined(id) = *self.c.kind(ty)
        {
            if name.name == sym().from {
                return Target::From(id);
            }
            if name.name == sym().clamp {
                return Target::Clamp(id);
            }
        }
        let found = self.c.type_members(of, name.name, &self.env);
        if found.is_empty() {
            let ty = match of {
                TypeOrName::Type(ty) => ty,
                TypeOrName::Name(def) => {
                    let args = self.c.type_params(def);
                    let args = crate::types::params_of(&args);
                    let args = args.into_iter().map(|t| self.c.ty(t)).collect();
                    self.c.applied(def, args)
                }
            };
            self.c
                .unknown_member(ty, name, false, name.span, false, &self.env);
            return Target::Error;
        }
        self.type_candidates(&found, name, of)
    }

    /// Members of a type that were found under a name.
    pub(super) fn type_candidates(
        &mut self,
        found: &[Candidate],
        name: Ident,
        of: TypeOrName,
    ) -> Target<'a> {
        let span = name.span;
        let one = match found {
            [one] => one.clone(),
            _ => return self.several(None, found, name),
        };
        match one {
            Candidate::Member { id, args, on } => {
                let member = self.c.members[id];
                self.c.index.refer(span, member.def);
                match member.kind {
                    MemberKind::Const(global) => Target::Value(self.global(global, span)),
                    MemberKind::GenericConst(func) => Target::Func {
                        func,
                        known: args,
                        this: None,
                    },
                    MemberKind::Static(func) => Target::Func {
                        func,
                        known: args,
                        this: None,
                    },
                    MemberKind::Case(case) => match self.c.kind(on) {
                        Ty::Enum(id, _) => {
                            let id = *id;
                            // The block of an enum has its type parameters.
                            Target::Case(id, case, args)
                        }
                        _ => Target::Error,
                    },
                    _ => Target::Error,
                }
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(span, def);
                }
                if self.c.is_const_of_trait(func) {
                    let ret = self.c.sig(func).ret;
                    let ty = self.c.subst(ret, &args, Some(on));
                    self.effect(EffectKind::Call(func), span);
                    // Whether it needs itself depends on the type, see `circles_in_traits`.
                    self.c.uses(Mention::Func(func));
                    let read = ExprKind::CallTrait {
                        of,
                        args,
                        method,
                        self_ty: on,
                        type_args: Vec::new(),
                        values: Vec::new(),
                    };
                    return Target::Value(Expr::new(read, ty, span));
                }
                Target::Trait {
                    of,
                    args,
                    method,
                    on,
                    this: None,
                }
            }
            Candidate::AllCases(id) => {
                let ty = self.c.ty(Ty::Enum(id, Vec::new()));
                let list = self.c.list(ty);
                let count = self.c.program.enums[id].cases.len();
                let cases = (0..count)
                    .map(|i| Expr::new(ExprKind::Variant(i as u32, Vec::new()), ty, span));
                Target::Value(Expr::new(ExprKind::List(cases.collect()), list, span))
            }
            _ => {
                let _ = of;
                Target::Error
            }
        }
    }
}
