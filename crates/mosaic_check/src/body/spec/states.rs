//! States in specs: `s is .paid` and `s.reaches(.paid)`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, CompId, Dim, Expr, ExprKind, Pattern, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, PatternKind};

use super::super::Body;
use super::super::expr::unit_in;
use super::super::pattern::Role;
use super::ANY;
use crate::checker::Checker;
use crate::text::{list_of_names, similar};

impl<'a> Body<'_, 'a> {
    /// `.paid` in `s.reaches(.paid)`: whether the state is that one.
    pub(super) fn reached(&mut self, state: &Expr, comp: CompId, e: &'a ast::Expr) -> Option<Expr> {
        if matches!(e.kind, ast::ExprKind::Error) {
            return None;
        }
        let case = match &e.kind {
            ast::ExprKind::Implied(name) => {
                self.states_here(name.span, comp);
                Some(name.name)
            }
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Implied(name) => {
                    self.states_here(name.span, comp);
                    Some(name.name)
                }
                _ => None,
            },
            ast::ExprKind::Bool(_) | ast::ExprKind::None => None,
            _ => {
                let diagnostic = Diagnostic::error(
                    "type.mismatch",
                    e.span,
                    "`reaches` asks for a case of a state, such as `.paid`",
                );
                // `idle` and `Step.idle` stand for `.idle`. What stands before the name goes.
                let (before, name) = match &e.kind {
                    ast::ExprKind::Name(name) => (e.span.at_start(), Some(*name)),
                    ast::ExprKind::Member { name, .. } => {
                        let before = Span::new(e.span.file, e.span.start, name.span.start);
                        (before, Some(name.name))
                    }
                    _ => (e.span, None),
                };
                let is_case = name.is_some_and(|name| {
                    self.c.state_cells(comp).into_iter().any(|cell| {
                        let ty = self.c.program.comps[comp].cells[cell].ty;
                        has_case(self.c, ty, name)
                    })
                });
                self.report(match is_case {
                    true => {
                        let title = "write the case with a dot";
                        diagnostic.fix(FixStatus::Likely, title, before, ".")
                    }
                    false => diagnostic,
                });
                return None;
            }
        };
        let cell = self.which_state(comp, e.span, case, |c, ty| match &e.kind {
            ast::ExprKind::Bool(_) => ty == TypeTable::BOOL,
            ast::ExprKind::None => matches!(c.kind(ty), Ty::Optional(_)),
            _ => case.is_some_and(|case| has_case(c, ty, case)),
        })?;
        let ty = self.c.program.comps[comp].cells[cell].ty;
        let pattern = self.pattern_of(e, ty)?;
        let kind = ExprKind::SpecStateIs(Box::new(state.clone()), cell, Box::new(pattern));
        Some(Expr::new(kind, TypeTable::BOOL, e.span))
    }

    /// The pattern that an expression after `reaches` stands for.
    fn pattern_of(&mut self, e: &'a ast::Expr, ty: TyId) -> Option<Pattern> {
        if let Ty::Optional(inner) = *self.c.kind(ty) {
            if matches!(e.kind, ast::ExprKind::None) {
                return Some(Pattern::None);
            }
            return Some(Pattern::Some(Box::new(self.pattern_of(e, inner)?)));
        }
        let base = self.c.underlying(ty);
        let (name, args) = match &e.kind {
            ast::ExprKind::Name(name) if name == "_" => return Some(Pattern::Any),
            ast::ExprKind::Implied(name) => (*name, None),
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Implied(name) => (*name, call.args.as_deref()),
                _ => return self.no_pattern(e),
            },
            _ => {
                let value = self.check(e, base);
                return match value.kind {
                    ExprKind::Const(value) => Some(Pattern::Const(value)),
                    ExprKind::Error => None,
                    _ => self.no_pattern(e),
                };
            }
        };
        let Ty::Enum(id, type_args) = self.c.kind(base).clone() else {
            return self.no_pattern(e);
        };
        let cases = self.c.program.enums[id].cases.iter();
        let mut cases = cases.enumerate();
        let Some((case, of)) = cases.find(|(_, c)| c.name == name.name) else {
            let shown = self.show(base);
            self.report(Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!("`{shown}` has no case `{}`", name.name),
            ));
            return None;
        };
        let payload: Vec<TyId> = of.payload.iter().map(|(_, ty)| *ty).collect();
        self.refer_case(id, case as u32, name.span);
        let payload = self.c.subst_all(&payload, &type_args, None);
        let Some(args) = args else {
            return Some(Pattern::Variant(
                case as u32,
                vec![Pattern::Any; payload.len()],
            ));
        };
        if args.len() != payload.len() {
            return self.no_pattern(e);
        }
        let mut parts = Vec::with_capacity(args.len());
        for (arg, ty) in args.iter().zip(payload) {
            let ast::ArgKind::Value { value, .. } = &arg.kind else {
                return self.no_pattern(e);
            };
            parts.push(self.pattern_of(value, ty)?);
        }
        Some(Pattern::Variant(case as u32, parts))
    }

    fn no_pattern<T>(&mut self, e: &ast::Expr) -> Option<T> {
        self.report(
            Diagnostic::error(
                "type.mismatch",
                e.span,
                "this isn't a case that a state can have",
            )
            .note("`reaches` takes a case, with `_` for a part that can be anything: `.failed(_)`"),
        );
        None
    }

    /// `s is paid`, for a state of a component.
    pub(in crate::body) fn state_is(
        &mut self,
        state: Expr,
        comp: CompId,
        pattern: &'a ast::Pattern,
        span: Span,
    ) -> Expr {
        let case = match &pattern.kind {
            PatternKind::Name(name) => {
                self.states_here(pattern.span, comp);
                Some(*name)
            }
            PatternKind::Case { name, .. } => {
                self.states_here(name.span, comp);
                Some(name.name)
            }
            _ => None,
        };
        let found = self.which_state(comp, pattern.span, case, |c, ty| fits(c, pattern, ty));
        let Some(cell) = found else {
            return self.wrong(span);
        };
        let ty = self.c.program.comps[comp].cells[cell].ty;
        let lowered = self.pattern(pattern, ty, true, Role::Test(state.span));
        let kind = ExprKind::SpecStateIs(Box::new(state), cell, Box::new(lowered.ir));
        Expr::new(kind, TypeTable::BOOL, span)
    }

    /// The only state cell whose values can match a pattern.
    fn which_state(
        &mut self,
        comp: CompId,
        span: Span,
        case: Option<Symbol>,
        fits: impl Fn(&Checker<'a>, TyId) -> bool,
    ) -> Option<CellId> {
        let text = self.c.text(span);
        let text = text.trim_start_matches('.').to_string();
        if comp == ANY {
            self.report(
                Diagnostic::error(
                    "spec.which_state",
                    span,
                    "a function about any component can't know what its states are called",
                )
                .note("compare states with each other here, and ask for a case in the `spec` of the component"),
            );
            return None;
        }
        let states = self.c.state_cells(comp);
        for cell in &states {
            // Some get their type from their value.
            let ty = self.type_of_cell(*cell, span);
            if self.c.has_error(ty) {
                // Nobody knows what this one could be.
                return None;
            }
        }
        let cells = &self.c.program.comps[comp].cells;
        let found: Vec<CellId> = states
            .iter()
            .copied()
            .filter(|cell| fits(self.c, cells[*cell].ty))
            .collect();
        if let [one] = found[..] {
            return Some(one);
        }
        let names = |of: &[CellId]| {
            let names: Vec<Symbol> = of.iter().map(|cell| cells[*cell].name).collect();
            list_of_names(names.iter())
        };
        let mut diagnostic = Diagnostic::error("spec.which_state", span, String::new());
        if found.len() > 1 {
            diagnostic.message = format!(
                "`{text}` can be said of {}, so it isn't clear which one is meant",
                names(&found)
            );
            for cell in &found {
                let cell = &cells[*cell];
                diagnostic = diagnostic.label(cell.span, format!("a `{}`", self.show(cell.ty)));
            }
            self.report(
                diagnostic
                    .note("a case with a name of its own in one of the enums tells them apart"),
            );
            return None;
        }
        let of = self.c.comps[comp].name;
        diagnostic.message = match states.is_empty() {
            true => format!("`{of}` has no states, so nothing in it can be `{text}`"),
            false => format!("no state of `{of}` can be `{text}`"),
        };
        for cell in &states {
            let cell = &cells[*cell];
            diagnostic = diagnostic.label(cell.span, format!("a `{}`", self.show(cell.ty)));
        }
        let mut cases = Vec::new();
        for cell in &states {
            let ty = self.c.below_optionals(cells[*cell].ty);
            if let Ty::Enum(id, _) = self.c.kind(ty) {
                let all = self.c.program.enums[*id].cases.iter();
                cases.extend(all.map(|c| c.name.as_str()));
            }
        }
        if let Some(case) = case
            && let Some(better) = similar(case.as_str(), cases)
        {
            let whole = self.c.text(span);
            let start = span.start + whole.find(case.as_str()).unwrap_or(0) as u32;
            let at = Span::new(span.file, start, start + case.as_str().len() as u32);
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("use `{better}`"), at, better);
        }
        self.report(diagnostic);
        None
    }
}

