//! What a type has that says the same as a member it lacks, found by the names of its functions and of what they take:
//! `plus_days(3)` for `plus(days: 3)`, and `k.is(.enter)` for `k.key == .enter`.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::Ident;

use super::Body;
use crate::decl::{MemberKind, Sig};
use crate::members::{Candidate, Written};
use crate::text::list_of_names;

/// How many members a note names.
const MOST: usize = 4;

/// The label of the first argument in the text after a name, with how far its value is from there, and whether it is the only
/// argument.
fn first_label(after: &str) -> Option<(&str, usize, bool)> {
    let inside = after.strip_prefix('(')?.trim_start();
    let label = &inside[..inside.find(|c: char| !c.is_alphanumeric() && c != '_')?];
    let value = inside[label.len()..].trim_start().strip_prefix(':')?;
    let value = value.trim_start();
    let mut depth = 0;
    let end = value.find(|c| match c {
        ',' | ')' if depth == 0 => true,
        '(' | '[' | '{' => {
            depth += 1;
            false
        }
        ')' | ']' | '}' => {
            depth -= 1;
            false
        }
        // What is in a text isn't looked at.
        _ => c == '"',
    })?;
    let is_only = value[end..].starts_with(')');
    Some((label, after.len() - value.len(), is_only))
}

/// What the text after a name compares it with: whether it is `==`, the other side, and where that ends.
fn compared_with(after: &str) -> Option<(bool, &str, usize)> {
    let text = after.trim_start();
    let is_equal = text.starts_with("==");
    let other = text
        .strip_prefix("==")
        .or_else(|| text.strip_prefix("!="))?;
    let other = other.trim_start();
    let len = match other.strip_prefix('"') {
        Some(inside) => inside.find('"')? + 2,
        None => {
            let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
            other.find(|c| !is_part(c)).unwrap_or(other.len())
        }
    };
    if len == 0 || other[len..].starts_with(['(', '[']) {
        return None;
    }
    Some((is_equal, &other[..len], after.len() - other.len() + len))
}

impl Body<'_, '_> {
    /// Adds a hint to the last message, if it says that a type has no such member and nothing more.
    pub(super) fn with_other_words(&mut self, object: Span, ty: TyId, name: Ident) {
        let Some(last) = self.c.diagnostics.last() else {
            return;
        };
        let has_hint = !last.notes.is_empty() || !last.fixes.is_empty();
        if last.code != "type.unknown_member" || last.span != name.span || has_hint {
            return;
        }
        let mut diagnostic = last.clone();
        let names = self.c.member_names(ty, true, Written::Dotted, &self.env);
        let funcs: Vec<(Symbol, Arc<Sig>)> = names
            .iter()
            .filter_map(|name| Some((*name, self.function_named(ty, *name)?)))
            .collect();
        let file = name.span.file;
        let after = &self.c.project.sources.file(file).text[name.span.end as usize..];
        if let Some((label, value, is_only)) = first_label(after) {
            let whole = format!("{}_{label}", name.name);
            let found = funcs.iter().find(|(name, _)| {
                // `plus(day: 1)` for `plus_days(1)`
                name.as_str().trim_end_matches('s') == whole.trim_end_matches('s')
            });
            if let Some((found, sig)) = found.filter(|(_, sig)| is_only && sig.params.len() == 1) {
                let is_same = sig.params[0].name.as_str() == label;
                let is_ours = self.c.func_named(ty, found.as_str()).is_some();
                let status = match is_same && is_ours {
                    true => FixStatus::Certain,
                    false => FixStatus::Likely,
                };
                let head = Span::new(file, name.span.start, name.span.end + value as u32);
                let title = format!("use `{found}`");
                diagnostic = diagnostic.fix(status, title, head, format!("{found}("));
                self.replace_last(diagnostic);
                return;
            }
            let takes = funcs.iter().filter(|(_, sig)| {
                sig.params.first().is_some_and(|p| p.name.as_str() == label)
                    && sig.params[1..].iter().all(|p| p.has_default)
            });
            let takes: Vec<Symbol> = takes.map(|(name, _)| *name).take(MOST).collect();
            if !takes.is_empty() {
                let verb = if takes.len() == 1 { "takes" } else { "take" };
                let takes = list_of_names(takes.iter());
                self.replace_last(diagnostic.note(format!("{takes} {verb} `{label}`")));
                return;
            }
        }
        // A function that tests what the name stands for.
        let tests = funcs.iter().find_map(|(func, sig)| match &sig.params[..] {
            [only] if only.name == name.name && sig.ret == TypeTable::BOOL => {
                Some((*func, only.ty))
            }
            _ => None,
        });
        if let Some((func, takes)) = tests {
            let compared = compared_with(after).map(|(is, other, end)| (is, other.to_owned(), end));
            let field = self.field_with(ty, takes);
            let shown = self.show(takes);
            diagnostic = diagnostic.note(match field {
                Some(field) => format!(
                    "`{func}(…)` takes a `{}`, and `{field}` is a `{shown}`",
                    name.name
                ),
                None => format!("`{func}(…)` takes a `{}`", name.name),
            });
            let dot = self.c.dot_before(name);
            let is_plain = self.c.text(dot).trim_end() == ".";
            if let Some((is_equal, other, end)) = compared
                && is_plain
                && let Some(other) = self.as_tested(takes, other)
            {
                let end = name.span.end + end as u32;
                let not = if is_equal { "" } else { "!" };
                let whole = Span::new(file, object.start, end);
                let new = format!("{not}{}.{func}({other})", self.c.text(object));
                diagnostic = diagnostic.fix(FixStatus::Likely, format!("use `{func}`"), whole, new);
            } else if let Some(field) = field
                && !after.trim_start().starts_with(['(', '=', '!'])
            {
                let title = format!("use `{field}`");
                diagnostic = diagnostic.fix(FixStatus::Likely, title, name.span, field.as_str());
            }
            self.replace_last(diagnostic);
            return;
        }
        let same = names.iter().filter(|n| {
            let mut words = n.as_str().split('_');
            words.clone().count() > 1 && words.any(|word| word == name.name.as_str())
        });
        let same: Vec<&Symbol> = same.take(MOST).collect();
        if !same.is_empty() {
            let shown = self.show(ty);
            let has = list_of_names(same.into_iter());
            self.replace_last(diagnostic.note(format!("a `{shown}` has {has}")));
        }
    }

