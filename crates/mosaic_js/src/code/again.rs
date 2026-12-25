//! What a page gives to the one that takes its place when the program was changed: `runtime/src/again.js`.

use std::fmt::Write;

use mosaic_base::Span;
use mosaic_ir::{CellId, CellKind, CompId, CompKind, Program, Ty, TyId};

use super::Gen;
use crate::js::tree::StmtKind as Js;
use crate::js::{self, Stmt, Var};

impl Gen<'_> {
    /// `child(up)`, with the name of the component if a changed page looks for its state.
    pub(super) fn new_instance(&mut self, comp: CompId, up: Var) -> js::Expr {
        let made = self.call("child", vec![up.into()], Span::default());
        if !self.options.keeps_state {
            return made;
        }
        let of = &self.program.comps[comp];
        let has_state = (of.cells.iter()).any(|cell| matches!(cell.kind, CellKind::State(_)));
        let args = vec![
            made,
            js::Expr::str(of.name.as_str()),
            js::Expr::Bool(has_state),
        ];
        self.call("withName", args, Span::default())
    }

    /// What the values of a state are, if a changed page can go on with them: then its description is the same there.
    pub(super) fn lasting(&self, comp: CompId, id: CellId) -> Option<String> {
        let of = &self.program.comps[comp];
        // The address has the place that somebody is at, and a gesture is over when the page is another.
        let is_other =
            matches!(of.kind, CompKind::Gesture { .. }) || self.history_of(comp) == Some(id);
        if !self.options.keeps_state || is_other {
            return None;
        }
        let mut shape = String::new();
        describe(self.program, of.cells[id].ty, &mut Vec::new(), &mut shape).then_some(shape)
    }

    /// `keptState(o, 'count', 'int', () => 0, () => count)`
    pub(super) fn kept_state(
        &mut self,
        name: &str,
        shape: &str,
        var: Var,
        mut make: Vec<Stmt>,
        value: js::Expr,
    ) -> js::Expr {
        make.push(Stmt::new(Js::Return(Some(value))));
        let now = vec![Stmt::new(Js::Return(Some(var.into())))];
        let args = vec![
            self.owner(),
            js::Expr::str(name),
            js::Expr::str(shape),
            js::Func::arrow(Vec::new(), make).into(),
            js::Func::arrow(Vec::new(), now).into(),
        ];
        self.call("keptState", args, Span::default())
    }
}

/// Writes a type with everything that its values depend on: a struct with its fields, an enum with its cases. False if there is something in it that
/// belongs to the program that made it, such as a function.
fn describe(program: &Program, ty: TyId, around: &mut Vec<TyId>, out: &mut String) -> bool {
    let mut all = |types: &[TyId], out: &mut String| {
        types.iter().all(|ty| {
            let is_fine = describe(program, *ty, around, out);
            out.push(',');
            is_fine
        })
    };
    match program.types.get(ty) {
        Ty::Bool
        | Ty::Char
        | Ty::Str
        | Ty::Color
        | Ty::Int(_)
        | Ty::Float32
        | Ty::Float
        | Ty::Dim(_)
        | Ty::Void => {
            out.push_str(&mosaic_ir::print::ty(program, ty));
            true
        }
        Ty::Optional(inner) => {
            out.push('?');
            all(&[*inner], out)
        }
        Ty::List(item) => {
            out.push_str("List ");
            all(&[*item], out)
        }
        Ty::Set(item) => {
            out.push_str("Set ");
            all(&[*item], out)
        }
        Ty::Map(key, value) => {
            out.push_str("Map ");
            all(&[*key, *value], out)
        }
        Ty::Tuple(parts) => {
            out.push('(');
            let is_fine = all(parts, out);
            out.push(')');
            is_fine
        }
        Ty::Struct(..) | Ty::Enum(..) | Ty::Refined(_) => named(program, ty, around, out),
        _ => false,
    }
}

/// The same for a type that is declared, and can have itself in it.
fn named(program: &Program, ty: TyId, around: &mut Vec<TyId>, out: &mut String) -> bool {
    let is_inside = around.contains(&ty);
    let name = mosaic_ir::print::ty(program, ty);
    out.push_str(&name);
    if is_inside {
        return true;
    }
    around.push(ty);
    out.push('{');
    let is_fine = match program.types.get(ty) {
        Ty::Struct(id, _) => program.structs[*id].fields.iter().all(|field| {
            _ = write!(out, "{}:", field.name);
            let is_fine = describe(program, field.ty, around, out);
            out.push(',');
            is_fine
        }),
        Ty::Enum(id, _) => program.enums[*id].cases.iter().all(|case| {
            _ = write!(out, "{}(", case.name);
            let is_fine = (case.payload.iter()).all(|(_, ty)| {
                let is_fine = describe(program, *ty, around, out);
                out.push(',');
                is_fine
            });
            out.push(')');
            is_fine
        }),
        Ty::Refined(id) => {
            let of = &program.refined[*id];
            out.push_str(&mosaic_ir::print::func(program, of.condition));
            describe(program, of.base, around, out)
        }
        _ => unreachable!("only declared types come here"),
    };
    out.push('}');
    around.pop();
    is_fine
}
