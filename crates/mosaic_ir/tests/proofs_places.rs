//! What is proved about places with fields after a position, such as `rows[i].inner.count`.

use mosaic_ir::{builder::*, proofs::Proofs, *};

#[test]
fn fields_after_a_position_are_not_fields_of_the_variable() {
    let mut b = Builder::new();
    let inner = b.strukt(
        "Inner",
        &[],
        &[("count", TypeTable::INT), ("name", TypeTable::STR)],
    );
    let inner = b.struct_ty(inner);
    let row = b.strukt("Row", &[], &[("id", TypeTable::INT), ("inner", inner)]);
    let row = b.struct_ty(row);
    let rows = b.list(row);
    let position = |local| PlaceStep::Index(make(ExprKind::Local(local), TypeTable::INT));
    let func = b.func(
        "f",
        &[("rows", rows), ("i", TypeTable::INT), ("j", TypeTable::INT)],
        rows,
        |f| {
            let (var, first) = f.var("changed", f.param(0));
            let change = |index: LocalId| {
                let place = Place {
                    root: PlaceRoot::Local(var),
                    path: vec![position(index), PlaceStep::Field(1), PlaceStep::Field(0)],
                    ty: TypeTable::INT,
                };
                stmt(StmtKind::AssignOp(BinaryOp::BitOr, place, int(1)))
            };
            let (i, j) = (LocalId(1), LocalId(2));
            let stmts = vec![first, change(i), change(i), change(j)];
            block(stmts, f.get(var))
        },
    );
    let program = b.finish();
    let proofs = Proofs::of(&program);
    let FuncBody::Expr(body) = &program.funcs[func].body else {
        unreachable!()
    };
    let ExprKind::Block(stmts, _) = &body.kind else {
        unreachable!()
    };
    let positions = stmts.iter().filter_map(|s| match &s.kind {
        StmtKind::AssignOp(_, place, _) => match &place.path[0] {
            PlaceStep::Index(e) => Some(proofs.is_index_safe(e)),
            _ => None,
        },
        _ => None,
    });
    assert_eq!(positions.collect::<Vec<_>>(), [false, true, false]);
}
