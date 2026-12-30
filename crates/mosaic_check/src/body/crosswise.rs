//! Arguments whose names lie crosswise: `area(h, w)` for `func area(w: int, h: int)`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::Ty;
use mosaic_syntax::ast::{self, ArgKind, ExprKind};

use super::Body;
use super::background::without_parens;
use super::infer::Defaults;
use super::unnamed::{Matched, Unnamed, names_of};
use crate::checker::Checker;

/// What a call gives to some of its parameters.
#[derive(Clone)]
pub(crate) struct Order<'a> {
    /// The place of the call.
    pub span: Span,
    /// The body that it stands in.
    body: u32,
    /// Where the parameters are declared.
    declared: Span,
    /// Parameters with the texts of their arguments.
    args: Vec<(usize, &'a str)>,
}

impl Order<'_> {
    fn has_all_of(&self, other: &Self) -> bool {
        self.body == other.body
            && self.declared == other.declared
            && other.args.iter().all(|arg| self.args.contains(arg))
    }
}

impl Checker<'_> {
    /// Reports arguments that lie crosswise. If the same body has the call the straight way, too, both are meant: it does something in
    /// both directions.
    pub fn crosswise_calls(&mut self) {
        for (straight, diagnostic) in std::mem::take(&mut self.pending_crosswise) {
            if !self.straight.iter().any(|call| call.has_all_of(&straight)) {
                self.report(diagnostic);
            }
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// Remembers the lambda whose code is a call: `(a, b) => order(b, a)`.
    pub(super) fn note_lambda(&mut self, lambda: &'a ast::Lambda) {
        let body = without_parens(&lambda.body);
        if matches!(body.kind, ExprKind::Call(_)) {
            self.calling.insert(body.span, lambda);
        }
    }

    /// Warns if each of some arguments carries the name of the parameter of another one, in a ring.
    pub(super) fn crosswise(&mut self, call: &Matched<'_, 'a>, unnamed: &[Unnamed<'a>]) {
        self.note_straight(call);
        let name_of = |param: usize| call.sig.params[param].name;
        // For each argument, the one whose parameter has the name that it carries.
        let other = |i: usize| {
            let name = carried(unnamed[i].value)?;
            let at = unnamed.iter().position(|arg| name_of(arg.param) == name);
            at.filter(|at| *at != i)
        };
        let is_in_ring = |i: &usize| {
            let ring = std::iter::successors(Some(*i), |at| other(*at));
            ring.skip(1).take(unnamed.len()).any(|at| at == *i)
        };
        let ring: Vec<usize> = (0..unnamed.len()).filter(is_in_ring).collect();
        let Some(first) = ring.first() else {
            return;
        };
        let Some(names) = names_of(call.sig, &unnamed[*first..]) else {
            return;
        };
        // What lies crosswise, each with the one whose place it could have.
        let moves: Vec<(Unnamed<'a>, Unnamed<'a>)> = ring
            .iter()
            .filter_map(|i| Some((unnamed[*i], unnamed[other(*i)?])))
            .collect();
        if self.is_in_own_body(call.defaults) || self.turns(call, &moves) {
            return;
        }
        if !moves
            .iter()
            .all(|(arg, to)| self.would_fit(call, arg, to.param))
        {
            return;
        }
        let parts = moves.iter().enumerate().map(|(i, (arg, to))| {
            let goes = if i == 0 { " goes" } else { "" };
            format!("`{}`{goes} to `{}`", name_of(to.param), name_of(arg.param))
        });
        let parts: Vec<String> = parts.collect();
        let (last, before) = parts.split_last().expect("a ring has two or more");
        let message = format!("{}, and {last}", before.join(", "));
        let swapped = moves.iter().map(|(arg, to)| Edit {
            span: to.value.span,
            text: self.c.text(arg.value.span).to_owned(),
        });
        let title = match moves.len() {
            2 => "swap them",
            _ => "put them in the order of the names",
        };
        let named = names.iter().map(|(at, name)| Edit {
            span: at.at_start(),
            text: format!("{name}: "),
        });
        let place = |i: usize| moves[i].0.value.span;
        let span = place(0).to(place(moves.len() - 1));
        let diagnostic = Diagnostic::warning("call.swapped", span, message)
            .fix_edits(FixStatus::Likely, title, swapped.collect())
            .fix_edits(
                FixStatus::Likely,
                "write the names, if it is meant",
                named.collect(),
            );
        let args = moves.iter().map(|(arg, to)| (to.param, arg.value));
        let straight = self.order(call, args.collect());
        self.c.pending_crosswise.push((straight, diagnostic));
    }

    /// Remembers a call in which arguments carry the names of their own parameters.
    fn note_straight(&mut self, call: &Matched<'_, 'a>) {
        let args = call.given.args.iter().zip(call.order);
        let straight = args.filter_map(|(arg, param)| match &arg.kind {
            ArgKind::Value { value, .. }
                if carried(value) == Some(call.sig.params[*param].name) =>
            {
                Some((*param, value))
            }
            _ => None,
        });
        let straight: Vec<(usize, &ast::Expr)> = straight.collect();
        if straight.len() > 1 {
            let order = self.order(call, straight);
            self.c.straight.push(order);
        }
    }

    fn order(&self, call: &Matched<'_, 'a>, args: Vec<(usize, &'a ast::Expr)>) -> Order<'a> {
        let args = args.into_iter();
        Order {
            span: call.given.span,
            body: self.number,
            declared: call.sig.params[0].span,
            args: args.map(|(p, e)| (p, self.c.text(e.span))).collect(),
        }
    }

    /// Whether the code belongs to what is called: a function that calls itself, or a type that makes one of its values.
    fn is_in_own_body(&self, called: Defaults) -> bool {
        let this = self.scope.this.map(|this| self.c.kind(this));
        match (called, this) {
            (Defaults::Func(func, _), _) => self.func == Some(func),
            (Defaults::Struct(id) | Defaults::Known(id), Some(Ty::Struct(this, _))) => *this == id,
            (Defaults::Case(id, ..), Some(Ty::Enum(this, _))) => *this == id,
            _ => false,
        }
    }

    /// Whether a lambda is only this call, and turns its own parameters: `xs.sorted_with((a, b) => order(b, a))`. Without that,
    /// `order` would do.
    fn turns(&self, call: &Matched<'_, 'a>, moves: &[(Unnamed<'a>, Unnamed<'a>)]) -> bool {
        let Some(lambda) = self.calling.get(&call.given.span) else {
            return false;
        };
        let is_name = |arg: &Unnamed| matches!(without_parens(arg.value).kind, ExprKind::Name(_));
        let mut names: Vec<usize> = moves.iter().map(|(arg, _)| arg.param).collect();
        names.sort_unstable();
        let names: Vec<Symbol> = names.iter().map(|p| call.sig.params[*p].name).collect();
        let own = lambda.params.iter().map(|param| param.name.name);
        let own: Vec<Symbol> = own.filter(|name| names.contains(name)).collect();
        moves.iter().all(|(arg, _)| is_name(arg)) && own == names
    }

    /// Whether an argument would also be right for another parameter.
    fn would_fit(&mut self, call: &Matched<'_, 'a>, arg: &Unnamed<'a>, param: usize) -> bool {
        if call.types[arg.param] == call.types[param] {
            return true;
        }
        let found = self.quietly_expr(arg.value).ty;
        self.fits(found, call.types[param])
    }
}

/// The name that an argument has by itself: `height` of `height`, `size.height` and `sizes[0]?.height`.
fn carried(value: &ast::Expr) -> Option<Symbol> {
    match &without_parens(value).kind {
        ExprKind::Name(name) => Some(*name),
        ExprKind::Member { name, .. } => Some(name.name),
        _ => None,
    }
}
