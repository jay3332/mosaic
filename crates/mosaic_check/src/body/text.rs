//! Strings with values in them.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Conversion, Expr, ExprKind, TraitId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::StrPart;

use super::Body;
use super::instance::Instead;
use crate::checker::Mention;
use crate::effects::EffectKind;
use crate::text::list_of_names;

impl<'a> Body<'_, 'a> {
    /// `"a $b ${c}"`
    pub(super) fn string(&mut self, parts: &'a [StrPart], span: Span) -> Expr {
        self.c.notes.string(span, parts);
        let constant = |text: &str| {
            let kind = ExprKind::Const(Const::Str(Symbol::new(text)));
            Expr::new(kind, TypeTable::STR, span)
        };
        match parts {
            [] => return constant(""),
            [StrPart::Text(text)] => return constant(text),
            _ => {}
        }
        let mut is_wrong = false;
        let mut out = Vec::with_capacity(parts.len());
        for part in parts {
            out.push(match part {
                StrPart::Text(text) => constant(text),
                StrPart::Expr(e) => {
                    let value = self.value(e, None);
                    let text = self.text_of(value, e.span);
                    is_wrong |= matches!(text.kind, ExprKind::Error);
                    text
                }
            });
        }
        if is_wrong {
            return Expr::new(ExprKind::Error, TypeTable::STR, span);
        }
        Expr::new(ExprKind::Concat(out), TypeTable::STR, span)
    }

    /// The text of a value, as it stands in a string.
    fn text_of(&mut self, value: Expr, at: Span) -> Expr {
        let span = value.span;
        let mut value = value;
        // A refinement type can have a text of its own.
        while let Ty::Refined(id) = *self.c.kind(value.ty)
            && !self.has_own_text(value.ty)
        {
            let base = self.c.program.refined[id].base;
            value = self.up_to(value, base);
        }
        match self.c.kind(value.ty) {
            Ty::Str => return value,
            Ty::Error => return Expr::new(ExprKind::Error, TypeTable::STR, span),
            Ty::Never => return super::control::to_type(value, TypeTable::STR),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Bool | Ty::Char => {
                let kind = ExprKind::Convert(Conversion::ToString, Box::new(value));
                return Expr::new(kind, TypeTable::STR, span);
            }
            _ => {}
        }
        if self.c.has_error(value.ty) {
            return Expr::new(ExprKind::Error, TypeTable::STR, span);
        }
        let Some(of) = self.c.lang.describable else {
            return self.error(span);
        };
        if !self.c.is_describable(value.ty, &self.env) {
            self.not_describable(value.ty, at);
            return Expr::new(ExprKind::Error, TypeTable::STR, span);
        }
        let func = self.c.program.traits[of].methods[0];
        self.effect(EffectKind::Call(func), at);
        self.mention(Mention::Func(func), at);
        self.describes(value.ty, at);
        Expr::new(
            ExprKind::CallTrait {
                of,
                args: Vec::new(),
                method: 0,
                self_ty: value.ty,
                type_args: Vec::new(),
                values: vec![value],
            },
            TypeTable::STR,
            span,
        )
    }

    /// Whether there is an implementation for the refinement type itself.
    fn has_own_text(&self, ty: TyId) -> bool {
        let of = self.c.lang.describable;
        let impls = of.and_then(|of| self.c.impls.get(&of));
        impls.is_some_and(|all| {
            all.iter()
                .any(|i| self.c.program.impls[*i as usize].ty == ty)
        })
    }

    /// Notes which function makes the text, for constants that need themselves.
    fn describes(&mut self, ty: TyId, span: Span) {
        let of = self.c.lang.describable;
        let impls = of.and_then(|of| self.c.impls.get(&of)).cloned();
        for index in impls.unwrap_or_default() {
            let found = &self.c.program.impls[index as usize];
            let mut args = vec![None; found.generics.len()];
            if self.c.unify(found.ty, ty, &mut args)
                && let Some(func) = found.methods.first().copied()
            {
                self.mention(Mention::Func(func), span);
                return;
            }
        }
    }

    fn not_describable(&mut self, ty: TyId, at: Span) {
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "type.not_describable",
            at,
            format!("a `{shown}` has no text"),
        );
        let inner = self.c.below_optionals(ty);
        if inner != ty {
            diagnostic = Diagnostic::error(
                "type.not_describable",
                at,
                format!("a `{shown}` can be `none`, which has no text"),
            )
            .note("`??` gives a value for that case: `${x ?? …}`");
            if inner == TypeTable::STR {
                diagnostic =
                    self.wrap_in_string(diagnostic, at, "use an empty text for `none`", " ?? \"\"");
            }
            self.report(diagnostic);
            return;
        }
        if let Some(loaded) = self.loaded_type(ty) {
            diagnostic = diagnostic.note(self.how_to_read(ty, at));
            if self.c.underlying(loaded) == TypeTable::STR
                && let Some(Instead { title, new }) = self.loaded_or_empty(ty, at)
            {
                let new = match self.is_short_in_string(at) {
                    true => format!("{{{new}}}"),
                    false => new,
                };
                diagnostic = diagnostic.fix(FixStatus::Likely, title, at, new);
            }
            self.report(diagnostic);
            return;
        }
        let has_name = matches!(self.c.kind(ty), Ty::Enum(id, _) if self.c.is_plain_enum(*id));
        if has_name {
            diagnostic = self.wrap_in_string(diagnostic, at, "use the name of the case", ".name");
        } else if let Ty::List(item) = *self.c.kind(ty)
            && item == TypeTable::STR
            && !self
                .c
                .value_members(ty, Symbol::new("join"), &self.env)
                .is_empty()
        {
            diagnostic =
                self.wrap_in_string(diagnostic, at, "put its items in a row", ".join(\", \")");
        } else if let Ty::List(item) = *self.c.kind(ty) {
            if self.c.is_describable(item, &self.env) {
                let row = ".map(item => \"$item\").join(\", \")";
                diagnostic = self.wrap_in_string(diagnostic, at, "put its items in a row", row);
            } else {
                diagnostic = diagnostic
                    .note("`.map(item => …).join(\", \")` puts something of each item in a row");
            }
        } else if let Some(inside) = self.value_inside(ty)
            && self.c.is_describable(inside, &self.env)
        {
            diagnostic = self.wrap_in_string(diagnostic, at, "show its `value`", ".value");
        } else if let Some(of) = self.c.lang.describable
            && matches!(
                self.c.kind(ty),
                Ty::Struct(..) | Ty::Enum(..) | Ty::Param(..)
            )
        {
            diagnostic = match self.c.can_give(ty, of, at) {
                true => self.c.with_trait(diagnostic, ty, (of, &[]), at, &self.env),
                false => diagnostic.note(self.instead_of_text_of(ty, of, at)),
            };
        }
        self.report(diagnostic);
    }

    /// What has a text where the type of a value at a place can't get one: what the type offers, or its fields.
    fn instead_of_text_of(&mut self, ty: TyId, of: TraitId, at: Span) -> String {
        let object = self.as_object(at);
        let texts = self.c.texts_of(ty, &self.env);
        if !texts.is_empty() {
            let gives = if texts.len() == 1 { "gives" } else { "give" };
            let texts = list_of_names(texts.iter().map(|text| format!("{object}.{text}")));
            return format!("{texts} {gives} one");
        }
        let parts = self.c.parts_with(ty, (of, &[]), at, &self.env);
        match parts.is_empty() {
            true => self.c.why_foreign(ty, of),
            false => format!("{} one", self.c.which_have(ty, &parts)),
        }
    }

    /// A fix that adds something to a value in a string: `$a` becomes `${a.name}`.
    fn wrap_in_string(
        &self,
        diagnostic: Diagnostic,
        at: Span,
        title: &str,
        add: &str,
    ) -> Diagnostic {
        if self.is_short_in_string(at) {
            let text = format!("{{{}{add}}}", self.c.text(at));
            return diagnostic.fix(FixStatus::Likely, title, at, text);
        }
        diagnostic.fix(FixStatus::Likely, title, at.at_end(), add)
    }

    /// Whether a value in a text is written as `$name`, without braces.
    fn is_short_in_string(&self, at: Span) -> bool {
        let file = &self.c.project.sources.file(at.file).text;
        file[..at.start as usize].ends_with('$')
    }
}
