//! Patterns: which names they bind, and what they match.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Dim, EnumId, ExprKind, Pattern, PatternVar, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, PatternKind};

use super::{Body, VarId, VarKind};
use crate::checker::Checker;
use crate::decl::Def;
use crate::patterns::{self, Case, Pat, PatKind, Shape};
use crate::text::{count_of, similar};

/// Where a pattern stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    /// In a `let`, a condition or a `for`: names bind, and become this kind of variable.
    Bind(VarKind),
    /// In an arm of a `match`: a name at the top must be a case if the value is an enum.
    Arm,
    /// After `is`: names can't be used by anything. With the value before it.
    Test(Span),
}

/// A pattern in both forms, and what it binds.
pub(super) struct Lowered {
    pub ir: Pattern,
    /// For questions about what it covers.
    pub pat: Pat,
    /// A mistake in it was reported.
    pub is_wrong: bool,
}

/// Names that a pattern has bound so far.
pub(super) struct Names {
    role: Role,
    /// It is fine if the pattern doesn't match.
    pub(super) can_fail: bool,
    /// The whole pattern.
    whole: Span,
    bound: Vec<Bound>,
    /// In the second and later alternatives: the names of the first one.
    first: Option<Vec<Bound>>,
}

#[derive(Clone, Copy)]
struct Bound {
    name: Ident,
    ty: TyId,
    place: PatternVar,
    var: VarId,
}

impl Names {
    /// Whether a word without a dot is a case there: at the top of an arm or after `is`.
    fn is_case_place(&self, top: bool) -> bool {
        top && matches!(self.role, Role::Arm | Role::Test(_))
    }
}

impl Checker<'_> {
    /// How the values of a type are made.
    fn shape(&mut self, ty: TyId) -> Shape<TyId> {
        match self.kind(self.underlying(ty)).clone() {
            Ty::Never => Shape::Enum(Vec::new()),
            Ty::Bool => Shape::Bool,
            Ty::Char => Shape::Char,
            Ty::Str => Shape::Text,
            Ty::Color => Shape::Color,
            Ty::Int(int) => Shape::Int(int.range().0, int.range().1),
            Ty::Float | Ty::Float32 => Shape::Float(""),
            Ty::Dim(dim) => match dim {
                Dim::Bytes => Shape::Bytes,
                Dim::Px => Shape::Float("px"),
                Dim::Fr => Shape::Float("fr"),
                Dim::Deg => Shape::Float("deg"),
                Dim::Duration => Shape::Float("ms"),
                Dim::Ratio => Shape::Float("x"),
            },
            Ty::Optional(inner) => Shape::Optional(inner),
            Ty::Tuple(parts) => Shape::Tuple(parts),
            Ty::Enum(id, args) => {
                let cases = self.program.enums[id].cases.clone();
                let cases = cases.into_iter().map(|case| {
                    let payload = case.payload.into_iter();
                    let payload = payload.map(|(name, ty)| (name, self.subst(ty, &args, None)));
                    Case {
                        name: case.name,
                        payload: payload.filter(|(_, ty)| *ty != TypeTable::VOID).collect(),
                    }
                });
                Shape::Enum(cases.collect())
            }
            _ => Shape::Opaque,
        }
    }

    /// Whether a pattern matches every value of a type.
    pub fn always_matches(&mut self, ty: TyId, pat: &Pat) -> bool {
        self.has_error(ty) || patterns::is_irrefutable(&mut |ty| self.shape(ty), ty, pat)
    }

    /// What arms do with the values of a type.
    pub fn coverage(&mut self, ty: TyId, arms: &[patterns::Arm]) -> patterns::Coverage {
        fn has_none(kind: &PatKind) -> bool {
            match kind {
                PatKind::None => true,
                PatKind::Or(all) => all.iter().any(|p| has_none(&p.kind)),
                _ => false,
            }
        }
        let is_none = |arm: &patterns::Arm| !arm.guarded && has_none(&arm.pattern.kind);
        let behind = arms.iter().skip_while(|arm| !is_none(arm));
        self.behind_none.extend(behind.map(|arm| arm.pattern.span));
        patterns::check(&mut |ty| self.shape(ty), ty, arms)
    }
}