    fn replace_last(&mut self, diagnostic: Diagnostic) {
        self.c.diagnostics.pop();
        self.report(diagnostic);
    }

    /// The function with a name that values of a type have.
    fn function_named(&mut self, ty: TyId, name: Symbol) -> Option<Arc<Sig>> {
        let found = self.c.value_members(ty, name, &self.env);
        let Some(Candidate::Member { id, .. }) = found.first() else {
            return None;
        };
        match self.c.members[*id].kind {
            MemberKind::Func(func) | MemberKind::Mutating(func) => Some(self.c.sig(func)),
            _ => None,
        }
    }

    /// For `k == .enter`: what a value has that can be this case, or tests whether it is.
    pub(super) fn part_with_case(&mut self, ty: TyId, case: Symbol) -> Option<String> {
        let shown = self.show(ty);
        for name in self.c.member_names(ty, true, Written::Dotted, &self.env) {
            if let Some(sig) = self.function_named(ty, name)
                && let [only] = &sig.params[..]
                && sig.ret == TypeTable::BOOL
                && self.enum_case(only.ty, case).is_some()
            {
                return Some(format!(
                    "`{name}(.{case})` of a `{shown}` says whether it is that"
                ));
            }
        }
        let Ty::Struct(id, _) = *self.c.kind(ty) else {
            return None;
        };
        let fields = self.c.program.structs[id].fields.iter();
        let mut fields = fields.filter(|field| self.enum_case(field.ty, case).is_some());
        let field = fields.next()?.name;
        Some(format!("the `{field}` of a `{shown}` can be `.{case}`"))
    }

    /// The only field of a struct with a type.
    fn field_with(&self, ty: TyId, with: TyId) -> Option<Symbol> {
        let Ty::Struct(id, _) = self.c.kind(ty) else {
            return None;
        };
        let mut fields = self.c.program.structs[*id]
            .fields
            .iter()
            .filter(|f| f.ty == with);
        fields
            .next()
            .filter(|_| fields.next().is_none())
            .map(|f| f.name)
    }

    /// The source of what is given to a test, for what stood behind the `==`.
    fn as_tested(&mut self, ty: TyId, other: String) -> Option<String> {
        if other.starts_with('"') {
            return match ty == TypeTable::STR {
                true => Some(other),
                false => self.constant_in_quotes(ty, &other),
            };
        }
        match other.strip_prefix('.') {
            Some(case) => self.enum_case(ty, Symbol::new(case)).map(|_| other.clone()),
            None => Some(other),
        }
    }
}
