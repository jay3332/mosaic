//! Templates that ask for the size of the component that they are for: `when self.width < 400px { … }`.
//!
//! Only the component itself knows its size, not where it is used. So such a use gets a copy of the component, whose root
//! view has the styles of the call. What they need from the place of the call becomes properties of the copy, and a
//! property that the template sets depending on the size becomes a computed value of it.
//!
//! The copy is made when all code of the program is there. Until then, code of the call says [`OWN_WIDTH`] and
//! [`OWN_HEIGHT`] for the size, and numbers of cells from [`EXTRA`] on for the properties that the copy will have.

use mosaic_abi::PropId;
use mosaic_base::{Idx, IndexVec, Span, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, each_expr, read, write};
use mosaic_ir::{
    Attr, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Expr, ExprKind, FuncId,
    GenericParam, Local, LocalId, Pattern, PatternVar, Program, Prop, Stmt, StmtKind, StyleCond,
    Ty, TyId, View, print,
};
use mosaic_syntax::ast::Ident;

use super::super::Body;
use super::sheet::Sheet;
use crate::checker::Checker;
use crate::comps::rules::walk::blocks_of;
use crate::comps::{CellInfo, Sort};
use crate::decl::{FuncInfo, Owner};
use crate::hash::Map;

/// The width of the component that a template is for, in code of a call.
pub(super) const OWN_WIDTH: CellId = CellId(u32::MAX - 1);
/// Its height.
pub(super) const OWN_HEIGHT: CellId = CellId(u32::MAX - 2);
/// The first of the properties that a copy will have in addition.
const EXTRA: u32 = 1 << 30;

/// A component that will be a copy of another one.
#[derive(Clone)]
pub(crate) struct Sized {
    id: CompId,
    of: CompId,
    /// For the root view.
    sheet: Sheet,
    /// Properties that depend on the size.
    computed: Vec<(CellId, Code)>,
    /// Types of the properties that it has in addition.
    extras: Vec<TyId>,
    /// The type parameters of the component with the call, which it has too. The code is about them.
    generics: Vec<GenericParam>,
    /// Where the size is used, as in [`crate::comps::CompInfo::sizes`].
    sizes: Vec<(Symbol, Span)>,
}

/// All copies that will be made.
#[derive(Clone, Default)]
pub(crate) struct AllSized {
    all: Vec<Sized>,
    /// Calls that say the same share a copy.
    known: Map<String, CompId>,
}

impl Body<'_, '_> {
    /// If the styles of a call or its values depend on the size of the component that is called, it becomes one of a copy.
    pub(super) fn sized(&mut self, usage: &mut CompUse) {
        let mut sizes = Vec::new();
        let mut look = |code: &Code| {
            let before = sizes.len();
            each_expr(&code.expr, &mut |e| match e.kind {
                ExprKind::Cell(OWN_WIDTH) => sizes.push((Symbol::new("self.width"), e.span)),
                ExprKind::Cell(OWN_HEIGHT) => sizes.push((Symbol::new("self.height"), e.span)),
                _ => {}
            });
            sizes.len() > before
        };
        for attr in &usage.outer {
            look(&attr.value);
        }
        for rule in &usage.outer_rules {
            codes_of(&rule.cond, &mut |code| {
                look(code);
            });
            for attr in &rule.attrs {
                look(&attr.value);
            }
        }
        let computed: Vec<CellId> = usage
            .props
            .iter()
            .filter(|(_, code)| look(code))
            .map(|(cell, _)| *cell)
            .collect();
        if sizes.is_empty() {
            return;
        }
        let (caller, _) = self.here();
        let mut has_width = false;
        for rule in &usage.outer_rules {
            has_width |= asks_width(&rule.cond);
        }
        let of_caller = has_width.then(|| self.c.fact_cell(caller, "self.width"));
        let mut taker = Taker {
            program: &self.c.program,
            caller,
            taken: Vec::new(),
            names: Vec::new(),
            locals: Default::default(),
        };
        // The theme and the direction are in force for everything in the component, not only for its root view.
        let (whole, attrs): (Vec<Attr>, Vec<Attr>) = std::mem::take(&mut usage.outer)
            .into_iter()
            .partition(|a| matches!(a.prop, PropId::Theme | PropId::Direction));
        let mut sheet = Sheet {
            attrs,
            rules: std::mem::take(&mut usage.outer_rules),
        };
        for attr in &mut sheet.attrs {
            taker.code(&mut attr.value);
        }
        for rule in &mut sheet.rules {
            taker.cond(&mut rule.cond, of_caller);
            for attr in &mut rule.attrs {
                taker.code(&mut attr.value);
            }
        }
        let (mut own, props) = std::mem::take(&mut usage.props)
            .into_iter()
            .partition::<Vec<_>, _>(|(cell, _)| computed.contains(cell));
        for (_, code) in &mut own {
            taker.code(code);
        }
        let taken = taker.taken;
        let of = usage.comp;
        let key = key(&self.c.program, usage, &sheet, &own, &taken);
        let generics = self.c.program.comps[caller].generics.clone();
        let copies = generics.iter().enumerate();
        let copies = copies.map(|(i, g)| Ty::Param(i as u32, g.name));
        let own_types: Vec<TyId> = copies.map(|ty| self.c.ty(ty)).collect();
        usage.type_args.extend(own_types);
        let id = match self.c.sized.known.get(&key) {
            Some(id) => *id,
            None => {
                let extras = taken.iter().map(|code| code.expr.ty).collect();
                let id = self.c.sized_comp(of);
                self.c.sized.known.insert(key, id);
                self.c.sized.all.push(Sized {
                    id,
                    of,
                    sheet,
                    computed: own,
                    extras,
                    generics,
                    sizes,
                });
                id
            }
        };
        usage.comp = id;
        usage.outer = whole;
        usage.props = props;
        let extras = taken.into_iter().enumerate();
        usage
            .props
            .extend(extras.map(|(i, code)| (CellId(EXTRA + i as u32), code)));
    }
}

