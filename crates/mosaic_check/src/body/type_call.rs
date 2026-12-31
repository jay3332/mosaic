//! Calls of the name of a type: making values and converting them, as in `float(n)` and `Percent.from(x)`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Conversion, Dim, Expr, ExprKind, FuncBody, RefinedId, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::call::unit_word;
use super::infer::Given;
use super::raw::each_last;
use super::unknown::attaches;
use super::{Body, Want};
use crate::checker::Mention;
use crate::decl::{Def, TypeDef};
use crate::text::in_text;

const MAKE_COLOR: &str = "a color is written out, `#cc2827`, or made from numbers: `rgb(204, 40, 39)` from 0 to 255, and `oklch(0.6, 0.15, 30.0)`";

impl<'a> Body<'_, 'a> {
    pub(super) fn call_type_name(&mut self, def: TypeDef, given: Given<'a>, want: Want) -> Expr {
        let made = match def {
            TypeDef::Struct(id) => Some((id, self.c.struct_sig(id))),
            TypeDef::Alias(id) => self.c.alias_sig(id),
            _ => None,
        };
        if let Some((id, sig)) = made {
            return self.make_struct(id, sig, Vec::new(), given, want);
        }
        self.quietly(given);
        self.no_such_call(None, given);
        self.error(given.span)
    }

    pub(super) fn call_type(&mut self, ty: TyId, given: Given<'a>, want: Want) -> Expr {
        match self.c.kind(ty).clone() {
            Ty::Error => {
                self.quietly(given);
                self.error(given.span)
            }
            Ty::Struct(id, args) => {
                let known = args.iter().map(|a| Some(*a)).collect();
                let sig = self.c.struct_sig(id);
                self.make_struct(id, sig, known, given, want)
            }
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => self.convert_call(ty, given, want),
            _ => {
                self.quietly(given);
                self.no_such_call(Some(ty), given);
                self.error(given.span)
            }
        }
    }

    /// A type that can't be called, with what makes values of it instead.
    fn no_such_call(&mut self, ty: Option<TyId>, given: Given<'a>) {
        if let Some(diagnostic) = ty.and_then(|ty| self.motion_with_parts(ty, given)) {
            return self.report(diagnostic);
        }
        let text = self.shorten(given.name);
        let mut diagnostic = Diagnostic::error(
            "call.not_callable",
            given.name,
            format!("`{text}` can't be called"),
        );
        if ty.is_some() && ty == self.c.theme_ty() {
            diagnostic = diagnostic.note(
                "a view takes its theme as an argument, and gives it to everything inside: `Column(theme: Mine) { … }`",
            );
        }
        match ty.map(|ty| self.c.kind(ty)) {
            Some(Ty::Refined(_)) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("`{text}(…)` doesn't say what happens if the value isn't allowed"),
                )
                .note(format!("`{text}.from(…)` gives `none` then, and `{text}.clamp(…)` the nearest value that is"));
            }
            Some(Ty::Enum(id, _)) => {
                let cases = self.c.program.enums[*id].cases.iter().take(4);
                let cases: Vec<String> = cases.map(|c| format!("{text}.{}", c.name)).collect();
                diagnostic = diagnostic.note(format!(
                    "a value of it is one of its cases: {}",
                    crate::text::list_of_names(cases.iter())
                ));
            }
            Some(Ty::Str) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    "a value becomes a text inside of one: `\"$value\"`",
                );
                if let [arg] = given.args
                    && let Some(parens) = given.parens
                {
                    let new = in_text(self.c.text(arg.span));
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        "use an interpolation",
                        given.name.to(parens),
                        new,
                    );
                }
            }
            Some(Ty::Color) => diagnostic = diagnostic.note(MAKE_COLOR),
            Some(Ty::Opaque(_)) if let Some(func) = ty.and_then(|ty| self.maker_of(ty)) => {
                diagnostic = diagnostic.note(format!(
                    "a `{text}` belongs to a foreign library, whose functions make it, such as `{func}`"
                ));
            }
            _ => {
                let has_from = matches!(text.as_str(), "Set");
                if has_from {
                    diagnostic = diagnostic.note("`Set.from(items)` makes a set of a list, and `[a, b]` is one where a set is expected");
                } else if matches!(text.as_str(), "List" | "Map") {
                    diagnostic =
                        diagnostic.note("a list is written `[a, b]`, and a map `[key: value]`");
                }
            }
        }
        self.report(diagnostic);
    }

    /// A foreign function that gives a handle.
    fn maker_of(&self, handle: TyId) -> Option<Symbol> {
        let gives = |ty: TyId| match self.c.kind(ty) {
            Ty::Optional(inner) => *inner == handle,
            Ty::Tuple(parts) => parts.contains(&handle),
            _ => ty == handle,
        };
        let mut funcs = self.c.program.funcs.iter();
        let found = funcs.find(|f| matches!(f.body, FuncBody::Extern(..)) && gives(f.ret));
        found.map(|f| f.name)
    }

    pub(super) fn not_callable(&mut self, def: Def, given: Given<'a>) {
        let what = self.c.what(def);
        let text = self.shorten(given.name);
        let mut diagnostic = Diagnostic::error(
            "call.not_callable",
            given.name,
            format!("`{text}` is {what}, so it can't be called"),
        );
        if let Def::Other(id) = def
            && self.c.others[id].is_gesture()
        {
            diagnostic = diagnostic.note(attaches(&text));
        }
        if let Def::Service(id) = def {
            diagnostic = diagnostic.note(self.c.instead_of_service(id));
        }
        self.report(diagnostic);
    }

    /// The single argument of `float(x)` or `Percent.from(x)`.
    fn single(&mut self, given: Given<'a>, of: &str) -> Option<&'a ast::Expr> {
        if let [arg] = given.args
            && let ast::ArgKind::Value { name, value, .. } = &arg.kind
            && given.children.is_none()
        {
            if let Some(name) = name {
                self.report(Diagnostic::error(
                    "call.unknown_name",
                    name.span,
                    format!("`{of}` takes one value without a name"),
                ));
            }
            return Some(value);
        }
        self.quietly(given);
        self.report(Diagnostic::error(
            "call.arguments",
            given.parens.unwrap_or(given.name),
            format!("`{of}` takes one value"),
        ));
        None
    }

    /// `int64(n)`, `float(n)`, `px(x)`
    fn convert_call(&mut self, ty: TyId, given: Given<'a>, want: Want) -> Expr {
        let span = given.span;
        let name = self.show(ty);
        if matches!(
            ty,
            TypeTable::DURATION | TypeTable::RATIO | TypeTable::BYTES
        ) {
            self.quietly(given);
            let unit = match ty {
                TypeTable::DURATION => "1ms",
                TypeTable::RATIO => "1x",
                _ => "1b",
            };
            self.report(
                Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("`{name}(…)` doesn't say which unit is meant"),
                )
                .note(format!("multiply a number by the unit: `{unit} * n`")),
            );
            return self.error(span);
        }
        let Some(arg) = self.single(given, &name) else {
            return Expr::new(ExprKind::Error, ty, span);
        };
        let is_dimension = matches!(self.c.kind(ty), Ty::Dim(_));
        let through = if is_dimension { TypeTable::FLOAT } else { ty };
        // `float(items.fold(0, …))` converts what the call gives, and isn't a wish for another call.
        let is_call = matches!(arg.kind, ast::ExprKind::Call(_)) && through == TypeTable::FLOAT;
        let around = self.converted.len();
        each_last(arg, &mut |e| self.converted.push(e.span));
        let value = self.value(arg, (!is_call).then_some(through));
        self.converted.truncate(around);
        if value.ty == TypeTable::ERROR || value.ty == TypeTable::NEVER {
            return Expr {
                ty: if value.ty == TypeTable::NEVER {
                    value.ty
                } else {
                    ty
                },
                ..value
            };
        }
        let value = self.without_refinement(value);
        let is_u32 = matches!(self.c.kind(value.ty), Ty::Int(mosaic_ir::IntTy::U32));
        let converted = if through == TypeTable::FLOAT && is_u32 {
            Ok(Expr::new(
                ExprKind::Convert(Conversion::IntToFloat, Box::new(value)),
                through,
                span,
            ))
        } else {
            self.convert_whole(value, through)
        };
        match converted {
            Ok(value) if is_dimension => Expr::new(
                ExprKind::Convert(Conversion::Retag, Box::new(value)),
                ty,
                span,
            ),
            // `float(1.5)` changes nothing, but its place is the whole call.
            Ok(value) => Expr { span, ..value },
            Err(value) => {
                if let Some(lanes) = self.lanes_converted(&value, ty, arg.span, span) {
                    return lanes;
                }
                self.lossy(ty, &value, arg, given, want);
                // What reads a text gives an optional, so what is around this may be right.
                let is_text = *self.c.kind(value.ty) == Ty::Str;
                let ty = if is_text { TypeTable::ERROR } else { ty };
                Expr::new(ExprKind::Error, ty, span)
            }
        }
    }

    /// A conversion that could lose something.
    fn lossy(&mut self, ty: TyId, value: &Expr, arg: &'a ast::Expr, given: Given<'a>, want: Want) {
        // Where the number itself is needed, what is `none` needs another one.
        let needs_value = want.is_some_and(|w| !matches!(self.c.kind(w), Ty::Optional(_)));
        let (to, from) = (self.show(ty), self.show(value.ty));
        let text = self.c.text(arg.span).to_string();
        let simple = matches!(
            arg.kind,
            ast::ExprKind::Name(_)
                | ast::ExprKind::Member { .. }
                | ast::ExprKind::Call(_)
                | ast::ExprKind::Paren(_)
                | ast::ExprKind::Index(..)
        );
        let object = if simple {
            text.clone()
        } else {
            format!("({text})")
        };
        let whole = given.span;
        let mut diagnostic = Diagnostic::error(
            "type.conversion",
            given.name,
            format!("a `{from}` can't always become a `{to}` without losing something"),
        );
        let (a, b) = (self.c.kind(value.ty).clone(), self.c.kind(ty).clone());
        match (a, b) {
            (Ty::Float | Ty::Float32, Ty::Int(_)) if ty == TypeTable::INT => {
                diagnostic = diagnostic
                    .note(
                        "`round()`, `floor()`, `ceil()` and `truncate()` say how the fraction goes",
                    )
                    .fix(
                        FixStatus::Likely,
                        "round to the nearest whole number",
                        whole,
                        format!("{object}.round()"),
                    );
            }
            (Ty::Int(_) | Ty::Float, Ty::Float | Ty::Float32) => {
                if let Some(new) = self.as_float(value.ty, ty, arg.span) {
                    let title = format!("take the nearest `{to}`");
                    diagnostic = diagnostic.fix(FixStatus::Likely, title, whole, new);
                }
            }
            (Ty::Float | Ty::Float32 | Ty::Int(_), Ty::Int(_)) => {
                if let Some(new) = self.fallible(value.ty, ty, arg.span) {
                    diagnostic = diagnostic.note(format!(
                        "`{new}` gives a `{to}?`, which is `none` for a number that doesn't fit"
                    ));
                    diagnostic = or_none(diagnostic, new, whole, needs_value);
                }
            }
            (Ty::Dim(Dim::Deg), Ty::Float) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` has a unit, so it isn't clear which number is meant"),
                );
                diagnostic = super::mismatch::as_number(diagnostic, &object, whole);
            }
            (Ty::Dim(_), Ty::Float | Ty::Float32 | Ty::Int(_)) => {
                let unit = unit_word(value.ty);
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` has a unit, so it isn't clear which number is meant"),
                )
                .fix(
                    FixStatus::Likely,
                    format!(
                        "divide by a unit: the number of `{}`",
                        unit.trim_start_matches('1')
                    ),
                    whole,
                    match ty {
                        TypeTable::FLOAT32 => format!("({object} / {unit}).to_float32()"),
                        _ => format!("{object} / {unit}"),
                    },
                );
                diagnostic = super::mismatch::with_radians(diagnostic, self.c.underlying(value.ty));
            }
            (Ty::Str, Ty::Int(_) | Ty::Float) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a text doesn't always hold a `{to}`"),
                )
                .note(format!(
                    "`{to}.parse({text})` gives a `{to}?`, which is `none` for other texts"
                ));
                diagnostic = or_none(
                    diagnostic,
                    format!("{to}.parse({text})"),
                    whole,
                    needs_value,
                );
            }
            (Ty::Optional(_), _) => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` can be `none`, which isn't a `{to}`"),
                )
                .note("`??` gives another value in that case");
            }
            _ => {
                diagnostic = Diagnostic::error(
                    "type.conversion",
                    given.name,
                    format!("a `{from}` isn't a number, so it can't become a `{to}`"),
                );
            }
        }
        self.report(diagnostic);
    }

    /// `Percent.from(x)`
    pub(super) fn refined_from(&mut self, id: RefinedId, given: Given<'a>) -> Expr {
        let name = self.c.program.refined[id].name;
        let ty = self.c.ty(Ty::Refined(id));
        let ret = self.c.optional(ty);
        let Some(arg) = self.single(given, &format!("{name}.from")) else {
            return Expr::new(ExprKind::Error, ret, given.span);
        };
        let base = self.c.program.refined[id].base;
        let value = self.check(arg, base);
        for condition in self.c.conditions(id) {
            self.mention(Mention::Func(condition), given.span);
        }
        Expr::new(ExprKind::CheckRefined(id, Box::new(value)), ret, given.span)
    }

    /// `Percent.clamp(x)`, for conditions that are a range.
    pub(super) fn refined_clamp(&mut self, id: RefinedId, given: Given<'a>) -> Expr {
        let name = self.c.program.refined[id].name;
        let ty = self.c.ty(Ty::Refined(id));
        let base = self.c.program.refined[id].base;
        let Some(arg) = self.single(given, &format!("{name}.clamp")) else {
            return Expr::new(ExprKind::Error, ty, given.span);
        };
        let value = self.check(arg, base);
        self.clamp_into(id, value, given)
    }
}

/// What to do about a conversion that can fail: `new`, whose value can be `none`. Which value stands for `none` is for the program to say, so no
/// fix writes one.
fn or_none(diagnostic: Diagnostic, new: String, whole: Span, needs_value: bool) -> Diagnostic {
    if needs_value {
        diagnostic.note(super::mismatch::ASK_FIRST)
    } else {
        let title = "use `none` where there is no such number";
        diagnostic.fix(FixStatus::Likely, title, whole, new)
    }
}