/// Whether a type is an enum with a case, or an optional of one.
fn has_case(c: &Checker<'_>, ty: TyId, case: Symbol) -> bool {
    match c.kind(ty) {
        Ty::Enum(id, _) => c.program.enums[*id].cases.iter().any(|c| c.name == case),
        Ty::Optional(inner) => has_case(c, *inner, case),
        Ty::Refined(id) => has_case(c, c.program.refined[*id].base, case),
        _ => false,
    }
}

/// Whether some value of a type can match a pattern, as far as its shape says.
fn fits(c: &Checker<'_>, p: &ast::Pattern, ty: TyId) -> bool {
    if let Ty::Refined(id) = c.kind(ty) {
        return fits(c, p, c.program.refined[*id].base);
    }
    if let Ty::Optional(inner) = c.kind(ty) {
        let is_none =
            matches!(&p.kind, PatternKind::Literal(e) if matches!(e.kind, ast::ExprKind::None));
        return is_none || fits(c, p, *inner);
    }
    let is_number = |unit: Option<Dim>| match c.kind(ty) {
        Ty::Int(_) | Ty::Float | Ty::Float32 => unit.is_none(),
        Ty::Dim(dim) => unit == Some(*dim),
        _ => false,
    };
    match &p.kind {
        PatternKind::Any | PatternKind::Error => true,
        PatternKind::Name(name) => has_case(c, ty, *name),
        PatternKind::Case { name, .. } => has_case(c, ty, name.name),
        PatternKind::Literal(e) => match &e.kind {
            ast::ExprKind::Bool(_) => ty == TypeTable::BOOL,
            ast::ExprKind::Char(_) => ty == TypeTable::CHAR,
            ast::ExprKind::Str(_) => ty == TypeTable::STR,
            ast::ExprKind::Color(_) => ty == TypeTable::COLOR,
            ast::ExprKind::None => false,
            _ => is_number(unit_in(e)),
        },
        PatternKind::Range { start, .. } => {
            is_number(unit_in(start))
                || ty == TypeTable::CHAR && matches!(start.kind, ast::ExprKind::Char(_))
        }
        PatternKind::Tuple(parts) => match c.kind(ty) {
            Ty::Tuple(types) => {
                types.len() == parts.len() && parts.iter().zip(types).all(|(p, ty)| fits(c, p, *ty))
            }
            _ => false,
        },
        PatternKind::Or(parts) => parts.iter().any(|p| fits(c, p, ty)),
    }
}
