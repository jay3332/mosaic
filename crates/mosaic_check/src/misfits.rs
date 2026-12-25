//! Declarations whose written type doesn't fit their value: `state left: float = 25min`.
//!
//! Either the type or the value is wrong. If it is the type, all uses of the name are right, and each of them would get an
//! error too. So nothing is said about the uses before it is decided.

use mosaic_base::{Diagnostic, Span};
use mosaic_syntax::ast::{self, ExprKind, FuncBody, ItemKind, MemberKind, StmtKind, TypeMember};

use crate::checker::Checker;
use crate::hash::Set;
use crate::index::DefinitionId;
use crate::text::is_inside;

/// How far a value stands behind the name of its argument at most.
const NEAR: u32 = 100;

/// A name with a written type, and the values that need to have it.
struct Typed<'a> {
    name: Span,
    values: Vec<&'a ast::Expr>,
}

impl<'a> Checker<'a> {
    /// Leaves out errors that only follow from a declaration whose type and value don't fit each other.
    pub(crate) fn leave_out_uses_of_misfits(&mut self) {
        let mismatches = self
            .diagnostics
            .iter()
            .filter(|d| d.code == "type.mismatch");
        let wrong: Set<Span> = mismatches.map(|d| d.span).collect();
        if wrong.is_empty() || self.diagnostics.len() < 2 {
            return;
        }
        let files: Set<_> = wrong.iter().map(|span| span.file).collect();
        let mut typed = Vec::new();
        for module in &self.modules {
            if files.contains(&module.file) {
                let items = module.ast.items.iter();
                items.for_each(|item| declared_in(item, &mut typed));
            }
        }
        for (name, value) in &self.typed_lets {
            typed.push(Typed {
                name: *name,
                values: vec![value],
            });
        }
        typed.retain(|t| {
            !t.values.is_empty() && t.values.iter().all(|value| fits_nowhere(value, &wrong))
        });
        if typed.is_empty() {
            return;
        }
        let names: Set<Span> = typed.iter().map(|t| t.name).collect();
        let declared = |id: DefinitionId| names.contains(&self.index.definitions[id].span);
        let references = self.index.references.iter();
        let mut uses: Vec<Span> = references
            .filter(|(span, id)| declared(*id) && !names.contains(span))
            .map(|(span, _)| *span)
            .collect();
        // Arguments that are given for it.
        let arguments = self.index.arguments.iter();
        uses.extend(
            arguments
                .filter(|(_, id)| declared(*id))
                .map(|(span, _)| *span),
        );
        let own: Vec<Span> = typed
            .iter()
            .flat_map(|t| &t.values)
            .map(|value| value.span)
            .collect();
        let sources = self.project.sources();
        let follows = |d: &Diagnostic| {
            let is_about_types = d.code.starts_with("type.") || d.code == "bind.type";
            is_about_types
                && !own.iter().any(|value| is_inside(d.span, *value))
                && uses.iter().any(|used| {
                    // `step: 1`, `left = 25min` and `left.clock_text()`, where the name stands before what is wrong.
                    let is_before = || {
                        used.file == d.span.file
                            && (used.end..used.end + NEAR).contains(&d.span.start)
                            && {
                                let between = Span::new(used.file, used.end, d.span.start);
                                matches!(sources.slice(between).trim(), ":" | "=" | "." | "?.")
                            }
                    };
                    is_inside(*used, d.span) || is_before()
                })
        };
        self.diagnostics.retain(|d| !follows(d));
    }
}

/// The names with a written type and a value in an item.
fn declared_in<'a>(item: &'a ast::Item, out: &mut Vec<Typed<'a>>) {
    match &item.kind {
        ItemKind::Const(of) => constant(of, out),
        ItemKind::Func(func) => function(func, out),
        ItemKind::Struct(of) => {
            for field in &of.fields {
                one(field.name.span, field.default.as_ref(), out);
            }
            type_members(&of.members, out);
        }
        ItemKind::Enum(of) => type_members(&of.members, out),
        ItemKind::Extend(of) => type_members(&of.members, out),
        ItemKind::Trait(of) => of.funcs.iter().for_each(|func| function(func, out)),
        ItemKind::Component(of) => members(&of.members, out),
        ItemKind::Service(of) => members(&of.members, out),
        ItemKind::Gesture(of) => {
            params(&of.params, out);
            members(&of.members, out);
        }
        ItemKind::Layout(of) | ItemKind::Draw(of) => {
            params(&of.params, out);
            of.funcs.iter().for_each(|func| function(func, out));
        }
        ItemKind::Template(of) => params(&of.params, out),
        _ => {}
    }
}

