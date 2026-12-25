//! `count:` and `free:`: memory that a function in C gives, and that a program copies right after the call.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{BinaryOp, Count, ExternId, Memory, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Expr, ExprKind, Given, NumberValue};

use super::border::At;
use super::{Declared, Head, Lang};
use crate::checker::Checker;
use crate::text::similar;

const READS: &str = "a count is made of parameters, `out` values, whole numbers, `+`, `-`, `*`, `/`, `count` of a list, and functions and constants of this block";

/// What can be copied from the memory of C.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    Text,
    Items,
}

impl<'a> Checker<'a> {
    /// What a result or an `out` value of this type is a copy of, or `None` if it isn't one.
    pub(super) fn kept(&self, lang: Lang, ty: TyId) -> Option<Kept> {
        if lang != Lang::C {
            return None;
        }
        let mut ty = self.underlying(ty);
        if let Ty::Optional(inner) = self.kind(ty) {
            ty = self.underlying(*inner);
        }
        match self.kind(ty) {
            Ty::Str => Some(Kept::Text),
            Ty::List(_) => {
                let fits = self.crosses(lang, ty, At::Argument, None).is_ok();
                fits.then_some(Kept::Items)
            }
            _ => None,
        }
    }

    /// Reads `count:` and `free:` of all functions in a block, when their heads are known.
    pub(super) fn foreign_memory(&mut self, library: ExternId) {
        let Some(lang) = self.externs[library].lang else {
            return;
        };
        let heads = std::mem::take(&mut self.externs[library].heads);
        for (i, head) in heads.iter().enumerate() {
            let mut all = Vec::new();
            for (ty, at, given) in &head.gives {
                all.push(self.memory(library, lang, &heads, i, (*ty, *at), *given));
            }
            if all.iter().any(|memory| *memory != Memory::default()) {
                self.program.externs[library].funcs[head.index as usize].memory = all;
            }
        }
        self.externs[library].heads = heads;
    }

