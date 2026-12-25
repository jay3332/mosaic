//! Puts values into what a template says.
//!
//! Templates are checked once, in a shape: a component whose properties stand for the parameters of the template and the
//! properties of the component that it is for. A [`Fitter`] copies what they say to where they are used, with values
//! instead of these properties. Small values are written out in every place, so that most conditions are decided here and
//! most styles stay constant. Others get a name, a `let` in the block around, so nothing is computed twice.

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{
    Attr, BinaryOp, BlockId, Cell, CellId, CellKind, Code, CompId, Const, Expr, ExprKind, FuncBody,
    FuncId, Local, LocalId, Rule, StyleCond, TyId, UnaryOp,
};

use super::args::Use;
use super::sheet::{Own, Sheet, Styling, alone, moved};
use super::sized::{OWN_HEIGHT, OWN_WIDTH, own_width_in};
use crate::checker::Checker;
use crate::comps::{CellInfo, Sort, no_code};
use crate::decl::{FuncInfo, OtherId, Owner};
use crate::hash::Map;
use crate::templates::TemplateId;

/// The largest value that is written out in every place, in parts.
const SMALL: usize = 8;

/// Copies code of a shape to where it is used.
pub(super) struct Fitter<'f, 'a> {
    c: &'f mut Checker<'a>,
    /// The component whose code is being copied: the shape, or for defaults of properties the one that has them.
    from: CompId,
    shape: CompId,
    /// The component and the block that get the code.
    to: (CompId, BlockId),
    known: Map<(CompId, CellId), Value>,
    /// Values of the properties of the component, if the template is for it.
    props: Vec<Prop>,
    /// The component of a call, if it isn't a built-in view.
    of: Option<CompId>,
    on: Option<OtherId>,
    type_args: Vec<TyId>,
    funcs: Map<(CompId, FuncId), FuncId>,
    /// Copies of blocks, and whether their views are there.
    blocks: Map<(CompId, BlockId), (BlockId, bool)>,
    /// The locals of the code that is being copied.
    locals: IndexVec<LocalId, Local>,
    /// The use of the template.
    span: Span,
}

/// What stands for a cell.
#[derive(Clone)]
enum Value {
    Code(Code),
    Cell(CellId),
}

/// A property of the component that the template is for.
struct Prop {
    /// In the shape.
    cell: CellId,
    /// In the component.
    own: Option<CellId>,
    name: Symbol,
    ty: TyId,
    value: Option<Code>,
}

impl<'f, 'a> Fitter<'f, 'a> {
    pub fn new(c: &'f mut Checker<'a>, shape: CompId, to: (CompId, BlockId), span: Span) -> Self {
        Self {
            c,
            from: shape,
            shape,
            to,
            known: Map::default(),
            props: Vec::new(),
            of: None,
            on: None,
            type_args: Vec::new(),
            funcs: Map::default(),
            blocks: Map::default(),
            locals: IndexVec::new(),
            span,
        }
    }

    /// Notes the arguments of the template.
    pub fn params(&mut self, id: TemplateId, values: Vec<Option<Code>>) {
        let cells = self.c.templates.infos[id].params.clone();
        for (cell, value) in cells.into_iter().zip(values) {
            // Others get the default when something reads them.
            if let Some(value) = value {
                let name = self.c.program.comps[self.shape].cells[cell].name;
                let value = self.settled(name, value);
                self.known.insert((self.shape, cell), value);
            }
        }
    }

    /// Notes the values that the properties of the component have in a call.
    pub fn props(&mut self, id: TemplateId, of: &Use<'a>) {
        let cells = self.c.templates.infos[id].props.clone();
        let props = cells.into_iter().enumerate().map(|(i, cell)| Prop {
            cell,
            own: of.sig.cells.get(i).copied(),
            name: of.sig.sig.params[i].name,
            ty: of.types[i],
            value: of.values.get(i).cloned().flatten(),
        });
        self.props = props.collect();
        self.of = of.sig.comp();
        self.on = of.on;
        self.type_args.clone_from(&of.type_args);
    }

    /// Notes the values of the properties in a call, to put them into code of the component itself.
    pub fn values(&mut self, of: &Use<'a>, values: &[Option<Code>]) {
        for (at, value) in values.iter().enumerate() {
            let cell = of.sig.cells[at];
            self.props.push(Prop {
                cell,
                own: Some(cell),
                name: of.sig.sig.params[at].name,
                ty: of.types[at],
                value: value.clone(),
            });
        }
        self.of = of.sig.comp();
        self.on = of.on;
        self.type_args.clone_from(&of.type_args);
    }

