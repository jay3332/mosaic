//! Conversions that happen by themselves where a type is expected.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    Arm, BinaryOp, Const, Conversion, Dim, Expr, ExprKind, FuncId, IntTy, Pattern, RefinedId, Stmt,
    StmtKind, Ty, TyId, TypeTable,
};

use super::Body;
use crate::checker::{Checker, Mention};
use crate::decl::{Head, MemberKind};

/// One change on the way from a type to another.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Without looking at the value.
    Convert(Conversion, TyId),
    /// Into a refinement type, whose condition must hold.
    Prove(RefinedId, TyId),
    /// Into a case with one part.
    Case(TyId, u32),
    /// By a function of the library with one parameter, such as `Insets.all`.
    Call(FuncId, TyId),
    /// Into a struct with the value in this field, which can be optional there, and the others have their defaults.
    Field(TyId, usize),
    /// `true` and `false` become these cases or numbers.
    Bool(TyId),
    /// The same for a `bool?` and a `Tristate`, whose `.unset` is `none`.
    MaybeBool(TyId),
}

impl Checker<'_> {
    /// The steps from a type to another, if there is an implicit conversion.
    fn conversion(&mut self, from: TyId, to: TyId) -> Option<Vec<Step>> {
        if from == to {
            return Some(Vec::new());
        }
        if from == TypeTable::NEVER {
            return Some(vec![Step::Convert(Conversion::FromNever, to)]);
        }
        if let Ty::Optional(inner) = *self.kind(to) {
            let mut steps = self.conversion(from, inner)?;
            steps.push(Step::Convert(Conversion::Wrap, to));
            return Some(steps);
        }
        if let Ty::Refined(id) = *self.kind(to)
            && !self.is_among_bases(from, to)
        {
            let base = self.program.refined[id].base;
            let mut steps = self.conversion(from, base)?;
            // The proof for this type includes those for what it is based on.
            if let Some(last) = steps.last_mut()
                && let Step::Prove(_, base) = *last
            {
                *last = Step::Convert(Conversion::Refine, base);
            }
            steps.push(Step::Prove(id, to));
            return Some(steps);
        }
        if let Ty::Refined(id) = *self.kind(from) {
            let base = self.program.refined[id].base;
            let mut steps = vec![Step::Convert(Conversion::Refine, base)];
            steps.extend(self.conversion(base, to)?);
            return Some(steps);
        }
        self.row(from, to).map(|step| vec![step])
    }

    fn is_among_bases(&self, mut ty: TyId, wanted: TyId) -> bool {
        while let Ty::Refined(id) = self.kind(ty) {
            ty = self.program.refined[*id].base;
            if ty == wanted {
                return true;
            }
        }
        false
    }

    /// The row of the table of conversions for two types.
    fn row(&mut self, from: TyId, to: TyId) -> Option<Step> {
        let convert = |how| Some(Step::Convert(how, to));
        match (self.kind(from).clone(), self.kind(to).clone()) {
            (Ty::Int(a), Ty::Int(b)) => {
                let ((least, greatest), (low, high)) = (a.range(), b.range());
                (low <= least && greatest <= high)
                    .then_some(Step::Convert(Conversion::IntToInt, to))
            }
            (Ty::Int(int), Ty::Float) if int == IntTy::I32 || int.bits() < 32 => {
                convert(Conversion::IntToFloat)
            }
            (Ty::Int(int), Ty::Float32) if int.bits() < 32 => convert(Conversion::IntToFloat),
            (Ty::Float32, Ty::Float) => convert(Conversion::FloatToFloat),
            (Ty::Dim(Dim::Ratio), Ty::Float) => convert(Conversion::Retag),
            (Ty::Str, Ty::View) => convert(Conversion::TextView),
            (Ty::Bool, Ty::Dim(Dim::Fr)) => Some(Step::Bool(to)),
            (_, Ty::Enum(id, _)) if self.lang.enums.values().any(|e| *e == id) => {
                self.style_case(from, to)
            }
            (_, Ty::Struct(id, _)) if self.lang.structs.values().any(|s| *s == id) => {
                let name = self.program.structs[id].name;
                match (from, name.as_str()) {
                    (TypeTable::PX, "Insets" | "Corners") => {
                        let func = self.static_func(Head::Struct(id), "all")?;
                        Some(Step::Call(func, to))
                    }
                    (TypeTable::COLOR, "Border") => Some(Step::Field(to, 0)),
                    (TypeTable::PX, "Offset") => Some(Step::Field(to, 0)),
                    (TypeTable::RATIO, "Offset") => Some(Step::Field(to, 1)),
                    (_, "Motions") if self.is_motion(from) => Some(Step::Field(to, 0)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn style_case(&mut self, from: TyId, to: TyId) -> Option<Step> {
        let Ty::Enum(id, _) = *self.kind(to) else {
            return None;
        };
        let name = self.program.enums[id].name;
        let case = match (name.as_str(), from) {
            ("Extent", TypeTable::PX) => "length",
            ("Extent", TypeTable::RATIO) => "part",
            ("Extent", TypeTable::FR) => "weight",
            ("Tracks" | "ColumnSpan", TypeTable::INT) => "count",
            ("Tracks", _) => match *self.kind(from) {
                Ty::List(item) if self.is_extent(item) => "list",
                _ => return None,
            },
            ("Paint", TypeTable::COLOR) => "solid",
            ("Label", TypeTable::STR) => "text",
            ("Tristate", TypeTable::BOOL) => return Some(Step::Bool(to)),
            ("Tristate", _) if matches!(self.kind(from), Ty::Optional(TypeTable::BOOL)) => {
                return Some(Step::MaybeBool(to));
            }
            _ => return None,
        };
        self.case_number(to, case).map(|c| Step::Case(to, c))
    }

    fn is_extent(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            Ty::Enum(id, _) => self.lang.enums.get(&Symbol::new("Extent")) == Some(id),
            _ => false,
        }
    }

    fn is_motion(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            Ty::Enum(id, _) => self.lang.enums.get(&Symbol::new("Motion")) == Some(id),
            _ => false,
        }
    }

    /// The number of a case by its name.
    pub(crate) fn case_number(&self, ty: TyId, name: &str) -> Option<u32> {
        let Ty::Enum(id, _) = self.kind(ty) else {
            return None;
        };
        let cases = &self.program.enums[*id].cases;
        cases.iter().position(|c| c.name == name).map(|i| i as u32)
    }

    fn static_func(&self, head: Head, name: &str) -> Option<FuncId> {
        let found = self.by_name.get(&(head, Symbol::new(name)))?;
        found.iter().find_map(|m| match self.members[*m].kind {
            MemberKind::Static(func) => Some(func),
            _ => None,
        })
    }
}

impl<'a> Body<'_, 'a> {
    /// Whether a value of a type could go where another is expected. What must be proved is left out.
    pub(super) fn fits(&mut self, from: TyId, to: TyId) -> bool {
        self.c.has_error(from) || self.c.has_error(to) || self.c.conversion(from, to).is_some()
    }

    /// Converts a value to the type of its place, or reports that it can't be done.
    pub(super) fn convert(&mut self, value: Expr, to: TyId, span: Span) -> Expr {
        match self.try_convert(value, to) {
            Ok(value) => value,
            Err(value) => {
                self.mismatch(&value, to, span);
                Expr::new(ExprKind::Error, to, value.span)
            }
        }
    }

    /// Converts a value, or gives it back. Reports a whole number that has lost its rest in a division and becomes a `float`.
    pub(super) fn try_convert(&mut self, value: Expr, to: TyId) -> Result<Expr, Expr> {
        if !self.converted.contains(&value.span)
            && let Some(lost) = self.lost_fraction(&value, self.c.below_optionals(to))
        {
            self.report(lost);
            return Ok(Expr::new(ExprKind::Error, to, value.span));
        }
        self.convert_whole(value, to)
    }

    /// The same where the whole number is meant, as in `float(i / columns)` and `height * (i / columns)`.
    pub(super) fn convert_whole(&mut self, value: Expr, to: TyId) -> Result<Expr, Expr> {
        if value.ty == to || self.c.is_open(to) {
            return Ok(value);
        }
        if self.c.has_error(value.ty) || self.c.has_error(to) {
            return Ok(Expr::new(ExprKind::Error, to, value.span));
        }
        let Some(steps) = self.c.conversion(value.ty, to) else {
            return Err(value);
        };
        Ok(steps
            .into_iter()
            .fold(value, |value, step| self.step(value, step)))
    }

    fn step(&mut self, value: Expr, step: Step) -> Expr {
        let span = value.span;
        match step {
            Step::Convert(how, to) => constant(&value, how, to)
                .unwrap_or_else(|| Expr::new(ExprKind::Convert(how, Box::new(value)), to, span)),
            Step::Prove(id, to) => {
                self.prove(id, &value, span);
                Expr::new(
                    ExprKind::Convert(Conversion::Refine, Box::new(value)),
                    to,
                    span,
                )
            }
            Step::Case(to, case) => Expr::new(ExprKind::Variant(case, vec![value]), to, span),
            Step::Call(func, to) => {
                self.mention(Mention::Func(func), span);
                Expr::new(ExprKind::Call(func, Vec::new(), vec![value]), to, span)
            }
            Step::Field(to, index) => {
                let Ty::Struct(id, _) = *self.c.kind(to) else {
                    return self.error(span);
                };
                let fields = &self.c.program.structs[id].fields;
                let types: Vec<TyId> = fields.iter().map(|f| f.ty).collect();
                let field = types.get(index).copied().unwrap_or(value.ty);
                let is_there = matches!(self.c.kind(field), Ty::Optional(of) if *of == value.ty);
                let mut value = Some(if is_there {
                    Expr::new(
                        ExprKind::Convert(Conversion::Wrap, Box::new(value)),
                        field,
                        span,
                    )
                } else {
                    value
                });
                let mut values = Vec::with_capacity(types.len());
                for (i, ty) in types.into_iter().enumerate() {
                    let given = value.take_if(|_| i == index);
                    let of = crate::decl::DefaultOf::Field(id, i as u32);
                    values.push(given.unwrap_or_else(|| self.use_default(of, &[], ty, span)));
                }
                Expr::new(ExprKind::Struct(values), to, span)
            }
            Step::Bool(to) => {
                let result = |c: &Checker<'_>, on: bool| {
                    let kind = if to == TypeTable::FR {
                        ExprKind::Const(Const::Float(if on { 1.0 } else { 0.0 }))
                    } else {
                        let case = c.case_number(to, if on { "on" } else { "off" });
                        ExprKind::Variant(case.unwrap_or(0), Vec::new())
                    };
                    Expr::new(kind, to, span)
                };
                if let ExprKind::Const(Const::Bool(on)) = value.kind {
                    return result(self.c, on);
                }
                let arms = [true, false].map(|on| Arm {
                    pattern: Pattern::Const(Const::Bool(on)),
                    guard: None,
                    body: result(self.c, on),
                });
                Expr::new(ExprKind::Match(Box::new(value), arms.into()), to, span)
            }
            Step::MaybeBool(to) => {
                let on = |on: bool| Pattern::Some(Box::new(Pattern::Const(Const::Bool(on))));
                let cases = [
                    ("on", on(true)),
                    ("off", on(false)),
                    ("unset", Pattern::None),
                ];
                let arms = cases.map(|(name, pattern)| {
                    let case = self.c.case_number(to, name).unwrap_or(0);
                    Arm {
                        pattern,
                        guard: None,
                        body: Expr::new(ExprKind::Variant(case, Vec::new()), to, span),
                    }
                });
                Expr::new(ExprKind::Match(Box::new(value), arms.into()), to, span)
            }
        }
    }

    // Refinement types

    /// `Percent.clamp(x)`
    pub(super) fn clamp_into(
        &mut self,
        id: RefinedId,
        value: Expr,
        given: super::infer::Given<'a>,
    ) -> Expr {
        let ty = self.c.ty(Ty::Refined(id));
        let name = self.c.program.refined[id].name;
        let span = given.span;
        if self.c.has_error(value.ty) {
            return Expr::new(ExprKind::Error, ty, span);
        }
        let (low, high) = match self.limits(id) {
            Ok(limits) => limits,
            Err(why) => {
                self.report(
                    Diagnostic::error(
                        "type.unknown_member",
                        given.name,
                        format!("`{name}` has no `clamp`, because {why}"),
                    )
                    .note(format!(
                        "`{name}.from(…)` gives a `{name}?`, which is `none` for other values"
                    )),
                );
                return Expr::new(ExprKind::Error, ty, span);
            }
        };
        let base = value.ty;
        let mut value = value;
        if let (Some(limit @ Const::Float(_)), None) = (&low, &high) {
            let value = self.at_least(value, limit.clone());
            return Expr::new(
                ExprKind::Convert(Conversion::Refine, Box::new(value)),
                ty,
                span,
            );
        }
        // `max` before `min`, as in `clamp`. Both are functions of the library.
        for (limit, func) in [(low, self.c.lang.max), (high, self.c.lang.min)] {
            let (Some(limit), Some(func)) = (limit, func) else {
                continue;
            };
            let limit = Expr::new(ExprKind::Const(limit), base, span);
            self.mention(Mention::Func(func), given.name);
            value = Expr::new(
                ExprKind::Call(func, vec![base], vec![value, limit]),
                base,
                span,
            );
        }
        Expr::new(
            ExprKind::Convert(Conversion::Refine, Box::new(value)),
            ty,
            span,
        )
    }

    /// `if value >= limit { value } else { limit }`, which is never NaN: `max` would give that back.
    fn at_least(&mut self, value: Expr, limit: Const) -> Expr {
        let (ty, span) = (value.ty, value.span);
        let name = self.temporary(ty, span);
        let known = Expr::new(ExprKind::Local(name), ty, span);
        let base = self.c.underlying(ty);
        let left = self.without_refinement(known.clone());
        let right = Expr::new(ExprKind::Const(limit.clone()), base, span);
        let condition = Expr::new(
            ExprKind::Binary(BinaryOp::Ge, Box::new(left), Box::new(right)),
            TypeTable::BOOL,
            span,
        );
        let limit = Expr::new(ExprKind::Const(limit), ty, span);
        let one = ExprKind::If(Box::new(condition), Box::new(known), Some(Box::new(limit)));
        let first = Stmt {
            kind: StmtKind::Let(name, value),
            span,
        };
        let one = Expr::new(one, ty, span);
        Expr::new(ExprKind::Block(vec![first], Some(Box::new(one))), ty, span)
    }
}

/// The result of a conversion of a constant, which is easier to read and to look into than the conversion.
fn constant(value: &Expr, how: Conversion, to: TyId) -> Option<Expr> {
    let ExprKind::Const(constant) = &value.kind else {
        return None;
    };
    let new = match (how, constant) {
        (Conversion::IntToInt, Const::Int(_))
        | (Conversion::Retag | Conversion::FloatToFloat, Const::Float(_)) => constant.clone(),
        // Exact: only integers of 32 bits and fewer get here.
        (Conversion::IntToFloat, Const::Int(n)) => Const::Float(*n as f64),
        _ => return None,
    };
    Some(Expr::new(ExprKind::Const(new), to, value.span))
}