    fn memory(
        &mut self,
        library: ExternId,
        lang: Lang,
        heads: &[Head<'a>],
        of: usize,
        (ty, at): (TyId, Span),
        given: Option<&'a Given>,
    ) -> Memory {
        let mut memory = Memory::default();
        let kept = self.kept(lang, ty);
        if kept == Some(Kept::Items) && given.is_none_or(|given| given.count.is_none()) {
            let shown = self.show(ty);
            self.report(
                Diagnostic::error(
                    "extern.count",
                    at,
                    format!("C gives an address, and nobody knows how many items of this `{shown}` are there"),
                )
                .note("write behind the type where the count is, such as `count: size`"),
            );
        }
        let Some(given) = given else {
            return memory;
        };
        if lang != Lang::C {
            self.report(
                Diagnostic::error(
                    "extern.count",
                    given.span,
                    format!(
                        "only C needs this, and the function is written in {}",
                        lang.name()
                    ),
                )
                .note("a value of another language knows how long it is, and who frees it"),
            );
            return memory;
        }
        if kept.is_none() {
            if self.underlying(ty) != TypeTable::ERROR {
                let shown = self.show(ty);
                self.report(
                    Diagnostic::error(
                        "extern.count",
                        given.span,
                        format!("a `{shown}` isn't copied from the memory of C"),
                    )
                    .note("only `Bytes`, lists of numbers and `string` are"),
                );
            }
            return memory;
        }
        memory.count = given
            .count
            .as_ref()
            .and_then(|count| self.count(library, heads, of, count));
        if let Some(free) = &given.free {
            let is_name = free
                .value
                .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && free
                    .value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_');
            if is_name {
                memory.free = Some(free.value.clone());
            } else {
                self.report(Diagnostic::error(
                    "extern.free",
                    free.span,
                    "`free:` needs the name of a function in C, which gets the address",
                ));
            }
        }
        memory
    }

    /// Reads the expression after `count:` of the function `of`.
    fn count(
        &mut self,
        library: ExternId,
        heads: &[Head<'a>],
        of: usize,
        e: &'a Expr,
    ) -> Option<Count> {
        match &e.kind {
            ExprKind::Paren(inner) => self.count(library, heads, of, inner),
            ExprKind::Number(number) if number.unit.is_none() => match number.value {
                NumberValue::Int(n) if i64::try_from(n).is_ok() => Some(Count::Number(n as i64)),
                _ => self.no_count(e.span, "a count is a whole number".into()),
            },
            ExprKind::Binary(op, a, b) => {
                let op = match op {
                    ast::BinaryOp::Add => BinaryOp::Add,
                    ast::BinaryOp::Sub => BinaryOp::Sub,
                    ast::BinaryOp::Mul => BinaryOp::Mul,
                    ast::BinaryOp::Div => BinaryOp::Div,
                    _ => {
                        return self
                            .no_count(e.span, "a count can't be worked out like this".into());
                    }
                };
                let a = self.count(library, heads, of, a);
                let b = self.count(library, heads, of, b);
                Some(Count::Binary(op, Box::new(a?), Box::new(b?)))
            }
            ExprKind::Name(name) => {
                let (count, ty) = self.count_name(library, &heads[of], *name, e.span)?;
                if matches!(self.kind(self.underlying(ty)), Ty::Int(_)) {
                    return Some(count);
                }
                self.not_whole(e.span, name.as_str(), ty)
            }
            ExprKind::Member {
                object,
                name,
                optional: false,
            } if name.name == "count"
                && let ExprKind::Name(list) = &object.kind =>
            {
                let (count, ty) = self.count_name(library, &heads[of], *list, object.span)?;
                match (count, self.kind(self.underlying(ty))) {
                    (_, Ty::Error) => None,
                    (Count::Param(at), Ty::List(_))
                        if !heads[of].ast.params[at as usize].is_out =>
                    {
                        Some(Count::Items(at))
                    }
                    _ => self.no_count(
                        e.span,
                        format!("`{list}` isn't a list that the function gets"),
                    ),
                }
            }
            ExprKind::Call(call) => self.count_call(library, heads, of, e.span, call),
            ExprKind::Error => None,
            _ => self.no_count(e.span, "a count can't be worked out like this".into()),
        }
    }

    fn no_count(&mut self, at: Span, message: String) -> Option<Count> {
        self.report(Diagnostic::error("extern.count", at, message).note(READS));
        None
    }

    fn not_whole(&mut self, at: Span, name: &str, ty: TyId) -> Option<Count> {
        if self.underlying(ty) == TypeTable::ERROR {
            return None;
        }
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "extern.count",
            at,
            format!("a count is a whole number, and `{name}` is a `{shown}`"),
        );
        if matches!(self.kind(self.underlying(ty)), Ty::List(_)) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "take how many items it has",
                at,
                format!("{name}.count"),
            );
        }
        self.report(diagnostic);
        None
    }

    /// A parameter or a constant, with its type.
    fn count_name(
        &mut self,
        library: ExternId,
        head: &Head<'a>,
        name: Symbol,
        at: Span,
    ) -> Option<(Count, TyId)> {
        let params = &head.ast.params;
        if let Some(i) = params.iter().position(|p| p.name.name == name) {
            return Some((Count::Param(i as u32), head.params[i]));
        }
        let consts = self.externs[library]
            .funcs
            .iter()
            .filter_map(|(id, of)| match of {
                Declared::Const(name, _) => Some((*id, name.name)),
                Declared::Func(..) => None,
            });
        let consts: Vec<_> = consts.collect();
        if let Some((id, _)) = consts.iter().find(|(_, known)| *known == name) {
            if let Some(def) = self.funcs[*id].def {
                self.index.refer(at, def);
            }
            return Some((
                Count::Const(name.as_str().to_owned()),
                self.program.funcs[*id].ret,
            ));
        }
        let known = params.iter().map(|p| p.name.name);
        let known: Vec<Symbol> = known.chain(consts.iter().map(|c| c.1)).collect();
        self.unknown_in_count(at, name, "a parameter or constant", &known);
        None
    }

    fn unknown_in_count(&mut self, at: Span, name: Symbol, what: &str, known: &[Symbol]) {
        let mut diagnostic = Diagnostic::error(
            "extern.count",
            at,
            format!("there is no `{name}` here that a count could use as {what}"),
        );
        diagnostic = match similar(name.as_str(), known.iter().map(|known| known.as_str())) {
            Some(better) => {
                diagnostic.fix(FixStatus::Likely, format!("use `{better}`"), at, better)
            }
            None => diagnostic.note(READS),
        };
        self.report(diagnostic);
    }

    /// `size(statement, column)`
    fn count_call(
        &mut self,
        library: ExternId,
        heads: &[Head<'a>],
        of: usize,
        at: Span,
        call: &'a ast::Call,
    ) -> Option<Count> {
        let ExprKind::Name(name) = call.callee.kind else {
            return self.no_count(at, "a count can't be worked out like this".into());
        };
        let Some(called) = heads.iter().find(|head| head.ast.name.name == name) else {
            let known: Vec<Symbol> = heads.iter().map(|head| head.ast.name.name).collect();
            self.unknown_in_count(call.callee.span, name, "a function", &known);
            return None;
        };
        let index = called.index as usize;
        let func = &self.program.externs[library].funcs[index];
        let foreign = func.foreign.clone();
        if let Some(def) = self.funcs[func.func].def {
            self.index.refer(call.callee.span, def);
        }
        if called.ast.is_async {
            return self.no_count(
                call.callee.span,
                format!("`{name}` is `async`, and the count is needed right after the call"),
            );
        }
        let is_whole = match called.gives[..] {
            [(ty, ..)] => {
                !called.ast.params.iter().any(|p| p.is_out)
                    && matches!(self.kind(self.underlying(ty)), Ty::Int(_) | Ty::Error)
            }
            _ => false,
        };
        if !is_whole {
            return self.no_count(
                call.callee.span,
                format!("`{name}` doesn't give a single whole number, as a count is"),
            );
        }
        let args = call.args.as_deref().unwrap_or_default();
        if args.len() != called.params.len() || call.children.is_some() {
            return self.no_count(
                at,
                format!(
                    "`{name}` gets {1} of the {0} values that it needs",
                    called.params.len(),
                    args.len()
                ),
            );
        }
        let mut all = Vec::new();
        for (arg, wanted) in args.iter().zip(&called.params) {
            let ArgKind::Value {
                mode: ArgMode::Plain,
                value,
                ..
            } = &arg.kind
            else {
                return self.no_count(
                    arg.span,
                    "a function in a count gets values in order".into(),
                );
            };
            all.push(self.count_arg(library, heads, of, *wanted, value)?);
        }
        Some(Count::Call(
            foreign.unwrap_or_else(|| name.as_str().to_owned()),
            all,
        ))
    }

    /// An argument of a function in a count, which has the type that the function wants.
    fn count_arg(
        &mut self,
        library: ExternId,
        heads: &[Head<'a>],
        of: usize,
        wanted: TyId,
        e: &'a Expr,
    ) -> Option<Count> {
        let wanted = self.underlying(wanted);
        let is_whole = matches!(self.kind(wanted), Ty::Int(_));
        let head = &heads[of];
        let count = match &e.kind {
            ExprKind::Name(name) => {
                let (count, ty) = self.count_name(library, head, *name, e.span)?;
                let ty = self.underlying(ty);
                let is_out =
                    matches!(count, Count::Param(at) if head.ast.params[at as usize].is_out);
                let is_one = !matches!(self.kind(ty), Ty::List(_) | Ty::Struct(..));
                if ty == TypeTable::ERROR || wanted == TypeTable::ERROR {
                    return None;
                }
                if ty == wanted && is_one && (is_whole || !is_out) {
                    return Some(count);
                }
                None
            }
            ExprKind::Number(_) | ExprKind::Member { .. } if is_whole => {
                return self.count(library, heads, of, e);
            }
            _ => None,
        };
        if count.is_none() {
            let shown = self.show(wanted);
            self.report(
                Diagnostic::error(
                    "extern.count",
                    e.span,
                    format!("the function wants a `{shown}` here"),
                )
                .note("in a count, a function gets parameters, constants and whole numbers as they are"),
            );
        }
        count
    }
}