    /// What a template says here.
    pub fn styling(mut self, says: &Styling) -> Styling {
        let mut sheet = Sheet::default();
        let attrs = says
            .sheet
            .attrs
            .iter()
            .map(|attr| self.attr(attr))
            .collect();
        let mut fitted = vec![Sheet {
            attrs,
            rules: Vec::new(),
        }];
        for rule in &says.sheet.rules {
            let cond = self.cond(&rule.cond);
            let is_true = matches!(&cond, StyleCond::All(all) if all.is_empty());
            if matches!(&cond, StyleCond::Any(any) if any.is_empty()) {
                continue;
            }
            let attrs = rule.attrs.iter().map(|attr| self.attr(attr)).collect();
            fitted.push(match is_true {
                true => Sheet {
                    attrs,
                    rules: Vec::new(),
                },
                false => Sheet {
                    attrs: Vec::new(),
                    rules: vec![Rule { cond, attrs }],
                },
            });
        }
        let mut own = Vec::new();
        for one in &says.own {
            let cond = one.cond.as_ref().map(|cond| self.cond(cond));
            let cond = match cond {
                Some(StyleCond::Any(any)) if any.is_empty() => continue,
                Some(StyleCond::All(all)) if all.is_empty() => None,
                other => other,
            };
            own.push(Own {
                prop: one.prop,
                cond,
                value: self.fitted(&one.value),
            });
        }
        for one in fitted {
            sheet.over(one, &self.c.program.types);
        }
        Styling { sheet, own }
    }

    fn attr(&mut self, attr: &Attr) -> Attr {
        Attr {
            prop: attr.prop,
            value: self.fitted(&attr.value),
        }
    }

    pub fn fitted(&mut self, code: &Code) -> Code {
        let mut code = code.clone();
        self.code(&mut code);
        code
    }

    /// The default of something in the component that `from` names.
    fn default_of(&mut self, from: CompId, code: &Code) -> Code {
        let outer = std::mem::replace(&mut self.from, from);
        let code = self.fitted(code);
        self.from = outer;
        code
    }

    /// Decides how a value reaches the places that use it.
    fn settled(&mut self, name: Symbol, code: Code) -> Value {
        if let ExprKind::Cell(cell) = code.expr.kind {
            return Value::Cell(cell);
        }
        if code.locals.is_empty() && size_of(&code.expr) <= SMALL {
            return Value::Code(code);
        }
        let (comp, block) = self.to;
        let cell = Cell {
            name,
            ty: code.expr.ty,
            kind: CellKind::Let(code),
            block: Some(block),
            span: self.span,
        };
        let module = self.c.comps[comp].module;
        let cell = self.c.new_cell(comp, cell, CellInfo::done(module));
        self.c.program.comps[comp].blocks[block].lets.push(cell);
        Value::Cell(cell)
    }

    /// What stands for a cell that is read.
    fn value(&mut self, cell: CellId) -> Value {
        let key = (self.from, cell);
        if let Some(value) = self.known.get(&key) {
            return value.clone();
        }
        let value = self.new_value(cell);
        self.known.insert(key, value.clone());
        value
    }

    fn new_value(&mut self, cell: CellId) -> Value {
        let is_shape = self.from == self.shape;
        let same = |p: &Prop| match is_shape {
            true => p.cell == cell,
            false => p.own == Some(cell),
        };
        if let Some(at) = self.props.iter().position(same) {
            return self.prop(at);
        }
        let of = &self.c.program.comps[self.from];
        let decl = of.cells[cell].clone();
        match decl.kind {
            CellKind::Prop => {
                let default = of.props.iter().find(|p| p.cell == cell);
                let default = default.and_then(|p| p.default.clone());
                let code = match default {
                    Some(default) => self.default_of(self.from, &default),
                    None => no_code(self.span),
                };
                self.settled(decl.name, code)
            }
            CellKind::Let(code) => {
                let code = self.fitted(&code);
                self.settled(decl.name, code)
            }
            CellKind::Environment(name) => Value::Cell(self.c.fact_cell(self.to.0, name.as_str())),
            CellKind::SelfWidth | CellKind::SelfHeight => {
                let is_width = matches!(decl.kind, CellKind::SelfWidth);
                Value::Cell(match (self.is_for_template(), is_width) {
                    (true, true) => self.c.fact_cell(self.to.0, "self.width"),
                    (true, false) => self.c.fact_cell(self.to.0, "self.height"),
                    (false, true) => OWN_WIDTH,
                    (false, false) => OWN_HEIGHT,
                })
            }
            // Something that a pattern in a copied block binds.
            _ => Value::Cell(self.copied_cell(cell)),
        }
    }

