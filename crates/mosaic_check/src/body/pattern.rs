//! Patterns: which names they bind, and what they match.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Dim, EnumId, ExprKind, Pattern, PatternVar, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, PatternKind};

use super::{Body, VarId, VarKind};
use crate::checker::Checker;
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
}

/// Names that a pattern has bound so far.
struct Names {
    role: Role,
    /// It is fine if the pattern doesn't match.
    can_fail: bool,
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
        let (ir, kind) = if opens {
            self.opened(p, ty, &mut names)
        } else {
            self.one(p, ty, true, &mut names)
        };
        Lowered {
            ir,
            pat: Pat::new(p.span, kind),
        }
    }

    /// The pattern of an arm, or one of its alternatives.
    fn opened(&mut self, p: &'a ast::Pattern, ty: TyId, names: &mut Names) -> (Pattern, PatKind) {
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
                some(p.span, ir, kind)
            }
        }
    }

    /// A pattern for a type as it is. `top` says that it isn't inside of another one.
    fn one(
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
        match self.bind(name, ty, top, names) {
            Some(var) => {
                if found.is_some()
                    && names.can_fail
                    && let Some(bound) = names.bound.last()
                {
                    self.vars[bound.var].like_case = true;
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
        let text = &self.c.project.sources.file(value.file).text;
        let mut whole = value.to(pattern);
        let mut new = format!("let {} = {}", self.c.text(pattern), self.c.text(value));
        // A `let` stands by itself between commas.
        let before = text[..value.start as usize].trim_end();
        if let Some(before) = before.strip_suffix("&&") {
            whole.start = before.trim_end().len() as u32;
            new.insert_str(0, ", ");
        } else if !before.ends_with("if") {
            return None;
        }
        let after = text[pattern.end as usize..].trim_start();
        if after.starts_with("&&") {
            whole.end = (text.len() - after.len() + 2) as u32;
            new.push(',');
        } else if !after.starts_with('{') {
            return None;
        }
        Some((whole, new))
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
    fn bind_unknown(&mut self, p: &'a ast::Pattern, names: &mut Names) {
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
            if i > 0 && errors == self.c.diagnostics.len() {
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

    // Cases

    /// The case with a name, if values of the type are of an enum that has it, or can be `none`.
    pub(super) fn enum_case(&self, ty: TyId, name: Symbol) -> Option<(EnumId, u32)> {
        let below = self.c.below_optionals(self.c.underlying(ty));
        match *self.c.kind(self.c.underlying(below)) {
            Ty::Enum(id, _) => Some((id, self.case_of(id, name)?)),
            _ => None,
        }
    }

    fn case_of(&self, id: EnumId, name: Symbol) -> Option<u32> {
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
    fn any_payload(&self, id: EnumId, case: u32) -> (Pattern, PatKind) {
        let count = self.c.program.enums[id].cases[case as usize].payload.len();
        (
            Pattern::Variant(case, vec![Pattern::Any; count]),
            PatKind::Case(case, None),
        )
    }

    fn unknown_case(&mut self, id: EnumId, ty: TyId, name: Ident) {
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
        } else if names.len() <= 12 {
            diagnostic = diagnostic.note(format!(
                "it has {}; `_` matches the rest",
                crate::text::list_of_names(names.iter())
            ));
        }
        self.report(diagnostic);
    }

    fn case_pattern(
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
            let mut diagnostic = Diagnostic::error(
                "match.pattern_type",
                p.span,
                format!(
                    "`{}` is a case of an enum, and the value is a `{shown}`",
                    name.name
                ),
            );
            if let ("some" | "Some", Some([inner])) = (name.name.as_str(), args) {
                diagnostic = diagnostic
                    .note("a value that is there has no case of its own: `case x` takes it, and `case none` is for the other")
                    .fix(FixStatus::Certain, "leave out the case", p.span, self.c.text(inner.span));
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

    fn literal(&mut self, e: &'a ast::Expr, ty: TyId) -> (Pattern, PatKind) {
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
            Const::Void => return nothing,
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

    fn range_pattern(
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

    /// Checks that a pattern matches every value, as in a `let` without `else`.
    pub(super) fn must_always_match(
        &mut self,
        p: &'a ast::Pattern,
        pat: &Pat,
        ty: TyId,
        is_let: bool,
    ) {
        if self.c.always_matches(ty, pat) {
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
