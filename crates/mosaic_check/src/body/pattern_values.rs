//! Patterns for cases, literals and ranges.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Const, EnumId, ExprKind, Pattern, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, PatternKind};

use super::pattern::Names;
use super::shortcuts::named_key;
use super::{Body, dropped};
use crate::patterns::{Pat, PatKind};
use crate::text::{count_of, similar};

impl<'a> Body<'_, 'a> {
    // Cases

    /// The case with a name, if values of the type are of an enum that has it, or can be `none`.
    pub(super) fn enum_case(&self, ty: TyId, name: Symbol) -> Option<(EnumId, u32)> {
        let below = self.c.below_optionals(self.c.underlying(ty));
        match *self.c.kind(self.c.underlying(below)) {
            Ty::Enum(id, _) => Some((id, self.case_of(id, name)?)),
            _ => None,
        }
    }

    pub(super) fn case_of(&self, id: EnumId, name: Symbol) -> Option<u32> {
        let cases = &self.c.program.enums[id].cases;
        cases.iter().position(|c| c.name == name).map(|i| i as u32)
    }

    pub(super) fn refer_case(&mut self, id: EnumId, case: u32, span: Span) {
        let head = crate::decl::Head::Enum(id);
        let name = self.c.program.enums[id].cases[case as usize].name;
        let found = self.c.by_name.get(&(head, name));
        let member = found.and_then(|all| {
            all.iter()
                .find(|m| self.c.members[**m].kind == crate::decl::MemberKind::Case(case))
        });
        if let Some(member) = member {
            let def = self.c.members[*member].def;
            self.c.index.refer(span, def);
        }
    }

    /// A case with whatever payload.
    pub(super) fn any_payload(&self, id: EnumId, case: u32) -> (Pattern, PatKind) {
        let count = self.c.program.enums[id].cases[case as usize].payload.len();
        (
            Pattern::Variant(case, vec![Pattern::Any; count]),
            PatKind::Case(case, None),
        )
    }

    pub(super) fn unknown_case(&mut self, id: EnumId, ty: TyId, name: Ident) {
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "match.unknown_case",
            name.span,
            format!("`{shown}` has no case `{}`", name.name),
        );
        let cases = &self.c.program.enums[id].cases;
        let names: Vec<&'static str> = cases.iter().map(|c| c.name.as_str()).collect();
        if let Some(better) = similar(name.name.as_str(), names.iter().copied()) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if names.is_empty() {
            diagnostic = diagnostic.note("it has no cases at all");
        } else if names.len() <= 12 {
            diagnostic = diagnostic.note(format!(
                "it has {}; `_` matches the rest",
                crate::text::list_of_names(names.iter())
            ));
        }
        self.report(diagnostic);
    }

    pub(super) fn case_pattern(
        &mut self,
        p: &'a ast::Pattern,
        path: Option<&'a ast::Path>,
        name: Ident,
        args: Option<&'a [ast::Pattern]>,
        ty: TyId,
        names: &mut Names,
    ) -> (Pattern, PatKind) {
        self.cases_here(name.span, ty);
        let shown = self.show(ty);
        let Ty::Enum(id, type_args) = self.c.kind(ty).clone() else {
            // `case User(name)`
            let message = match self.c.kind(ty) {
                Ty::Struct(id, _) if self.c.program.structs[*id].name == name.name => {
                    format!("patterns don't look into a struct such as `{shown}`")
                }
                _ => format!(
                    "`{}` is a case of an enum, and the value is a `{shown}`",
                    name.name
                ),
            };
            let mut diagnostic = Diagnostic::error("match.pattern_type", p.span, message);
            if self.c.is_key(ty) && named_key(&name.name.as_str().replace('_', " ")).is_some() {
                diagnostic = diagnostic.note(format!(
                    "`k.is(.{0})` asks for this key alone, and `match k.named {{ case .{0} => … }}` whatever is held with it",
                    name.name
                ));
            } else if let Ty::Struct(..) = self.c.kind(ty) {
                diagnostic = diagnostic.note("a name takes the whole value, and conditions look at its fields: `case x if x.done => …`");
            }
            if let ("some" | "Some", Some([inner])) = (name.name.as_str(), args) {
                diagnostic = if names.can_fail {
                    diagnostic
                        .note("a value that is there has no case of its own: `case x` takes it, and `case none` is for the other")
                        .fix(FixStatus::Certain, "leave out the case", p.span, self.c.text(inner.span))
                } else {
                    diagnostic.note("a value that is there has no case of its own: `if let x = …` and `let x = … else { … }` take it out")
                };
            }
            self.report(diagnostic);
            self.bind_unknown(p, names);
            return (Pattern::Any, PatKind::Any);
        };
        if let Some(path) = path {
            let of = self
                .c
                .path_entry(path, self.env.module, crate::types::Wanted::Type);
            let head = match of.map(|e| e.def) {
                Some(crate::decl::Def::Type(def)) => self.c.head_of_name(def),
                _ => None,
            };
            let span = path.parts[0].span.to(path.parts[path.parts.len() - 1].span);
            if head != Some(crate::decl::Head::Enum(id)) {
                if of.is_some() {
                    let text = self.c.text(span);
                    self.report(Diagnostic::error(
                        "match.pattern_type",
                        span,
                        format!("this is a case of `{text}`, and the value is a `{shown}`"),
                    ));
                }
                self.bind_unknown(p, names);
                return (Pattern::Any, PatKind::Any);
            }
        }
        let Some(case) = self.case_of(id, name.name) else {
            if name.name != Symbol::EMPTY {
                self.unknown_case(id, ty, name);
            }
            self.bind_unknown(p, names);
            return (Pattern::Any, PatKind::Any);
        };
        self.refer_case(id, case, name.span);
        let Some(args) = args else {
            return self.any_payload(id, case);
        };
        let payload = self.c.program.enums[id].cases[case as usize]
            .payload
            .clone();
        let types: Vec<TyId> = payload.iter().map(|(_, ty)| *ty).collect();
        let types = self.c.subst_all(&types, &type_args, None);
        let count = types.iter().filter(|t| **t != TypeTable::VOID).count();
        if count != args.len() && args.len() == 2 && self.is_dropped_file(id, case) {
            self.report(
                Diagnostic::error("match.payload", p.span, dropped::ONE_PART)
                    .note(dropped::READS)
                    .fix(
                        FixStatus::Likely,
                        "take the file",
                        args[0].span.to(args[1].span),
                        "file",
                    ),
            );
            self.bind_unknown(p, names);
            return (Pattern::Any, PatKind::Any);
        }
        if count != args.len() {
            let mut diagnostic = Diagnostic::error(
                "match.payload",
                p.span,
                format!(
                    "the case `{}` has {}, and this pattern is for {}",
                    name.name,
                    count_of(count, "part"),
                    args.len()
                ),
            );
            if count == 0 || args.is_empty() {
                let after = Span::new(p.span.file, name.span.end, p.span.end);
                let binds = args.iter().any(|a| !matches!(a.kind, PatternKind::Any));
                diagnostic = diagnostic.fix(
                    if binds {
                        FixStatus::Likely
                    } else {
                        FixStatus::Certain
                    },
                    "leave out the parentheses, which matches any payload",
                    after,
                    "",
                );
            } else if args.len() < count
                && let Some(last) = args.last()
            {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    "use `_` for the parts that don't matter",
                    last.span.at_end(),
                    ", _".repeat(count - args.len()),
                );
            }
            self.report(diagnostic);
            self.bind_unknown(p, names);
            return (Pattern::Any, PatKind::Any);
        }
        let mut args = args.iter();
        let mut parts = Vec::with_capacity(types.len());
        let mut pats = Vec::with_capacity(count);
        for ty in types {
            if ty == TypeTable::VOID {
                parts.push(Pattern::Any);
                continue;
            }
            let Some(p) = args.next() else {
                break;
            };
            let (ir, kind) = self.one(p, ty, false, names);
            parts.push(ir);
            pats.push(Pat::new(p.span, kind));
        }
        (
            Pattern::Variant(case, parts),
            PatKind::Case(case, Some(pats)),
        )
    }

    // Literals

    pub(super) fn literal(&mut self, e: &'a ast::Expr, ty: TyId) -> (Pattern, PatKind) {
        let nothing = (Pattern::Any, PatKind::Any);
        let Some(value) = self.pattern_constant(e, ty) else {
            return nothing;
        };
        let kind = match &value {
            Const::Bool(b) => PatKind::Bool(*b),
            Const::Int(n) => PatKind::Whole(*n),
            Const::Char(c) => PatKind::Whole(i128::from(u32::from(*c))),
            Const::Float(f) => PatKind::Float(*f),
            Const::Str(text) => PatKind::Literal(Symbol::new(&format!("{:?}", text.as_str()))),
            Const::Color(c) => {
                let text = match c & 0xff {
                    0xff => format!("#{:06x}", c >> 8),
                    _ => format!("#{c:08x}"),
                };
                PatKind::Literal(Symbol::new(&text))
            }
            Const::Void | Const::Bytes(_) => return nothing,
        };
        (Pattern::Const(value), kind)
    }

    /// The value of a literal in a pattern for a type.
    fn pattern_constant(&mut self, e: &'a ast::Expr, ty: TyId) -> Option<Const> {
        let shown = self.show(ty);
        if matches!(e.kind, ast::ExprKind::None) {
            self.report(Diagnostic::error(
                "match.pattern_type",
                e.span,
                format!("a `{shown}` is never `none`"),
            ));
            return None;
        }
        let value = self.value(e, Some(ty));
        if self.c.has_error(value.ty) {
            return None;
        }
        // Whole numbers for a dimension stay `int`s, which is wrong here as everywhere.
        let value = if value.ty == ty {
            value
        } else if matches!((value.ty, ty), (TypeTable::RATIO, TypeTable::FLOAT)) {
            self.convert(value, ty, e.span)
        } else {
            let is = self.show(value.ty);
            let mut diagnostic = Diagnostic::error(
                "match.pattern_type",
                e.span,
                format!("this is a `{is}`, and the value is a `{shown}`"),
            );
            if let ast::ExprKind::Number(n) = &e.kind
                && n.unit.is_none()
                && let Ty::Dim(_) = self.c.kind(ty)
            {
                let unit = super::call::unit_word(ty).trim_start_matches('1');
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("give it the unit `{unit}`"),
                    e.span.at_end(),
                    unit,
                );
            }
            self.report(diagnostic);
            return None;
        };
        match value.kind {
            ExprKind::Const(c) => Some(c),
            _ => {
                self.report(Diagnostic::error(
                    "match.pattern_type",
                    e.span,
                    "a pattern is made of literals, not of values that are computed",
                ));
                None
            }
        }
    }

    pub(super) fn range_pattern(
        &mut self,
        span: Span,
        start: &'a ast::Expr,
        end: &'a ast::Expr,
        exclusive: bool,
        ty: TyId,
    ) -> (Pattern, PatKind) {
        let nothing = (Pattern::Any, PatKind::Any);
        let has_order = matches!(
            self.c.kind(ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char
        );
        if !has_order {
            let shown = self.show(ty);
            self.report(Diagnostic::error(
                "match.pattern_type",
                span,
                format!("a range is for numbers and characters, and the value is a `{shown}`"),
            ));
            return nothing;
        }
        let (Some(low), Some(high)) = (
            self.pattern_constant(start, ty),
            self.pattern_constant(end, ty),
        ) else {
            return nothing;
        };
        let whole = |c: &Const| match c {
            Const::Int(n) => Some(*n),
            Const::Char(c) => Some(i128::from(u32::from(*c))),
            _ => None,
        };
        let kind = match (&low, &high) {
            (Const::Float(a), Const::Float(b)) => PatKind::FloatRange {
                start: *a,
                end: *b,
                exclusive,
            },
            _ => match (whole(&low), whole(&high)) {
                (Some(a), Some(b)) => PatKind::WholeRange(a, if exclusive { b - 1 } else { b }),
                _ => return nothing,
            },
        };
        (Pattern::Range(low, high, exclusive), kind)
    }
}
