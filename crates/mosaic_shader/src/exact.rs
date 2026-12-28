//! Which functions give the same with CUDA as on the processor, also with floating-point numbers.

use std::collections::HashSet;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BinaryOp, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, GlobalId, KernelId, Program,
    Stmt, StmtKind, Ty, TyId, UnaryOp, intrinsics,
};

use crate::lower::known_float;

/// Functions of the library that compute with `float`, and give the same `float32` with CUDA.
const SAME: &[&str] = &[
    "float32.abs",
    "float32.compare",
    "float32.exp",
    "float32.floored",
    "float32.multiply_add",
    "float32.pow",
    "float32.sin",
    "float32.sqrt",
];

/// Functions that make something else of a `float`.
const TAKE: &[&str] = &[
    "float.ceil",
    "float.compare",
    "float.floor",
    "float.is_nan",
    "float.round",
    "float.to_float32",
    "float.truncate",
];

/// Whether a function gives the same with CUDA as on the processor, to the last bit. It does if all of its floating-point numbers are
/// `float32`, because `float` and what is stored like one have 64 bits on the processor. A `float` that is only a `float32` on its way to
/// somewhere else doesn't count, as in `x.pow(2.4)`, `float(x).round()`, and `float(x).sqrt().to_float32()`, which the optimizer makes of
/// `x.sqrt()`.
///
/// Functions with a `float` may give the same as well, but nobody has looked.
pub fn is_exact_with_cuda(program: &Program, func: FuncId) -> bool {
    let mut search = Search {
        program,
        seen: HashSet::new(),
        next: vec![func],
        is_exact: true,
    };
    while let Some(func) = search.next.pop()
        && search.is_exact
    {
        if search.seen.insert(func) {
            search.func(&program.funcs[func]);
        }
    }
    search.is_exact
}

struct Search<'a> {
    program: &'a Program,
    seen: HashSet<FuncId>,
    /// Functions that are called and haven't been looked at.
    next: Vec<FuncId>,
    is_exact: bool,
}

impl<'a> Search<'a> {
    /// Whether values of a type have numbers with 64 bits.
    fn is_wide(&self, ty: TyId) -> bool {
        match self.program.types.get(ty) {
            Ty::Float | Ty::Dim(_) => true,
            Ty::Refined(id) => self.is_wide(self.program.refined[*id].base),
            Ty::Tuple(parts) => parts.iter().any(|part| self.is_wide(*part)),
            Ty::List(item) => self.is_wide(*item),
            // What contains itself has been refused.
            Ty::Struct(id, _) => {
                let mut fields = self.program.structs[*id].fields.iter();
                fields.any(|field| self.is_wide(field.ty))
            }
            _ => false,
        }
    }

    /// The name of a function that could be in one of the lists above. Others with the same name have none here.
    fn name(&self, func: FuncId) -> String {
        let func = &self.program.funcs[func];
        match &func.body {
            FuncBody::Intrinsic(name) => intrinsics::normalized(name.as_str()),
            _ if intrinsics::is_from_library(func) => func.name.as_str().to_owned(),
            _ => String::new(),
        }
    }

    /// Looks at an operand, which may be a `float` if that has the same value on the card. Where it `is_rounded` to a `float32` right away, it's
    /// enough if that is the same.
    fn operand(&mut self, e: &Expr, is_rounded: bool) {
        if !self.is_wide(e.ty) {
            return self.expr(e);
        }
        // What is made of constants is computed with 64 bits, and then written with 32.
        if let Some(value) = known_float(self.program, e) {
            self.is_exact &= is_rounded || f64::from(value as f32) == value;
            return;
        }
        match &e.kind {
            ExprKind::Global(id) => {
                let program = self.program;
                self.operand(&program.globals[*id].value.expr, is_rounded);
            }
            // All of them have the same value there: see `func` and `stmt`.
            ExprKind::Local(_) => {}
            ExprKind::Unary(UnaryOp::Neg, a) => self.operand(a, is_rounded),
            // One step with 64 bits that is rounded again gives the nearest `float32`, as a step with 32 bits does.
            ExprKind::Binary(
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div,
                a,
                b,
            ) if is_rounded => {
                self.operand(a, false);
                self.operand(b, false);
            }
            ExprKind::Call(func, _, args) => {
                self.is_exact &= match self.name(*func).as_str() {
                    "float.sqrt" => is_rounded,
                    "float.abs" | "float.floored" => true,
                    _ => false,
                };
                for arg in args {
                    self.operand(arg, false);
                }
            }
            ExprKind::Block(stmts, Some(value)) => {
                for stmt in stmts {
                    self.stmt(stmt);
                }
                self.operand(value, is_rounded);
            }
            ExprKind::If(cond, then, Some(or_else)) => {
                self.expr(cond);
                self.operand(then, is_rounded);
                self.operand(or_else, is_rounded);
            }
            ExprKind::Convert(Conversion::FloatToFloat, a) => self.expr(a),
            ExprKind::Convert(Conversion::IntToFloat, a) => {
                let is_short =
                    matches!(self.program.types.get(a.ty), Ty::Int(ty) if ty.bits() <= 16);
                self.is_exact &= is_rounded || is_short;
                self.expr(a);
            }
            _ => self.is_exact = false,
        }
    }
}

impl Visitor for Search<'_> {
    fn func(&mut self, func: &Func) {
        let FuncBody::Expr(body) = &func.body else {
            return read::walk_func(self, func);
        };
        // The other locals get what `stmt` has looked at.
        let given = (func.captures + func.params) as usize;
        for local in &func.locals.raw[..given] {
            self.ty(&local.ty);
        }
        self.ty(&func.ret);
        self.expr(body);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let(_, value) => self.operand(value, false),
            _ => read::walk_stmt(self, stmt),
        }
    }

    fn ty(&mut self, id: &TyId) {
        self.is_exact &= !self.is_wide(*id);
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        let name = self.name(*id);
        match self.program.funcs[*id].body {
            // Channels are mixed with `float`.
            FuncBody::Intrinsic(_) => self.is_exact &= name != "color.covered",
            _ if SAME.contains(&name.as_str()) || TAKE.contains(&name.as_str()) => {}
            _ => self.next.push(*id),
        }
    }

    fn kernel_id(&mut self, id: &KernelId) {
        self.next.push(self.program.kernels[*id].reference);
    }

    fn global_id(&mut self, id: &GlobalId) {
        let program = self.program;
        self.code(&program.globals[*id].value);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) => {
                self.ty(&e.ty);
                self.func_id(func, None);
                let name = self.name(*func);
                for (i, arg) in args.iter().enumerate() {
                    match name.as_str() {
                        // This one has all digits of a constant.
                        "float32.pow" if i == 1 && known_float(self.program, arg).is_some() => {}
                        name if SAME.contains(&name) || TAKE.contains(&name) => {
                            self.operand(arg, name == "float.to_float32");
                        }
                        _ => self.expr(arg),
                    }
                }
            }
            ExprKind::Binary(_, a, b) if !self.is_wide(e.ty) => {
                self.operand(a, false);
                self.operand(b, false);
            }
            _ => read::walk_expr(self, e),
        }
    }
}