    /// The value of a property of the component: from the call, or its default.
    fn prop(&mut self, at: usize) -> Value {
        let (cell, own) = (self.props[at].cell, self.props[at].own);
        let name = self.props[at].name;
        let given = self.props[at].value.clone();
        let code = match (given, self.of, own) {
            (Some(code), ..) => code,
            (None, Some(comp), Some(own)) => {
                self.c.cell_code(comp, own, self.span);
                let props = &self.c.program.comps[comp].props;
                let default = props.iter().find(|p| p.cell == own);
                match default.and_then(|p| p.default.clone()) {
                    Some(default) => self.default_of(comp, &default),
                    None => no_code(self.span),
                }
            }
            _ => {
                let ty = self.props[at].ty;
                let on = self.on;
                let default = on.and_then(|on| self.c.built_in_default(on, name, ty));
                default.unwrap_or_else(|| no_code(self.span))
            }
        };
        let value = self.settled(name, code);
        self.known.insert((self.shape, cell), value.clone());
        if let (Some(comp), Some(own)) = (self.of, own) {
            self.known.insert((comp, own), value.clone());
        }
        value
    }

    // Conditions

    /// A condition with what is known of it: `All` without parts always holds, and `Any` without parts never.
    fn cond(&mut self, cond: &StyleCond) -> StyleCond {
        match cond {
            StyleCond::Code(code) => {
                let mut code = self.fitted(code);
                match truth(&code.expr) {
                    Some(known) => always(known),
                    None if without_known(&mut code.expr) => {
                        let code = alone(&code.locals, code.expr);
                        self.c.native(self.to.0, code)
                    }
                    None => self.c.native(self.to.0, code),
                }
            }
            StyleCond::Not(inner) => match self.cond(inner) {
                StyleCond::All(all) if all.is_empty() => always(false),
                StyleCond::Any(any) if any.is_empty() => always(true),
                other => StyleCond::Not(Box::new(other)),
            },
            StyleCond::SelfWidth(from, below) if !self.is_for_template() => {
                StyleCond::Code(own_width_in(*from, *below, self.span))
            }
            StyleCond::All(parts) => self.conds(parts, true),
            StyleCond::Any(parts) => self.conds(parts, false),
            other => other.clone(),
        }
    }

    /// Whether a template for the same component gets the code. It has the same sizes.
    fn is_for_template(&self) -> bool {
        matches!(self.c.comps[self.to.0].sort, Sort::Template(_))
    }

    fn conds(&mut self, parts: &[StyleCond], is_all: bool) -> StyleCond {
        let mut out = Vec::new();
        for part in parts {
            let part = self.cond(part);
            let known = match &part {
                StyleCond::All(all) if all.is_empty() => Some(true),
                StyleCond::Any(any) if any.is_empty() => Some(false),
                _ => None,
            };
            match known {
                Some(known) if known == is_all => {}
                Some(known) => return always(known),
                None => out.push(part),
            }
        }
        if out.len() == 1 {
            return out.swap_remove(0);
        }
        match is_all {
            true => StyleCond::All(out),
            false => StyleCond::Any(out),
        }
    }

    // Parts that belong to the component

    fn copied_func(&mut self, func: FuncId) -> FuncId {
        let key = (self.from, func);
        if let Some(copy) = self.funcs.get(&key) {
            return *copy;
        }
        let info = &self.c.funcs[func];
        let mut new = FuncInfo::made(info.module, Owner::Made, info.names.clone());
        new.effects.clone_from(&info.effects);
        new.needs.clone_from(&info.needs);
        let mut copy = self.c.program.funcs[func].clone();
        let id = self.c.new_func(copy.name, copy.span, new);
        self.funcs.insert(key, id);
        copy.owner = Some(self.to);
        copy.generics
            .clone_from(&self.c.program.comps[self.to.0].generics);
        self.ty(&mut copy.ret);
        let outer = std::mem::replace(&mut self.locals, std::mem::take(&mut copy.locals));
        self.local_types();
        if let FuncBody::Expr(body) = &mut copy.body {
            self.expr(body);
        }
        copy.locals = std::mem::replace(&mut self.locals, outer);
        self.c.program.funcs[id] = copy;
        id
    }