/// Two calls with the same text make the same copy.
fn key(
    program: &Program,
    usage: &CompUse,
    sheet: &Sheet,
    own: &[(CellId, Code)],
    taken: &[Code],
) -> String {
    use std::fmt::Write;
    let shown = |code: &Code| print::expr(program, None, &code.locals, &code.expr);
    let mut key = format!("{:?}", usage.comp);
    let taken = taken.iter().map(|code| code.expr.ty);
    for ty in usage.type_args.iter().copied().chain(taken) {
        let _ = write!(key, " {}", ty.0);
    }
    for (cell, code) in own {
        let _ = write!(key, "\n{cell:?} = {}", shown(code));
    }
    for attr in &sheet.attrs {
        let _ = write!(key, "\n{:?} = {}", attr.prop, shown(&attr.value));
    }
    for rule in &sheet.rules {
        key.push_str("\nwhen ");
        write_cond(&mut key, &rule.cond, &shown);
        for attr in &rule.attrs {
            let _ = write!(key, "\n  {:?} = {}", attr.prop, shown(&attr.value));
        }
    }
    key
}

fn write_cond(out: &mut String, cond: &StyleCond, shown: &dyn Fn(&Code) -> String) {
    let (word, parts) = match cond {
        StyleCond::Code(code) => return out.push_str(&shown(code)),
        StyleCond::Not(inner) => ("not", std::slice::from_ref(&**inner)),
        StyleCond::All(parts) => ("all", &parts[..]),
        StyleCond::Any(parts) => ("any", &parts[..]),
        other => return out.push_str(&format!("{other:?}")),
    };
    out.push_str(word);
    for part in parts {
        out.push('(');
        write_cond(out, part, shown);
        out.push(')');
    }
}

/// Whether a condition is about the width of the component with the call.
fn asks_width(cond: &StyleCond) -> bool {
    match cond {
        StyleCond::SelfWidth(..) => true,
        StyleCond::Not(inner) => asks_width(inner),
        StyleCond::All(parts) | StyleCond::Any(parts) => parts.iter().any(asks_width),
        _ => false,
    }
}

/// Calls `f` for the code in a condition.
fn codes_of(cond: &StyleCond, f: &mut dyn FnMut(&Code)) {
    match cond {
        StyleCond::Code(code) => f(code),
        StyleCond::Not(inner) => codes_of(inner, f),
        StyleCond::All(parts) | StyleCond::Any(parts) => {
            parts.iter().for_each(|part| codes_of(part, f));
        }
        _ => {}
    }
}

