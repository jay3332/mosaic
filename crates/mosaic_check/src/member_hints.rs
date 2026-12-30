//! What a member that a value doesn't have was most likely meant to be, although it is something else.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::Ident;

use crate::body::unit_word;
use crate::checker::Checker;
use crate::decl::{Def, MemberKind};
use crate::members::{Candidate, Env};

impl Checker<'_> {
    /// `min(a, b)` for `a.min(b)`, `width.rounded()` for `width.round()`, and `(angle / 1deg).sin()` for `angle.sin()`.
    pub fn meant_elsewhere(
        &mut self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        object: Span,
        env: &Env,
    ) -> Option<Diagnostic> {
        self.meant_function(diagnostic, ty, name, object, env)
            .or_else(|| self.meant_unit(diagnostic, ty, name, object))
            .or_else(|| self.meant_whole(diagnostic, ty, name, env))
            .or_else(|| self.meant_number(diagnostic, ty, name, object, env))
            .or_else(|| self.meant_text(diagnostic, ty, name, object, env))
    }

    /// `answer.text.lines()` for `answer.body.lines()`: what a server has sent is a `Body`, and a text has the member.
    fn meant_text(
        &mut self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        object: Span,
        env: &Env,
    ) -> Option<Diagnostic> {
        if !self.is_sent(ty) {
            return None;
        }
        let word = self.sent_word(object)?;
        self.value_members(TypeTable::STR, name.name, env).first()?;
        let title = format!("`{}` is a member of its text", name.name);
        let diagnostic = diagnostic.clone();
        Some(diagnostic.fix(FixStatus::Certain, title, word, "text"))
    }

    /// A function of the module or the library takes the value first.
    fn meant_function(
        &mut self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        object: Span,
        env: &Env,
    ) -> Option<Diagnostic> {
        let after = &self.project.sources.file(name.span.file).text[name.span.end as usize..];
        let inside = after.strip_prefix('(')?;
        let is_empty = inside.trim_start().starts_with(')');
        let Some(Def::Func(func)) = self.lookup(env.module, name.name).map(|entry| entry.def)
        else {
            return None;
        };
        let sig = self.sig(func);
        let takes = sig.params.first()?.ty;
        let fits = match self.kind(takes) {
            Ty::Param(at, _) => {
                let bounds = sig.generics.get(*at as usize)?.bounds.clone();
                let mut bounds = bounds.iter();
                bounds.all(|(of, args)| self.implements(ty, *of, args, env))
            }
            _ => takes == ty,
        };
        let rest = &sig.params[1..];
        let is_enough = match is_empty {
            true => rest.iter().all(|p| p.has_default),
            false => !rest.is_empty(),
        };
        let dot = self.dot_before(name);
        let before = &self.project.sources.file(dot.file).text[..dot.start as usize];
        if !fits || !is_enough || before.ends_with('?') || self.text(dot) != "." {
            return None;
        }
        let edits = vec![
            Edit {
                span: object.at_start(),
                text: format!("{}(", name.name),
            },
            Edit {
                span: Span::new(name.span.file, dot.start, name.span.end + 1),
                text: if is_empty { "" } else { ", " }.into(),
            },
        ];
        let title = format!("call the function `{}`", name.name);
        let diagnostic = diagnostic.clone();
        Some(
            diagnostic
                .note(format!(
                    "`{}` is a function, which takes the value",
                    name.name
                ))
                .fix_edits(FixStatus::Certain, title, edits),
        )
    }

    /// `time / 1min` for `time.minutes`, and `count * 1min` for `count.minutes`.
    fn meant_unit(
        &self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        object: Span,
    ) -> Option<Diagnostic> {
        let words = name.name.as_str().replace('_', "").to_lowercase();
        let unit = ["in", "total", "whole"]
            .iter()
            .fold(words.as_str(), |rest, start| {
                rest.strip_prefix(start).unwrap_or(rest)
            });
        let time = match unit {
            "milliseconds" | "millis" => Some("1ms"),
            "seconds" => Some("1s"),
            "minutes" => Some("1min"),
            "hours" => Some("1h"),
            "days" => Some("24h"),
            _ => None,
        };
        let is_number = ty == TypeTable::INT || ty == TypeTable::FLOAT;
        let (sign, one, how, note) = match unit {
            _ if ty == TypeTable::DURATION => {
                let note = "a length of time divided by another is a number";
                ("/", time?, "divide", note)
            }
            _ if !is_number => return None,
            "px" | "dp" | "sp" | "pt" => ("*", "1px", "multiply", "a number of px is a `px`"),
            _ => {
                let note = "a number times a `Duration` is one, too";
                ("*", time?, "multiply", note)
            }
        };
        let dot = self.dot_before(name);
        if self.text(dot) != "." {
            return None;
        }
        let after = &self.project.sources.file(name.span.file).text[name.span.end as usize..];
        let end = name.span.end + if after.starts_with("()") { 2 } else { 0 };
        let edits = vec![
            Edit {
                span: object.at_start(),
                text: "(".into(),
            },
            Edit {
                span: Span::new(name.span.file, dot.start, end),
                text: format!(" {sign} {one})"),
            },
        ];
        let title = format!("{how} it by `{one}`");
        let diagnostic = diagnostic.clone().note(note);
        Some(diagnostic.fix_edits(FixStatus::Likely, title, edits))
    }

    /// A value with a unit keeps it when it is rounded, unlike a `float`.
    fn meant_whole(
        &mut self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        env: &Env,
    ) -> Option<Diagnostic> {
        let better = match name.name.as_str() {
            "round" => "rounded",
            "floored" => "floor",
            _ => return None,
        };
        if !matches!(self.kind(ty), Ty::Dim(_)) {
            return None;
        }
        self.value_members(ty, Symbol::new(better), env).first()?;
        let shown = self.show(ty);
        Some(diagnostic.clone().fix(
            FixStatus::Likely,
            format!("use `{better}`, which gives a `{shown}`"),
            name.span,
            better,
        ))
    }

    /// A `float` has the member, and the value is one with a unit.
    fn meant_number(
        &mut self,
        diagnostic: &Diagnostic,
        ty: TyId,
        name: Ident,
        object: Span,
        env: &Env,
    ) -> Option<Diagnostic> {
        if !matches!(self.kind(ty), Ty::Dim(_)) {
            return None;
        }
        let found = self.value_members(TypeTable::FLOAT, name.name, env);
        let Some(Candidate::Member { id, .. }) = found.first() else {
            return None;
        };
        let what = match self.members[*id].kind {
            MemberKind::Mutating(_) => return None,
            _ => self.members[*id].kind.what(),
        };
        let (one, shown) = (unit_word(ty), self.show(ty));
        let edits = vec![
            Edit {
                span: object.at_start(),
                text: "(".into(),
            },
            Edit {
                span: object.at_end(),
                text: format!(" / {one})"),
            },
        ];
        let note = format!(
            "`{}` is {what} of a `float`, which a `{shown}` gives divided by `{one}`",
            name.name
        );
        let title = format!("take its number of `{}`", one.trim_start_matches('1'));
        Some(
            diagnostic
                .clone()
                .note(note)
                .fix_edits(FixStatus::Likely, title, edits),
        )
    }
}