impl<'a> Body<'_, 'a> {
    /// Checks a pattern for values of a type, and introduces its names in the innermost block. With `opens`, an optional is
    /// opened first: names and other patterns are for the value inside.
    pub(super) fn pattern(
        &mut self,
        p: &'a ast::Pattern,
        ty: TyId,
        opens: bool,
        role: Role,
    ) -> Lowered {
        let mut names = Names {
            role,
            can_fail: opens,
            whole: p.span,
            bound: Vec::new(),
            first: None,
        };
        let reported = self.c.diagnostics.len();
        let (ir, kind) = if opens {
            self.opened(p, ty, &mut names)
        } else {
            self.one(p, ty, true, &mut names)
        };
        Lowered {
            ir,
            pat: Pat::new(p.span, kind),
            is_wrong: self.c.diagnostics[reported..].iter().any(|d| d.is_error()),
        }
    }

    /// The pattern of an arm, or one of its alternatives.
    pub(super) fn opened(
        &mut self,
        p: &'a ast::Pattern,
        ty: TyId,
        names: &mut Names,
    ) -> (Pattern, PatKind) {
        let Ty::Optional(inner) = *self.c.kind(ty) else {
            return self.one(p, ty, true, names);
        };
        match &p.kind {
            PatternKind::Any | PatternKind::Error => (Pattern::Any, PatKind::Any),
            PatternKind::Literal(e) if matches!(e.kind, ast::ExprKind::None) => {
                (Pattern::None, PatKind::None)
            }
            PatternKind::Or(all) => {
                self.alternatives(all, ty, true, names, |s, p, names| s.opened(p, ty, names))
            }
            PatternKind::Name(name) if self.foreign_none(*name, p.span, ty, names) => {
                (Pattern::None, PatKind::None)
            }
            _ => {
                let (ir, kind) = self.one(p, inner, true, names);
                if let (Role::Arm, Pattern::Bind(_), Some(bound)) =
                    (names.role, &ir, names.bound.last())
                {
                    self.vars[bound.var].opened = true;
                }
                some(p.span, ir, kind)
            }
        }
    }

    /// A pattern for a type as it is. `top` says that it isn't inside of another one.
    pub(super) fn one(
        &mut self,
        p: &'a ast::Pattern,
        ty: TyId,
        top: bool,
        names: &mut Names,
    ) -> (Pattern, PatKind) {
        match &p.kind {
            PatternKind::Any | PatternKind::Error => return (Pattern::Any, PatKind::Any),
            PatternKind::Name(name) => {
                let name = Ident {
                    name: *name,
                    span: p.span,
                };
                return self.name_or_case(name, ty, top, names);
            }
            PatternKind::Or(all) => {
                return self
                    .alternatives(all, ty, top, names, |s, p, names| s.one(p, ty, top, names));
            }
            _ => {}
        }
        if self.c.has_error(ty) || ty == TypeTable::NEVER {
            self.bind_unknown(p, names);
            return (Pattern::Any, PatKind::Any);
        }
        let base = self.c.underlying(ty);
        if let Ty::Optional(inner) = *self.c.kind(base) {
            if let PatternKind::Literal(e) = &p.kind
                && matches!(e.kind, ast::ExprKind::None)
            {
                return (Pattern::None, PatKind::None);
            }
            let (ir, kind) = self.one(p, inner, false, names);
            return some(p.span, ir, kind);
        }
        match &p.kind {
            PatternKind::Case { path, name, args } => {
                if path.is_none()
                    && name.span.start == p.span.start
                    && !names.is_case_place(top)
                    && matches!(self.c.kind(base), Ty::Enum(..))
                {
                    self.missing_dot(*name, &[name.span]);
                }
                self.case_pattern(p, path.as_ref(), *name, args.as_deref(), base, names)
            }
            PatternKind::Literal(e) => self.literal(e, base),
            PatternKind::Range {
                exclusive,
                start,
                end,
            } => self.range_pattern(p.span, start, end, *exclusive, base),
            PatternKind::Tuple(parts) => {
                let types = match self.c.kind(base) {
                    Ty::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                if types.len() != parts.len() {
                    let shown = self.show(ty);
                    self.report(Diagnostic::error(
                        "match.pattern_type",
                        p.span,
                        if types.is_empty() {
                            format!("this pattern is for a tuple, and the value is a `{shown}`")
                        } else {
                            format!(
                                "this pattern has {}, and the value is a `{shown}`",
                                count_of(parts.len(), "part")
                            )
                        },
                    ));
                    self.bind_unknown(p, names);
                    return (Pattern::Any, PatKind::Any);
                }
                let parts = parts.iter().zip(types);
                let (ir, pats) = parts
                    .map(|(p, ty)| {
                        let (ir, kind) = self.one(p, ty, false, names);
                        (ir, Pat::new(p.span, kind))
                    })
                    .unzip();
                (Pattern::Tuple(ir), PatKind::Tuple(pats))
            }
            PatternKind::Any | PatternKind::Error | PatternKind::Name(_) | PatternKind::Or(_) => {
                (Pattern::Any, PatKind::Any)
            }
        }
    }

    // Names

    /// Whether a name is that of a constant that values of this type can be compared with.
    fn is_constant(&mut self, name: Symbol, ty: TyId) -> bool {
        let Some(Def::Const(id)) = self.c.lookup(self.env.module, name).map(|e| e.def) else {
            return false;
        };
        self.c.global(id);
        let of = |b: &Self, ty| b.c.underlying(b.c.below_optionals(b.c.underlying(ty)));
        of(self, self.c.program.globals[id].ty) == of(self, ty)
    }

    fn name_or_case(
        &mut self,
        name: Ident,
        ty: TyId,
        top: bool,
        names: &mut Names,
    ) -> (Pattern, PatKind) {
        if name.name == Symbol::EMPTY {
            return (Pattern::Any, PatKind::Any);
        }
        if self.foreign_none(name.name, name.span, ty, names) {
            return match self.c.kind(self.c.underlying(ty)) {
                Ty::Optional(_) => (Pattern::None, PatKind::None),
                _ => (Pattern::Any, PatKind::Any),
            };
        }
        if let Some(found) = self.foreign_bool(name, ty, names) {
            return found;
        }
        let is_case_place = names.is_case_place(top);
        // Elsewhere a case has its dot.
        if is_case_place {
            self.cases_here(name.span, ty);
        }
        let found = self.enum_case(ty, name.name);
        if let Some((id, case)) = found {
            // Nothing could use a name there, so it is meant as the case.
            let is_test = matches!(names.role, Role::Test(_));
            if is_test && !is_case_place {
                self.missing_dot(name, &[name.span]);
            }
            if is_test || is_case_place {
                return self.bare_case(id, case, ty, name.span);
            }
        } else if top && names.role == Role::Arm {
            let below = self.c.below_optionals(self.c.underlying(ty));
            let below = self.c.underlying(below);
            if let Ty::Enum(id, _) = *self.c.kind(below) {
                self.unknown_case(id, below, name);
                return (Pattern::Any, PatKind::Any);
            }
        }
        let is_constant = found.is_none() && names.can_fail && self.is_constant(name.name, ty);
        match self.bind(name, ty, top, names) {
            Some(var) => {
                if names.can_fail
                    && let Some(bound) = names.bound.last()
                {
                    self.vars[bound.var].like_case = found.is_some();
                    self.vars[bound.var].like_constant = is_constant;
                }
                (Pattern::Bind(var), PatKind::Any)
            }
            None => (Pattern::Any, PatKind::Any),
        }
    }

    /// Whether a word means `none` in another language and no case here. That is reported.
    fn foreign_none(&mut self, name: Symbol, span: Span, ty: TyId, names: &Names) -> bool {
        let word = name.as_str();
        if !matches!(word, "null" | "nil" | "undefined" | "None")
            || matches!(names.role, Role::Bind(_))
            || self.enum_case(ty, name).is_some()
        {
            return false;
        }
        let is_optional = matches!(self.c.kind(self.c.underlying(ty)), Ty::Optional(_));
        let diagnostic = if is_optional || self.c.has_error(ty) {
            Diagnostic::error("syntax.none", span, format!("`{word}` is written `none`")).fix(
                FixStatus::Certain,
                "write `none`",
                span,
                "none",
            )
        } else {
            let shown = self.show(ty);
            Diagnostic::error(
                "match.pattern_type",
                span,
                format!("`{word}` is written `none`, and a `{shown}` is never `none`"),
            )
        };
        self.report(diagnostic);
        true
    }

    /// What `True` or `False` means, unless a case is called like this. That is reported.
    fn foreign_bool(&mut self, name: Ident, ty: TyId, names: &Names) -> Option<(Pattern, PatKind)> {
        let value = match name.name.as_str() {
            "True" => true,
            "False" => false,
            _ => return None,
        };
        if self.enum_case(ty, name.name).is_some() {
            return None;
        }
        let below = self.c.below_optionals(self.c.underlying(ty));
        let is_bool = matches!(self.c.kind(self.c.underlying(below)), Ty::Bool);
        // `if let True = x` tests a `bool`. Other values get this name, as they get every other one.
        if matches!(names.role, Role::Bind(_)) && !(is_bool && names.can_fail) {
            return None;
        }
        let diagnostic = if is_bool || self.c.has_error(ty) {
            let message = format!("`{}` is written `{value}`", name.name);
            Diagnostic::error("syntax.keyword", name.span, message).fix(
                FixStatus::Certain,
                format!("write `{value}`"),
                name.span,
                value.to_string(),
            )
        } else {
            let shown = self.show(ty);
            let word = name.name;
            let message =
                format!("`{word}` is written `{value}`, and a `{shown}` is never `{value}`");
            Diagnostic::error("match.pattern_type", name.span, message)
        };
        self.report(diagnostic);
        Some(match self.c.kind(self.c.underlying(ty)) {
            Ty::Bool => (Pattern::Const(Const::Bool(value)), PatKind::Bool(value)),
            _ => (Pattern::Any, PatKind::Any),
        })
    }

    /// A case that is written as a single word.
    fn bare_case(&mut self, id: EnumId, case: u32, ty: TyId, span: Span) -> (Pattern, PatKind) {
        self.refer_case(id, case, span);
        let (mut ir, mut kind) = self.any_payload(id, case);
        let mut at = self.c.underlying(ty);
        while let Ty::Optional(inner) = *self.c.kind(at) {
            (ir, kind) = some(span, ir, kind);
            at = self.c.underlying(inner);
        }
        (ir, kind)
    }

    /// Whether words among alternatives can only be meant as cases, where they would be new names: alternatives bind the
    /// same names, and these are different. That is reported.
    fn cases_in_alternatives(
        &mut self,
        all: &[ast::Pattern],
        ty: TyId,
        top: bool,
        names: &Names,
    ) -> bool {
        if names.is_case_place(top) {
            return false;
        }
        let word = |p: &ast::Pattern| match p.kind {
            PatternKind::Name(name) if name != Symbol::EMPTY => Some(name),
            _ => None,
        };
        let first = word(&all[0]);
        if first.is_some() && all.iter().all(|p| word(p) == first) {
            return false;
        }
        let cases = all.iter().filter_map(|p| {
            let name = word(p)?;
            self.enum_case(ty, name)?;
            Some(Ident { name, span: p.span })
        });
        let cases: Vec<Ident> = cases.collect();
        let Some(first) = cases.first() else {
            return false;
        };
        let spans: Vec<Span> = cases.iter().map(|case| case.span).collect();
        self.missing_dot(*first, &spans);
        true
    }

    /// A case without its dot, where only a new name can stand without one.
    fn missing_dot(&mut self, name: Ident, all: &[Span]) {
        let edits = all.iter().map(|span| Edit {
            span: span.at_start(),
            text: ".".into(),
        });
        self.report(
            Diagnostic::error(
                "match.missing_dot",
                name.span,
                format!("the case is written `.{}` here, with a dot", name.name),
            )
            .note("without one, a word is a case only at the top of a `case` and after `is`")
            .fix_edits(FixStatus::Certain, "add the dot", edits.collect()),
        );
    }

    /// `value is pattern` in a condition, as `let pattern = value`.
    fn as_binding(&self, value: Span, pattern: Span) -> Option<(Span, String)> {
        let new = format!("let {} = {}", self.c.text(pattern), self.c.text(value));
        self.as_let(value.to(pattern), new)
    }

    fn bind(&mut self, name: Ident, ty: TyId, top: bool, names: &mut Names) -> Option<PatternVar> {
        if let Role::Test(value) = names.role {
            let mut diagnostic = Diagnostic::error(
                "match.binds_nothing",
                name.span,
                format!("nothing could use `{}` after `is`", name.name),
            );
            let below = self.c.below_optionals(self.c.underlying(ty));
            let cases: Vec<&'static str> = match self.c.kind(self.c.underlying(below)) {
                Ty::Enum(id, _) => {
                    let cases = self.c.program.enums[*id].cases.iter();
                    cases.map(|c| c.name.as_str()).collect()
                }
                _ => Vec::new(),
            };
            diagnostic = diagnostic.note("`if let … = …` tests a value and names its parts");
            diagnostic = match similar(name.name.as_str(), cases) {
                Some(better) => {
                    let better = if top {
                        better.to_owned()
                    } else {
                        format!(".{better}")
                    };
                    let title = format!("use `{better}`");
                    diagnostic.fix(FixStatus::Likely, title, name.span, better)
                }
                None => match self.as_binding(value, names.whole) {
                    Some((whole, new)) => diagnostic.fix(
                        FixStatus::Likely,
                        "take the value apart with `if let`",
                        whole,
                        new,
                    ),
                    None => diagnostic.fix(
                        FixStatus::Likely,
                        "use `_` for a part that doesn't matter",
                        name.span,
                        "_",
                    ),
                },
            };
            self.not_bound.push(name.name);
            self.report(diagnostic);
            return None;
        }
        if let Some(before) = names.bound.iter().find(|b| b.name.name == name.name) {
            let before = before.name.span;
            self.report(
                Diagnostic::error(
                    "match.duplicate_name",
                    name.span,
                    format!("this pattern binds `{}` twice", name.name),
                )
                .label(before, "the first time here"),
            );
            return None;
        }
        if let Some(first) = &names.first {
            let same = first.iter().find(|b| b.name.name == name.name).copied();
            let Some(same) = same else {
                // It may be a case of a type that isn't known.
                if self.c.is_unclear(ty) {
                    return None;
                }
                self.report(
                    Diagnostic::error(
                        "match.alternatives",
                        name.span,
                        format!("only this alternative binds `{}`", name.name),
                    )
                    .note("all alternatives bind the same names, so that the code can use them"),
                );
                return None;
            };
            self.c.index.refer(name.span, self.vars[same.var].def);
            if same.ty != ty && !self.c.has_error(ty) && !self.c.has_error(same.ty) {
                let (a, b) = (self.show(same.ty), self.show(ty));
                self.report(
                    Diagnostic::error(
                        "match.alternatives",
                        name.span,
                        format!(
                            "`{}` is a `{b}` here, and a `{a}` in the first alternative",
                            name.name
                        ),
                    )
                    .label(same.name.span, format!("a `{a}`")),
                );
            }
            names.bound.push(Bound { name, ..same });
            return Some(same.place);
        }
        let kind = match names.role {
            Role::Bind(kind) => kind,
            _ => VarKind::Pattern,
        };
        let (var, place) = self.bind_name(name, ty, kind);
        names.bound.push(Bound {
            name,
            ty,
            place,
            var,
        });
        Some(place)
    }

    /// Gives the names of a wrong pattern a meaning, so that their uses aren't errors too.
    pub(super) fn bind_unknown(&mut self, p: &'a ast::Pattern, names: &mut Names) {
        match &p.kind {
            PatternKind::Name(name) => {
                if matches!(names.role, Role::Test(_))
                    || names.bound.iter().any(|b| b.name.name == *name)
                {
                    return;
                }
                let name = Ident {
                    name: *name,
                    span: p.span,
                };
                self.bind(name, TypeTable::ERROR, false, names);
            }
            PatternKind::Case { args, .. } => {
                for p in args.iter().flatten() {
                    self.bind_unknown(p, names);
                }
            }
            PatternKind::Tuple(parts) => {
                for p in parts {
                    self.bind_unknown(p, names);
                }
            }
            PatternKind::Or(parts) => {
                if let Some(p) = parts.first() {
                    self.bind_unknown(p, names);
                }
            }
            _ => {}
        }
    }

    /// `a | b`
    fn alternatives(
        &mut self,
        all: &'a [ast::Pattern],
        ty: TyId,
        top: bool,
        names: &mut Names,
        mut each: impl FnMut(&mut Self, &'a ast::Pattern, &mut Names) -> (Pattern, PatKind),
    ) -> (Pattern, PatKind) {
        let are_cases = self.cases_in_alternatives(all, ty, top, names);
        let mut patterns = Vec::with_capacity(all.len());
        let mut pats = Vec::with_capacity(all.len());
        let from = names.bound.len();
        // An alternative inside of a later alternative follows the names of the outer first one.
        let outer = names.first.clone();
        let mut first: Vec<Bound> = Vec::new();
        for (i, p) in all.iter().enumerate() {
            let earlier = names.bound.split_off(from);
            if i == 1 {
                first = earlier;
            }
            if i > 0 && outer.is_none() {
                names.first = Some(first.clone());
            }
            let errors = self.c.diagnostics.len();
            let case = match p.kind {
                PatternKind::Name(name) if are_cases => self.enum_case(ty, name),
                _ => None,
            };
            let (ir, kind) = match case {
                Some((id, case)) => self.bare_case(id, case, ty, p.span),
                None => each(self, p, names),
            };
            if i > 0 && errors == self.c.diagnostics.len() && !self.c.is_unclear(ty) {
                let missing = first.iter().find(|b| {
                    let mut here = names.bound[from..].iter();
                    !here.any(|n| n.name.name == b.name.name)
                });
                if let Some(missing) = missing {
                    let name = missing.name;
                    self.report(
                        Diagnostic::error(
                            "match.alternatives",
                            p.span,
                            format!("this alternative doesn't bind `{}`", name.name),
                        )
                        .label(name.span, "the first one does")
                        .note(
                            "all alternatives bind the same names, so that the code can use them",
                        ),
                    );
                }
            }
            pats.push(Pat::new(p.span, kind));
            patterns.push(ir);
        }
        names.bound.truncate(from);
        if all.len() == 1 {
            first = names.bound.split_off(from);
        }
        names.bound.extend(first);
        names.first = outer;
        // After an error, alternatives can bind different names, which nothing after this expects.
        let consistent = patterns.windows(2).all(|p| binds(&p[0]) == binds(&p[1]));
        if !consistent {
            return (Pattern::Any, PatKind::Any);
        }
        (Pattern::Or(patterns), PatKind::Or(pats))
    }

    /// Checks that a pattern matches every value, as in a `let` without `else`.
    pub(super) fn must_always_match(
        &mut self,
        p: &'a ast::Pattern,
        Lowered { pat, is_wrong, .. }: &Lowered,
        ty: TyId,
        is_let: bool,
    ) {
        if *is_wrong || self.c.always_matches(ty, pat) {
            return;
        }
        let arm = patterns::Arm {
            pattern: pat.clone(),
            guarded: false,
        };
        let coverage = self.c.coverage(ty, &[arm]);
        let mut diagnostic = Diagnostic::error(
            "match.refutable",
            p.span,
            "this pattern doesn't match every value",
        );
        if let Some(missing) = coverage.missing.first() {
            let example = &missing.example;
            let is_case = matches!(self.c.kind(self.c.underlying(ty)), Ty::Enum(..));
            let dot = if is_case && example != "_" { "." } else { "" };
            diagnostic = diagnostic.note(format!("for example, not `{dot}{example}`"));
        }
        diagnostic = diagnostic.note(if is_let {
            "`let … = … else { … }` says what happens otherwise, with a block that leaves"
        } else {
            "`match` or `if let` in the loop can choose the items"
        });
        self.report(diagnostic);
    }

    /// `e is p`
    pub(super) fn is(
        &mut self,
        value: &'a ast::Expr,
        pattern: &'a ast::Pattern,
        span: Span,
    ) -> mosaic_ir::Expr {
        let tested = value.span;
        let value = self.value(value, None);
        let ty = value.ty;
        if let Ty::StateRef(comp) = *self.c.kind(ty) {
            return self.state_is(value, comp, pattern, span);
        }
        let lowered = self.pattern(pattern, ty, true, Role::Test(tested));
        if ty == TypeTable::ERROR {
            return mosaic_ir::Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        mosaic_ir::Expr::new(
            ExprKind::Is(Box::new(value), Box::new(lowered.ir)),
            TypeTable::BOOL,
            span,
        )
    }
}

fn some(span: Span, ir: Pattern, kind: PatKind) -> (Pattern, PatKind) {
    (
        Pattern::Some(Box::new(ir)),
        PatKind::Some(Box::new(Pat::new(span, kind))),
    )
}

/// The locals and cells that a pattern sets, sorted.
fn binds(p: &Pattern) -> Vec<(bool, u32)> {
    fn go(p: &Pattern, out: &mut Vec<(bool, u32)>) {
        match p {
            Pattern::Bind(PatternVar::Local(local)) => out.push((false, local.0)),
            Pattern::Bind(PatternVar::Cell(cell)) => out.push((true, cell.0)),
            Pattern::Some(p) => go(p, out),
            Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
                parts.iter().for_each(|p| go(p, out));
            }
            // All alternatives set the same.
            Pattern::Or(parts) => {
                if let Some(p) = parts.first() {
                    go(p, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    go(p, &mut out);
    out.sort_unstable();
    out
}