fn one<'a>(name: Span, value: Option<&'a ast::Expr>, out: &mut Vec<Typed<'a>>) {
    let values = value.into_iter().collect();
    out.push(Typed { name, values });
}

fn constant<'a>(of: &'a ast::Const, out: &mut Vec<Typed<'a>>) {
    if of.ty.is_some() {
        one(of.name.span, Some(&of.value), out);
    }
}

fn params<'a>(params: &'a [ast::Param], out: &mut Vec<Typed<'a>>) {
    for param in params.iter().filter(|p| p.ty.is_some()) {
        one(param.name.span, param.default.as_ref(), out);
    }
}

fn function<'a>(func: &'a ast::Func, out: &mut Vec<Typed<'a>>) {
    params(&func.params, out);
    let mut values = Vec::new();
    match &func.body {
        Some(FuncBody::Expr(value)) if func.ret.is_some() => values.push(value),
        Some(FuncBody::Block(block)) if func.ret.is_some() => returned(block, &mut values),
        _ => return,
    }
    let name = func.name.span;
    out.push(Typed { name, values });
}

fn type_members<'a>(members: &'a [TypeMember], out: &mut Vec<Typed<'a>>) {
    for member in members {
        match member {
            TypeMember::Const(_, of) => constant(of, out),
            TypeMember::Computed { name, value, .. } => one(name.span, value.as_ref(), out),
            TypeMember::Func(func) => function(func, out),
        }
    }
}

fn members<'a>(members: &'a [ast::Member], out: &mut Vec<Typed<'a>>) {
    for member in members {
        match &member.kind {
            MemberKind::Property(param) => params(std::slice::from_ref(param), out),
            MemberKind::State(of) | MemberKind::Computed { decl: of, .. } => constant(of, out),
            MemberKind::Func(func) => function(func, out),
            _ => {}
        }
    }
}

/// The values of all `return`s in a function.
fn returned<'a>(block: &'a ast::Block, out: &mut Vec<&'a ast::Expr>) {
    for stmt in &block.stmts {
        match &stmt.kind {
            StmtKind::Return(value) => out.extend(value),
            StmtKind::Expr(e) => returned_in(e, out),
            StmtKind::Let { or_else, .. } => {
                or_else.iter().for_each(|block| returned(block, out));
            }
            StmtKind::While(_, body)
            | StmtKind::For { body, .. }
            | StmtKind::Provide { body, .. } => returned(body, out),
            _ => {}
        }
    }
}

fn returned_in<'a>(e: &'a ast::Expr, out: &mut Vec<&'a ast::Expr>) {
    match &e.kind {
        ExprKind::If(i) => {
            returned(&i.then, out);
            i.or_else.iter().for_each(|block| returned(block, out));
        }
        ExprKind::Match(m) => m.arms.iter().for_each(|arm| returned(&arm.body, out)),
        ExprKind::Block(block) => returned(block, out),
        _ => {}
    }
}

/// Whether a value has another type than the one that is needed, in each of its branches.
fn fits_nowhere(value: &ast::Expr, wrong: &Set<Span>) -> bool {
    let last = |block: &ast::Block| match block.stmts.last().map(|stmt| &stmt.kind) {
        Some(StmtKind::Expr(e)) => fits_nowhere(e, wrong),
        _ => false,
    };
    wrong.contains(&value.span)
        || match &value.kind {
            ExprKind::Paren(e) => fits_nowhere(e, wrong),
            ExprKind::If(i) => last(&i.then) && i.or_else.as_ref().is_some_and(last),
            ExprKind::Match(m) => m.arms.iter().all(|arm| last(&arm.body)),
            ExprKind::Block(block) => last(block),
            // Only the first of its items that don't fit is reported.
            ExprKind::List(items) => items.iter().any(|e| fits_nowhere(e, wrong)),
            _ => false,
        }
}
