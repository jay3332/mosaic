//! Properties whose default follows something.
//!
//! `property twice: int = from * 2` acts like a computed value as long as nobody gives it one. So it becomes one before code is made for it, beside a
//! property that says what was given, if anything:
//!
//! ```text
//! property given: int? = none
//! computed twice = match given { some(it) => it, none => from * 2 }
//! ```
//!
//! A default that always stays the same is written into the property once, which is shorter, and one that everybody replaces is left out.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use mosaic_base::Idx;
use mosaic_ir::visit::{Visitor, VisitorMut, each_expr, read, write};
use mosaic_ir::{
    Arm, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Conversion, Expr, ExprKind,
    Local, Pattern, PatternVar, Program, Prop, Ty, TyId,
};

use super::calls::Calls;
use super::members::{has_views, reads_cells};
use super::view::facts::Facts;

/// The program, in which every default that can get another value is computed. Somebody outside gives the `open` components a property and takes it back, so
/// theirs always are.
pub(crate) fn follow_defaults<'p>(program: &'p Program, open: &[CompId]) -> Cow<'p, Program> {
    let mut out = Cow::Borrowed(program);
    if !program
        .comps
        .iter()
        .any(|comp| comp.props.iter().any(is_code))
    {
        return out;
    }
    let left_out = LeftOut::of(program, open);
    // Nobody needs the others.
    for (at, comp) in out.to_mut().comps.iter_mut().enumerate() {
        let id = CompId::new(at);
        if matches!(comp.kind, CompKind::View) {
            for prop in &mut comp.props {
                if !is_code(prop) || left_out.contains(&(id, prop.cell)) {
                    continue;
                }
                let Some(code) = prop.default.take() else {
                    continue;
                };
                // Views that nobody shows need no styles.
                each_expr(&code.expr, &mut |e| {
                    if let ExprKind::ViewBlock(block) = e.kind {
                        comp.blocks[block].views.clear();
                    }
                });
            }
        }
    }
    // Whatever uses one of them can change then too.
    loop {
        let found = followers(&out, &left_out, open);
        if found.is_empty() {
            return out;
        }
        let program = out.to_mut();
        let mut given = Given(HashMap::new());
        for (comp, at) in found {
            let (old, new, ty) = split(program, comp, at);
            given.0.insert((comp, old), (new, ty));
        }
        write::walk_program(&mut given, program);
    }
}

fn may_follow(prop: &Prop) -> bool {
    let default = prop.default.as_ref();
    default.is_some_and(|code| reads_cells(code) && !has_views(code))
}

/// Whether a default is more than a value that is always the same, or something to show, which has a style.
fn is_code(prop: &Prop) -> bool {
    let default = prop.default.as_ref();
    may_follow(prop) || default.is_some_and(|code| has_views(code) || is_text_view(code))
}

fn is_text_view(code: &Code) -> bool {
    matches!(code.expr.kind, ExprKind::Convert(Conversion::TextView, _))
}

/// Which properties of which components have such a default, and are left out somewhere.
fn followers(
    program: &Program,
    left_out: &HashSet<(CompId, CellId)>,
    open: &[CompId],
) -> Vec<(CompId, usize)> {
    let services = Calls::of(program);
    let facts = Facts::of(program, &services, open, false);
    let mut found = Vec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        if !matches!(comp.kind, CompKind::View) {
            continue;
        }
        for (at, prop) in comp.props.iter().enumerate() {
            let default = prop.default.as_ref().filter(|_| may_follow(prop));
            if left_out.contains(&(id, prop.cell))
                && default.is_some_and(|code| {
                    open.contains(&id) || facts.can_change(program, &services, id, code)
                })
            {
                found.push((id, at));
            }
        }
    }
    found
}

/// Makes a property a computed value. Gives its cell, the new one for what is given, and the type of that.
fn split(program: &mut Program, comp: CompId, at: usize) -> (CellId, CellId, TyId) {
    let old = program.comps[comp].props[at].cell;
    let ty = program.comps[comp].cells[old].ty;
    let given_ty = program.types.intern(Ty::Optional(ty));
    let of = &mut program.comps[comp];
    let (name, span) = (of.cells[old].name, of.cells[old].span);
    let new = of.cells.push(Cell {
        name,
        ty: given_ty,
        kind: CellKind::Prop,
        block: None,
        span,
    });
    let expr = |kind, ty| Expr { kind, ty, span };
    let none = Code::constant(expr(ExprKind::None, given_ty));
    let prop = &mut of.props[at];
    prop.cell = new;
    let mut code = prop.default.replace(none).expect("it has a default");
    let it = code.locals.push(Local {
        name,
        ty,
        mutable: false,
        span,
    });
    let arm = |pattern, body| Arm {
        pattern,
        guard: None,
        body,
    };
    let arms = vec![
        arm(
            Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(it)))),
            expr(ExprKind::Local(it), ty),
        ),
        arm(Pattern::None, code.expr),
    ];
    let given = Box::new(expr(ExprKind::Cell(new), given_ty));
    code.expr = expr(ExprKind::Match(given, arms), ty);
    code.deps.insert(new.index());
    of.cells[old].kind = CellKind::Computed(code);
    (old, new, given_ty)
}

/// The properties whose default is code that some use doesn't give a value.
struct LeftOut<'p> {
    program: &'p Program,
    found: HashSet<(CompId, CellId)>,
}

impl<'p> LeftOut<'p> {
    fn of(program: &'p Program, open: &[CompId]) -> HashSet<(CompId, CellId)> {
        let mut out = Self {
            program,
            found: HashSet::new(),
        };
        // An address gives only what stands in it.
        for route in program.app.iter().flat_map(|app| &app.routes) {
            out.used(route.comp, &[]);
        }
        for comp in open {
            out.used(*comp, &[]);
        }
        read::walk_program(&mut out, program);
        out.found
    }

    fn used(&mut self, comp: CompId, given: &[CellId]) {
        let props = self.program.comps[comp].props.iter();
        let props = props.filter(|prop| is_code(prop) && !given.contains(&prop.cell));
        self.found.extend(props.map(|prop| (comp, prop.cell)));
    }
}

impl Visitor for LeftOut<'_> {
    fn comp_use(&mut self, usage: &CompUse) {
        let given: Vec<CellId> = usage.props.iter().map(|(cell, _)| *cell).collect();
        self.used(usage.comp, &given);
        read::walk_comp_use(self, usage);
    }
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Render(render) = &e.kind {
            let given: Vec<CellId> = render.props.iter().map(|(cell, _)| *cell).collect();
            self.used(render.comp, &given);
        }
        read::walk_expr(self, e);
    }
}

/// Gives values to the new properties: the old cell of each, with the new one and its type.
struct Given(HashMap<(CompId, CellId), (CellId, TyId)>);

impl Given {
    fn change(&self, comp: CompId, cell: &mut CellId, value: &mut Expr) {
        if let Some((new, ty)) = self.0.get(&(comp, *cell)) {
            *cell = *new;
            let span = value.span;
            let given = std::mem::replace(value, Expr::new(ExprKind::None, *ty, span));
            value.kind = ExprKind::Some(Box::new(given));
        }
    }
}

impl VisitorMut for Given {
    fn comp_use(&mut self, usage: &mut CompUse) {
        for (cell, code) in &mut usage.props {
            self.change(usage.comp, cell, &mut code.expr);
        }
        write::walk_comp_use(self, usage);
    }
    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Render(render) = &mut e.kind {
            for (cell, value) in &mut render.props {
                self.change(render.comp, cell, value);
            }
        }
        write::walk_expr(self, e);
    }
}
