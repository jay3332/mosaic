//! The arguments of a call of a component, sorted by what they are for.

use std::sync::Arc;

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, Edit, Fix, FixStatus, Span, Symbol};
use mosaic_ir::{Code, TyId, TypeTable, ViewKind};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident};

use super::super::Body;
use super::super::address::Leads;
use super::super::arguments::name_them;
use super::super::infer::Given;
use super::block::is_path;
use super::carry::is_drop;
use super::command::Commanded;
use super::guard::goes_on;
use crate::checker::Checker;
use crate::comps::{Change, EventSig, InstanceKind, ViewSig, ViewTarget};
use crate::decl::{Def, OtherId, ParamSig};
use crate::hash::Map;
use crate::suggest::{SHOWN, Use as Place, foreign, foreign_where};
use crate::text::{list_of_names, similar};

/// A call of a component.
pub(super) struct Use<'a> {
    /// What is called. `None` after a mistake in the head of a template.
    pub on: Option<OtherId>,
    pub sig: Arc<ViewSig>,
    /// What every view takes.
    pub every: Arc<ViewSig>,
    pub given: Given<'a>,
    /// The types of its properties, with its type arguments in them.
    pub types: Vec<TyId>,
    pub type_args: Vec<TyId>,
    /// The values of its properties, as far as they are given and templates can ask for them.
    pub values: Vec<Option<Code>>,
    /// Arguments for its own properties.
    pub own: Vec<Value<'a>>,
    /// Arguments that every view takes.
    pub universal: Vec<Value<'a>>,
    pub handlers: Vec<Handled<'a>>,
    /// Handlers for `key` and `wheel` with a condition. If there is no other one for the event, the first of them stands in `handlers`, too.
    pub guarded: Vec<&'a ast::Handler>,
    /// What it says with `command` and `commands`.
    pub commands: Commanded,
    pub templates: Vec<&'a ast::Use>,
    pub rules: Vec<(&'a ast::Expr, &'a [ast::Style])>,
    /// An argument was reported, which can be the one that is missing.
    pub is_wrong: bool,
}

/// An argument with a value.
#[derive(Clone, Copy)]
pub(super) struct Value<'a> {
    /// The place of the property.
    pub prop: usize,
    pub name: Symbol,
    pub mode: ArgMode,
    pub value: &'a ast::Expr,
}

/// A handler with its event.
#[derive(Clone, Copy)]
pub(super) struct Handled<'a> {
    pub event: EventOf,
    pub ast: &'a ast::Handler,
}

/// The number of an event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum EventOf {
    /// One that the component has itself.
    Own(usize),
    /// One that every view has.
    Every(usize),
}