/// Takes everything out of code that only the place of the call knows.
struct Taker<'p> {
    program: &'p Program,
    caller: CompId,
    /// What the call has to say to the copy.
    taken: Vec<Code>,
    /// The same as text, so that nothing is said twice.
    names: Vec<String>,
    locals: IndexVec<LocalId, Local>,
}

impl Taker<'_> {
    fn cond(&mut self, cond: &mut StyleCond, caller_width: Option<CellId>) {
        match cond {
            StyleCond::Code(code) => self.code(code),
            StyleCond::Not(inner) => self.cond(inner, caller_width),
            StyleCond::All(parts) | StyleCond::Any(parts) => {
                parts
                    .iter_mut()
                    .for_each(|part| self.cond(part, caller_width));
            }
            // This is the width of the component with the call.
            StyleCond::SelfWidth(from, below) => {
                let Some(cell) = caller_width else {
                    return;
                };
                let code = super::style::in_range(cell, *from, *below, Span::default());
                let mut code = Code::constant(code);
                self.code(&mut code);
                *cond = StyleCond::Code(code);
            }
            _ => {}
        }
    }

    /// Replaces an expression by a property that has its value.
    fn take(&mut self, e: &mut Expr) {
        let name = print::expr(self.program, Some(self.caller), &self.locals, e);
        let at = self.names.iter().position(|known| *known == name);
        let at = at.unwrap_or_else(|| {
            self.names.push(name);
            self.taken
                .push(super::sheet::alone(&self.locals, e.clone()));
            self.taken.len() - 1
        });
        e.kind = ExprKind::Cell(CellId(EXTRA + at as u32));
    }
}

impl VisitorMut for Taker<'_> {
    fn code(&mut self, code: &mut Code) {
        self.locals.clone_from(&code.locals);
        self.expr(&mut code.expr);
        *code = super::sheet::alone(&code.locals, code.expr.clone());
    }

    fn expr(&mut self, e: &mut Expr) {
        let mut found = Found {
            program: self.program,
            needs_caller: false,
            needs_size: false,
            used: Vec::new(),
            bound: Vec::new(),
        };
        found.expr(e);
        if !found.needs_caller {
            return;
        }
        let is_free = found.used.iter().all(|local| found.bound.contains(local));
        match is_free && !found.needs_size {
            true => self.take(e),
            false => write::walk_expr(self, e),
        }
    }
}

/// What an expression needs.
struct Found<'p> {
    program: &'p Program,
    /// The instance with the call.
    needs_caller: bool,
    /// The size of the component that is called.
    needs_size: bool,
    used: Vec<LocalId>,
    /// Locals that are made in the expression itself.
    bound: Vec<LocalId>,
}

impl Visitor for Found<'_> {
    fn cell(&mut self, id: &CellId) {
        match *id {
            OWN_WIDTH | OWN_HEIGHT => self.needs_size = true,
            _ => self.needs_caller = true,
        }
    }

    fn block_id(&mut self, _: &BlockId) {
        self.needs_caller = true;
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.needs_caller |= self.program.funcs[*id].owner.is_some();
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => self.used.push(*id),
            ExprKind::Emit(..) | ExprKind::CallService(..) | ExprKind::ServiceCell(..) => {
                self.needs_caller = true;
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Let(local, _) = &stmt.kind {
            self.bound.push(*local);
        }
        read::walk_stmt(self, stmt);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        if let Pattern::Bind(PatternVar::Local(local)) = pattern {
            self.bound.push(*local);
        }
        read::walk_pattern(self, pattern);
    }
}

