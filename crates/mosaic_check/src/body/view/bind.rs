//! `bind`: a property that gets its value from a place, and stores there what comes back.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, CellKind, Expr, ExprKind, Stmt, StmtKind, TyId, TypeTable};
use mosaic_syntax::ast;

use super::super::members::Object;
use super::super::names::Root;
use super::super::{Body, place};
use super::args::{EventOf, Handled, Use, Value};
use crate::comps::{Change, InstanceKind};
use crate::effects::EffectKind;

/// A property that is bound.
pub(super) struct Bound<'a> {
    /// The event that reports its changes.
    pub event: EventOf,
    pub target: &'a ast::Expr,
    into: Goal,
    /// The word `bind` with the target.
    pub span: Span,
}

/// Where changes go.
#[derive(Clone, Copy, Debug)]
enum Goal {
    /// A state, or a part of one.
    State,
    /// To the parent, through this event of the component around.
    Event(u32, TyId),
}

/// The name of an argument whose value starts at a place.
fn name_before(text: &str, value: Span, name: Symbol) -> Option<Span> {
    let before = text[..value.start as usize].trim_end().strip_suffix(':')?;
    let before = before.trim_end();
    let start = before.strip_suffix(name.as_str())?.len();
    Some(Span::new(value.file, start as u32, before.len() as u32))
}

/// The event that reports changes of a property: `name_change`, or `change` if it only brings this property.
fn reports(events: &[(Symbol, Vec<Symbol>)], prop: Symbol) -> Option<usize> {
    let own = format!("{prop}_change");
    if let Some(found) = events.iter().position(|(name, _)| *name == *own) {
        return Some(found).filter(|i| events[*i].1.len() == 1);
    }
    let is_it = |(name, params): &(Symbol, Vec<Symbol>)| *name == "change" && params[..] == [prop];
    events.iter().position(is_it)
}

impl<'a> Use<'a> {
    /// A property that must have a value and has none, although an event says how it changes: `value` of a `Checkbox`.
    pub fn unbound(&self) -> Option<Unbound> {
        let events = self.events();
        let params = self.sig.sig.params.iter().enumerate();
        let mut missing =
            params.filter(|(i, p)| !p.has_default && self.own.iter().all(|v| v.prop != *i));
        missing.find_map(|(_, param)| {
            let event = reports(&events, param.name)?;
            let is_handled = |h: &Handled| h.event == EventOf::Own(event);
            let is_open = !self.sig.events[event].optional && !self.handlers.iter().any(is_handled);
            is_open.then_some(Unbound {
                name: param.name,
                event,
            })
        })
    }
}

/// See [`Use::unbound`].
#[derive(Clone, Copy)]
pub(super) struct Unbound {
    /// The property.
    pub name: Symbol,
    /// The place of the event, which nothing handles.
    pub event: usize,
}