impl Use<'_> {
    /// The declaration of an event.
    pub fn event(&self, of: EventOf) -> &EventSig {
        match of {
            EventOf::Own(i) => &self.sig.events[i],
            EventOf::Every(i) => &self.every.events[i],
        }
    }

    /// Where the name and the parentheses end.
    pub fn head_end(&self) -> u32 {
        self.given.parens.map_or(self.given.name.end, |p| p.end)
    }

    /// The names of its own events, with those of what they bring.
    pub fn events(&self) -> Vec<(Symbol, Vec<Symbol>)> {
        let events = self.sig.events.iter();
        let params = |e: &EventSig| e.sig.params.iter().map(|p| p.name).collect();
        events.map(|e| (e.sig.name, params(e))).collect()
    }

    /// The word before which another argument can be inserted, and what comes before it.
    pub fn place_for_argument(&self) -> (Span, &'static str, &'static str) {
        match self.given.parens {
            Some(parens) => {
                let at = Span::new(parens.file, parens.end - 1, parens.end - 1);
                match self.given.args.last() {
                    Some(last) => (last.span.at_end(), ", ", ""),
                    None => (at, "", ""),
                }
            }
            None => (self.given.name.at_end(), "(", ")"),
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// Finds out what each argument is for.
    pub(super) fn sorted(&mut self, on: OtherId, sig: Arc<ViewSig>, given: Given<'a>) -> Use<'a> {
        let every = self.c.every_of(&sig);
        let mut call = Use {
            on: Some(on),
            values: vec![None; sig.sig.params.len()],
            types: sig.sig.params.iter().map(|p| p.ty).collect(),
            type_args: Vec::new(),
            sig,
            every,
            given,
            own: Vec::new(),
            universal: Vec::new(),
            handlers: Vec::new(),
            guarded: Vec::new(),
            commands: Commanded::default(),
            templates: Vec::new(),
            rules: Vec::new(),
            is_wrong: false,
        };
        let mut names: Map<Symbol, Span> = Map::default();
        let mut events: Map<Symbol, Span> = Map::default();
        for (i, arg) in given.args.iter().enumerate() {
            match &arg.kind {
                ArgKind::Value { name, mode, value } => {
                    self.raw_in_branches(value);
                    let mode = if *mode == ArgMode::Lent {
                        let sign = self.sign(arg.span, value.span);
                        let message = "`&` lends a place to a function with a `mutating` parameter, and this isn't one";
                        self.report(
                            Diagnostic::error("lend.needless", sign, message)
                                .note("`bind` connects a property of a component to a state")
                                .fix(mosaic_base::FixStatus::Certain, "remove `&`", sign, ""),
                        );
                        ArgMode::Plain
                    } else {
                        *mode
                    };
                    let marks = self.c.diagnostics.len();
                    let Some(name) = self.argument_name(&mut call, *name, value, i, arg.span)
                    else {
                        call.is_wrong = true;
                        let end = self.c.diagnostics.len();
                        self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                        self.other_than_a_value(value, marks, end);
                        continue;
                    };
                    let own = call.sig.prop(name.name);
                    let is_universal = own.is_none();
                    let Some(prop) = own.or_else(|| call.every.prop(name.name)) else {
                        call.is_wrong = true;
                        if let Some(handler) = mosaic_syntax::handler_like_property(name, value) {
                            self.report(handler);
                            // It runs when the event happens, so it may have effects.
                            let quiet = std::mem::replace(&mut self.quiet, true);
                            self.code(|b| b.quietly_expr(value));
                            self.quiet = quiet;
                            continue;
                        }
                        if self.meant_as_use(&call, name, value, arg.span) {
                            continue;
                        }
                        let is_event = call.sig.event(name.name).is_some()
                            || call.every.event(name.name).is_some();
                        // It is meant to run when the event happens, so it may have effects.
                        let quiet = self.quiet;
                        self.quiet |= is_event;
                        self.code(|b| match is_event {
                            true => b.quietly_expr(value),
                            false => b.expr(value, Some(TypeTable::ERROR)),
                        });
                        self.quiet = quiet;
                        if name.name != Symbol::EMPTY {
                            self.unknown_property(&call.sig.clone(), name, given.args);
                        }
                        continue;
                    };
                    let of = if is_universal { &call.every } else { &call.sig };
                    if arg.span.start == name.span.start && arg.span != value.span {
                        self.c.index.refer(name.span, of.prop_defs[prop]);
                    } else {
                        self.c
                            .index
                            .argument(value.span, false, &of.sig.params[prop]);
                    }
                    if let Some(first) = names.insert(name.name, arg.span) {
                        self.given_twice(name.name, arg.span, first);
                        self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                        continue;
                    }
                    let value = Value {
                        prop,
                        name: name.name,
                        mode,
                        value,
                    };
                    if is_universal {
                        call.universal.push(value);
                    } else {
                        call.own.push(value);
                    }
                }
                ArgKind::On(handler) => {
                    let name = handler.event;
                    let own = call.sig.event(name.name).map(EventOf::Own);
                    let event = own.or_else(|| call.every.event(name.name).map(EventOf::Every));
                    let Some(event) = event else {
                        call.is_wrong = true;
                        self.unknown_event(&call, handler);
                        self.quietly_handler(handler);
                        continue;
                    };
                    self.c.index.refer(name.span, call.event(event).def);
                    if matches!(event, EventOf::Every(_)) && goes_on(name.name) {
                        self.one_of_several(&mut call, event, handler);
                        events.entry(name.name).or_insert(name.span);
                        continue;
                    }
                    if is_drop(&call, event) {
                        call.handlers.push(Handled {
                            event,
                            ast: handler,
                        });
                        events.entry(name.name).or_insert(name.span);
                        continue;
                    }
                    self.c.no_types_here(handler);
                    self.c.guard_of_other(handler);
                    if let Some(first) = events.insert(name.name, name.span) {
                        self.report(
                            Diagnostic::error(
                                "event.duplicate",
                                name.span,
                                format!("`{}` has a handler already", name.name),
                            )
                            .label(first, "the first one is here")
                            .note("one handler can do both, one after the other"),
                        );
                        continue;
                    }
                    call.handlers.push(Handled {
                        event,
                        ast: handler,
                    });
                }
                ArgKind::Use(template) => call.templates.push(template),
                ArgKind::When(cond, styles) => call.rules.push((cond, styles)),
            }
        }
        if let Some(children) = given.children
            && let Some(first) = names.get(&Symbol::new("children"))
        {
            let brace = Span::new(
                children.span.file,
                children.span.start,
                children.span.start + 1,
            );
            self.given_twice(Symbol::new("children"), brace, *first);
        }
        self.view_here(&call.sig, &call.every, given, &names, &events);
        self.addresses(&call);
        call
    }

    /// One of the handlers for `key` or `wheel`: any number with a condition, and then one without.
    fn one_of_several(&mut self, call: &mut Use<'a>, event: EventOf, ast: &'a ast::Handler) {
        let handled = call.handlers.iter_mut().find(|h| h.event == event);
        match handled {
            Some(first) if first.ast.guard.is_none() => {
                let diagnostic = match ast.guard {
                    Some(_) => Checker::never_asked("event.duplicate", ast, first.ast),
                    None => Diagnostic::error(
                        "event.duplicate",
                        ast.event.span,
                        format!("`{}` has a handler already", ast.event.name),
                    )
                    .label(first.ast.event.span, "the first one is here")
                    .note("one handler can do both, one after the other"),
                };
                self.report(diagnostic);
                return;
            }
            Some(first) if ast.guard.is_none() => first.ast = ast,
            Some(_) => {}
            None => call.handlers.push(Handled { event, ast }),
        }
        if ast.guard.is_some() {
            call.guarded.push(ast);
        }
    }

    /// Looks at what is written for an `href`, and for where a `Redirect` of the library leads.
    fn addresses(&mut self, call: &Use<'a>) {
        let is_redirect = call.on.is_some_and(|id| {
            let other = &self.c.others[id];
            self.c.index.definitions[other.def].name == "Redirect"
                && self.c.modules[other.module].is_std
        });
        for arg in call.own.iter().chain(&call.universal) {
            if arg.name == "href" {
                self.address(arg.value, Leads::Anywhere);
            } else if is_redirect && arg.name == "to" {
                self.address(arg.value, Leads::Inside);
            }
        }
    }

    /// `align .center` without the `:`, and `use Big, Loud`: what stands there isn't a value in a wrong place. `marks` is
    /// where the messages about its place start, and `end` where those about itself do.
    fn other_than_a_value(&mut self, value: &ast::Expr, marks: usize, end: usize) {
        let is_no_value = |d: &Diagnostic| {
            matches!(d.code, "name.unknown" | "name.not_a_value")
                && d.span.start == value.span.start
        };
        let own = self.c.diagnostics[end..].iter().position(is_no_value);
        let (Some(own), true) = (own, end > marks) else {
            return;
        };
        if self.names_template(value) {
            let at = value.span.at_start();
            let title = format!("write `use {}`", self.c.text(value.span));
            let diagnostic = &mut self.c.diagnostics[end + own];
            *diagnostic = (diagnostic.clone()).fix(FixStatus::Certain, title, at, "use ");
        }
        if self.c.diagnostics[end - 1].code == "call.order" {
            self.c.diagnostics.remove(end - 1);
        }
    }

    /// Whether a value is the name of a template, or a call of one.
    fn names_template(&self, value: &ast::Expr) -> bool {
        let of = match &value.kind {
            ast::ExprKind::Call(call) => &call.callee,
            _ => value,
        };
        let ast::ExprKind::Name(of) = of.kind else {
            return false;
        };
        let entry = self.c.modules[self.env.module].names.get(&of).copied();
        entry.is_some_and(|entry| match entry.def {
            Def::Other(id) => matches!(self.c.others[id].item.kind, ast::ItemKind::Template(_)),
            _ => false,
        })
    }

    /// The name of an argument. The first one can do without, and then it is for the first property.
    fn argument_name(
        &mut self,
        call: &mut Use<'a>,
        name: Option<Ident>,
        value: &'a ast::Expr,
        place: usize,
        span: Span,
    ) -> Option<Ident> {
        if name.is_some() {
            return name;
        }
        let params = &call.sig.sig.params;
        if place == 0
            && let Some(first) = params.first()
        {
            let first = first.name;
            return Some(Ident {
                name: self.for_another(call, first, value).unwrap_or(first),
                span: value.span,
            });
        }
        // One message is enough for all of them, with all names.
        let is_wrong = |(i, arg): &(usize, &ast::Arg)| {
            matches!(arg.kind, ArgKind::Value { name: None, .. }) && (*i > 0 || params.is_empty())
        };
        let mut all = call.given.args.iter().enumerate().filter(is_wrong);
        if all.clone().next().is_some_and(|(first, _)| first < place) {
            return None;
        }
        let of = call.sig.sig.name;
        let has_named = call.given.args[..place]
            .iter()
            .any(|a| !matches!(a.kind, ArgKind::Value { name: None, .. }));
        let is_gesture = matches!(call.sig.target, ViewTarget::Gesture(_));
        let mut diagnostic = if params.is_empty() && is_gesture {
            Diagnostic::error(
                "component.unknown_argument",
                span,
                format!("the gesture `{of}` takes no values"),
            )
        } else if params.is_empty() {
            Diagnostic::error(
                "component.unknown_argument",
                span,
                format!("`{of}` has no properties of its own, so every argument needs a name"),
            )
        } else if has_named {
            Diagnostic::error(
                "call.order",
                span,
                "an argument without a name can only be the first one",
            )
        } else {
            Diagnostic::error(
                "component.unknown_argument",
                span,
                format!("only the first property of `{of}` can be given without its name"),
            )
        };
        let given = |name: Symbol| {
            call.given.args.iter().enumerate().any(|(i, a)| {
                matches!(&a.kind, ArgKind::Value { name: n, .. }
                    if n.map_or(i == 0 && params[0].name == name, |n| n.name == name))
            })
        };
        let free = params.iter().filter(|p| !given(p.name));
        let needed = free.clone().filter(|p| !p.has_default);
        let free = needed.chain(free.filter(|p| p.has_default));
        let is_missing = all.any(|(_, arg)| {
            matches!(&arg.kind, ArgKind::Value { value, .. } if matches!(value.kind, ast::ExprKind::Error))
        });
        if !is_missing {
            let all = call.given.args.iter().enumerate().filter(is_wrong);
            let named = all.zip(free).map(|((_, arg), p)| (arg.span, p.name));
            diagnostic = name_them(diagnostic, FixStatus::Likely, &named.collect::<Vec<_>>());
        }
        self.report(diagnostic);
        None
    }

    /// The property that the first argument is meant for, if it has no name and isn't for the `first` one: in
    /// `Progress(40%, label: "Bread")`, `label` has its value already.
    fn for_another(
        &mut self,
        call: &Use<'a>,
        first: Symbol,
        value: &'a ast::Expr,
    ) -> Option<Symbol> {
        let names = call.given.args.iter().filter_map(|arg| match &arg.kind {
            ArgKind::Value { name, .. } => *name,
            _ => None,
        });
        let names: Vec<Symbol> = names.map(|name| name.name).collect();
        let params = &call.sig.sig.params;
        let is_free =
            |p: &&ParamSig| p.name != "children" && p.name != first && !names.contains(&p.name);
        let mut free = params.iter().filter(is_free);
        // Without the other name, a number is all that surely isn't meant for a text.
        let is_given = names.contains(&first);
        if !is_given && !matches!(value.kind, ast::ExprKind::Number(_))
            || free.clone().next().is_none()
        {
            return None;
        }
        let ty = self.code(|b| b.quietly_expr(value)).expr.ty;
        if self.c.has_error(ty) {
            return None;
        }
        let wanted = params.iter().find(|p| p.name == first).map(|p| p.ty)?;
        if !is_given && (wanted != TypeTable::STR || self.fits(ty, wanted)) {
            return None;
        }
        let mut fitting: Vec<(bool, Symbol)> = Vec::new();
        for param in free.by_ref() {
            if self.fits(ty, param.ty) {
                fitting.push((param.has_default, param.name));
            }
        }
        // One that is needed is meant more likely than one that has a value anyway.
        let needed = fitting.iter().filter(|(has_default, _)| !has_default);
        let needed: Vec<Symbol> = needed.map(|(_, name)| *name).collect();
        let meant = match (&needed[..], &fitting[..]) {
            ([one], _) => *one,
            ([], [(_, one)]) if is_given => *one,
            _ => return None,
        };
        let of = call.sig.sig.name;
        self.report(
            Diagnostic::error(
                "component.unknown_argument",
                value.span,
                format!("only `{first}` of `{of}` can be given without its name"),
            )
            .fix(
                FixStatus::Certain,
                format!("name it `{meant}`"),
                value.span.at_start(),
                format!("{meant}: "),
            ),
        );
        Some(meant)
    }

    /// Reports `template: Loud`, which is written `use Loud`.
    fn meant_as_use(
        &mut self,
        call: &Use<'a>,
        name: Ident,
        value: &ast::Expr,
        whole: Span,
    ) -> bool {
        const WORDS: [&str; 7] = [
            "use",
            "template",
            "style",
            "variant",
            "look",
            "class",
            "class_name",
        ];
        let of = match &value.kind {
            ast::ExprKind::Call(call) => &call.callee,
            _ => value,
        };
        let ast::ExprKind::Name(of) = of.kind else {
            return false;
        };
        if !self.names_template(value) || !WORDS.contains(&name.name.as_str()) {
            return false;
        }
        // It is known, so that nothing says that it is never used.
        self.c.lookup(self.env.module, of);
        let new = format!("use {}", self.c.text(value.span));
        let diagnostic = Diagnostic::error(
            "component.unknown_argument",
            name.span,
            format!("`{}` has no property `{}`", call.sig.sig.name, name.name),
        );
        self.report(diagnostic.fix(FixStatus::Certain, format!("write `{new}`"), whole, new));
        true
    }

    fn given_twice(&mut self, name: Symbol, at: Span, first: Span) {
        let mut diagnostic = Diagnostic::error(
            "component.duplicate_argument",
            at,
            format!("`{name}` is given twice"),
        )
        .label(first, "the first time here");
        if name == "children" {
            diagnostic = diagnostic.note("what stands in the braces is the argument `children`");
        }
        self.report(diagnostic);
    }

    /// Reports the name of an argument that nothing here takes. `args` are all arguments, if it is one.
    pub(super) fn unknown_property(&mut self, sig: &ViewSig, name: Ident, args: &[ast::Arg]) {
        if let ViewTarget::Gesture(_) = sig.target {
            self.unknown_parameter(sig, name, args);
            return;
        }
        if sig.shows() == ViewKind::Thing {
            self.not_on_thing(sig, name, args);
            return;
        }
        let of = sig.sig.name;
        let text = name.name.as_str();
        let every = self.c.every_of(sig);
        let mut diagnostic = Diagnostic::error(
            match self.is_template() {
                true => "template.property",
                false => "component.unknown_argument",
            },
            name.span,
            format!("`{of}` has no property `{text}`"),
        );
        let has = |name: &str| {
            let name = Symbol::new(name);
            (sig.prop(name).is_some() || every.prop(name).is_some()) && !is_given(sig, args, name)
        };
        // An event with this name, or one that is written like a property elsewhere.
        if sig.event(name.name).is_some() || every.event(name.name).is_some() {
            diagnostic = diagnostic.note(format!(
                "`{text}` is an event, which is handled with `on {text} => …`"
            ));
            diagnostic.fixes.extend(self.as_handler(name, args));
            self.report(diagnostic);
            return;
        }
        if let ViewTarget::Comp(comp) = sig.target
            && let Some(member) = self.c.comps[comp].members.get(&name.name)
            && matches!(member.kind, InstanceKind::Cell(_, Change::Assigned))
        {
            let place = self.c.index.definitions[member.def].span;
            self.report(diagnostic.label(place, "declared here").note(format!(
                "`{text}` is a `state`, which belongs to `{of}` alone; a `property` gets its value from outside"
            )));
            return;
        }
        let free = |params: &'_ [ParamSig]| -> Vec<&'static str> {
            let names = params.iter().map(|p| p.name);
            let names = names.filter(|n| !is_given(sig, args, *n));
            names.map(Symbol::as_str).collect()
        };
        let (free, known) = (free(&sig.sig.params), free(&every.sig.params));
        let free = free.into_iter();
        // Elsewhere, `align` is for the lines of a text, too.
        if text == "align" && matches!(of.as_str(), "Text" | "Heading") && has("text_align") {
            self.report(diagnostic.fix(
                FixStatus::Likely,
                "use `text_align`",
                name.span,
                "text_align",
            ));
            return;
        }
        // What is close to a property of the component itself is meant more likely than what the name says elsewhere.
        let close = similar(text, free.clone());
        if close.is_none()
            && text == "weight"
            && let Some(diagnostic) = self.weight(&diagnostic, sig, name, args)
        {
            self.report(diagnostic);
            return;
        }
        // `selection` is the `value` of a `Select`. A `Text` has none, and in a `NumberField` with a `value` it isn't meant.
        let is_about_another = |write: &str, hint: &str| {
            let Some((property, _)) = write.split_once(": bind ") else {
                return false;
            };
            let property = Symbol::new(property);
            every.prop(property).is_none()
                || (hint.starts_with("`bind`") && is_given(sig, args, property))
        };
        let elsewhere = foreign_where(text, Place::Argument, has);
        // What has a meaning elsewhere isn't a typing mistake.
        let is_word = elsewhere.is_some();
        if close.is_none()
            && let Some(found) = elsewhere
        {
            if is_about_another(found.write, found.hint) {
                self.report(diagnostic.note(what_it_has(sig)));
                return;
            }
            // What it is called in other components says nothing about this one.
            let may_have = |name: &str| {
                let is_name = name.chars().all(|c| c.is_alphanumeric() || c == '_');
                let name = Symbol::new(name);
                !is_name || sig.prop(name).is_some() || every.prop(name).is_some()
            };
            if let Some(status) = found.fix
                && has(found.write)
            {
                // Of two that are the same here, one is meant.
                let status = match mean(args, found.write) {
                    0 | 1 => status,
                    _ => FixStatus::Likely,
                };
                diagnostic = diagnostic.fix(
                    status,
                    format!("use `{}`", found.write),
                    name.span,
                    found.write,
                );
            } else if !found.write.is_empty() && may_have(found.write) {
                diagnostic = diagnostic.note(format!("here it is written as `{}`", found.write));
            } else if found.hint.is_empty() {
                diagnostic = diagnostic.note(what_it_has(sig));
            }
            if found.hint == SHOWN {
                diagnostic = diagnostic.note(self.only_sometimes(sig, name, args));
            } else if !found.hint.is_empty() {
                diagnostic = diagnostic.note(found.hint);
            }
            self.report(diagnostic);
            return;
        }
        if let Some(better) = close.or_else(|| match is_word {
            true => None,
            false => similar(text, free.chain(known)),
        }) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else {
            diagnostic = diagnostic.note(what_it_has(sig));
        }
        self.report(diagnostic);
    }

    /// `click: () => save()` as `on click => save()`.
    fn as_handler(&self, name: Ident, args: &[ast::Arg]) -> Option<Fix> {
        let value = args.iter().find_map(|arg| match &arg.kind {
            ArgKind::Value {
                name: Some(n),
                value,
                ..
            } if n.span == name.span => Some(value),
            _ => None,
        })?;
        let ast::ExprKind::Lambda(lambda) = &value.kind else {
            return None;
        };
        if lambda.params.iter().any(|p| p.ty.is_some()) {
            return None;
        }
        let params: Vec<&str> = lambda.params.iter().map(|p| p.name.name.as_str()).collect();
        let params = params.join(", ");
        // An assignment is a block too, without braces.
        let arrow = match self.c.text(lambda.body.span).starts_with('{') {
            true => "",
            false => "=> ",
        };
        let (status, new) = match params.is_empty() {
            true => (FixStatus::Certain, format!("on {} {arrow}", name.name)),
            false => (
                FixStatus::Likely,
                format!("on {}({params}) {arrow}", name.name),
            ),
        };
        let edits = vec![Edit {
            span: Span::new(name.span.file, name.span.start, lambda.body.span.start),
            text: new,
        }];
        Some(Fix {
            status,
            title: "handle the event".into(),
            edits,
        })
    }

    /// `Text("a", weight: .bold)`, which is a part of the font. In a layout, it is a share of the space.
    fn weight(
        &self,
        diagnostic: &Diagnostic,
        sig: &ViewSig,
        name: Ident,
        args: &[ast::Arg],
    ) -> Option<Diagnostic> {
        let is_text = matches!(
            sig.target,
            ViewTarget::Node(NodeKind::Text | NodeKind::TextInput)
        );
        let named = |wanted: &dyn Fn(Ident) -> bool| {
            args.iter().find_map(|arg| match &arg.kind {
                ArgKind::Value {
                    name: Some(n),
                    value,
                    ..
                } if wanted(*n) => Some((arg.span, self.c.text(value.span))),
                _ => None,
            })
        };
        let weight = named(&|n| n.span == name.span);
        let made = weight.and_then(|(_, text)| {
            let number = text.parse::<u32>().ok().filter(|n| (100..=900).contains(n));
            match number {
                Some(n) => Some(format!("with(weight: {n})")),
                None => ["bold", "semibold", "medium"]
                    .into_iter()
                    .find(|known| text.strip_prefix('.') == Some(known))
                    .map(str::to_owned),
            }
        });
        if !is_text && made.is_none() {
            return None;
        }
        let font = named(&|n| n.name == "font");
        // `font: bold` and `font: "Inter"` aren't fonts.
        let base = font.map(|(_, text)| text);
        let base = base.filter(|text| text.contains('.') && !text.contains('"'));
        let base = base.unwrap_or("font.body");
        let shown = format!("font: {base}.{}", made.as_deref().unwrap_or("bold"));
        let diagnostic = diagnostic
            .clone()
            .note(format!("it is a part of the font: `{shown}`"));
        Some(match (weight, made, font) {
            (Some((at, _)), Some(_), None) => {
                diagnostic.fix(FixStatus::Likely, format!("write `{shown}`"), at, shown)
            }
            _ => diagnostic,
        })
    }

    /// How to do what `Dialog(open: is_open)` means.
    fn only_sometimes(&self, sig: &ViewSig, name: Ident, args: &[ast::Arg]) -> String {
        let value = args.iter().find_map(|arg| match &arg.kind {
            ArgKind::Value {
                name: Some(n),
                value,
                ..
            } if n.span == name.span => Some(value),
            _ => None,
        });
        let state = value.filter(|value| is_path(value));
        let state = state.map(|value| self.c.text(value.span));
        let cond = value.map(|value| self.c.text(value.span));
        let cond = cond.filter(|text| text.len() < 40 && !text.contains(['\n', '`']));
        let of = sig.sig.name;
        let closes = sig.event("close".into()).is_some();
        let shown = state.or(cond).unwrap_or("is_open");
        let rest = match closes {
            true if state.is_some() => format!("{of}(…, on close => {shown} = false)"),
            true => format!("{of}(…, on close => …)"),
            false => format!("{of}(…)"),
        };
        format!("show a view only sometimes with `if`: `if {shown} {{ {rest} }}`")
    }

    fn unknown_event(&mut self, call: &Use<'a>, handler: &'a ast::Handler) {
        let name = handler.event;
        if name.name == Symbol::EMPTY {
            return;
        }
        if let ViewTarget::Gesture(_) = call.sig.target {
            self.unknown_event_of_gesture(call, name);
            return;
        }
        if call.sig.shows() == ViewKind::Thing {
            self.no_event_of_thing(&call.sig, name);
            return;
        }
        let text = name.name.as_str();
        let (sig, args) = (&*call.sig, call.given.args);
        let free = |events: &'_ [EventSig]| -> Vec<&'static str> {
            let names = events.iter().map(|e| e.sig.name);
            let names = names.filter(|n| !is_given(sig, args, *n));
            names.map(Symbol::as_str).collect()
        };
        let own = call.sig.events.iter().map(|e| e.sig.name.as_str());
        let (free, every) = (free(&call.sig.events), free(&call.every.events));
        let free = free.into_iter();
        let mut diagnostic = Diagnostic::error(
            "event.unknown",
            name.span,
            match call.sig.target {
                ViewTarget::Gesture(_) => {
                    format!("the gesture `{}` has no event `{text}`", call.sig.sig.name)
                }
                _ => format!(
                    "neither `{}` nor views in general have an event `{text}`",
                    call.sig.sig.name
                ),
            },
        );
        let has = |name: &str| {
            let name = Symbol::new(name);
            let is_known = call.sig.event(name).is_some() || call.every.event(name).is_some();
            is_known && !is_given(sig, args, name)
        };
        let close = similar(text, free.clone());
        // `enter` is a key in a field, and the pointer elsewhere.
        let named = foreign(text, Place::Event);
        let here = named.filter(|found| found.fix.is_none() || has(found.write));
        // What only other components have says nothing about this one.
        let is_elsewhere = |write: &str| {
            let name = Symbol::new(write.split('(').next().unwrap_or(write));
            !write.is_empty() && call.sig.event(name).is_none() && call.every.event(name).is_none()
        };
        let found = here
            .or_else(|| foreign(&format!("mouse_{text}"), Place::Event))
            .or(named)
            .filter(|found| !found.hint.is_empty() || !is_elsewhere(found.write));
        if close.is_none()
            && let Some(found) = found
        {
            if let Some(status) = found.fix
                && has(found.write)
            {
                // Of two that are the same here, one is meant.
                let status = match mean(args, found.write) {
                    0 | 1 => status,
                    _ => FixStatus::Likely,
                };
                diagnostic = diagnostic.fix(
                    status,
                    format!("use `{}`", found.write),
                    name.span,
                    found.write,
                );
            } else if !found.write.is_empty() && !is_elsewhere(found.write) {
                diagnostic = diagnostic.note(format!("here it is written as `{}`", found.write));
            }
            if !found.hint.is_empty() {
                diagnostic = diagnostic.note(found.hint);
            }
        } else if let Some(better) = close.or_else(|| similar(text, free.chain(every))) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if matches!(call.sig.target, ViewTarget::Gesture(_)) {
            if !call.sig.events.is_empty() {
                diagnostic = diagnostic.note(format!("it has {}", list_of_names(own)));
            }
        } else if call.sig.events.is_empty() {
            diagnostic = diagnostic.note(
                "every view has `click`, `hover`, `key` and the other events of the pointer and the keyboard",
            );
        } else {
            let own: Vec<String> = own.map(|n| format!("`{n}`")).collect();
            diagnostic = diagnostic.note(format!(
                "it has {}, and those of every view, such as `click` and `key`",
                own.join(", ")
            ));
        }
        self.report(diagnostic);
    }

    /// Reports a call of `View`, which only says what other views take.
    pub(super) fn not_shown(&mut self, sig: &ViewSig, given: Given<'a>) {
        debug_assert_eq!(sig.target, ViewTarget::Every);
        self.report(
            Diagnostic::error(
                "name.not_a_value",
                given.name,
                "`View` is the type of all views, and can't be shown itself",
            )
            .fix(
                FixStatus::Likely,
                "put the views into a `Column`",
                given.name,
                "Column",
            ),
        );
    }
}

/// How many arguments and handlers have names from elsewhere that are written as `name` here.
fn mean(args: &[ast::Arg], name: &str) -> usize {
    let foreign = args.iter().filter_map(|arg| match &arg.kind {
        ArgKind::Value { name, .. } => foreign(name.as_ref()?.name.as_str(), Place::Argument),
        ArgKind::On(handler) => foreign(handler.event.name.as_str(), Place::Event),
        _ => None,
    });
    foreign.filter(|found| found.write == name).count()
}

/// Whether an argument or handler with this name is among the arguments.
pub(super) fn is_given(sig: &ViewSig, args: &[ast::Arg], name: Symbol) -> bool {
    let first = sig.sig.params.first().map(|p| p.name);
    args.iter().enumerate().any(|(i, arg)| match &arg.kind {
        ArgKind::Value { name: None, .. } => i == 0 && first == Some(name),
        ArgKind::Value { name: given, .. } => given.is_some_and(|n| n.name == name),
        ArgKind::On(handler) => handler.event.name == name,
        _ => false,
    })
}

/// What can be given to a component, for a message about something else.
fn what_it_has(sig: &ViewSig) -> String {
    let own = sig.sig.params.iter().map(|p| format!("`{}`", p.name));
    let own = own.collect::<Vec<_>>().join(", ");
    match (matches!(sig.target, ViewTarget::Gesture(_)), &own[..]) {
        (true, "") => "it has none".into(),
        (true, own) => format!("it has {own}"),
        (_, "") => {
            "it takes the arguments that every view has, such as `width`, `pad` and `label`".into()
        }
        (_, own) => format!(
            "it has {own}, and the arguments that every view takes, such as `width` and `pad`"
        ),
    }
}
