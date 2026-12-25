//! Declarations whose written type doesn't fit their value: `state left: float = 25min`.
//!
//! Either the type or the value is wrong. If it is the type, all uses of the name are right, and each of them would get an
//! error too. So nothing is said about the uses before it is decided.

use mosaic_base::source::SourceMap;
use mosaic_base::{Diagnostic, FileId, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId};
use mosaic_syntax::ast::{self, ExprKind, FuncBody, ItemKind, MemberKind, StmtKind, TypeMember};

use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::hash::Set;
use crate::index::DefinitionId;
use crate::text::is_inside;

/// How far a value stands behind the name of its argument at most.
const NEAR: u32 = 100;

/// A name with a written type, and the values that need to have it.
struct Typed<'a> {
    name: Span,
    ty: Span,
    values: Vec<&'a ast::Expr>,
}

impl<'a> Checker<'a> {
    /// Leaves out errors that only follow from a declaration whose type and value don't fit each other: those that would not
    /// be there if it had the type of its value.
    pub(crate) fn leave_out_uses_of_misfits(&mut self) {
        let mismatches = self
            .diagnostics
            .iter()
            .filter(|d| d.code == "type.mismatch");
        let wrong: Set<Span> = mismatches.map(|d| d.span).collect();
        if wrong.is_empty() || self.diagnostics.len() < 2 {
            return;
        }
        let mut typed = self.typed_lets.clone();
        let mut found: Vec<(ModuleId, Typed<'a>)> = Vec::new();
        for (id, module) in self.modules.iter_enumerated() {
            if !wrong.iter().any(|span| span.file == module.file) {
                continue;
            }
            let mut here = Vec::new();
            let items = module.ast.items.iter();
            items.for_each(|item| declared_in(item, &mut here));
            for (name, ty, value) in typed.extract_if(.., |(name, ..)| name.file == module.file) {
                let values = vec![value];
                here.push(Typed { name, ty, values });
            }
            found.extend(here.into_iter().map(|t| (id, t)));
        }
        for (module, typed) in found {
            let is_misfit = !typed.values.is_empty()
                && typed.values.iter().all(|value| fits_nowhere(value, &wrong))
                && !typed.values.iter().any(|value| self.is_only_quoted(value));
            if is_misfit && let Some(ty) = self.type_that_is_there(typed.values[0], &wrong) {
                self.leave_out_uses(module, &typed, ty);
            }
        }
    }

    /// Files that this look leaves out, but whose code can have the reason for something that is wrong here: a name with a written type
    /// that its value doesn't fit, whose uses [`Self::leave_out_uses_of_misfits`] says nothing about.
    pub(crate) fn reasons_elsewhere(&self) -> Set<FileId> {
        let mut found = Set::default();
        let Some(files) = &self.looked_at else {
            return found;
        };
        let mut about: Vec<&Diagnostic> = self.early.iter().collect();
        about.retain(|d| is_about_types(d) && files.contains(&d.span.file));
        if about.is_empty() {
            return found;
        }
        let sources = self.project.sources();
        let references = self.index.references.iter().chain(&self.index.arguments);
        for (used, id) in references {
            let file = self.index.definitions[*id].span.file;
            let is_left_out = !files.contains(&file) && !self.project.is_std(file);
            if is_left_out && about.iter().any(|d| is_about(sources, d, used)) {
                found.insert(file);
            }
        }
        found
    }

    /// Whether a value of the right type stands in quotes, as in `let pause: Duration = "3s"`.
    fn is_only_quoted(&self, value: &ast::Expr) -> bool {
        let inner = self.text(value.span).strip_prefix('"');
        let Some(inner) = inner.and_then(|text| text.strip_suffix('"')) else {
            return false;
        };
        let mut about = self.diagnostics.iter().filter(|d| d.span == value.span);
        about.any(|d| {
            let edits = d.fixes.iter().flat_map(|fix| &fix.edits);
            edits.into_iter().any(|edit| edit.text == inner)
        })
    }

    /// The type that a value has where it doesn't fit.
    fn type_that_is_there(&mut self, value: &ast::Expr, wrong: &Set<Span>) -> Option<TyId> {
        if wrong.contains(&value.span) {
            let ty = self.index.type_of(value.span)?;
            return (!self.has_error(ty)).then_some(ty);
        }
        match &value.kind {
            ExprKind::Paren(e) => self.type_that_is_there(e, wrong),
            ExprKind::If(i) => self.type_that_is_there(last(&i.then)?, wrong),
            ExprKind::Match(m) => self.type_that_is_there(last(&m.arms.first()?.body)?, wrong),
            ExprKind::Block(block) => self.type_that_is_there(last(block)?, wrong),
            ExprKind::List(items) => {
                let item = items.iter().find(|e| fits_nowhere(e, wrong))?;
                let item = self.type_that_is_there(item, wrong)?;
                Some(self.ty(Ty::List(item)))
            }
            _ => None,
        }
    }

    /// Leaves out what is wrong with the uses of a name, and would not be if it had the type `ty`.
    fn leave_out_uses(&mut self, module: ModuleId, typed: &Typed<'a>, ty: TyId) {
        let declared = |id: DefinitionId| self.index.definitions[id].span == typed.name;
        let references = self.index.references.iter().chain(&self.index.arguments);
        let uses: Vec<Span> = references
            .filter(|(span, id)| declared(*id) && *span != typed.name)
            .map(|(span, _)| *span)
            .collect();
        let shown = self.show(ty);
        let quoted = format!("`{shown}`");
        let is_number = matches!(
            self.kind(ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_)
        );
        let written = self.text(typed.ty);
        let is_written_number = matches!(written, "int" | "float" | "float32" | "px" | "Duration");
        let head = self.head(ty);
        let sources = self.project.sources();
        let fits = |d: &Diagnostic| match d.code {
            "type.unknown_member" => {
                let name = Symbol::new(sources.slice(d.span));
                head.is_some_and(|head| self.by_name.contains_key(&(head, name)))
            }
            "type.operator" if is_number && !is_written_number => true,
            _ => d.message.contains(&quoted),
        };
        let follows = |d: &Diagnostic| {
            is_about_types(d)
                && !typed
                    .values
                    .iter()
                    .any(|value| is_inside(d.span, value.span))
                && uses.iter().any(|used| is_about(sources, d, used))
                && fits(d)
        };
        let (left_out, mut kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.diagnostics)
            .into_iter()
            .partition(follows);
        // The uses agree with the value, so it is the type that is wrong.
        if !left_out.is_empty() && self.can_be_written(module, &shown) {
            let of_values = kept.iter_mut().filter(|d| {
                d.code == "type.mismatch"
                    && typed
                        .values
                        .iter()
                        .any(|value| is_inside(d.span, value.span))
            });
            for diagnostic in of_values {
                diagnostic.fixes.clear();
                diagnostic.notes.clear();
                let title = format!("write the type {quoted}");
                *diagnostic = diagnostic
                    .clone()
                    .fix(FixStatus::Likely, title, typed.ty, &shown);
            }
        }
        self.diagnostics = kept;
    }

    /// Whether a module knows all names in a type.
    fn can_be_written(&self, module: ModuleId, ty: &str) -> bool {
        let mut names = ty
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|n| !n.is_empty());
        names.all(|name| {
            let name = Symbol::new(name);
            self.modules[module].names.contains_key(&name) || self.prelude.contains_key(&name)
        })
    }
}

