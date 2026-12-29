//! Building programs by hand, for tests of passes and backends.
//!
//! ```
//! use mosaic_ir::{builder::*, TypeTable as T};
//!
//! let mut b = Builder::new();
//! let double = b.func("double", &[("x", T::INT)], T::INT, |f| add(f.param(0), f.param(0)));
//! let program = b.finish();
//! assert_eq!(mosaic_ir::print::func(&program, double), "fn double#0(x: int) -> int pure = x + x\n");
//! ```
//!
//! The free functions make expressions whose type follows from their parts. What depends on declarations is a method of
//! [`Body`], which also keeps the locals of the function being built.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{BitSet, IndexVec, Span, Symbol};

use crate::{
    Arm, Attr, BinaryOp, Block, BlockId, Case, Cell, CellId, CellKind, Code, CompId, CompKind,
    CompUse, Component, Const, Conversion, Enum, EnumId, Expr, ExprKind, Field, Func, FuncBody,
    FuncId, GenericParam, Global, GlobalId, Iter, Local, LocalId, Node, Pattern, PatternVar, Place,
    PlaceRoot, PlaceStep, Program, Prop, Stmt, StmtKind, Struct, StructId, Ty, TyId, TypeTable,
    UnaryOp, View, ViewKind,
};

/// Builds a [`Program`].
#[derive(Default)]
pub struct Builder {
    /// The program so far.
    pub program: Program,
}

/// The locals of the function or code being built, with the program they refer to.
pub struct Body<'a> {
    /// The program so far.
    pub program: &'a mut Program,
    /// Locals so far. Captures and parameters come first.
    pub locals: IndexVec<LocalId, Local>,
}

impl Builder {
    /// An empty program.
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes effects and dependencies and gives the program.
    pub fn finish(mut self) -> Program {
        crate::effects::compute(&mut self.program);
        self.program
    }

    /// Interns a type.
    pub fn ty(&mut self, ty: Ty) -> TyId {
        self.program.types.intern(ty)
    }
    /// `T?`
    pub fn optional(&mut self, ty: TyId) -> TyId {
        self.ty(Ty::Optional(ty))
    }
    /// `List<T>`
    pub fn list(&mut self, ty: TyId) -> TyId {
        self.ty(Ty::List(ty))
    }
    /// `(A, B)`
    pub fn tuple(&mut self, parts: &[TyId]) -> TyId {
        self.ty(Ty::Tuple(parts.to_vec()))
    }
    /// `(A) -> B`
    pub fn func_ty(&mut self, params: &[TyId], ret: TyId) -> TyId {
        self.ty(Ty::Func {
            is_async: false,
            params: params.to_vec(),
            ret,
        })
    }
    /// The type parameter at `index`.
    pub fn param(&mut self, index: u32, name: &str) -> TyId {
        self.ty(Ty::Param(index, Symbol::new(name)))
    }
    /// A struct without type arguments, as a type.
    pub fn struct_ty(&mut self, id: StructId) -> TyId {
        self.ty(Ty::Struct(id, Vec::new()))
    }
    /// An enum without type arguments, as a type.
    pub fn enum_ty(&mut self, id: EnumId) -> TyId {
        self.ty(Ty::Enum(id, Vec::new()))
    }

    /// Declares a struct.
    pub fn strukt(&mut self, name: &str, generics: &[&str], fields: &[(&str, TyId)]) -> StructId {
        self.program.structs.push(Struct {
            name: name.into(),
            generics: generic_params(generics),
            fields: fields
                .iter()
                .map(|(name, ty)| Field {
                    name: (*name).into(),
                    ty: *ty,
                    default: None,
                    has_other_default: false,
                    is_private: false,
                })
                .collect(),
            span: Span::default(),
        })
    }
    /// Declares an enum.
    pub fn enumeration(
        &mut self,
        name: &str,
        generics: &[&str],
        cases: &[(&str, &[TyId])],
    ) -> EnumId {
        self.program.enums.push(Enum {
            name: name.into(),
            generics: generic_params(generics),
            cases: cases
                .iter()
                .map(|(name, payload)| Case {
                    name: (*name).into(),
                    payload: payload.iter().map(|ty| (None, *ty)).collect(),
                    defaults: Vec::new(),
                })
                .collect(),
            numbers: None,
            foreign: None,
            span: Span::default(),
        })
    }
    /// Declares a constant.
    pub fn global(&mut self, name: &str, value: Expr) -> GlobalId {
        self.program.globals.push(Global {
            name: name.into(),
            ty: value.ty,
            value: Code::constant(value),
            span: Span::default(),
        })
    }