    fn local_types(&mut self) {
        for i in 0..self.locals.len() {
            let mut ty = self.locals.raw[i].ty;
            self.ty(&mut ty);
            self.locals.raw[i].ty = ty;
        }
    }

    /// Makes room for a copy of a block.
    fn copied_block(&mut self, block: BlockId) -> BlockId {
        if let Some((copy, _)) = self.blocks.get(&(self.from, block)) {
            return *copy;
        }
        let parent = self.c.program.comps[self.from].blocks[block].parent;
        let parent = match parent {
            Some(parent) if parent != BlockId(0) => self.copied_block(parent),
            _ => self.to.1,
        };
        let copy = self.c.new_block(self.to.0, Some(parent));
        self.blocks.insert((self.from, block), (copy, false));
        copy
    }

    /// Copies what stands in a block.
    fn fill_block(&mut self, block: BlockId) -> BlockId {
        let copy = self.copied_block(block);
        let is_filled = &mut self
            .blocks
            .get_mut(&(self.from, block))
            .expect("just made")
            .1;
        if std::mem::replace(is_filled, true) {
            return copy;
        }
        let of = self.c.program.comps[self.from].blocks[block].clone();
        let known = |v: Value| match v {
            Value::Cell(cell) => cell,
            Value::Code(_) => unreachable!("a cell of a block is copied"),
        };
        let params = of.params.iter().map(|cell| known(self.value(*cell)));
        let params: Vec<CellId> = params.collect();
        for cell in &of.lets {
            let decl = self.c.program.comps[self.from].cells[*cell].clone();
            let CellKind::Let(code) = decl.kind else {
                continue;
            };
            let code = self.fitted(&code);
            let cell_copy = self.copied_cell(*cell);
            let of = &mut self.c.program.comps[self.to.0];
            of.cells[cell_copy].kind = CellKind::Let(code);
            of.blocks[copy].lets.push(cell_copy);
            self.known
                .insert((self.from, *cell), Value::Cell(cell_copy));
        }
        let mut views = of.views;
        for view in &mut views {
            self.view(block, view);
        }
        let into = &mut self.c.program.comps[self.to.0].blocks[copy];
        (into.params, into.views) = (params, views);
        copy
    }

    /// Copies a cell of a block as it is.
    fn copied_cell(&mut self, cell: CellId) -> CellId {
        let mut decl = self.c.program.comps[self.from].cells[cell].clone();
        decl.block = decl.block.map(|block| self.copied_block(block));
        self.ty(&mut decl.ty);
        let module = self.c.comps[self.to.0].module;
        self.c.new_cell(self.to.0, decl, CellInfo::done(module))
    }
}

impl VisitorMut for Fitter<'_, '_> {
    fn ty(&mut self, id: &mut TyId) {
        if !self.type_args.is_empty() {
            *id = self.c.subst(*id, &self.type_args, None);
        }
    }

    fn cell(&mut self, id: &mut CellId) {
        if let Value::Cell(cell) = self.value(*id) {
            *id = cell;
        }
    }

    fn block_id(&mut self, id: &mut BlockId) {
        *id = self.fill_block(*id);
    }

    fn func_id(&mut self, id: &mut FuncId, args: Option<&mut Vec<TyId>>) {
        write::walk_type_args(self, args);
        let owner = self.c.program.funcs[*id].owner;
        if owner.is_some_and(|(comp, _)| comp == self.from) {
            *id = self.copied_func(*id);
        }
    }

    fn code(&mut self, code: &mut Code) {
        let outer = std::mem::replace(&mut self.locals, std::mem::take(&mut code.locals));
        self.local_types();
        self.expr(&mut code.expr);
        code.locals = std::mem::replace(&mut self.locals, outer);
        code.deps = Default::default();
    }

    fn style_cond(&mut self, cond: &mut StyleCond) {
        *cond = self.cond(cond);
    }

    fn expr(&mut self, e: &mut Expr) {
        let ExprKind::Cell(cell) = e.kind else {
            write::walk_expr(self, e);
            return;
        };
        self.ty(&mut e.ty);
        match self.value(cell) {
            Value::Cell(cell) => e.kind = ExprKind::Cell(cell),
            Value::Code(code) => {
                let value = moved(&code.locals, code.expr, &mut self.locals);
                e.kind = value.kind;
            }
        }
    }
}