/// Whether something is wrong with a type, which can follow from another mistake.
fn is_about_types(d: &Diagnostic) -> bool {
    d.code.starts_with("type.") || d.code == "bind.type"
}

/// Whether something is wrong with the use of a name.
fn is_about(sources: &SourceMap, d: &Diagnostic, used: &Span) -> bool {
    // `step: 1`, `left = 25min` and `left.clock_text()`, where the name stands before what is wrong.
    let is_near = used.file == d.span.file && (used.end..used.end + NEAR).contains(&d.span.start);
    let is_before = || {
        let between = sources.slice(Span::new(used.file, used.end, d.span.start));
        matches!(between.trim(), ":" | "=" | "." | "?.")
    };
    is_inside(*used, d.span) || is_near && is_before()
}

/// The names with a written type and a value in an item.
fn declared_in<'a>(item: &'a ast::Item, out: &mut Vec<Typed<'a>>) {
    match &item.kind {
        ItemKind::Const(of) => constant(of, out),
        ItemKind::Func(func) => function(func, out),
        ItemKind::Struct(of) => {
            for field in &of.fields {
                one(field.name.span, &field.ty, field.default.as_ref(), out);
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

fn one<'a>(name: Span, ty: &ast::Type, value: Option<&'a ast::Expr>, out: &mut Vec<Typed<'a>>) {
    let values = value.into_iter().collect();
    let ty = ty.span;
    out.push(Typed { name, ty, values });
}

fn constant<'a>(of: &'a ast::Const, out: &mut Vec<Typed<'a>>) {
    if let Some(ty) = &of.ty {
        one(of.name.span, ty, Some(&of.value), out);
    }
}

fn params<'a>(params: &'a [ast::Param], out: &mut Vec<Typed<'a>>) {
    for param in params {
        if let Some(ty) = &param.ty {
            one(param.name.span, ty, param.default.as_ref(), out);
        }
    }
}

fn function<'a>(func: &'a ast::Func, out: &mut Vec<Typed<'a>>) {
    params(&func.params, out);
    let (Some(ret), Some(body)) = (&func.ret, &func.body) else {
        return;
    };
    let mut values = Vec::new();
    match body {
        FuncBody::Expr(value) => values.push(value),
        FuncBody::Block(block) => returned(block, &mut values),
    }
    let (name, ty) = (func.name.span, ret.span);
    out.push(Typed { name, ty, values });
}

fn type_members<'a>(members: &'a [TypeMember], out: &mut Vec<Typed<'a>>) {
    for member in members {
        match member {
            TypeMember::Const { decl, .. } => constant(decl, out),
            TypeMember::Computed {
                name, ty, value, ..
            } => one(name.span, ty, value.as_ref(), out),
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

/// The value of a block.
fn last(block: &ast::Block) -> Option<&ast::Expr> {
    match block.stmts.last().map(|stmt| &stmt.kind) {
        Some(StmtKind::Expr(e)) => Some(e),
        _ => None,
    }
}

/// Whether a value has another type than the one that is needed, in each of its branches.
fn fits_nowhere(value: &ast::Expr, wrong: &Set<Span>) -> bool {
    let last = |block: &ast::Block| last(block).is_some_and(|e| fits_nowhere(e, wrong));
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