    /// Declares a function without a body, so that others can call it before [`Self::define`].
    pub fn declare(&mut self, name: &str, params: &[(&str, TyId)], ret: TyId) -> FuncId {
        self.program.funcs.push(Func {
            name: name.into(),
            span: Span::default(),
            owner: None,
            generics: Vec::new(),
            locals: params
                .iter()
                .map(|(name, ty)| Local {
                    name: (*name).into(),
                    ty: *ty,
                    mutable: false,
                    span: Span::default(),
                })
                .collect(),
            captures: 0,
            params: params.len() as u32,
            defaults: Vec::new(),
            inout_self: false,
            ret,
            is_async: false,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: true,
        })
    }
    /// Gives a declared function its body.
    pub fn define(&mut self, id: FuncId, body: impl FnOnce(&mut Body<'_>) -> Expr) {
        let mut b = Body {
            locals: std::mem::take(&mut self.program.funcs[id].locals),
            program: &mut self.program,
        };
        let expr = body(&mut b);
        let locals = b.locals;
        let func = &mut self.program.funcs[id];
        func.locals = locals;
        func.body = FuncBody::Expr(expr);
    }
    /// Declares a function with its body.
    pub fn func(
        &mut self,
        name: &str,
        params: &[(&str, TyId)],
        ret: TyId,
        body: impl FnOnce(&mut Body<'_>) -> Expr,
    ) -> FuncId {
        let id = self.declare(name, params, ret);
        self.define(id, body);
        id
    }
    /// Declares a function implemented by backends.
    pub fn intrinsic(&mut self, name: &str, params: &[(&str, TyId)], ret: TyId) -> FuncId {
        let id = self.declare(name, params, ret);
        self.program.funcs[id].body = FuncBody::Intrinsic(name.into());
        id
    }
    /// Gives a function type parameters.
    pub fn generics(&mut self, id: FuncId, names: &[&str]) {
        self.program.funcs[id].generics = generic_params(names);
    }

    /// Declares a view component with an empty root block.
    pub fn component(&mut self, name: &str) -> CompId {
        self.program.comps.push(Component {
            name: name.into(),
            path: name.into(),
            kind: CompKind::View,
            shows: ViewKind::Flat,
            pixel: None,
            exported: true,
            generics: Vec::new(),
            cells: IndexVec::new(),
            props: Vec::new(),
            events: Vec::new(),
            consumes: Vec::new(),
            funcs: Vec::new(),
            watches: Vec::new(),
            mounts: Vec::new(),
            page: Vec::new(),
            blocks: [Block {
                parent: None,
                params: Vec::new(),
                lets: Vec::new(),
                views: Vec::new(),
            }]
            .into_iter()
            .collect(),
            implements: None,
            specs: Vec::new(),
            uses_size: None,
            kept: BitSet::new(),
            span: Span::default(),
        })
    }
    /// Adds a member cell.
    pub fn cell(&mut self, comp: CompId, name: &str, ty: TyId, kind: CellKind) -> CellId {
        self.program.comps[comp].cells.push(Cell {
            name: name.into(),
            ty,
            kind,
            block: None,
            span: Span::default(),
        })
    }
    /// Adds a `state` cell.
    pub fn state(&mut self, comp: CompId, name: &str, value: Expr) -> CellId {
        self.cell(comp, name, value.ty, CellKind::State(Code::constant(value)))
    }
    /// Adds a property.
    pub fn prop(&mut self, comp: CompId, name: &str, ty: TyId, default: Option<Expr>) -> CellId {
        let cell = self.cell(comp, name, ty, CellKind::Prop);
        self.program.comps[comp].props.push(Prop {
            cell,
            default: default.map(Code::constant),
        });
        cell
    }
    /// Adds a cell introduced by a block: `let` cells are listed in [`Block::lets`], others in [`Block::params`].
    pub fn block_cell(
        &mut self,
        comp: CompId,
        block: BlockId,
        name: &str,
        ty: TyId,
        kind: CellKind,
    ) -> CellId {
        let is_let = matches!(kind, CellKind::Let(_));
        let id = self.cell(comp, name, ty, kind);
        let comp = &mut self.program.comps[comp];
        comp.cells[id].block = Some(block);
        if is_let {
            comp.blocks[block].lets.push(id);
        } else {
            comp.blocks[block].params.push(id);
        }
        id
    }
    /// Adds an empty block inside another.
    pub fn block(&mut self, comp: CompId, parent: BlockId) -> BlockId {
        self.program.comps[comp].blocks.push(Block {
            parent: Some(parent),
            params: Vec::new(),
            lets: Vec::new(),
            views: Vec::new(),
        })
    }
    /// Adds a view to a block.
    pub fn view(&mut self, comp: CompId, block: BlockId, view: View) {
        self.program.comps[comp].blocks[block].views.push(view);
    }
    /// Declares a function owned by a component, able to use the cells of `block`.
    pub fn method(
        &mut self,
        comp: CompId,
        block: BlockId,
        name: &str,
        params: &[(&str, TyId)],
        ret: TyId,
        body: impl FnOnce(&mut Body<'_>) -> Expr,
    ) -> FuncId {
        let id = self.func(name, params, ret, body);
        self.program.funcs[id].owner = Some((comp, block));
        id
    }
    /// An expression with its own locals.
    pub fn code(&mut self, body: impl FnOnce(&mut Body<'_>) -> Expr) -> Code {
        let mut b = Body {
            program: &mut self.program,
            locals: IndexVec::new(),
        };
        let expr = body(&mut b);
        Code {
            locals: b.locals,
            expr,
            deps: BitSet::new(),
            needs_size: false,
        }
    }
}

impl Body<'_> {
    /// The parameter (or capture) at `index`.
    pub fn param(&self, index: u32) -> Expr {
        self.get(LocalId(index))
    }
    /// Reads a local.
    pub fn get(&self, id: LocalId) -> Expr {
        make(ExprKind::Local(id), self.locals[id].ty)
    }
    fn local(&mut self, name: &str, ty: TyId, mutable: bool) -> LocalId {
        self.locals.push(Local {
            name: name.into(),
            ty,
            mutable,
            span: Span::default(),
        })
    }
    /// Declares a local set by a pattern.
    pub fn name(&mut self, name: &str, ty: TyId) -> LocalId {
        self.local(name, ty, false)
    }
    /// `let name = value`
    pub fn bind(&mut self, name: &str, value: Expr) -> (LocalId, Stmt) {
        let id = self.local(name, value.ty, false);
        (id, stmt(StmtKind::Let(id, value)))
    }
    /// `var name = value`
    pub fn var(&mut self, name: &str, value: Expr) -> (LocalId, Stmt) {
        let id = self.local(name, value.ty, true);
        (id, stmt(StmtKind::Let(id, value)))
    }
    /// Calls a function without type arguments.
    pub fn call(&self, func: FuncId, args: Vec<Expr>) -> Expr {
        let ty = self.program.funcs[func].ret;
        make(ExprKind::Call(func, Vec::new(), args), ty)
    }
    /// Calls a function that changes a local.
    pub fn call_mut(&self, func: FuncId, target: LocalId, args: Vec<Expr>) -> Expr {
        let ty = self.program.funcs[func].ret;
        let place = place(target, self.locals[target].ty);
        make(
            ExprKind::CallMut(func, Vec::new(), Box::new(place), args),
            ty,
        )
    }
    /// A function value.
    pub fn closure(&mut self, func: FuncId, captures: Vec<Expr>) -> Expr {
        let f = &self.program.funcs[func];
        let params = f.locals.raw[f.captures as usize..(f.captures + f.params) as usize]
            .iter()
            .map(|l| l.ty)
            .collect();
        let ty = Ty::Func {
            is_async: f.is_async,
            params,
            ret: f.ret,
        };
        let ty = self.program.types.intern(ty);
        make(ExprKind::Closure(func, captures), ty)
    }
    /// Calls a function value.
    pub fn call_value(&self, callee: Expr, args: Vec<Expr>) -> Expr {
        let Ty::Func { ret, .. } = self.program.types.get(callee.ty) else {
            panic!("not a function value: {:?}", callee.ty)
        };
        let ret = *ret;
        make(ExprKind::CallValue(Box::new(callee), args), ret)
    }
    /// `a.field`, by position.
    pub fn field(&self, value: Expr, index: u32) -> Expr {
        let ty = match self.program.types.get(value.ty) {
            Ty::Tuple(parts) => parts[index as usize],
            Ty::Struct(id, _) => self.program.structs[*id].fields[index as usize].ty,
            other => panic!("no fields in {other:?}"),
        };
        make(ExprKind::Field(Box::new(value), index), ty)
    }
    /// `[a, b]`
    pub fn list(&mut self, item: TyId, items: Vec<Expr>) -> Expr {
        let ty = self.program.types.intern(Ty::List(item));
        make(ExprKind::List(items), ty)
    }
    /// `(a, b)`
    pub fn tuple(&mut self, parts: Vec<Expr>) -> Expr {
        let ty = Ty::Tuple(parts.iter().map(|p| p.ty).collect());
        let ty = self.program.types.intern(ty);
        make(ExprKind::Tuple(parts), ty)
    }
    /// An optional holding a value.
    pub fn some(&mut self, value: Expr) -> Expr {
        let ty = self.program.types.intern(Ty::Optional(value.ty));
        make(ExprKind::Some(Box::new(value)), ty)
    }
}

fn generic_params(names: &[&str]) -> Vec<GenericParam> {
    names
        .iter()
        .map(|name| GenericParam::written((*name).into(), Vec::new()))
        .collect()
}

/// Makes an expression without a position.
pub fn make(kind: ExprKind, ty: TyId) -> Expr {
    Expr::new(kind, ty, Span::default())
}
/// Makes a statement without a position.
pub fn stmt(kind: StmtKind) -> Stmt {
    Stmt {
        kind,
        span: Span::default(),
    }
}
/// An `int`.
pub fn int(value: i32) -> Expr {
    make(ExprKind::Const(Const::Int(value.into())), TypeTable::INT)
}
/// A `float`.
pub fn float(value: f64) -> Expr {
    make(ExprKind::Const(Const::Float(value)), TypeTable::FLOAT)
}
/// A length.
pub fn px(value: f64) -> Expr {
    make(ExprKind::Const(Const::Float(value)), TypeTable::PX)
}
/// A `string`.
pub fn string(value: &str) -> Expr {
    make(ExprKind::Const(Const::Str(value.into())), TypeTable::STR)
}
/// A `bool`.
pub fn boolean(value: bool) -> Expr {
    make(ExprKind::Const(Const::Bool(value)), TypeTable::BOOL)
}
/// A `Color` as `0xRRGGBBAA`.
pub fn color(value: u32) -> Expr {
    make(ExprKind::Const(Const::Color(value)), TypeTable::COLOR)
}
/// Reads a cell.
pub fn cell(id: CellId, ty: TyId) -> Expr {
    make(ExprKind::Cell(id), ty)
}
/// A two-sided operator. The type follows from the operator and the left side.
pub fn binary(op: BinaryOp, a: Expr, b: Expr) -> Expr {
    let ty = match op {
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            TypeTable::BOOL
        }
        BinaryOp::Div
            if a.ty == b.ty && (TypeTable::PX.0..=TypeTable::BYTES.0).contains(&a.ty.0) =>
        {
            TypeTable::FLOAT
        }
        _ => a.ty,
    };
    make(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty)
}
/// `a + b`
pub fn add(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Add, a, b)
}
/// `a - b`
pub fn sub(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Sub, a, b)
}
/// `a * b`
pub fn mul(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Mul, a, b)
}
/// `a < b`
pub fn lt(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Lt, a, b)
}
/// `a == b`
pub fn eq(a: Expr, b: Expr) -> Expr {
    binary(BinaryOp::Eq, a, b)
}
/// `!a` or `-a`
pub fn unary(op: UnaryOp, a: Expr) -> Expr {
    let ty = a.ty;
    make(ExprKind::Unary(op, Box::new(a)), ty)
}
/// A conversion to `ty`.
pub fn convert(conversion: Conversion, a: Expr, ty: TyId) -> Expr {
    make(ExprKind::Convert(conversion, Box::new(a)), ty)
}
/// `if c { a } else { b }`
pub fn if_else(cond: Expr, then: Expr, or_else: Expr) -> Expr {
    let ty = then.ty;
    make(
        ExprKind::If(Box::new(cond), Box::new(then), Some(Box::new(or_else))),
        ty,
    )
}
/// `if c { a }`
pub fn if_only(cond: Expr, then: Expr) -> Expr {
    make(
        ExprKind::If(Box::new(cond), Box::new(then), None),
        TypeTable::VOID,
    )
}
/// `match value { … }`; the type is that of the first arm.
pub fn match_on(value: Expr, arms: Vec<(Pattern, Expr)>) -> Expr {
    let ty = arms[0].1.ty;
    let arms = arms
        .into_iter()
        .map(|(pattern, body)| Arm {
            pattern,
            guard: None,
            body,
        })
        .collect();
    make(ExprKind::Match(Box::new(value), arms), ty)
}
/// Statements with a value at the end.
pub fn block(stmts: Vec<Stmt>, value: Expr) -> Expr {
    let ty = value.ty;
    make(ExprKind::Block(stmts, Some(Box::new(value))), ty)
}
/// Statements without a value.
pub fn steps(stmts: Vec<Stmt>) -> Expr {
    make(ExprKind::Block(stmts, None), TypeTable::VOID)
}
/// Drops the value of an expression.
pub fn discard(e: Expr) -> Stmt {
    stmt(StmtKind::Expr(e))
}
/// `return e`
pub fn ret(e: Expr) -> Stmt {
    stmt(StmtKind::Return(Some(e)))
}
/// `x = e`
pub fn assign(target: LocalId, e: Expr) -> Stmt {
    let place = place(target, e.ty);
    stmt(StmtKind::Assign(place, e))
}
/// `x op= e`
pub fn assign_op(op: BinaryOp, target: LocalId, e: Expr) -> Stmt {
    let place = place(target, e.ty);
    stmt(StmtKind::AssignOp(op, place, e))
}
/// `cell = e`
pub fn assign_cell(target: CellId, e: Expr) -> Stmt {
    let place = Place {
        root: PlaceRoot::Cell(target),
        path: Vec::new(),
        ty: e.ty,
    };
    stmt(StmtKind::Assign(place, e))
}
/// A local as a place.
pub fn place(target: LocalId, ty: TyId) -> Place {
    Place {
        root: PlaceRoot::Local(target),
        path: Vec::new(),
        ty,
    }
}
/// `target[index]` as a place holding a `ty`.
pub fn place_index(target: LocalId, index: Expr, ty: TyId) -> Place {
    Place {
        root: PlaceRoot::Local(target),
        path: vec![PlaceStep::Index(index)],
        ty,
    }
}
/// `while c { … }`
pub fn while_loop(cond: Expr, body: Vec<Stmt>) -> Stmt {
    stmt(StmtKind::While(cond, steps(body)))
}
/// `for x in start..<end { … }`
pub fn for_range(name: LocalId, start: Expr, end: Expr, body: Vec<Stmt>) -> Stmt {
    stmt(StmtKind::For {
        pattern: bound(name),
        iter: Iter::Range {
            start,
            end,
            exclusive: true,
        },
        body: steps(body),
    })
}
/// `for x in xs { … }`
pub fn for_each(name: LocalId, items: Expr, body: Vec<Stmt>) -> Stmt {
    stmt(StmtKind::For {
        pattern: bound(name),
        iter: Iter::Value(items),
        body: steps(body),
    })
}
/// A pattern that names what it matches.
pub fn bound(name: LocalId) -> Pattern {
    Pattern::Bind(PatternVar::Local(name))
}
/// A scene node with constant attributes and children.
pub fn node(kind: NodeKind, attrs: Vec<(PropId, Expr)>, children: Vec<View>) -> View {
    View::Node(Box::new(Node {
        kind,
        comp: None,
        attrs: attrs
            .into_iter()
            .map(|(prop, value)| Attr::constant(prop, value))
            .collect(),
        rules: Vec::new(),
        handlers: Vec::new(),
        gestures: Vec::new(),
        is_root: false,
        children,
        span: Span::default(),
    }))
}
/// An instance of a component.
pub fn instance(comp: CompId, props: Vec<(CellId, Expr)>) -> CompUse {
    CompUse {
        comp,
        type_args: Vec::new(),
        props: props
            .into_iter()
            .map(|(cell, value)| (cell, Code::constant(value)))
            .collect(),
        handlers: Vec::new(),
        outer: Vec::new(),
        outer_rules: Vec::new(),
        outer_handlers: Vec::new(),
        outer_gestures: Vec::new(),
        span: Span::default(),
    }
}