impl Checker<'_> {
    /// Makes room for a copy.
    fn sized_comp(&mut self, of: CompId) -> CompId {
        let info = &self.comps[of];
        let (module, env, names) = (info.module, info.env.clone(), info.names.clone());
        let name = Ident {
            name: info.name,
            span: self.program.comps[of].span,
        };
        let id = self.new_comp(name, module, Sort::Made, CompKind::View, env, names);
        let path = format!(
            "{}+{}",
            self.program.comps[of].path,
            self.sized.all.len() + 1
        );
        self.program.comps[id].path = Symbol::new(&path);
        self.comps[id].copy_of = Some(of);
        // The component itself says so if it has none.
        self.comps[id].has_root = Some(true);
        id
    }

    /// Makes all copies. Every component is complete.
    pub fn finish_sized(&mut self) {
        let all = std::mem::take(&mut self.sized.all);
        if all.is_empty() {
            return;
        }
        // Where the additional properties of each one start.
        let mut starts: Map<CompId, u32> = Map::default();
        for one in all {
            starts.insert(one.id, self.program.comps[one.of].cells.len() as u32);
            self.copy_sized(one);
        }
        write::walk_program(&mut Finder { starts: &starts }, &mut self.program);
    }

    fn copy_sized(&mut self, mut one: Sized) {
        let id = one.id;
        // The type parameters of the call come after those of the component.
        let count = self.program.comps[one.of].generics.len();
        let added = one.generics.iter().enumerate();
        let added = added.map(|(i, g)| Ty::Param((count + i) as u32, g.name));
        let added: Vec<TyId> = added.map(|ty| self.ty(ty)).collect();
        if !added.is_empty() {
            self.move_types(&mut one, &added);
        }
        let old = &self.program.comps[one.of];
        let start = old.cells.len() as u32;
        let mut comp = old.clone();
        comp.path = self.program.comps[id].path;
        comp.exported = false;
        comp.specs.clear();
        // Its code is about its own cells.
        let owned = self.program.funcs.iter_enumerated();
        let owned = owned.filter(|(_, f)| f.owner.is_some_and(|(owner, _)| owner == one.of));
        let owned: Vec<FuncId> = owned.map(|(id, _)| id).collect();
        let mut funcs: Map<FuncId, FuncId> = Map::default();
        for func in &owned {
            let info = &self.funcs[*func];
            let mut new = FuncInfo::made(info.module, Owner::Made, info.names.clone());
            new.needs.clone_from(&info.needs);
            new.quiet = true;
            let copy = self.program.funcs[*func].clone();
            let made = self.new_func(copy.name, copy.span, new);
            self.program.funcs[made] = copy;
            // What functions do is known by now, and the copy does the same.
            debug_assert_eq!(made.index(), self.does.len());
            self.does.push(self.does[func.index()]);
            funcs.insert(*func, made);
        }
        comp.generics.extend(one.generics.iter().cloned());
        let mut renamer = Renamer {
            funcs: &funcs,
            added: &added,
        };
        write::walk_component(&mut renamer, &mut comp);
        for func in funcs.values() {
            let func = &mut self.program.funcs[*func];
            write::walk_func(&mut renamer, func);
            func.owner = func.owner.map(|(_, block)| (id, block));
            func.generics.extend(one.generics.iter().cloned());
        }
        let info = &self.comps[one.of];
        let (module, facts) = (info.module, info.facts.clone());
        let mut sizes = one.sizes;
        sizes.extend(info.sizes.iter().copied());
        let count = comp.cells.len();
        for (i, ty) in one.extras.iter().enumerate() {
            comp.cells.push(Cell {
                name: Symbol::new(&format!("use{}", i + 1)),
                ty: *ty,
                kind: CellKind::Prop,
                block: None,
                span: comp.span,
            });
            comp.props.push(Prop {
                cell: CellId(start + i as u32),
                default: None,
            });
        }
        self.program.comps[id] = comp;
        let info = &mut self.comps[id];
        info.facts = facts;
        info.sizes = sizes;
        for _ in 0..count + one.extras.len() {
            info.cells.push(CellInfo::done(module));
        }
        let asks = |name: &str| self.comps[id].sizes.iter().any(|(size, _)| *size == name);
        let (width, height) = (asks("self.width"), asks("self.height"));
        let mut placer = Placer {
            start,
            width: width.then(|| self.fact_cell(id, "self.width")),
            height: height.then(|| self.fact_cell(id, "self.height")),
        };
        for (cell, mut code) in one.computed {
            placer.code(&mut code);
            let comp = &mut self.program.comps[id];
            comp.cells[cell].kind = CellKind::Computed(code);
            comp.props.retain(|prop| prop.cell != cell);
        }
        let mut sheet = one.sheet;
        for attr in &mut sheet.attrs {
            placer.code(&mut attr.value);
        }
        for rule in &mut sheet.rules {
            self.placed_cond(&mut placer, &mut rule.cond, id);
            for attr in &mut rule.attrs {
                placer.code(&mut attr.value);
            }
        }
        let mut open = vec![BlockId(0)];
        while let Some(block) = open.pop() {
            let blocks = &mut self.program.comps[id].blocks.raw;
            let Some(block) = blocks.get_mut(block.0 as usize) else {
                continue;
            };
            for view in &mut block.views {
                if !matches!(view, View::For { .. }) {
                    blocks_of(view, &mut |block, _| open.push(block));
                }
                let (attrs, rules) = match view {
                    View::Node(node) => (&mut node.attrs, &mut node.rules),
                    View::Comp(usage) => (&mut usage.outer, &mut usage.outer_rules),
                    _ => continue,
                };
                let mut under = Sheet {
                    attrs: std::mem::take(attrs),
                    rules: std::mem::take(rules),
                };
                under.over(sheet.clone(), &self.program.types);
                (*attrs, *rules) = (under.attrs, under.rules);
            }
        }
    }

    /// Lets the code of a call be about type parameters in other places.
    fn move_types(&mut self, one: &mut Sized, added: &[TyId]) {
        let mut mover = Mover { c: self, added };
        for ty in &mut one.extras {
            mover.ty(ty);
        }
        write::walk_generics(&mut mover, &mut one.generics);
        for (_, code) in &mut one.computed {
            mover.code(code);
        }
        for attr in &mut one.sheet.attrs {
            mover.attr(attr);
        }
        for rule in &mut one.sheet.rules {
            mover.rule(rule);
        }
    }

    fn placed_cond(&self, placer: &mut Placer, cond: &mut StyleCond, comp: CompId) {
        match cond {
            StyleCond::Code(code) => {
                placer.code(code);
                *cond = self.native(comp, code.clone());
            }
            StyleCond::Not(inner) => self.placed_cond(placer, inner, comp),
            StyleCond::All(parts) | StyleCond::Any(parts) => {
                parts
                    .iter_mut()
                    .for_each(|part| self.placed_cond(placer, part, comp));
            }
            _ => {}
        }
    }
}