/// A condition that always or never holds.
fn always(holds: bool) -> StyleCond {
    match holds {
        true => StyleCond::All(Vec::new()),
        false => StyleCond::Any(Vec::new()),
    }
}

/// How many parts a value has. What can't be written twice counts as large.
fn size_of(e: &Expr) -> usize {
    let mut size = 0;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        size += match e.kind {
            ExprKind::Const(Const::Str(_)) | ExprKind::Cell(_) | ExprKind::Token(_) => 1,
            ExprKind::Const(_) | ExprKind::Variant(..) | ExprKind::None | ExprKind::Some(_) => 1,
            ExprKind::Struct(_) | ExprKind::Field(..) | ExprKind::Convert(..) => 1,
            ExprKind::Unary(..) | ExprKind::Binary(..) => 2,
            _ => SMALL + 1,
        };
    });
    size
}

/// What a condition is, as far as it can be seen.
pub(super) fn truth(e: &Expr) -> Option<bool> {
    match &e.kind {
        ExprKind::Const(Const::Bool(holds)) => Some(*holds),
        ExprKind::Unary(UnaryOp::Not, inner) => truth(inner).map(|holds| !holds),
        ExprKind::And(a, b) => match (truth(a), truth(b)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        ExprKind::Or(a, b) => match (truth(a), truth(b)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
        ExprKind::Binary(BinaryOp::Eq, a, b) => same(a, b),
        ExprKind::Binary(BinaryOp::Ne, a, b) => same(a, b).map(|same| !same),
        ExprKind::Binary(op, a, b) => {
            let order = match (&a.kind, &b.kind) {
                (ExprKind::Const(Const::Int(a)), ExprKind::Const(Const::Int(b))) => a.cmp(b),
                (ExprKind::Const(Const::Float(a)), ExprKind::Const(Const::Float(b))) => {
                    a.partial_cmp(b)?
                }
                _ => return None,
            };
            match op {
                BinaryOp::Lt => Some(order.is_lt()),
                BinaryOp::Le => Some(order.is_le()),
                BinaryOp::Gt => Some(order.is_gt()),
                BinaryOp::Ge => Some(order.is_ge()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Takes the parts that always hold out of `a && b`, and those that never do out of `a || b`. Says whether there are any.
fn without_known(e: &mut Expr) -> bool {
    let (a, b, neutral) = match &mut e.kind {
        ExprKind::Unary(UnaryOp::Not, inner) => return without_known(inner),
        ExprKind::And(a, b) => (a, b, Some(true)),
        ExprKind::Or(a, b) => (a, b, Some(false)),
        _ => return false,
    };
    let other = match (truth(a) == neutral, truth(b) == neutral) {
        (true, _) => b,
        (_, true) => a,
        _ => {
            let changed = without_known(a);
            return without_known(b) || changed;
        }
    };
    without_known(other);
    let other = std::mem::replace(&mut other.kind, ExprKind::None);
    e.kind = other;
    true
}

/// Whether two values that are written out are the same.
fn same(a: &Expr, b: &Expr) -> Option<bool> {
    match (&a.kind, &b.kind) {
        (ExprKind::Const(Const::Int(a)), ExprKind::Const(Const::Int(b))) => Some(a == b),
        (ExprKind::Const(Const::Bool(a)), ExprKind::Const(Const::Bool(b))) => Some(a == b),
        (ExprKind::Const(Const::Str(a)), ExprKind::Const(Const::Str(b))) => Some(a == b),
        (ExprKind::Const(Const::Float(a)), ExprKind::Const(Const::Float(b))) => Some(a == b),
        (ExprKind::None, ExprKind::None) => Some(true),
        (ExprKind::None, ExprKind::Some(_)) | (ExprKind::Some(_), ExprKind::None) => Some(false),
        (ExprKind::Some(a), ExprKind::Some(b)) => same(a, b),
        (ExprKind::Variant(a, xs), ExprKind::Variant(b, ys)) => {
            if a != b {
                return Some(false);
            }
            let parts: Vec<_> = xs.iter().zip(ys).map(|(x, y)| same(x, y)).collect();
            if parts.contains(&Some(false)) {
                return Some(false);
            }
            parts.iter().all(Option::is_some).then_some(true)
        }
        _ => None,
    }
}
