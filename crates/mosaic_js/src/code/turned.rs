//! Whether something in a program can be turned or scaled, which positions of the pointer have to take back.

use mosaic_abi::PropId;
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{Attr, Const, Expr, ExprKind, Program, Ty};

struct Search<'p>(&'p Program, bool);

impl Visitor for Search<'_> {
    fn attr(&mut self, attr: &Attr) {
        self.1 |= matches!(attr.prop, PropId::Scale | PropId::Rotate);
        self.code(&attr.value);
    }

    fn expr(&mut self, e: &Expr) {
        if let (ExprKind::Struct(fields), Ty::Struct(id, _)) = (&e.kind, self.0.types.get(e.ty))
            && self.0.structs[*id].name == "Transition"
        {
            let all = self.0.structs[*id].fields.iter().zip(fields);
            self.1 |= all.into_iter().any(|(field, value)| {
                let usual = match field.name.as_str() {
                    "scale" => 1.0,
                    "rotate" => 0.0,
                    _ => return false,
                };
                !matches!(value.kind, ExprKind::Const(Const::Float(v)) if v == usual)
            });
        }
        read::walk_expr(self, e);
    }
}

/// Whether a view has `scale` or `rotate`, or comes or goes with one of them.
pub(super) fn has_turned(program: &Program) -> bool {
    let mut search = Search(program, false);
    (program.comps.iter()).for_each(|comp| search.component(comp));
    (program.funcs.iter()).for_each(|func| search.func(func));
    (program.globals.iter()).for_each(|global| search.code(&global.value));
    search.1
}
