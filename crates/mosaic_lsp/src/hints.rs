//! Types that aren't written and names of arguments, shown between the code.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::DefinitionKind;
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{Arg, ArgKind, Call, Expr, ExprKind, MemberKind, StmtKind};
use mosaic_tools::position::to_editor;

use crate::analysis::Analysis;
use crate::hover::is_obvious;
use crate::protocol::{Reply, position, text_edit};
use crate::question::Question;
use crate::walk::{Node, visit};

/// Longer types are cut.
const LONGEST: usize = 40;

/// Answers `textDocument/inlayHint`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let within = question.span()?;
    let mut hints = Hints {
        question,
        analysis,
        within,
        out: Vec::new(),
    };
    visit(&question.parsed().module, &mut |node| hints.node(node));
    hints.out.sort_by_key(|(at, _)| *at);
    let found = hints.out.into_iter().map(|(_, hint)| hint);
    Ok(Json::Arr(found.collect()))
}

struct Hints<'a> {
    question: &'a Question<'a>,
    analysis: &'a Analysis,
    within: Span,
    out: Vec<(u32, Json)>,
}

impl Hints<'_> {
    fn node(&mut self, node: Node) {
        match node {
            Node::Stmt(stmt) => match &stmt.kind {
                StmtKind::Let {
                    pattern,
                    ty: None,
                    value,
                    ..
                } => {
                    let is_single = Node::Pattern(pattern).name().is_some();
                    if !(is_single && is_obvious(value)) {
                        self.names(Node::Pattern(pattern), is_single);
                    }
                }
                StmtKind::For { pattern, .. } => self.names(Node::Pattern(pattern), false),
                _ => {}
            },
            Node::Member(member) => {
                let (MemberKind::State(decl) | MemberKind::Computed { decl, .. }) = &member.kind
                else {
                    return;
                };
                if decl.ty.is_none() && !is_obvious(&decl.value) {
                    self.ty(decl.name.span, true);
                }
            }
            Node::Const(decl) if decl.ty.is_none() && !is_obvious(&decl.value) => {
                self.ty(decl.name.span, true);
            }
            Node::Expr(expr) => match &expr.kind {
                ExprKind::Lambda(lambda) => {
                    let params = lambda.params.iter();
                    let params = params.filter(|param| param.ty.is_none());
                    params.for_each(|param| self.ty(param.name.span, false));
                }
                ExprKind::Call(call) => self.arguments(call),
                _ => {}
            },
            _ => {}
        }
    }

    /// The types of all names in a pattern.
    fn names(&mut self, pattern: Node, can_write: bool) {
        let mut todo = vec![pattern];
        while let Some(node) = todo.pop() {
            if let (Node::Pattern(_), Some((_, span))) = (node, node.name()) {
                self.ty(span, can_write);
            }
            crate::walk::parts(node, &mut |part| todo.push(part));
        }
    }

    fn is_shown(&self, at: u32) -> bool {
        self.within.touches(at)
    }

    /// The type of a name, after it. Where a type could be written, accepting the hint does that.
    fn ty(&mut self, name: Span, can_write: bool) {
        if !self.is_shown(name.end) || self.out.last().is_some_and(|(at, _)| *at == name.end) {
            return;
        }
        let index = self.analysis.index();
        let Some(id) = index.definition_at(name.file, name.start) else {
            return;
        };
        if self.analysis.definition(id).span != name {
            return;
        }
        let Some(ty) = self
            .analysis
            .type_of(id)
            .filter(|ty| says_something(self.analysis, *ty))
        else {
            return;
        };
        let whole = self.analysis.show(ty);
        let mut shown = whole.clone();
        if shown.chars().count() > LONGEST {
            shown = shown.chars().take(LONGEST - 1).chain(['…']).collect();
        }
        let file = self.question.source();
        let mut hint = obj! {
            "position" => position(to_editor(file, name.end)),
            "label" => format!(": {shown}"),
            "kind" => 1,
        };
        if let Json::Obj(fields) = &mut hint {
            if can_write && can_be_written(self.analysis, ty) {
                let edit = text_edit(file, name.at_end(), &format!(": {whole}"));
                fields.push(("textEdits".into(), vec![edit].into()));
            }
            if shown != whole {
                fields.push(("tooltip".into(), whole.into()));
            }
        }
        self.out.push((name.end, hint));
    }

    /// Names of arguments that are plain values, which say nothing about what they are for.
    fn arguments(&mut self, call: &Call) {
        let args = call.args.as_deref().unwrap_or_default();
        let is_plain = |arg: &&Arg| matches!(&arg.kind, ArgKind::Value { name: None, .. });
        let is_view = Node::Expr(&call.callee)
            .name()
            .is_some_and(|(name, _)| name.as_str().starts_with(char::is_uppercase));
        for (i, arg) in args.iter().filter(is_plain).enumerate() {
            let ArgKind::Value { value, .. } = &arg.kind else {
                continue;
            };
            // `Text("Hello")`, `list.take(3)`: with one argument, or the main one of a view, it is clear.
            let is_clear = args.len() == 1 || (is_view && i == 0);
            if is_clear || !self.is_shown(value.span.start) || !is_literal(value) {
                continue;
            }
            let arguments = &self.analysis.index().arguments;
            let key = |span: Span| (span.file, span.start);
            let at = arguments.partition_point(|(span, _)| key(*span) < key(value.span));
            let near = arguments[at..].iter().take(4);
            let Some((_, id)) = near.into_iter().find(|(span, _)| *span == value.span) else {
                continue;
            };
            let definition = self.analysis.definition(*id);
            // Payloads of cases and tuples have none.
            let name = definition.name.as_str();
            if name.is_empty() || definition.kind == DefinitionKind::Case {
                continue;
            }
            let file = self.question.source();
            let hint = obj! {
                "position" => position(to_editor(file, value.span.start)),
                "label" => format!("{name}:"),
                "kind" => 2,
                "paddingRight" => true,
            };
            self.out.push((value.span.start, hint));
        }
    }
}

fn is_literal(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Number(_)
        | ExprKind::Bool(_)
        | ExprKind::None
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Raw(_)
        | ExprKind::Color(_) => true,
        ExprKind::List(items) => items.is_empty(),
        ExprKind::Unary(_, value) => is_literal(value),
        _ => false,
    }
}

fn says_something(analysis: &Analysis, ty: TyId) -> bool {
    let types = &analysis.checked.program.types;
    !matches!(types.get(ty), Ty::Error | Ty::Never | Ty::Void) && ty != TypeTable::VOID
}

/// Whether a type has a name that can be used in code. Some that the checker makes have none.
pub fn can_be_written(analysis: &Analysis, ty: TyId) -> bool {
    match analysis.checked.program.types.get(ty) {
        Ty::Error | Ty::Never | Ty::Void | Ty::Service(..) | Ty::Rendered(_) | Ty::ViewRef => false,
        Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) | Ty::Task(ty) => {
            can_be_written(analysis, *ty)
        }
        Ty::Map(key, value) => can_be_written(analysis, *key) && can_be_written(analysis, *value),
        Ty::Tuple(parts) | Ty::Struct(_, parts) | Ty::Enum(_, parts) => {
            parts.iter().all(|ty| can_be_written(analysis, *ty))
        }
        Ty::Func { params, ret, .. } => {
            let mut all = params.iter().chain([ret]);
            all.all(|ty| *ty == TypeTable::VOID || can_be_written(analysis, *ty))
        }
        _ => true,
    }
}