/// Puts the functions of a copy in the place of those that it was made from.
struct Renamer<'m> {
    funcs: &'m Map<FuncId, FuncId>,
    /// Type parameters that these have in addition.
    added: &'m [TyId],
}

impl VisitorMut for Renamer<'_> {
    fn func_id(&mut self, id: &mut FuncId, args: Option<&mut Vec<TyId>>) {
        if let Some(new) = self.funcs.get(id) {
            *id = *new;
            if let Some(args) = args {
                args.extend(self.added);
            }
        }
    }
}

/// Puts types in the place of the type parameters of a call.
struct Mover<'c, 'a> {
    c: &'c mut Checker<'a>,
    added: &'c [TyId],
}

impl VisitorMut for Mover<'_, '_> {
    fn ty(&mut self, id: &mut TyId) {
        *id = self.c.subst(*id, self.added, None);
    }
}

/// Puts the cells of a copy into code of the call.
struct Placer {
    start: u32,
    width: Option<CellId>,
    height: Option<CellId>,
}

impl VisitorMut for Placer {
    fn cell(&mut self, id: &mut CellId) {
        *id = match *id {
            OWN_WIDTH => self.width.expect("the size is used"),
            OWN_HEIGHT => self.height.expect("the size is used"),
            CellId(extra) if extra >= EXTRA => CellId(extra - EXTRA + self.start),
            other => other,
        };
    }
}

/// Gives calls of copies the right numbers for the properties that these have in addition.
struct Finder<'m> {
    starts: &'m Map<CompId, u32>,
}

impl VisitorMut for Finder<'_> {
    fn foreign_cell(&mut self, comp: CompId, cell: &mut CellId) {
        if let Some(start) = self.starts.get(&comp)
            && cell.0 >= EXTRA
        {
            *cell = CellId(cell.0 - EXTRA + start);
        }
    }
}

/// A test whether a size of the component that a template is for is in a range.
pub(super) fn own_width_in(from: Option<f64>, below: Option<f64>, span: Span) -> Code {
    Code::constant(super::style::in_range(OWN_WIDTH, from, below, span))
}