impl<'a> Body<'_, 'a> {
    /// Checks both sides of a `bind`.
    pub(super) fn bound(&mut self, call: &Use<'a>, of: &Value<'a>, own: bool) -> Option<Bound<'a>> {
        let span = self.bind_word(of.value.span).to(of.value.span);
        let event = reports(&call.events(), of.name).filter(|_| own);
        let Some(event) = event else {
            self.not_bindable(call, of, own);
            return None;
        };
        if self.is_part_of_property(call, of, event) {
            return None;
        }
        let into = self.bind_target(of.value)?;
        Some(Bound {
            event: EventOf::Own(event),
            target: of.value,
            into,
            span,
        })
    }

    /// Reports `value: bind page.title`, where `page` is a property. Its event brings a whole `page`, so a handler makes one:
    /// `value: page.title, on change(v) => page_change(page.with(title: v))`.
    fn is_part_of_property(&mut self, call: &Use<'a>, of: &Value<'a>, event: usize) -> bool {
        let (root, found, true) = self.bind_root(of.value) else {
            return false;
        };
        let Root::Instance(member) = found else {
            return false;
        };
        let InstanceKind::Cell(cell, Change::Property) = member.kind else {
            return false;
        };
        let Some(own) = self.event_of_property(cell) else {
            return false;
        };
        let (comp, _) = self.here();
        let own = self.c.program.comps[comp].events[own].name;
        let name = self.c.text(root.span);
        let diagnostic = self
            .not_bound(
                of.value,
                format!("this is a part of the property `{name}`, which only the parent changes"),
            )
            .note(format!(
                "`{own}` tells the parent about a whole new `{name}`"
            ));
        let sig = &call.sig.events[event].sig;
        let change = sig.name;
        let is_handled = |h: &super::args::Handled| call.event(h.event).sig.name == change;
        let whole = match call.handlers.iter().any(is_handled) {
            true => None,
            false => self.with_part(of.value, "v"),
        };
        let word = self.bind_word(of.value.span);
        self.report(match whole {
            Some(whole) => {
                let handler = format!("on {change}(v) => {own}({whole})");
                diagnostic.fix_edits(
                    FixStatus::Likely,
                    format!("tell the parent: `{handler}`"),
                    vec![
                        Edit {
                            span: Span::new(word.file, word.start, of.value.span.start),
                            text: String::new(),
                        },
                        Edit {
                            span: of.value.span.at_end(),
                            text: format!(", {handler}"),
                        },
                    ],
                )
            }
            None => diagnostic.note(format!(
                "pass the value, and make the new `{name}` in a handler of `{change}`"
            )),
        });
        true
    }

    /// `page.with(title: v)` for `page.title`, if each step on the way is a field.
    fn with_part(&self, place: &ast::Expr, value: &str) -> Option<String> {
        match &place.kind {
            ast::ExprKind::Paren(inner) => self.with_part(inner, value),
            ast::ExprKind::Name(_) => Some(value.to_owned()),
            ast::ExprKind::Member {
                object,
                name,
                optional: false,
            } => {
                let object_text = self.c.text(object.span);
                self.with_part(
                    object,
                    &format!("{object_text}.with({}: {value})", name.name),
                )
            }
            _ => None,
        }
    }

    /// The word `bind` before a value.
    fn bind_word(&self, value: Span) -> Span {
        let text = &self.c.project.sources.file(value.file).text;
        let before = text[..value.start as usize].trim_end();
        match before.strip_suffix("bind") {
            Some(before) => {
                let start = before.len() as u32;
                Span::new(value.file, start, start + 4)
            }
            None => value.at_start(),
        }
    }

    /// The property that a `bind` is for, if it stands at another one: `checked: bind done` or only `bind done` for
    /// `value: bind done`. With the change that puts it there.
    fn meant_to_bind(&self, call: &Use<'a>, of: &Value<'a>, own: bool) -> Option<(Symbol, Edit)> {
        let meant = call.unbound()?.name;
        let first: String = self.needed_texts(call, of, meant).collect();
        let word = self.bind_word(of.value.span);
        let text = &self.c.project.sources.file(word.file).text;
        let edit = match name_before(text, word, of.name) {
            Some(span) if !own => Edit {
                span,
                text: format!("{first}{meant}"),
            },
            None if own => Edit {
                span: word.at_start(),
                text: format!("{first}{meant}: "),
            },
            _ => return None,
        };
        Some((meant, edit))
    }

    /// `label: "…", ` for each text that a component needs, and that isn't given either when `of` is for `meant`.
    fn needed_texts(
        &self,
        call: &Use<'a>,
        of: &Value<'a>,
        meant: Symbol,
    ) -> impl Iterator<Item = String> {
        let is_given = |name: Symbol| {
            let mut given = call.own.iter();
            given.any(|v| v.name == name && v.value.span != of.value.span)
        };
        let params = call.sig.sig.params.iter();
        let needed = params.filter(move |p| {
            !p.has_default && p.name != meant && p.ty == TypeTable::STR && !is_given(p.name)
        });
        needed.map(|p| format!("{}: \"…\", ", p.name))
    }

    /// Whether a `bind` was reported together with the property that it is for.
    pub(super) fn binds_other(&self, call: &Use<'a>) -> bool {
        let events = call.events();
        let is_bind = |v: &&Value<'a>| v.mode == ast::ArgMode::Bind;
        let mut own = call.own.iter().filter(is_bind);
        let mut other = call.universal.iter().filter(is_bind);
        own.any(|v| {
            reports(&events, v.name).is_none() && self.meant_to_bind(call, v, true).is_some()
        }) || other.any(|v| self.meant_to_bind(call, v, false).is_some())
    }

    fn not_bindable(&mut self, call: &Use<'a>, of: &Value<'a>, own: bool) {
        let word = self.bind_word(of.value.span);
        let name = of.name;
        let mut diagnostic = Diagnostic::error(
            "bind.property",
            word,
            format!(
                "`{}` never says that `{name}` has changed, so there is nothing to bind",
                call.sig.sig.name
            ),
        );
        if let Some((meant, edit)) = self.meant_to_bind(call, of, own) {
            let title = format!("bind `{meant}`");
            self.report(
                diagnostic
                    .note(format!("what it changes is its `{meant}`"))
                    .fix(FixStatus::Likely, title, edit.span, edit.text),
            );
            return;
        }
        let mut events = call.sig.events.iter();
        let brings_more = events.find(|e| {
            (e.sig.name == "change" || e.sig.name.as_str() == format!("{name}_change"))
                && e.sig.params.iter().any(|p| p.name == name)
        });
        let whole = Span::new(word.file, word.start, of.value.span.start);
        if let Some(event) = brings_more.filter(|_| own) {
            let sig = &event.sig;
            let change = sig.name;
            diagnostic = Diagnostic::error(
                "bind.property",
                word,
                format!(
                    "`{change}` brings more than a new `{name}`, so nothing can be bound to it"
                ),
            )
            .label(self.c.index.definitions[event.def].span, "declared here");
            if call
                .handlers
                .iter()
                .all(|h| call.event(h.event).sig.name != change)
            {
                let target = self.c.text(of.value.span);
                let at = sig.params.iter().position(|p| p.name == name);
                let mut params: Vec<&str> = vec!["_"; at.unwrap_or(0)];
                params.push(name.as_str());
                diagnostic = diagnostic.fix_edits(
                    FixStatus::Likely,
                    "pass the value, and store the new one in a handler",
                    vec![
                        Edit {
                            span: whole,
                            text: String::new(),
                        },
                        Edit {
                            span: of.value.span.at_end(),
                            text: format!(
                                ", on {change}({}) => {target} = {name}",
                                params.join(", ")
                            ),
                        },
                    ],
                );
            }
            self.report(diagnostic);
            return;
        }
        if own {
            diagnostic = diagnostic.note(format!(
                "a property can be bound if there is an event `{name}_change({name}: …)`, or `change({name}: …)`"
            ));
        }
        self.report(diagnostic.fix(FixStatus::Likely, "only pass the value", whole, ""));
    }

    /// The value that is given for the property whose changes an event reports.
    pub(super) fn value_of_event<'c>(
        &self,
        call: &'c Use<'a>,
        event: usize,
    ) -> Option<&'c Value<'a>> {
        let events = call.events();
        let mut plain = call.own.iter().filter(|v| v.mode == ast::ArgMode::Plain);
        plain.find(|v| reports(&events, v.name) == Some(event))
    }

    /// Whether `bind` could stand before the value of a property.
    pub(super) fn is_bindable(&mut self, call: &Use<'a>, of: &Value<'a>) -> bool {
        let (_, found, is_part) = self.bind_root(of.value);
        let Root::Instance(member) = found else {
            return false;
        };
        let can_change = match member.kind {
            InstanceKind::Cell(_, Change::Assigned) => true,
            InstanceKind::Cell(cell, Change::Property) => {
                !is_part && self.event_of_property(cell).is_some()
            }
            _ => false,
        };
        // The type must fit in both directions.
        can_change && self.type_at(of.value.span) == Some(call.types[of.prop])
    }

    /// The name at the start of a place, what it is, and whether the place is only a part of that.
    fn bind_root(&mut self, e: &'a ast::Expr) -> (&'a ast::Expr, Root, bool) {
        let mut root = e;
        let mut is_part = false;
        let found = loop {
            match &root.kind {
                ast::ExprKind::Paren(inner) => root = inner,
                ast::ExprKind::Name(name) => break self.root(*name),
                ast::ExprKind::Member {
                    object,
                    name,
                    optional: false,
                } => {
                    if let Some(found) = self.root_member(object, name.name) {
                        break found;
                    }
                    is_part = true;
                    root = object;
                }
                ast::ExprKind::Index(object, _) => {
                    is_part = true;
                    root = object;
                }
                _ => break Root::Other,
            }
        };
        (root, found, is_part)
    }

    /// Whether changes can go to a place, which is reported if they can't.
    fn bind_target(&mut self, e: &'a ast::Expr) -> Option<Goal> {
        let (root, found, is_part) = self.bind_root(e);
        let name = self.c.text(root.span);
        let is_service = matches!(found, Root::Service(_));
        let behind = self.first_optional(e);
        let diagnostic = match found {
            // It is reported when its value is looked at.
            Root::Unknown => return Some(Goal::State),
            Root::Instance(member) => match member.kind {
                InstanceKind::Cell(_, Change::Assigned) => return Some(Goal::State),
                InstanceKind::Cell(cell, Change::Property) => {
                    return self.bind_property(e, cell, is_part);
                }
                InstanceKind::Cell(_, Change::Derived) => self.not_bound(
                    e,
                    format!("`{name}` is a computed value, which can't be changed"),
                ),
                _ => self.not_bound(e, "this isn't a place that can take a new value"),
            },
            Root::Var(cell) => {
                let is_item = cell.is_some_and(|cell| {
                    let (comp, _) = self.here();
                    matches!(self.c.program.comps[comp].cells[cell].kind, CellKind::Item)
                });
                if is_item {
                    self.not_bound(e, format!("`{name}` is a copy of the item, so changes would be lost"))
                        .note("go through the list instead: `for i in 0..<items.count { … bind items[i].name … }`")
                } else {
                    self.not_bound(e, format!("`{name}` can't get a new value"))
                }
            }
            Root::Service(service) => self
                .not_bound(
                    e,
                    format!("only the service `{service}` changes its values"),
                )
                .note("pass the value, and call a function of the service in a handler"),
            Root::Other if behind.is_some() => {
                let place = self.c.text(e.span);
                self.not_bound(e, "there may be nothing before `?.`, and then nothing takes the new value")
                    .note(format!(
                        "pass a value, and store the new one in a handler: `{place} = …` does nothing if there is nothing to change"
                    ))
            }
            Root::Other => self.not_bound(e, "this isn't a place that can take a new value"),
        };
        self.report(if is_service || behind.is_some() {
            diagnostic
        } else {
            diagnostic
                .note("`bind` takes a `state` of this component, a part of one, or a property that can be bound itself")
        });
        None
    }

    fn not_bound(&self, e: &ast::Expr, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error("bind.target", e.span, message)
    }

    /// The event of the component around that reports changes of one of its properties.
    pub(in crate::body) fn event_of_property(&self, cell: CellId) -> Option<usize> {
        let (comp, _) = self.here();
        let of = &self.c.program.comps[comp];
        let events = of.events.iter();
        let events = events.map(|e| (e.name, e.params.iter().map(|p| p.0).collect()));
        reports(&events.collect::<Vec<_>>(), of.cells[cell].name)
    }

    /// `p: bind q`, where `q` is a property of the component around.
    fn bind_property(&mut self, e: &'a ast::Expr, cell: CellId, is_part: bool) -> Option<Goal> {
        let (comp, _) = self.here();
        let of = &self.c.program.comps[comp];
        let name = of.cells[cell].name;
        match self.event_of_property(cell) {
            Some(event) if !is_part => {
                let ty = of.events[event].params[0].1;
                Some(Goal::Event(event as u32, ty))
            }
            _ => {
                let diagnostic = if is_part {
                    self.not_bound(
                        e,
                        format!(
                            "this is a part of the property `{name}`, which only the parent changes"
                        ),
                    )
                    .note("the whole property can be bound, if there is an event for it")
                } else {
                    let ty = self.c.program.comps[comp].cells[cell].ty;
                    let ty = self.show(ty);
                    self.not_bound(
                        e,
                        format!("`{name}` belongs to the parent, and nothing here tells it about a change"),
                    )
                    .note(format!("declare an event for it: `event change({name}: {ty})`"))
                };
                self.report(diagnostic);
                None
            }
        }
    }

    /// Reports that a value doesn't fit in one of the directions.
    pub(super) fn wrong_bind(&mut self, at: Span, has: TyId, name: Symbol, needs: TyId) {
        let is_same = |d: &Diagnostic| d.code == "bind.type" && d.span == at;
        // If it is wrong in both directions, that is still one mistake.
        if self.c.has_error(has)
            || self.c.has_error(needs)
            || self.c.diagnostics.iter().any(is_same)
        {
            return;
        }
        let inside = self.value_inside(has).filter(|inside| *inside == needs);
        let (has, needs) = (self.show(has), self.show(needs));
        let diagnostic = Diagnostic::error(
            "bind.type",
            at,
            format!("this is a `{has}`, and `{name}` is a `{needs}`"),
        );
        if inside.is_some() {
            // `bind text` for a `History<string>`
            let title = "bind its `value`";
            self.report(diagnostic.fix(FixStatus::Likely, title, at.at_end(), ".value"));
            return;
        }
        self.report(
            diagnostic.note("a value that is bound goes both ways, so both have the same type; pass the value and handle the event to convert it"),
        );
    }

    /// Converts what an event has brought to the type that is needed. Any value can come, so there is nothing to show that it
    /// fits a condition.
    fn fitting(&mut self, value: Expr, needs: TyId, name: Symbol, at: Span) -> Option<Expr> {
        let reported = self.c.diagnostics.len();
        let has = value.ty;
        match self.try_convert(value, needs) {
            Ok(value) if self.c.diagnostics.len() == reported => Some(value),
            _ => {
                self.c.diagnostics.truncate(reported);
                self.wrong_bind(at, has, name, needs);
                None
            }
        }
    }

    /// Stores what an event has brought.
    pub(super) fn store(&mut self, bound: &Bound<'a>, ty: TyId, out: &mut Vec<Stmt>) {
        let span = bound.target.span;
        let value = self.brought(ty, span);
        if let Goal::Event(event, wanted) = bound.into {
            let (comp, _) = self.here();
            let name = self.c.program.comps[comp].events[event as usize].params[0].0;
            let Some(value) = self.fitting(value, wanted, name, span) else {
                return;
            };
            let (comp, _) = self.here();
            let name = self.c.program.comps[comp].events[event as usize].name;
            self.effect(EffectKind::Emit(name), span);
            let call = Expr::new(ExprKind::Emit(event, vec![value]), TypeTable::VOID, span);
            out.push(Stmt {
                kind: StmtKind::Expr(call),
                span,
            });
            return;
        }
        let reported = self.c.diagnostics.len();
        let read = self.expr(bound.target, None);
        // What is wrong with the target was said when its value was looked at.
        self.c.diagnostics.truncate(reported);
        let Some(place) = self.place(read, Object::Written(bound.target), place::Use::Assign)
        else {
            return;
        };
        let name = Symbol::new(self.c.text(span));
        let Some(value) = self.fitting(value, place.ty, name, span) else {
            return;
        };
        self.wrote(&place, span);
        self.assigned(&place, None);
        out.push(Stmt {
            kind: StmtKind::Assign(place, value),
            span,
        });
    }
}
