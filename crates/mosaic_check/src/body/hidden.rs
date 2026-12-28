//! Calls by a name that stands for something else than somebody meant: a member hides a function of the module, or a
//! built-in type hides a member.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{self, Ident};

use super::Body;
use super::expr::called_by_name;
use crate::collect::is_reserved;
use crate::comps::{Change, InstanceKind, InstanceName};
use crate::decl::{Def, Entry, MemberKind};
use crate::members::{Candidate, Written};
use crate::text::is_inside;

const FUNCTION: &str = "the function";

impl<'a> Body<'_, 'a> {
    /// After a call by a name: says which function the name hides, if something was wrong with the call. `marks` is where its
    /// messages start.
    pub(super) fn call_of_hidden(&mut self, call: &'a ast::Call, span: Span, marks: usize) {
        let ast::ExprKind::Name(name) = call.callee.kind else {
            return;
        };
        let name = Ident {
            name,
            span: call.callee.span,
        };
        let args = call.args.as_deref().unwrap_or(&[]);
        // Not the message about a call in an argument.
        let is_about_it = |d: &Diagnostic| {
            let is_argument = args.iter().any(|a| {
                let value = match &a.kind {
                    ast::ArgKind::Value { value, .. } => value.span,
                    _ => a.span,
                };
                d.span == value
                    || d.span == a.span
                    || d.code == "call.unknown_name" && is_inside(d.span, a.span)
            });
            d.is_error()
                && match d.code {
                    "call.arguments" | "call.unknown_name" | "call.not_callable"
                    | "type.mismatch" => {
                        is_argument
                            || d.span == name.span
                            || d.span == span
                            || Some(d.span) == call.args_span
                    }
                    "type.conversion" => d.span == name.span,
                    _ => false,
                }
        };
        let Some(found) = self.c.diagnostics[marks..].iter().position(is_about_it) else {
            return;
        };
        let diagnostic = self.c.diagnostics.remove(marks + found);
        let diagnostic = self.with_hidden(diagnostic, name);
        self.c.diagnostics.insert(marks + found, diagnostic);
    }

    /// Whether a call by name may be meant for a function that the name hides.
    pub(super) fn is_hidden_call(&mut self, e: &ast::Expr) -> bool {
        let empty = Diagnostic::error("async.task_value", e.span, "");
        called_by_name(e).is_some_and(|name| !self.with_hidden(empty, name).notes.is_empty())
    }

    /// Adds to a message about a call which function its name hides.
    pub(super) fn with_hidden(&mut self, diagnostic: Diagnostic, name: Ident) -> Diagnostic {
        if is_reserved(name.name, self.c.is_strict()) {
            return self.with_member_of_type_name(diagnostic, name);
        }
        let Some((what, of)) = self.member_named(name, Written::Alone) else {
            return diagnostic;
        };
        let module = self.env.module;
        let entry = self.c.modules[module].names.get(&name.name).copied();
        let is_own = entry.is_some();
        let entry = entry.or_else(|| self.c.known_in(module).get(&name.name).copied());
        let Some(Entry {
            def: Def::Func(_),
            import,
            ..
        }) = entry
        else {
            return diagnostic;
        };
        self.c.lookup(module, name.name);
        let name_of_it = name.name;
        let Some(import) = import else {
            let (place, which) = match is_own {
                true => ("in this module", "one of the two"),
                false => ("that every module knows", "it"),
            };
            return diagnostic.note(format!(
                "here, `{name_of_it}` is {what} of `{of}`, which hides the function {place}, so {which} needs another name"
            ));
        };
        let import = &self.c.modules[module].imports[import as usize];
        let (item, alone) = (import.item, import.alone);
        let imported = self.c.text(import.span);
        let original = imported.split(" as ").next().unwrap_or(imported).trim();
        let shown = self.c.text(item);
        let path = shown.split(".{").next().unwrap_or(shown);
        let from = path.trim_start_matches("import").trim();
        let last = from.rsplit(['.', '/']).next().unwrap_or(from);
        let import = match alone {
            true => Edit {
                span: Span::new(item.file, item.start + path.len() as u32, item.end),
                text: String::new(),
            },
            false => Edit {
                span: item.at_start(),
                text: format!("{path}\n"),
            },
        };
        let other = Edit {
            span: name.span,
            text: format!("{last}.{original}"),
        };
        diagnostic
            .note(format!(
                "here, `{name_of_it}` is {what} of `{of}`, which hides the one from `{from}`"
            ))
            .fix_edits(
                FixStatus::Likely,
                format!("call `{last}.{original}`, with `{path}`"),
                vec![import, other],
            )
    }

    /// The name in `float(2)`, if a function around has it, too.
    pub(super) fn type_name_called(&mut self, call: Span) -> Option<Ident> {
        let (name, _) = self.c.text(call).split_once('(')?;
        let end = call.start + name.len() as u32;
        let name = Ident {
            name: Symbol::new(name),
            span: Span::new(call.file, call.start, end),
        };
        if !is_reserved(name.name, self.c.is_strict()) {
            return None;
        }
        let (what, _) = self.member_named(name, Written::Dotted)?;
        (what == FUNCTION).then_some(name)
    }

    /// `image(2)` in a type that has a function `image`.
    pub(super) fn with_member_of_type_name(
        &mut self,
        diagnostic: Diagnostic,
        name: Ident,
    ) -> Diagnostic {
        let Some((FUNCTION, of)) = self.member_named(name, Written::Dotted) else {
            return diagnostic;
        };
        let name_of_it = name.name;
        diagnostic
            .note(format!(
                "`{name_of_it}` always means the built-in type, and the function of `{of}` is `self.{name_of_it}`"
            ))
            .fix(
                FixStatus::Likely,
                format!("call `self.{name_of_it}`"),
                name.span.at_start(),
                "self.",
            )
    }

    /// The member of the declaration around that has a name, and the name of the declaration: `the function`, `session`.
    fn member_named(&mut self, name: Ident, written: Written) -> Option<(&'static str, String)> {
        if let Some(comp) = self.comp() {
            let member = self.instance_name(name.name);
            let member = member.filter(|member| !self.is_kept(member))?;
            return Some((what(&member), self.c.comps[comp].name.to_string()));
        }
        let ty = self.vars[self.self_var?].ty;
        let found = match written {
            Written::Dotted => self.c.value_members(ty, name.name, &self.env),
            Written::Alone => self.c.members_alone(ty, name.name, &self.env),
        };
        let what = match found.first()? {
            Candidate::Member { id, .. } => match self.c.members[*id].kind {
                MemberKind::Field(_) => "the field",
                MemberKind::Computed(_) => "the computed value",
                _ => FUNCTION,
            },
            Candidate::Trait { .. } => FUNCTION,
            _ => return None,
        };
        Some((what, self.show(ty)))
    }
}

fn what(member: &InstanceName) -> &'static str {
    match &member.kind {
        InstanceKind::Cell(_, Change::Property) => "the property",
        InstanceKind::Cell(_, Change::Assigned) => "the state",
        InstanceKind::Cell(_, Change::Derived) => "the computed value",
        InstanceKind::Func(_) => FUNCTION,
        InstanceKind::Event(..) => "the event",
    }
}
